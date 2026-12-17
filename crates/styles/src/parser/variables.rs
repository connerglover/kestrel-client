//! Delayed evaluation for custom properties and their consumers. Only typed
//! declarations survive compilation, so frame-time queries do no substitution.
use super::*;
use std::rc::Rc;

const MAX_DEPTH: usize = 16;
const MAX_TOKENS: usize = 65_536;
const MAX_BYTES: usize = 1024 * 1024;

pub(super) enum Token<'a> {
    Text(&'a str),
    Group(&'a str, Vec<Token<'a>>),
    Reference(&'a str, Vec<Token<'a>>),
}

impl<'a> Parser<'a> {
    // Look only as far as this value's terminator. Ignore semicolons and
    // references inside comments, including unterminated comments.
    pub(super) fn has_reference(&self) -> Result<bool, Diagnostic> {
        let mut p = Parser::new(self.source, self.layer);
        p.pos = self.pos;
        loop {
            p.whitespace()?;
            if p.rest().is_empty() || p.rest().starts_with([';', '}']) {
                return Ok(false);
            }
            if p.rest().starts_with("var(") {
                return Ok(true);
            }
            let Some(next) = p.rest().find([';', '}', '/', 'v']) else {
                return Ok(false);
            };
            p.pos += next.max(1);
        }
    }

    // Retain tokens rather than substituting substrings. In particular a
    // custom value cannot manufacture a unit, identifier or declaration.
    pub(super) fn expression(
        &mut self,
        depth: usize,
        math: bool,
    ) -> Result<Vec<Token<'a>>, Diagnostic> {
        if depth > MAX_DEPTH {
            return Err(self.error("value nesting limit exceeded"));
        }
        let mut tokens = Vec::new();
        let mut need_value = true;
        loop {
            let end = self.pos;
            self.whitespace()?;
            let start = self.pos;
            if self.rest().is_empty() || self.rest().starts_with([';', ')']) {
                if need_value {
                    return Err(self.error("expected a value"));
                }
                self.pos = end;
                return Ok(tokens);
            }
            if self.rest().starts_with(',')
                || (math && !need_value && self.rest().starts_with(['+', '-', '*', '/']))
            {
                if need_value {
                    return Err(self.error("expected a value before comma"));
                }
                self.pos += 1;
                tokens.push(Token::Text(&self.source[start..self.pos]));
                need_value = true;
                continue;
            }
            if !need_value && (math || start == end) {
                return Err(self.error("expected a separator between values"));
            }
            need_value = false;
            if self.eat("var(") {
                self.expect("--", "expected a custom property name")?;
                let name = self.ident()?;
                self.whitespace()?;
                let fallback = if self.eat(",") {
                    self.expression(depth + 1, false)?
                } else {
                    Vec::new()
                };
                self.expect(")", "expected a closing parenthesis after variable")?;
                tokens.push(Token::Reference(name, fallback));
            } else if self.function().is_some()
                || (!math && self.eat("linear-gradient("))
                || (math && self.eat("("))
            {
                let open = &self.source[start..self.pos];
                let group = self.expression(depth + 1, open != "linear-gradient(")?;
                self.expect(")", "expected a closing parenthesis")?;
                tokens.push(Token::Group(open, group));
            } else {
                if !math && self.rest().starts_with('#') {
                    self.color()?;
                } else if math
                    || ![
                        "none",
                        "solid",
                        "resource",
                        "interface",
                        "asset(self)",
                        "cover",
                        "contain",
                        "stretch",
                        "tile",
                    ]
                    .into_iter()
                    .any(|word| self.eat(word))
                {
                    self.literal()?;
                }
                tokens.push(Token::Text(&self.source[start..self.pos]));
            }
        }
    }
}

#[derive(Clone)]
pub(super) struct Rule<'a> {
    pub source: &'a str,
    pub layer: Layer,
    pub span: Range<usize>,
    pub name: &'a str,
    pub property: Option<Property>,
    pub tokens: Rc<[Token<'a>]>,
    pub pressed: bool,
    pub named: bool,
}

impl Rule<'_> {
    fn error(&self, message: impl Into<String>) -> Diagnostic {
        Diagnostic::new(self.source, self.layer, self.span.clone(), message)
    }

    fn priority(&self) -> (Layer, bool, bool, usize) {
        (self.layer, self.named, self.pressed, self.span.start)
    }
}

#[derive(Default)]
pub(super) struct Rules<'a> {
    any: Vec<Rule<'a>>,
    named: BTreeMap<&'a str, Vec<Rule<'a>>>,
}

