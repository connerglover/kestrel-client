use super::*;
mod variables;

#[derive(Default)]
pub(super) struct Budget<'a> {
    rules: usize,
    declarations: usize,
    variables: variables::Rules<'a>,
}

impl Budget<'_> {
    pub(super) fn finish(self, sheet: &mut Sheet) -> Result<(), Diagnostic> {
        self.variables.resolve(sheet)
    }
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

// Keep arithmetic dimension-safe before checking the property's value range.
#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Scalar,
    Px,
    Deg,
}

enum Numeric {
    Offset,
    Length,
    FontSize,
    Scale,
    Opacity,
    Angle,
    Blur,
}

#[derive(Clone, Copy)]
struct Number {
    n: f64,
    unit: Unit,
}

impl Number {
    fn parse(s: &str) -> Result<Self, &'static str> {
        let (digits, unit) = if let Some(d) = s.strip_suffix("px") {
            (d, Unit::Px)
        } else if let Some(d) = s.strip_suffix("deg") {
            (d, Unit::Deg)
        } else {
            (s, Unit::Scalar)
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

    fn checked(self, kind: Numeric) -> Result<f32, &'static str> {
        use Numeric::*;
        let Self { n, unit } = self;
        if !n.is_finite() || n.abs() > 1_000_000. || (n != 0. && n as f32 == 0.) {
            return Err("number outside supported range");
        }
        match kind {
            Opacity | Scale if unit != Unit::Scalar => Err("expected a dimensionless number"),
            Angle if unit != Unit::Deg => Err("expected an angle in degrees (deg)"),
            Offset | Length | FontSize | Blur
                if unit != Unit::Px && !(unit == Unit::Scalar && n == 0.) =>
            {
                Err("expected logical pixels (px)")
            }
            FontSize if n <= 0. || n > 256. => Err("font size must be positive and at most 256px"),
            Scale if n <= 0. || n > 32. => Err("scale must be positive and at most 32"),
            Length if n < 0. => Err("expected a nonnegative length"),
            Blur if !(0.0..=16.).contains(&n) => Err("shadow blur must be between 0 and 16px"),
            Opacity if !(0.0..=1.).contains(&n) => Err("opacity must be between 0 and 1"),
            _ => Ok(n as f32),
        }
    }
}

