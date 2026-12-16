use super::*;

#[derive(Default)]
pub(super) struct Budget {
    rules: usize,
    declarations: usize,
}

pub(super) fn valid_id(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn color(s: &str) -> Option<[u8; 4]> {
    let hex = s.strip_prefix('#')?;
    if !matches!(hex.len(), 3 | 4 | 6 | 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut rgba = [255; 4];
    let width = if hex.len() < 5 { 1 } else { 2 };
    for (i, channel) in rgba.iter_mut().take(hex.len() / width).enumerate() {
        let n = u8::from_str_radix(&hex[i * width..(i + 1) * width], 16).ok()?;
        *channel = if width == 1 { n * 17 } else { n };
    }
    Some(rgba)
}

// Stage 1 supports logical lengths and dimensionless values. A separate tag
// prevents accidentally combining e.g. two lengths as a length product.
#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Scalar,
    Px,
}

#[derive(Clone, Copy)]
struct Number {
    n: f64,
    unit: Unit,
}

impl Number {
    fn parse(s: &str) -> Result<Self, &'static str> {
        let (digits, unit) = match s.strip_suffix("px") {
            Some(d) => (d, Unit::Px),
            None => (s, Unit::Scalar),
        };
        let unsigned = digits.strip_prefix(['+', '-']).unwrap_or(digits);
        if unsigned.ends_with('.') || !unsigned.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            return Err("expected a decimal value with compatible units");
        }
        let n = digits
            .parse::<f64>()
            .map_err(|_| "expected a decimal value")?;
        if !n.is_finite()
            || n.abs() > 1_000_000.
            || (n == 0. && unsigned.bytes().any(|b| matches!(b, b'1'..=b'9')))
        {
            return Err("number outside supported range");
        }
        Ok(Self { n, unit })
    }

    fn checked(self, property: Property) -> Result<Value, &'static str> {
        use Property::*;
        let Self { n, unit } = self;
        if !n.is_finite() || n.abs() > 1_000_000. || (n != 0. && n as f32 == 0.) {
            return Err("number outside supported range");
        }
        if matches!(property, Opacity | Scale) {
            if unit != Unit::Scalar {
                return Err("expected a dimensionless number");
            }
        } else if n != 0. && unit != Unit::Px {
            return Err("expected logical pixels (px)");
        }
        match property {
            Color | Background => Err("expected a color"),
            FontSize if n <= 0. || n > 256. => Err("font size must be positive and at most 256px"),
            Scale if n <= 0. || n > 32. => Err("scale must be positive and at most 32"),
            Padding | Radius if n < 0. => Err("expected a nonnegative length"),
            Opacity if !(0.0..=1.).contains(&n) => Err("opacity must be between 0 and 1"),
            _ => Ok(Value::Scalar(n as f32)),
        }
    }
}

pub(super) fn value(property: Property, s: &str) -> Result<Value, &'static str> {
    if matches!(property, Property::Color | Property::Background) {
        return color(s)
            .map(Value::Color)
            .ok_or("expected #RGB, #RGBA, #RRGGBB or #RRGGBBAA");
    }
    Number::parse(s)?.checked(property)
}

#[derive(Clone, Copy)]
enum Function {
    Calc,
    Min,
    Max,
    Clamp,
}