impl<'a> Rules<'a> {
    pub(super) fn add(&mut self, list: &[Selector<'a>], rule: Rule<'a>) {
        for selector in list {
            let dst = match selector.id {
                Some(id) => self.named.entry(id).or_default(),
                None => &mut self.any,
            };
            dst.push(Rule {
                pressed: rule.pressed || selector.pressed,
                named: selector.id.is_some(),
                ..rule.clone()
            });
        }
    }

    pub(super) fn resolve(self, sheet: &mut Sheet) -> Result<(), Diagnostic> {
        let mut budget = Work::default();
        self.target(&[], &mut sheet.any, &mut budget)?;
        for (id, local) in &self.named {
            self.target(
                local,
                sheet.named.entry(id.to_string()).or_default(),
                &mut budget,
            )?;
        }
        Ok(())
    }

    fn target(
        &self,
        local: &[Rule<'a>],
        dst: &mut Target,
        budget: &mut Work,
    ) -> Result<(), Diagnostic> {
        let all = || self.any.iter().chain(local);
        // Limit even repeated visits to shadowed declarations in a large
        // universal block, which do not otherwise cost expanded tokens.
        budget.visits += self.any.len() + local.len();
        if budget.visits > MAX_TOKENS {
            return Err(local[0].error("variable cascade limit exceeded"));
        }
        let has_pressed = all().any(|rule| rule.pressed);
        for pressed in [false, true] {
            if pressed && !has_pressed {
                break;
            }
            let applicable = || all().filter(|rule| pressed || !rule.pressed);
            let mut resolver = Resolver::default();
            for rule in applicable().filter(|rule| rule.property.is_none()) {
                if resolver
                    .defs
                    .get(rule.name)
                    .is_none_or(|old| old.priority() <= rule.priority())
                {
                    resolver.defs.insert(rule.name, rule);
                }
            }
            // Check all winners, even tokens not consumed by a widget yet.
            for rule in applicable() {
                if let Some(property) = rule.property {
                    let result = resolver.expand(rule, &rule.tokens, 0, true, budget)?;
                    let value = value(property, &result.text).map_err(|e| rule.error(e.message))?;
                    let declaration = Declaration {
                        property,
                        value,
                        span: rule.span.clone(),
                        single_target: false,
                        level: rule.layer,
                        pressed: rule.pressed,
                        named: rule.named,
                    };
                    if !has_pressed {
                        dst.add(true, declaration.clone());
                    }
                    dst.add(pressed, declaration);
                } else if resolver.defs[rule.name].priority() == rule.priority() {
                    resolver.variable(rule.name, 0, budget)?;
                    // Named targets only store their own wins. Universal
                    // definitions remain available from the shared target.
                    if local.is_empty() || rule.named {
                        let origins = dst.custom.entry(rule.name.to_owned()).or_default();
                        let origin = Some((rule.layer, rule.span.clone()));
                        if !has_pressed {
                            origins[1] = origin.clone();
                        }
                        origins[pressed as usize] = origin;
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Work {
    visits: usize,
    tokens: usize,
    bytes: usize,
}

impl Work {
    fn charge(&mut self, rule: &Rule, tokens: usize, bytes: usize) -> Result<(), Diagnostic> {
        self.tokens += tokens;
        self.bytes += bytes;
        if self.tokens > MAX_TOKENS || self.bytes > MAX_BYTES {
            return Err(rule.error("variable expansion limit exceeded"));
        }
        Ok(())
    }
}

#[derive(Default)]
struct Expansion {
    text: String,
    tokens: usize,
    depth: usize,
}

#[derive(Default)]
struct Resolver<'a> {
    defs: BTreeMap<&'a str, &'a Rule<'a>>,
    cache: BTreeMap<&'a str, Rc<Expansion>>,
    stack: Vec<&'a str>,
}

impl<'a> Resolver<'a> {
    fn variable(
        &mut self,
        name: &'a str,
        depth: usize,
        budget: &mut Work,
    ) -> Result<Rc<Expansion>, Diagnostic> {
        let rule = self.defs[name];
        if let Some(result) = self.cache.get(name) {
            if depth + result.depth > MAX_DEPTH {
                return Err(rule.error("variable nesting limit exceeded"));
            }
            return Ok(result.clone());
        }
        if self.stack.contains(&name) {
            self.stack.push(name);
            return Err(rule.error(format!("variable cycle: --{}", self.stack.join(" -> --"))));
        }
        self.stack.push(name);
        let result = Rc::new(self.expand(rule, &rule.tokens, depth, true, budget)?);
        self.stack.pop();
        self.cache.insert(name, result.clone());
        Ok(result)
    }

    fn expand(
        &mut self,
        rule: &'a Rule,
        tokens: &[Token<'a>],
        depth: usize,
        active: bool,
        budget: &mut Work,
    ) -> Result<Expansion, Diagnostic> {
        if depth > MAX_DEPTH {
            return Err(rule.error("variable nesting limit exceeded"));
        }
        let mut out = Expansion::default();
        for token in tokens {
            if !out.text.is_empty() {
                out.text.push(' ');
            }
            match token {
                Token::Text(text) => {
                    budget.charge(rule, 1, text.len() + 1)?;
                    out.text.push_str(text);
                    out.tokens += 1;
                }
                Token::Group(open, inner) => {
                    let group = self.expand(rule, inner, depth + 1, active, budget)?;
                    budget.charge(rule, 2, open.len() + 2)?;
                    out.text.push_str(open);
                    out.text.push_str(&group.text);
                    out.text.push(')');
                    out.tokens += group.tokens + 2;
                    out.depth = out.depth.max(group.depth + 1);
                }
                Token::Reference(name, fallback) => {
                    // Walk even dormant fallback edges to catch indirect cycles.
                    let defined = self.defs.contains_key(name);
                    let alternate =
                        self.expand(rule, fallback, depth + 1, active && !defined, budget)?;
                    out.depth = out.depth.max(alternate.depth + 1);
                    if defined {
                        let result = self.variable(name, depth + 1, budget)?;
                        budget.charge(rule, result.tokens, result.text.len() + 1)?;
                        out.text.push_str(&result.text);
                        out.tokens += result.tokens;
                        out.depth = out.depth.max(result.depth + 1);
                    } else if !fallback.is_empty() {
                        out.text.push_str(&alternate.text);
                        out.tokens += alternate.tokens;
                    } else if active {
                        return Err(rule.error(format!("missing custom property --{name}")));
                    } else {
                        // An unused missing reference still costs a lookup.
                        budget.charge(rule, 1, 0)?;
                    }
                }
            }
        }
        Ok(out)
    }
}
