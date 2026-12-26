//! Parser and static checks for theme files. See docs/themes.md for the language.
use crate::value::{FUNCTIONS, Value};
use std::{collections::HashSet, fmt, ops::Range, rc::Rc};

pub type Name = Rc<str>;
const DEPTH: usize = 48;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Pos {
    pub line: u32,
    pub column: u32,
    pub byte: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub at: Pos,
    pub message: String,
}
impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Line {}, column {}: {}",
            self.at.line, self.at.column, self.message
        )
    }
}
impl std::error::Error for Problem {}
type Result<T> = std::result::Result<T, Problem>;

fn fail<T>(at: Pos, message: impl Into<String>) -> Result<T> {
    Err(Problem {
        at,
        message: message.into(),
    })
}

#[derive(Debug)]
pub enum Expr {
    Lit(Value),
    Name(Name, Pos),
    Field(Box<Expr>, Name),
    List(Vec<Expr>),
    Call(&'static str, Vec<Expr>),
    Not(Box<Expr>),
    Neg(Box<Expr>),
    Bin(&'static str, Box<Expr>, Box<Expr>),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease {
    Linear,
    Smooth,
    Out,
    Spring,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    pub ms: f64,
    pub ease: Ease,
}

#[derive(Debug)]
pub enum Action {
    Set(Name, Expr, Pos),
    Call(Name, Vec<Expr>, Pos),
    If(Expr, Vec<Action>, Vec<Action>),
}

#[derive(Debug)]
pub struct Element {
    pub kind: &'static str,
    pub at: Pos,
    pub items: Rc<Vec<Item>>,
}

#[derive(Debug)]
pub enum Item {
    Prop(&'static str, Expr, Pos),
    Node(Element),
    Part(Name, Vec<Expr>, Pos),
    If(Expr, Vec<Item>, Vec<Item>),
    Each(Name, Expr, Vec<Item>, Pos),
    Let(Name, Expr),
    On(&'static str, Rc<Vec<Action>>),
    Enter(Timing, Vec<(&'static str, Expr)>),
    Animate(Vec<&'static str>, Timing),
}

#[derive(Debug)]
pub struct Part {
    pub name: Name,
    pub params: Vec<Name>,
    pub items: Rc<Vec<Item>>,
    pub at: Pos,
}
#[derive(Debug)]
pub struct State {
    pub name: Name,
    pub first: Expr,
    pub saved: bool,
    pub at: Pos,
}

/// Where something is written in a theme's file, for tools that change it.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub all: Range<usize>,
    /// How deep it is nested. What it contains follows it, one deeper.
    pub depth: usize,
    pub what: Thing,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Thing {
    Prop {
        name: &'static str,
        value: Range<usize>,
    },
    /// `inner` is what stands between the braces.
    Element {
        kind: &'static str,
        inner: Range<usize>,
    },
    Part {
        name: Name,
        args: Vec<Range<usize>>,
    },
    If {
        test: Range<usize>,
        inner: Vec<Range<usize>>,
    },
    Each {
        inner: Range<usize>,
    },
    On {
        event: &'static str,
        inner: Range<usize>,
    },
    /// A let, enter or animate line.
    Rule,
    Let {
        name: Name,
        value: Range<usize>,
    },
    Definition {
        name: Name,
        params: Vec<Name>,
        inner: Range<usize>,
    },
    Screen {
        name: Name,
        inner: Range<usize>,
    },
}

#[derive(Debug, Default)]
pub struct File {
    pub spots: Vec<Spot>,
    pub meta: Vec<(Name, Value, Pos)>,
    pub window: Vec<(Name, Value, Pos)>,
    pub fonts: Vec<(Name, Pos)>,
    pub states: Vec<State>,
    pub lets: Vec<(Name, Expr)>,
    pub parts: Vec<Part>,
    pub screens: Vec<(Name, Rc<Vec<Item>>)>,
    pub keys: Vec<(Name, Rc<Vec<Action>>)>,
}

pub const KINDS: &[&str] = &["box", "row", "column", "text", "icon", "image", "input"];
pub const EVENTS: &[&str] = &[
    "click",
    "slide",
    "carry",
    "submit",
    "change",
    "swipe_left",
    "swipe_right",
    "outside",
    "leave",
];
pub const PROPS: &[&str] = &[
    "width",
    "height",
    "min_width",
    "max_width",
    "min_height",
    "max_height",
    "grow",
    "shrink",
    "padding",
    "margin",
    "gap",
    "align",
    "justify",
    "self",
    "wrap",
    "absolute",
    "left",
    "top",
    "right",
    "bottom",
    "aspect",
    "fill",
    "fill2",
    "angle",
    "radius",
    "pixel",
    "border",
    "border_color",
    "dash",
    "shadow",
    "shadow_color",
    "shadow_y",
    "shadow_tint",
    "glow",
    "flow",
    "glow_color",
    "rotate",
    "mask",
    "blend",
    "border_picture",
    "edge",
    "edges",
    "pack",
    "locked",
    "together",
    "opacity",
    "x",
    "y",
    "scale",
    "clip",
    "scroll",
    "glass",
    "saturate",
    "bend",
    "bevel",
    "shine",
    "fringe",
    "source",
    "zoom",
    "focus_x",
    "focus_y",
    "fit",
    "cut",
    "cut_of",
    "crisp",
    "text",
    "own",
    "runs",
    "name_font",
    "name_color",
    "size",
    "weight",
    "color",
    "font",
    "line",
    "spacing",
    "text_align",
    "path",
    "view",
    "stroke",
    "bind",
    "placeholder",
    "autofocus",
    "caret",
    "lines",
    "label",
    "disabled",
    "modal",
    "drag",
    "hidden",
    "piece",
    "ring",
    "ring_width",
    "default",
    "limit",
    "value",
    "step",
];
/// Words with a fixed meaning. They read as text.
pub const WORDS: &[&str] = &[
    "auto", "start", "center", "end", "between", "stretch", "left", "right", "cover", "contain",
];
const LOCALS: &[&str] = &["hover", "pressed", "focus", "primed"];
const GLOBALS: &[&str] = &["width", "height", "time"];

fn known(list: &'static [&'static str], name: &str) -> Option<&'static str> {
    list.iter().find(|s| **s == name).copied()
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Ident(Name),
    Lit(Value),
    Ms(f64),
    Sign(&'static str),
    End,
}

fn lex(source: &str) -> Result<Vec<(Token, Pos, usize)>> {
    const SIGNS: &[&str] = &[
        "==", "!=", "<=", ">=", "{", "}", "(", ")", "[", "]", ":", ";", ",", ".", "+", "-", "*",
        "/", "<", ">", "?", "=",
    ];
    let mut out = Vec::new();
    let mut rest = source;
    let mut at = Pos {
        line: 1,
        column: 1,
        byte: 0,
    };
    let step = |rest: &mut &str, at: &mut Pos, bytes: usize| {
        for c in rest[..bytes].chars() {
            if c == '\n' {
                at.line += 1;
                at.column = 1;
            } else {
                at.column += 1;
            }
        }
        at.byte += bytes as u32;
        *rest = &rest[bytes..];
    };
    while let Some(c) = rest.chars().next() {
        let start = at;
        if c.is_whitespace() {
            step(&mut rest, &mut at, c.len_utf8());
            continue;
        }
        if rest.starts_with("//") {
            let n = rest.find('\n').unwrap_or(rest.len());
            step(&mut rest, &mut at, n);
            continue;
        }
        let run = |f: fn(char) -> bool| rest.find(|c| !f(c)).unwrap_or(rest.len());
        let (token, used) = if c.is_ascii_alphabetic() || c == '_' {
            let n = run(|c| c.is_ascii_alphanumeric() || c == '_');
            let token = match &rest[..n] {
                "true" => Token::Lit(true.into()),
                "false" => Token::Lit(false.into()),
                "none" => Token::Lit(Value::Null),
                word => Token::Ident(word.into()),
            };
            (token, n)
        } else if c.is_ascii_digit() {
            let n = run(|c| c.is_ascii_digit() || c == '.');
            let Ok(value) = rest[..n].parse::<f64>() else {
                return fail(start, "This number is not valid.");
            };
            let tail = &rest[n..];
            if tail.starts_with('%') {
                (Token::Lit(Value::Percent(value)), n + 1)
            } else if tail.starts_with("ms") {
                (Token::Ms(value), n + 2)
            } else {
                (Token::Lit(value.into()), n)
            }
        } else if c == '#' {
            let n = 1 + rest[1..]
                .find(|c: char| !c.is_ascii_hexdigit())
                .unwrap_or(rest.len() - 1);
            let mut hex = rest[1..n].to_string();
            if matches!(hex.len(), 3 | 4) {
                hex = hex.chars().flat_map(|c| [c, c]).collect();
            }
            if !matches!(hex.len(), 6 | 8) {
                return fail(start, "Colors need 3, 4, 6 or 8 hexadecimal digits.");
            }
            let mut color = [1.; 4];
            for (i, channel) in color.iter_mut().enumerate().take(hex.len() / 2) {
                *channel =
                    u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0) as f32 / 255.;
            }
            (Token::Lit(Value::Color(color)), n)
        } else if c == '"' {
            let mut text = String::new();
            let mut chars = rest.char_indices().skip(1);
            let end = loop {
                match chars.next() {
                    None | Some((_, '\n')) => {
                        return fail(start, "This text has no closing quote.");
                    }
                    Some((i, '"')) => break i + 1,
                    Some((_, '\\')) => match chars.next() {
                        Some((_, 'n')) => text.push('\n'),
                        Some((_, c @ ('"' | '\\'))) => text.push(c),
                        _ => return fail(start, "Use \\n, \\\" or \\\\ after a backslash."),
                    },
                    Some((_, c)) => text.push(c),
                }
            };
            (Token::Lit(text.as_str().into()), end)
        } else if let Some(sign) = SIGNS.iter().find(|s| rest.starts_with(**s)) {
            (Token::Sign(sign), sign.len())
        } else {
            return fail(start, format!("Unexpected character {c:?}."));
        };
        out.push((token, start, start.byte as usize + used));
        step(&mut rest, &mut at, used);
    }
    out.push((Token::End, at, source.len()));
    Ok(out)
}

/// All quoted text in a theme, used to find its pictures before drawing.
pub fn texts(source: &str) -> Result<Vec<Name>> {
    Ok(lex(source)?
        .into_iter()
        .filter_map(|(t, ..)| match t {
            Token::Lit(Value::Text(s)) => Some(s),
            _ => None,
        })
        .collect())
}

/// Every name in a theme.
pub fn names(source: &str) -> Result<HashSet<Name>> {
    let names = lex(source)?.into_iter().filter_map(|(t, ..)| match t {
        Token::Ident(name) => Some(name),
        _ => None,
    });
    Ok(names.collect())
}

/// The choices in a value such as `hover ? a : b`: each test with its value,
/// and last the value without one. A plain value has only that.
#[allow(clippy::type_complexity)]
pub fn choices(value: &str) -> Result<Vec<(Option<Range<usize>>, Range<usize>)>> {
    let mut p = Parser::new(value)?;
    let mut out = Vec::new();
    loop {
        let (_, test) = p.spanned(|p| p.binary(0))?;
        if !p.eat("?") {
            out.push((None, test));
            break;
        }
        let (_, yes) = p.spanned(Parser::expr)?;
        p.need(":")?;
        out.push((Some(test), yes));
    }
    match p.peek() {
        Token::End => Ok(out),
        _ => fail(p.at(), "Use one value here."),
    }
}

/// The values a theme compares or sets each name to, such as the pages in
/// `page == "home"`.
pub fn heard(source: &str) -> Result<Vec<(Name, Vec<Value>)>> {
    let tokens = lex(source)?;
    let mut out: Vec<(Name, Vec<Value>)> = Vec::new();
    for (i, w) in tokens.windows(3).enumerate() {
        let (Token::Ident(name), Token::Sign(sign), Token::Lit(v @ Value::Text(_))) =
            (&w[0].0, &w[1].0, &w[2].0)
        else {
            continue;
        };
        let before = i.checked_sub(1).map(|i| &tokens[i].0);
        let field = before == Some(&Token::Sign("."));
        let set = matches!(before, Some(Token::Ident(b)) if matches!(&**b, "set" | "state"));
        if field || !(matches!(*sign, "==" | "!=") || (*sign == "=" && set)) {
            continue;
        }
        let slot = match out.iter_mut().find(|o| o.0 == *name) {
            Some(slot) => slot,
            None => {
                out.push((name.clone(), Vec::new()));
                out.last_mut().expect("just added")
            }
        };
        if !slot.1.contains(v) {
            slot.1.push(v.clone());
        }
    }
    Ok(out)
}

/// Read one value on its own.
pub fn value(value: &str) -> Result<Expr> {
    let mut p = Parser::new(value)?;
    let e = p.expr()?;
    match p.peek() {
        Token::End => Ok(e),
        _ => fail(p.at(), "Use one value here."),
    }
}

/// The plain value that a piece of a theme stands for, unless it is a formula.
pub fn plain(value: &str) -> Option<Value> {
    let mut p = Parser::new(value).ok()?;
    let e = p.expr().ok()?;
    match (e, p.peek()) {
        (Expr::Lit(v), Token::End) => Some(v),
        (Expr::Neg(e), Token::End) => match *e {
            Expr::Lit(Value::Num(n)) => Some(Value::Num(-n)),
            Expr::Lit(Value::Percent(n)) => Some(Value::Percent(-n)),
            _ => None,
        },
        _ => None,
    }
}

struct Parser {
    tokens: Vec<(Token, Pos, usize)>,
    next: usize,
    depth: usize,
    spots: Vec<Spot>,
    level: usize,
    /// The last finished block, branches and list of values.
    inner: Range<usize>,
    branches: Vec<Range<usize>>,
    list: Vec<Range<usize>>,
}

impl Parser {
    fn new(source: &str) -> Result<Self> {
        Ok(Self {
            tokens: lex(source)?,
            next: 0,
            depth: 0,
            spots: Vec::new(),
            level: 0,
            inner: 0..0,
            branches: Vec::new(),
            list: Vec::new(),
        })
    }
    fn start(&self) -> usize {
        self.at().byte as usize
    }
    /// Where the last taken token ended.
    fn end(&self) -> usize {
        self.tokens[self.next.saturating_sub(1)].2
    }
    fn spanned<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<(T, Range<usize>)> {
        let start = self.start();
        let out = f(self)?;
        Ok((out, start..self.end()))
    }
    /// Note where something is written. `f` also says what it is.
    fn spot<T>(
        &mut self,
        start: usize,
        f: impl FnOnce(&mut Self) -> Result<(T, Thing)>,
    ) -> Result<T> {
        let slot = self.spots.len();
        self.spots.push(Spot {
            all: start..start,
            depth: self.level,
            what: Thing::Rule,
        });
        self.level += 1;
        let (out, what) = f(self)?;
        self.level -= 1;
        self.spots[slot].all.end = self.end();
        self.spots[slot].what = what;
        Ok(out)
    }

    fn at(&self) -> Pos {
        self.tokens[self.next].1
    }
    fn peek(&self) -> &Token {
        &self.tokens[self.next].0
    }
    fn after(&self) -> &Token {
        &self.tokens[(self.next + 1).min(self.tokens.len() - 1)].0
    }
    fn take(&mut self) -> Token {
        let t = self.tokens[self.next].0.clone();
        self.next = (self.next + 1).min(self.tokens.len() - 1);
        t
    }
    fn eat(&mut self, sign: &str) -> bool {
        let yes = matches!(self.peek(), Token::Sign(s) if *s == sign);
        if yes {
            self.take();
        }
        yes
    }
    fn word(&mut self, word: &str) -> bool {
        let yes = matches!(self.peek(), Token::Ident(s) if &**s == word);
        if yes {
            self.take();
        }
        yes
    }
    fn need(&mut self, sign: &str) -> Result<()> {
        if self.eat(sign) {
            Ok(())
        } else {
            fail(self.at(), format!("Expected {sign} here."))
        }
    }
    fn ident(&mut self, what: &str) -> Result<Name> {
        let at = self.at();
        match self.take() {
            Token::Ident(s) => Ok(s),
            _ => fail(at, format!("Expected {what} here.")),
        }
    }
    fn string(&mut self, what: &str) -> Result<Name> {
        let at = self.at();
        match self.take() {
            Token::Lit(Value::Text(s)) => Ok(s),
            _ => fail(at, format!("Expected {what} in quotes.")),
        }
    }
    fn nest<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.depth += 1;
        if self.depth > DEPTH {
            return fail(self.at(), "This is nested too deeply.");
        }
        let result = f(self);
        self.depth -= 1;
        result
    }

    fn expr(&mut self) -> Result<Expr> {
        self.nest(|p| {
            let test = p.binary(0)?;
            if !p.eat("?") {
                return Ok(test);
            }
            let yes = p.expr()?;
            p.need(":")?;
            Ok(Expr::If(test.into(), yes.into(), p.expr()?.into()))
        })
    }
    fn binary(&mut self, level: usize) -> Result<Expr> {
        const LEVELS: &[&[&str]] = &[
            &["or"],
            &["and"],
            &["==", "!=", "<=", ">=", "<", ">"],
            &["+", "-"],
            &["*", "/"],
        ];
        let Some(ops) = LEVELS.get(level) else {
            return self.unary();
        };
        let mut left = self.binary(level + 1)?;
        let mut count = 0;
        loop {
            let op = match self.peek() {
                Token::Sign(s) => known(ops, s),
                Token::Ident(s) => known(ops, s),
                _ => None,
            };
            let Some(op) = op else { return Ok(left) };
            // Bound the tree depth of long chains as well as nested ones.
            count += 1;
            if count > 64 {
                return fail(self.at(), "This expression is too long.");
            }
            self.take();
            left = Expr::Bin(op, left.into(), self.binary(level + 1)?.into());
        }
    }
    fn unary(&mut self) -> Result<Expr> {
        self.nest(|p| {
            if p.word("not") {
                return Ok(Expr::Not(p.unary()?.into()));
            }
            if p.eat("-") {
                return Ok(Expr::Neg(p.unary()?.into()));
            }
            let at = p.at();
            let mut value = match p.take() {
                Token::Lit(v) => Expr::Lit(v),
                Token::Sign("(") => {
                    let e = p.expr()?;
                    p.need(")")?;
                    e
                }
                Token::Sign("[") => Expr::List(p.args("]")?),
                Token::Ident(name) if p.eat("(") => {
                    let args = p.args(")")?;
                    let Some((name, min, max)) = FUNCTIONS.iter().find(|f| *f.0 == *name) else {
                        return fail(at, format!("There is no function called {name}."));
                    };
                    if !(*min..=*max).contains(&args.len()) {
                        return fail(
                            at,
                            format!("{name} takes {min} values, not {}.", args.len()),
                        );
                    }
                    Expr::Call(name, args)
                }
                Token::Ident(name) => match known(WORDS, &name) {
                    Some(word) => Expr::Lit(word.into()),
                    None => Expr::Name(name, at),
                },
                _ => return fail(at, "Expected a value here."),
            };
            while p.eat(".") {
                value = Expr::Field(value.into(), p.ident("a field name")?);
            }
            Ok(value)
        })
    }
    fn args(&mut self, end: &str) -> Result<Vec<Expr>> {
        let mut out = Vec::new();
        let mut list = Vec::new();
        while !self.eat(end) {
            if !out.is_empty() {
                self.need(",")?;
            }
            let (value, span) = self.spanned(Self::expr)?;
            out.push(value);
            list.push(span);
        }
        self.list = list;
        Ok(out)
    }

    fn block<T>(&mut self, mut f: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        self.need("{")?;
        let start = self.end();
        self.nest(|p| {
            let mut out = Vec::new();
            loop {
                while p.eat(";") || p.eat(",") {}
                let end = p.start();
                if p.eat("}") {
                    p.inner = start..end;
                    return Ok(out);
                }
                if *p.peek() == Token::End {
                    return fail(p.at(), "A block is missing its closing }.");
                }
                out.push(f(p)?);
            }
        })
    }
    fn timing(&mut self) -> Result<Timing> {
        let at = self.at();
        let Token::Ms(ms) = self.take() else {
            return fail(at, "Expected a duration such as 200ms.");
        };
        if ms > 10_000. {
            return fail(at, "Animations can last up to 10000ms.");
        }
        let ease = if self.word("linear") {
            Ease::Linear
        } else if self.word("out") {
            Ease::Out
        } else if self.word("spring") {
            Ease::Spring
        } else {
            self.word("smooth");
            Ease::Smooth
        };
        Ok(Timing { ms, ease })
    }
    fn prop(&mut self) -> Result<(&'static str, Pos)> {
        let at = self.at();
        let name = self.ident("a property")?;
        known(PROPS, &name).map(|p| (p, at)).ok_or_else(|| Problem {
            at,
            message: format!("There is no property called {name}."),
        })
    }

    fn item(&mut self) -> Result<Item> {
        self.spot(self.start(), Self::written)
    }
    fn written(&mut self) -> Result<(Item, Thing)> {
        let at = self.at();
        if matches!(self.after(), Token::Sign(":")) {
            let (name, at) = self.prop()?;
            self.need(":")?;
            let (e, value) = self.spanned(Self::expr)?;
            return Ok((Item::Prop(name, e, at), Thing::Prop { name, value }));
        }
        let word = self.ident("a property, an element or a rule")?;
        let mut what = Thing::Rule;
        let item = match &*word {
            "if" => {
                let start = self.start();
                let (test, yes, no) = self.branch(Self::item)?;
                let inner = self.branches.clone();
                // The test ends before the brace of the first branch.
                let test_end = inner[0].start - 1;
                what = Thing::If {
                    test: start..test_end,
                    inner,
                };
                Item::If(test, yes, no)
            }
            "each" => {
                let name = self.ident("a name")?;
                if !self.word("in") {
                    return fail(self.at(), "Expected in here, as in each p in profiles.");
                }
                let list = self.expr()?;
                let body = self.block(Self::item)?;
                let inner = self.inner.clone();
                what = Thing::Each { inner };
                Item::Each(name, list, body, at)
            }
            "let" => {
                let name = self.ident("a name")?;
                self.need("=")?;
                Item::Let(name, self.expr()?)
            }
            "on" => {
                let at = self.at();
                let name = self.ident("an event")?;
                let Some(event) = known(EVENTS, &name) else {
                    return fail(at, format!("There is no event called {name}."));
                };
                let actions = self.block(Self::action)?.into();
                let inner = self.inner.clone();
                what = Thing::On { event, inner };
                Item::On(event, actions)
            }
            "enter" => {
                let timing = self.timing()?;
                Item::Enter(
                    timing,
                    self.block(|p| {
                        let (name, _) = p.prop()?;
                        p.need(":")?;
                        Ok((name, p.expr()?))
                    })?,
                )
            }
            "animate" => {
                let mut props = vec![self.prop()?.0];
                while self.eat(",") {
                    props.push(self.prop()?.0);
                }
                Item::Animate(props, self.timing()?)
            }
            _ if self.eat("(") => {
                let args = self.args(")")?;
                what = Thing::Part {
                    name: word.clone(),
                    args: self.list.clone(),
                };
                Item::Part(word, args, at)
            }
            _ => {
                let Some(kind) = known(KINDS, &word) else {
                    return fail(at, format!("There is no element called {word}."));
                };
                let items = self.block(Self::item)?.into();
                let inner = self.inner.clone();
                what = Thing::Element { kind, inner };
                Item::Node(Element { kind, at, items })
            }
        };
        Ok((item, what))
    }
    #[allow(clippy::type_complexity)]
    fn branch<T>(&mut self, f: fn(&mut Self) -> Result<T>) -> Result<(Expr, Vec<T>, Vec<T>)> {
        let test = self.expr()?;
        let yes = self.block(f)?;
        let mut branches = vec![self.inner.clone()];
        let no = if !self.word("else") {
            Vec::new()
        } else if matches!(self.peek(), Token::Ident(s) if &**s == "if") {
            let start = self.start();
            let next = vec![self.nest(f)?];
            branches.push(start..self.end());
            next
        } else {
            let no = self.block(f)?;
            branches.push(self.inner.clone());
            no
        };
        self.branches = branches;
        Ok((test, yes, no))
    }
    fn action(&mut self) -> Result<Action> {
        let at = self.at();
        let word = self.ident("an action")?;
        Ok(match &*word {
            "if" => {
                let (test, yes, no) = self.branch(Self::action)?;
                Action::If(test, yes, no)
            }
            "set" => {
                let name = self.ident("a state name")?;
                self.need("=")?;
                Action::Set(name, self.expr()?, at)
            }
            _ => {
                self.need("(")?;
                Action::Call(word, self.args(")")?, at)
            }
        })
    }
    fn literals(&mut self) -> Result<Vec<(Name, Value, Pos)>> {
        self.block(|p| {
            let at = p.at();
            let name = p.ident("a name")?;
            p.need(":")?;
            match p.take() {
                Token::Lit(v) => Ok((name, v, at)),
                _ => fail(at, "This needs a plain value."),
            }
        })
    }
    fn file(&mut self) -> Result<File> {
        let mut file = File::default();
        loop {
            let at = self.at();
            if *self.peek() == Token::End {
                file.spots = std::mem::take(&mut self.spots);
                return Ok(file);
            }
            let from = self.start();
            let word = self.ident("theme, window, font, state, let, part, screen or key")?;
            match &*word {
                "theme" => file.meta.extend(self.literals()?),
                "window" => file.window.extend(self.literals()?),
                "font" => file.fonts.push((self.string("a font file")?, at)),
                "state" | "saved" => {
                    let saved = &*word == "saved";
                    if saved && !self.word("state") {
                        return fail(self.at(), "Expected saved state here.");
                    }
                    let name = self.ident("a name")?;
                    self.need("=")?;
                    let first = self.expr()?;
                    file.states.push(State {
                        name,
                        first,
                        saved,
                        at,
                    });
                }
                "let" => {
                    let made = self.spot(from, |p| {
                        let name = p.ident("a name")?;
                        p.need("=")?;
                        let (e, value) = p.spanned(Self::expr)?;
                        let what = Thing::Let {
                            name: name.clone(),
                            value,
                        };
                        Ok(((name, e), what))
                    })?;
                    file.lets.push(made);
                }
                "part" => {
                    let name = self.ident("a part name")?;
                    self.need("(")?;
                    let mut params = Vec::new();
                    while !self.eat(")") {
                        if !params.is_empty() {
                            self.need(",")?;
                        }
                        params.push(self.ident("a name")?);
                    }
                    let items = self.spot(from, |p| {
                        let items = p.block(Self::item)?.into();
                        let what = Thing::Definition {
                            name: name.clone(),
                            params: params.clone(),
                            inner: p.inner.clone(),
                        };
                        Ok((items, what))
                    })?;
                    file.parts.push(Part {
                        name,
                        params,
                        items,
                        at,
                    });
                }
                "screen" => {
                    let name = self.ident("a screen name")?;
                    let items = self.spot(from, |p| {
                        let items = p.block(Self::item)?.into();
                        let what = Thing::Screen {
                            name: name.clone(),
                            inner: p.inner.clone(),
                        };
                        Ok((items, what))
                    })?;
                    file.screens.push((name, items));
                }
                "key" => {
                    let name = self.string("a shortcut")?;
                    let name = name.to_lowercase().replace(' ', "").into();
                    file.keys.push((name, self.block(Self::action)?.into()));
                }
                _ => return fail(at, format!("{word} is not something a theme can declare.")),
            }
        }
    }
}

/// What a host program offers to themes: named data and named actions.
#[derive(Clone, Copy, Debug)]
pub struct Contract {
    pub data: &'static [&'static str],
    pub actions: &'static [(&'static str, usize)],
}

struct Check<'a> {
    file: &'a File,
    contract: Contract,
    names: Vec<Name>,
}