impl Parser<'_> {
    fn function(&mut self) -> Option<Function> {
        if self.eat("calc(") {
            Some(Function::Calc)
        } else if self.eat("min(") {
            Some(Function::Min)
        } else if self.eat("max(") {
            Some(Function::Max)
        } else if self.eat("clamp(") {
            Some(Function::Clamp)
        } else {
            None
        }
    }

    fn call(&mut self, func: Function, depth: usize) -> Result<Number, Diagnostic> {
        if depth > 16 {
            return Err(self.error("math nesting limit exceeded"));
        }
        let mut a = self.sum(depth)?;
        match func {
            Function::Calc => {}
            Function::Min | Function::Max => {
                while self.eat(",") {
                    let b = self.sum(depth)?;
                    if a.unit != b.unit {
                        return Err(self.error("incompatible math units"));
                    }
                    a.n = if matches!(func, Function::Min) {
                        a.n.min(b.n)
                    } else {
                        a.n.max(b.n)
                    };
                }
            }
            Function::Clamp => {
                self.expect(",", "expected the clamp value")?;
                let input = self.sum(depth)?;
                self.expect(",", "expected the clamp maximum")?;
                let end = self.sum(depth)?;
                if a.unit != input.unit || input.unit != end.unit {
                    return Err(self.error("incompatible clamp units"));
                }
                if a.n > end.n {
                    return Err(self.error("clamp bounds out of order"));
                }
                a.n = input.n.clamp(a.n, end.n);
            }
        }
        self.expect(")", "expected a closing parenthesis")?;
        Ok(a)
    }
    fn sum(&mut self, depth: usize) -> Result<Number, Diagnostic> {
        let mut a = self.product(depth)?;
        loop {
            let sign = if self.eat("+") {
                1.
            } else if self.eat("-") {
                -1.
            } else {
                break;
            };
            let b = self.product(depth)?;
            if a.unit != b.unit {
                return Err(self.error("incompatible math units"));
            }
            a.n += sign * b.n;
            if !a.n.is_finite() {
                return Err(self.error("arithmetic overflow"));
            }
        }
        Ok(a)
    }
    fn product(&mut self, depth: usize) -> Result<Number, Diagnostic> {
        let mut a = self.term(depth)?;
        loop {
            self.whitespace()?;
            if self.eat("*") {
                let b = self.term(depth)?;
                if a.unit == Unit::Px && b.unit == Unit::Px {
                    return Err(self.error("multiplication needs a scalar"));
                }
                if b.unit == Unit::Px {
                    a.unit = Unit::Px
                }
                a.n *= b.n;
            } else if self.eat("/") {
                let b = self.term(depth)?;
                if b.unit != Unit::Scalar || b.n == 0. {
                    return Err(self.error("division needs a nonzero scalar"));
                }
                a.n /= b.n;
            } else {
                break;
            }
            if !a.n.is_finite() {
                return Err(self.error("arithmetic overflow"));
            }
        }
        Ok(a)
    }
    fn term(&mut self, depth: usize) -> Result<Number, Diagnostic> {
        self.whitespace()?;
        if let Some(func) = self.function() {
            return self.call(func, depth + 1);
        }
        if self.eat("(") {
            return self.call(Function::Calc, depth + 1);
        }
        let start = self.pos;
        if self.rest().starts_with(['+', '-']) {
            self.pos += 1;
        }
        self.pos += self
            .rest()
            .bytes()
            .take_while(|b| b.is_ascii_digit() || *b == b'.')
            .count();
        self.eat("px");
        Number::parse(&self.source[start..self.pos])
            .map_err(|msg| Diagnostic::new(self.source, self.layer, start..self.pos, msg))
    }
}
#[derive(Clone, Copy)]
struct Selector<'a> {
    id: Option<&'a str>,
    pressed: bool,
}