/// Visual controls use the stylesheet grammar with an explicit end-of-input
/// check. A control may supply exactly one complete value.
pub(super) fn value(property: Property, source: &str) -> Result<Value, Diagnostic> {
    let mut p = Parser::new(source, Layer::User);
    p.whitespace()?;
    let parsed = p.property_value(property)?;
    p.whitespace()?;
    if !p.rest().is_empty() {
        return Err(p.error("unexpected text after value"));
    }
    Ok(parsed)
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
                if a.unit != Unit::Scalar && b.unit != Unit::Scalar {
                    return Err(self.error("multiplication needs a scalar"));
                }
                if b.unit != Unit::Scalar {
                    a.unit = b.unit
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
        self.literal()
    }
    fn literal(&mut self) -> Result<Number, Diagnostic> {
        let start = self.pos;
        if self.rest().starts_with(['+', '-']) {
            self.pos += 1;
        }
        self.pos += self
            .rest()
            .bytes()
            .take_while(|b| b.is_ascii_digit() || *b == b'.')
            .count();
        if !self.eat("px") {
            self.eat("deg");
        }
        if self.pos == start {
            return Err(self.error("expected a decimal value"));
        }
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
    has_math: bool,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str, layer: Layer) -> Self {
        Self {
            source,
            layer,
            pos: 0,
            has_math: false,
        }
    }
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
    fn gap(&mut self) -> Result<(), Diagnostic> {
        let start = self.pos;
        self.whitespace()?;
        if self.pos == start {
            return Err(self.error("expected space between values"));
        }
        Ok(())
    }
    fn number(&mut self, kind: Numeric) -> Result<f32, Diagnostic> {
        let start = self.pos;
        let number = if let Some(func) = self.function() {
            self.has_math = true;
            self.call(func, 1)?
        } else {
            self.literal()?
        };
        number
            .checked(kind)
            .map_err(|msg| Diagnostic::new(self.source, self.layer, start..self.pos, msg))
    }
    fn color(&mut self) -> Result<[u8; 4], Diagnostic> {
        let start = self.pos;
        self.pos += self
            .rest()
            .bytes()
            .take_while(|b| {
                !b.is_ascii_whitespace() && !matches!(b, b'/' | b';' | b'}' | b',' | b')')
            })
            .count();
        color(&self.source[start..self.pos]).ok_or_else(|| {
            Diagnostic::new(
                self.source,
                self.layer,
                start..self.pos,
                "expected #RGB, #RGBA, #RRGGBB or #RRGGBBAA",
            )
        })
    }
    fn gradient(&mut self) -> Result<Value, Diagnostic> {
        self.whitespace()?;
        let angle = self.number(Numeric::Angle)?;
        self.expect(",", "expected a comma before gradient start color")?;
        self.whitespace()?;
        let start = self.color()?;
        self.expect(",", "expected a comma before gradient end color")?;
        self.whitespace()?;
        let end = self.color()?;
        self.expect(")", "expected a closing parenthesis after two colors")?;
        Ok(Value::Gradient(LinearGradient { angle, start, end }))
    }
    fn radii(&mut self) -> Result<Value, Diagnostic> {
        let mut corners = [self.number(Numeric::Length)?; 4];
        for i in 1..4 {
            let end = self.pos;
            self.whitespace()?;
            if self.pos == end || self.rest().is_empty() || self.rest().starts_with(';') {
                // Keep the trailing comment or whitespace outside the edit span.
                self.pos = end;
                break;
            }
            corners[i] = self.number(Numeric::Length)?;
            if i == 1 {
                corners[3] = corners[1];
            }
        }
        Ok(Value::Radii(corners))
    }
    fn property_value(&mut self, property: Property) -> Result<Value, Diagnostic> {
        use Property::*;
        Ok(match property {
            X | Y | OffsetX | OffsetY => Value::Scalar(self.number(Numeric::Offset)?),
            Padding => Value::Scalar(self.number(Numeric::Length)?),
            FontSize => Value::Scalar(self.number(Numeric::FontSize)?),
            Family if self.eat("resource") => Value::Font(crate::FontFamily::Resource),
            Family => {
                self.expect("interface", "expected resource or interface")?;
                Value::Font(crate::FontFamily::Interface)
            }
            Scale => Value::Scalar(self.number(Numeric::Scale)?),
            Opacity => Value::Scalar(self.number(Numeric::Opacity)?),
            Radius => self.radii()?,
            Background if self.eat("linear-gradient(") => self.gradient()?,
            Background | Color => Value::Color(self.color()?),
            BackgroundImage if self.eat("asset(self)") => Value::Image(true),
            BackgroundImage => {
                self.expect("none", "expected asset(self) or none")?;
                Value::Image(false)
            }
            BackgroundSize if self.eat("cover") => Value::ImageSize(crate::BackgroundSize::Cover),
            BackgroundSize if self.eat("contain") => {
                Value::ImageSize(crate::BackgroundSize::Contain)
            }
            BackgroundSize if self.eat("stretch") => {
                Value::ImageSize(crate::BackgroundSize::Stretch)
            }
            BackgroundSize => {
                self.expect("tile", "expected cover, contain, stretch or tile")?;
                Value::ImageSize(crate::BackgroundSize::Tile)
            }
            Border if self.eat("none") => Value::Border(None),
            Border => {
                let width = self.number(Numeric::Length)?;
                self.gap()?;
                if self.eat("solid") {
                    self.gap()?;
                }
                Value::Border(Some(crate::Border {
                    width,
                    color: self.color()?,
                }))
            }
            BoxShadow if self.eat("none") => Value::Shadow(None),
            BoxShadow => {
                let x = self.number(Numeric::Offset)?;
                self.gap()?;
                let y = self.number(Numeric::Offset)?;
                self.gap()?;
                let blur = if self.rest().starts_with('#') {
                    0.
                } else {
                    let px = self.number(Numeric::Blur)?;
                    self.gap()?;
                    px
                };
                Value::Shadow(Some(Shadow {
                    x,
                    y,
                    blur,
                    color: self.color()?,
                }))
            }
        })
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
        budget: &mut Budget<'a>,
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
            let custom = self.eat("--");
            let name = self.ident()?;
            let property = if custom {
                None
            } else {
                Some(Property::parse(name).ok_or_else(|| {
                    Diagnostic::new(
                        self.source,
                        self.layer,
                        start..self.pos,
                        "unknown or unsupported property",
                    )
                })?)
            };
            self.expect(":", "expected a colon after property")?;
            self.whitespace()?;
            budget.declarations += list.len();
            if budget.declarations > MAX_DECLARATIONS {
                return Err(self.error("expanded declaration limit exceeded"));
            }
            let start = self.pos;
            if property.is_none() || self.has_reference()? {
                let tokens = self.expression(0, false)?;
                let rule = variables::Rule {
                    source: self.source,
                    layer: self.layer,
                    span: start..self.pos,
                    name,
                    property,
                    tokens: tokens.into(),
                    pressed: nested,
                    named: false,
                };
                self.expect(";", "expected a semicolon after value")?;
                budget.variables.add(list, rule);
                continue;
            }
            let property = property.expect("custom properties handled above");
            self.has_math = false;
            let parsed = self.property_value(property)?;
            let span = start..self.pos;
            // Preserve comments and expressions inside compound values by
            // appending an override instead of replacing the authored text.
            let patchable = !self.has_math && !self.source[span.clone()].contains("/*");
            self.expect(";", "expected a semicolon after value")?;
            for selector in list {
                let dst = match selector.id {
                    Some(id) => sheet.named.entry(id.to_owned()).or_default(),
                    None => &mut sheet.any,
                };
                let declaration = Declaration {
                    property,
                    value: parsed,
                    span: span.clone(),
                    level: self.layer,
                    pressed: nested || selector.pressed,
                    named: selector.id.is_some(),
                    single_target: list.len() == 1 && !nested && selector.id.is_some() && patchable,
                };
                if !declaration.pressed {
                    dst.add(false, declaration.clone());
                }
                dst.add(true, declaration);
            }
        }
    }
}

pub(super) fn compile<'a>(
    source: &'a str,
    layer: Layer,
    budget: &mut Budget<'a>,
    sheet: &mut Sheet,
) -> Result<(), Diagnostic> {
    let mut p = Parser::new(source, layer);
    p.whitespace()?;
    while !p.rest().is_empty() {
        let selectors = p.selectors()?;
        p.block(&selectors, false, budget, sheet)?;
        p.whitespace()?;
    }
    Ok(())
}