impl Check<'_> {
    fn expr(&self, e: &Expr) -> Result<()> {
        match e {
            Expr::Lit(_) => Ok(()),
            Expr::Name(name, at) if !self.names.contains(name) => {
                fail(*at, format!("Nothing here is called {name}."))
            }
            Expr::Name(..) => Ok(()),
            Expr::Field(e, _) | Expr::Not(e) | Expr::Neg(e) => self.expr(e),
            Expr::List(list) | Expr::Call(_, list) => list.iter().try_for_each(|e| self.expr(e)),
            Expr::Bin(_, a, b) => self.expr(a).and_then(|_| self.expr(b)),
            Expr::If(a, b, c) => [a, b, c].into_iter().try_for_each(|e| self.expr(e)),
        }
    }
    fn state(&self, name: &Name, at: Pos) -> Result<()> {
        if self.file.states.iter().any(|s| s.name == *name) {
            Ok(())
        } else {
            fail(at, format!("There is no state called {name}."))
        }
    }
    fn actions(&self, list: &[Action]) -> Result<()> {
        list.iter().try_for_each(|a| match a {
            Action::Set(name, value, at) => {
                self.state(name, *at)?;
                self.expr(value)
            }
            Action::If(test, yes, no) => {
                self.expr(test)?;
                self.actions(yes)?;
                self.actions(no)
            }
            Action::Call(name, args, at) => {
                match self.contract.actions.iter().find(|a| *a.0 == **name) {
                    None => return fail(*at, format!("There is no action called {name}.")),
                    Some((_, n)) if *n != args.len() => {
                        return fail(*at, format!("{name} takes {n} values, not {}.", args.len()));
                    }
                    _ => {}
                }
                args.iter().try_for_each(|e| self.expr(e))
            }
        })
    }
    fn items(&mut self, list: &[Item]) -> Result<()> {
        let scope = self.names.len();
        for item in list {
            match item {
                Item::Prop("bind", Expr::Name(name, _), at) => self.state(name, *at)?,
                Item::Prop("bind", _, at) => return fail(*at, "bind needs the name of a state."),
                Item::Prop(_, e, _) => self.expr(e)?,
                Item::Node(node) => self.items(&node.items)?,
                Item::Part(name, args, at) => {
                    let Some(part) = self.file.parts.iter().find(|p| p.name == *name) else {
                        return fail(*at, format!("There is no part called {name}."));
                    };
                    if part.params.len() != args.len() {
                        let n = part.params.len();
                        return fail(*at, format!("{name} takes {n} values, not {}.", args.len()));
                    }
                    args.iter().try_for_each(|e| self.expr(e))?;
                }
                Item::If(test, yes, no) => {
                    self.expr(test)?;
                    self.items(yes)?;
                    self.items(no)?;
                }
                Item::Each(name, over, body, _) => {
                    self.expr(over)?;
                    let n = self.names.len();
                    self.names.extend([name.clone(), "index".into()]);
                    self.items(body)?;
                    self.names.truncate(n);
                }
                Item::Let(name, e) => {
                    self.expr(e)?;
                    self.names.push(name.clone());
                }
                Item::On(event, actions) => {
                    // A slide also says where it is, from 0 to 1.
                    let n = self.names.len();
                    if *event == "slide" {
                        self.names.extend(["at".into(), "down".into()]);
                    } else if *event == "carry" {
                        self.names.push("over".into());
                    }
                    self.actions(actions)?;
                    self.names.truncate(n);
                }
                Item::Enter(_, props) => props.iter().try_for_each(|(_, e)| self.expr(e))?,
                Item::Animate(..) => {}
            }
        }
        self.names.truncate(scope);
        Ok(())
    }
}