struct Parser<'a> {
    source: &'a str,
    layer: Layer,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.source[self.pos..]
    }
    fn error(&self, message: &'static str) -> Diagnostic {
        let size = self.rest().chars().next().map_or(0, |c| c.len_utf8());
        Diagnostic::new(self.source, self.layer, self.pos..self.pos + size, message)
    }
    fn eat(&mut self, token: &str) -> bool {
        if !self.rest().starts_with(token) {
            return false;
        }
        self.pos += token.len();
        true
    }
    fn whitespace(&mut self) -> Result<(), Diagnostic> {
        loop {
            self.pos = self.source.len()
                - self
                    .rest()
                    .trim_start_matches(|c: char| c.is_ascii_whitespace())
                    .len();
            if !self.eat("/*") {
                return Ok(());
            }
            let len = self
                .rest()
                .find("*/")
                .ok_or_else(|| self.error("unterminated comment"))?;
            self.pos += len + 2;
        }
    }
    fn expect(&mut self, s: &str, message: &'static str) -> Result<(), Diagnostic> {
        self.whitespace()?;
        if self.eat(s) {
            Ok(())
        } else {
            Err(self.error(message))
        }
    }
    fn ident(&mut self) -> Result<&'a str, Diagnostic> {
        let n = self
            .rest()
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            .count();
        let result = &self.rest()[..n];
        if !valid_id(result) {
            return Err(self.error("expected an ASCII identifier of 1-128 bytes"));
        }
        self.pos += n;
        Ok(result)
    }
    fn selectors(&mut self) -> Result<Vec<Selector<'a>>, Diagnostic> {
        let mut list = Vec::new();
        loop {
            self.whitespace()?;
            let id = if self.eat("#") {
                Some(self.ident()?)
            } else if self.eat("*") || self.rest().starts_with(":pressed") {
                None
            } else {
                return Err(self.error("expected an ID, universal or :pressed selector"));
            };
            let pressed = self.eat(":pressed");
            list.push(Selector { id, pressed });
            if list.len() > MAX_RULES {
                return Err(self.error("selector limit exceeded"));
            }
            self.whitespace()?;
            if !self.eat(",") {
                return Ok(list);
            }
        }
    }
    fn block(
        &mut self,
        list: &[Selector<'a>],
        nested: bool,
        budget: &mut Budget,
        sheet: &mut Sheet,
    ) -> Result<(), Diagnostic> {
        self.expect("{", "expected an opening brace")?;
        budget.rules += list.len();
        if budget.rules > MAX_RULES {
            return Err(self.error("expanded rule limit exceeded"));
        }
        loop {
            self.whitespace()?;
            if self.eat("}") {
                return Ok(());
            }
            if self.rest().is_empty() {
                return Err(self.error("expected a closing brace"));
            }
            if self.eat("&:pressed") {
                if nested || list.iter().any(|s| s.pressed) {
                    return Err(self.error("duplicate pressed state"));
                }
                self.block(list, true, budget, sheet)?;
                continue;
            }
            let start = self.pos;
            let prop = self.ident()?;
            let property = Property::parse(prop).ok_or_else(|| {
                Diagnostic::new(
                    self.source,
                    self.layer,
                    start..self.pos,
                    "unknown or unsupported property",
                )
            })?;
            self.expect(":", "expected a colon after property")?;
            self.whitespace()?;
            let start = self.pos;
            let formula = self.function();
            let parsed = if let Some(func) = formula {
                self.call(func, 1)?
                    .checked(property)
                    .map_err(|m| Diagnostic::new(self.source, self.layer, start..self.pos, m))?
            } else {
                self.pos += self
                    .rest()
                    .bytes()
                    .take_while(|b| !b.is_ascii_whitespace() && !matches!(b, b'/' | b';' | b'}'))
                    .count();
                value(property, &self.source[start..self.pos])
                    .map_err(|m| Diagnostic::new(self.source, self.layer, start..self.pos, m))?
            };
            let span = start..self.pos;
            self.expect(";", "expected a semicolon after value")?;
            // Charge expansion before creating any declarations or map entries.
            budget.declarations += list.len();
            if budget.declarations > MAX_DECLARATIONS {
                return Err(self.error("expanded declaration limit exceeded"));
            }
            for selector in list {
                let dst = match selector.id {
                    Some(id) => sheet.named.entry(id.to_owned()).or_default(),
                    None => &mut sheet.any,
                };
                dst.add(Declaration {
                    property,
                    value: parsed,
                    span: span.clone(),
                    level: self.layer,
                    pressed: nested || selector.pressed,
                    named: selector.id.is_some(),
                    single_target: list.len() == 1
                        && !nested
                        && selector.id.is_some()
                        && formula.is_none(),
                });
            }
        }
    }
}

pub(super) fn compile(
    source: &str,
    layer: Layer,
    budget: &mut Budget,
    sheet: &mut Sheet,
) -> Result<(), Diagnostic> {
    let mut p = Parser {
        source,
        layer,
        pos: 0,
    };
    p.whitespace()?;
    while !p.rest().is_empty() {
        let selectors = p.selectors()?;
        p.block(&selectors, false, budget, sheet)?;
        p.whitespace()?;
    }
    Ok(())
}