/// A theme file without a look at what its host provides.
pub fn read(source: &str) -> Result<File> {
    Parser::new(source)?.file()
}

pub fn parse(source: &str, contract: Contract) -> Result<File> {
    let file = read(source)?;
    let mut check = Check {
        file: &file,
        contract,
        names: contract
            .data
            .iter()
            .chain(GLOBALS)
            .map(|s| (*s).into())
            .collect(),
    };
    for state in &file.states {
        check.expr(&state.first)?;
        if check.names.contains(&state.name) {
            return fail(state.at, format!("{} is already in use.", state.name));
        }
    }
    check
        .names
        .extend(file.states.iter().map(|s| s.name.clone()));
    for (name, value) in &file.lets {
        check.expr(value)?;
        check.names.push(name.clone());
    }
    for (_, actions) in &file.keys {
        check.actions(actions)?;
    }
    check.names.extend(LOCALS.iter().map(|s| (*s).into()));
    for part in &file.parts {
        if file
            .parts
            .iter()
            .any(|p| p.name == part.name && p.at != part.at)
        {
            return fail(part.at, format!("Two parts are called {}.", part.name));
        }
        let n = check.names.len();
        check.names.extend(part.params.iter().cloned());
        check.items(&part.items)?;
        check.names.truncate(n);
    }
    for (_, items) in &file.screens {
        check.items(items)?;
    }
    Ok(file)
}
