//! Stage 1 KSS override sheets. One literal per property, one exact ID per rule.
//! IDs passed to the API omit the selector's leading '#'.
//! The stage 1 geometry limit is 16,384 logical px, with font sizes up to 256 px.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;

pub const MAX_BYTES: usize = 256 * 1024;
const MAX_RULES: usize = 4096;
const MAX_DECLARATIONS: usize = 16_384;
const MAX_CASCADE_BYTES: usize = 1024 * 1024;
const LAYERS: [&str; 5] = ["framework", "global", "plugin", "element", "user"];
const PORTABLE_IDS: [&str; 2] = ["fps", "keys"];
const MAX_PX: f64 = 16_384.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub x: f32,
    pub y: f32,
    pub padding: f32,
    pub border_radius: f32,
    pub font_size: f32,
    pub opacity: f32,
    /// Straight sRGB with linear alpha.
    pub color: [u8; 4],
    pub background: [u8; 4],
}

impl Default for Style {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            padding: 0.0,
            border_radius: 0.0,
            font_size: 16.0,
            opacity: 1.0,
            color: [255; 4],
            background: [0; 4],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Zero-based layer in a cascade, absent for standalone input or an invalid ID.
    pub layer: Option<usize>,
    /// Half-open UTF-8 byte range in the rejected input.
    pub span: Range<usize>,
    /// One-based line and Unicode scalar column.
    pub line: usize,
    pub column: usize,
    pub message: &'static str,
}

impl Diagnostic {
    pub(crate) fn new(text: &str, span: Range<usize>, message: &'static str) -> Self {
        let prefix = &text[..span.start];
        Self {
            layer: None,
            line: 1 + prefix.bytes().filter(|b| *b == b'\n').count(),
            column: 1 + prefix
                .rsplit('\n')
                .next()
                .unwrap_or_default()
                .chars()
                .count(),
            span,
            message,
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(name) = self.layer.and_then(|i| LAYERS.get(i)) {
            write!(f, "{name} ")?;
        }
        write!(f, "{}:{}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for Diagnostic {}

#[derive(Debug, Default, Clone)]
struct Rule {
    style: Style,
    values: BTreeMap<String, Declaration>,
    close: usize,
}

#[derive(Debug, Clone)]
struct Declaration {
    name: Range<usize>,
    colon: usize,
    literal: Range<usize>,
    semicolon: usize,
}

#[derive(Debug, Clone)]
pub struct Sheet {
    source: Option<String>,
    rules: BTreeMap<String, Rule>,
}

impl Sheet {
    pub fn style(&self, id: &str) -> Style {
        self.rules.get(id).map(|r| r.style).unwrap_or_default()
    }

    /// Export the two reviewed displays as self-contained KSS. Rebuild from
    /// resolved values alone, including defaults, so source text stays private.
    pub fn portable(&self) -> String {
        PORTABLE_IDS
            .into_iter()
            .filter_map(|id| self.portable_for(id))
            .collect()
    }

    /// Return one canonical line ending in LF for the exact ID `fps` or `keys`.
    /// An absent reviewed display exports its defaults. Other IDs are private.
    pub fn portable_for(&self, id: &str) -> Option<String> {
        if !PORTABLE_IDS.contains(&id) {
            return None;
        }
        let style = self.style(id);
        let color = u32::from_be_bytes(style.color);
        let background = u32::from_be_bytes(style.background);
        Some(format!(
            "#{id} {{ x: {}px; y: {}px; padding: {}px; border-radius: {}px; \
             font-size: {}px; opacity: {}; color: #{color:08x}; background: #{background:08x}; }}\n",
            decimal(style.x),
            decimal(style.y),
            decimal(style.padding),
            decimal(style.border_radius),
            decimal(style.font_size),
            decimal(style.opacity),
        ))
    }

    /// Replace the winning literal or add a declaration for this ID. Validate each
    /// argument independently so a value can never inject a second declaration.
    /// To edit a layered display, parse the user layer separately and resolve again.
    pub fn edit(&self, id: &str, property: &str, value: &str) -> Result<String, Diagnostic> {
        let source = self.source.as_ref().ok_or_else(|| {
            Diagnostic::new("", 0..0, "resolved sheet is read-only, edit the user layer")
        })?;
        check_id(id)?;
        check_size(property)?;
        check_size(value)?;
        let mut expected = self.style(id);
        expected.set(property, value).map_err(|message| {
            let input = if message == UNKNOWN { property } else { value };
            Diagnostic::new(input, 0..input.len(), message)
        })?;

        let mut text = source.clone();
        if let Some(rule) = self.rules.get(id) {
            if let Some(declaration) = rule.values.get(property) {
                text.replace_range(declaration.literal.clone(), value);
            } else {
                text.insert_str(rule.close, &format!(" {property}: {value}; "));
            }
        } else {
            let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
            if !text.is_empty() && !text.ends_with('\n') {
                text.push_str(newline);
            }
            text.push_str(&format!("#{id} {{ {property}: {value}; }}{newline}"));
        }
        if parse(&text)?.style(id) != expected {
            return Err(Diagnostic::new(
                value,
                0..value.len(),
                "edit did not resolve",
            ));
        }
        Ok(text)
    }

    /// Remove only the winning declaration. Earlier declarations become
    /// visible again. Keep comments, including those between the tokens.
    pub fn unset(&self, id: &str, property: &str) -> Result<String, Diagnostic> {
        let source = self.source.as_ref().ok_or_else(|| {
            Diagnostic::new("", 0..0, "resolved sheet is read-only, edit the user layer")
        })?;
        check_id(id)?;
        check_size(property)?;
        let d = self
            .rules
            .get(id)
            .and_then(|r| r.values.get(property))
            .ok_or_else(|| {
                Diagnostic::new(
                    property,
                    0..property.len(),
                    "no declaration for this ID and property",
                )
            })?;
        let mut text = String::with_capacity(source.len());
        text.push_str(&source[..d.name.start]);
        for gap in [
            d.name.end..d.colon,
            d.colon + 1..d.literal.start,
            d.literal.end..d.semicolon,
        ] {
            let trivia = &source[gap];
            if trivia.contains("/*") || trivia.contains(['\r', '\n']) {
                text.push_str(trivia);
            }
        }
        text.push_str(&source[d.semicolon + 1..]);
        parse(&text)?;
        Ok(text)
    }
}

const UNKNOWN: &str = "unsupported KSS property";

// The parser accepts finite values only, reads decimals as f64, then narrows.
// Prefer concise f32 Display output. Widen before formatting if the intermediate
// conversion would change a value. Display keeps tiny numbers out of exponent form.
fn decimal(value: f32) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    let text = value.to_string();
    if text.parse::<f64>().map(|n| n as f32) == Ok(value) {
        text
    } else {
        f64::from(value).to_string()
    }
}

impl Style {
    fn set(&mut self, name: &str, value: &str) -> Result<(), &'static str> {
        match name {
            "color" => self.color = hex_color(value)?,
            "background" => self.background = hex_color(value)?,
            "opacity" => self.opacity = number(value, 0.0, 1.0)?,
            "x" => self.x = length(value, -MAX_PX, MAX_PX)?,
            "y" => self.y = length(value, -MAX_PX, MAX_PX)?,
            "padding" => self.padding = length(value, 0.0, MAX_PX)?,
            "border-radius" => self.border_radius = length(value, 0.0, MAX_PX)?,
            "font-size" => self.font_size = length(value, f64::from(f32::MIN_POSITIVE), 256.0)?,
            _ => return Err(UNKNOWN),
        }
        Ok(())
    }
}

fn length(token: &str, min: f64, max: f64) -> Result<f32, &'static str> {
    let digits = token.strip_suffix("px");
    let value = number(digits.unwrap_or(token), min, max)?;
    if digits.is_none() && value != 0.0 {
        return Err("expected a length in px or unitless zero");
    }
    Ok(value)
}

fn number(token: &str, min: f64, max: f64) -> Result<f32, &'static str> {
    let body = token.strip_prefix(['+', '-']).unwrap_or(token);
    let (whole, fraction) = body.split_once('.').unwrap_or((body, ""));
    if body.is_empty()
        || body.ends_with('.')
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return Err("expected a decimal number");
    }
    let n = token.parse::<f64>().map_err(|_| "invalid decimal number")?;
    // Decimal conversion can round a value just beyond an integer limit
    // back onto it, e.g. opacity: 1.000000000000000001.
    let exceeds_integer_limit = n.abs() == max
        && whole.parse::<u32>().ok() == Some(max as u32)
        && fraction.bytes().any(|b| b != b'0');
    if !(min..=max).contains(&n)
        || exceeds_integer_limit
        || (n as f32 == 0.0 && body.bytes().any(|b| matches!(b, b'1'..=b'9')))
    {
        return Err("number outside supported range");
    }
    Ok(n as f32)
}

fn hex_color(token: &str) -> Result<[u8; 4], &'static str> {
    const ERROR: &str = "expected #RGB, #RGBA, #RRGGBB or #RRGGBBAA";
    let hex = token.strip_prefix('#').ok_or(ERROR)?;
    let step = match hex.len() {
        3 | 4 => 1,
        6 | 8 => 2,
        _ => return Err(ERROR),
    };
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ERROR);
    }
    let mut channels = [255; 4];
    for (index, offset) in (0..hex.len()).step_by(step).enumerate() {
        let component = u8::from_str_radix(&hex[offset..offset + step], 16).map_err(|_| ERROR)?;
        channels[index] = if step == 1 { component * 17 } else { component };
    }
    Ok(channels)
}

fn check_size(source: &str) -> Result<(), Diagnostic> {
    if source.len() > MAX_BYTES {
        return Err(Diagnostic::new(
            source,
            0..source.len(),
            "KSS exceeds 256 KiB",
        ));
    }
    Ok(())
}

fn ident_len(text: &str) -> usize {
    if !text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
        return 0;
    }
    text.bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(*b, b'_' | b'-'))
        .count()
}

fn check_id(id: &str) -> Result<(), Diagnostic> {
    check_size(id)?;
    if id.is_empty() || ident_len(id) != id.len() {
        return Err(Diagnostic::new(id, 0..id.len(), "expected a bare ID"));
    }
    Ok(())
}

struct Parser<'a> {
    source: &'a str,
    pos: usize,
    editable: bool,
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.source[self.pos..]
    }

    fn error(&self, message: &'static str) -> Diagnostic {
        let end = self.pos + self.rest().chars().next().map_or(0, char::len_utf8);
        Diagnostic::new(self.source, self.pos..end, message)
    }

    fn skip(&mut self) -> Result<(), Diagnostic> {
        loop {
            self.pos += self
                .rest()
                .bytes()
                .take_while(u8::is_ascii_whitespace)
                .count();
            let Some(comment) = self.rest().strip_prefix("/*") else {
                return Ok(());
            };
            let end = comment
                .find("*/")
                .ok_or_else(|| self.error("unclosed block comment"))?;
            self.pos += end + 4;
        }
    }

    fn expect(&mut self, token: char, message: &'static str) -> Result<(), Diagnostic> {
        if !self.rest().starts_with(token) {
            return Err(self.error(message));
        }
        self.pos += token.len_utf8();
        Ok(())
    }

    fn ident(&mut self) -> Result<&'a str, Diagnostic> {
        let len = ident_len(self.rest());
        if len == 0 {
            return Err(self.error("expected an ASCII identifier"));
        }
        let start = self.pos;
        self.pos += len;
        Ok(&self.source[start..self.pos])
    }

    fn declaration(&mut self, rule: &mut Rule) -> Result<(), Diagnostic> {
        let start = self.pos;
        let property = self.ident()?;
        self.skip()?;
        let colon = self.pos;
        self.expect(':', "expected ':' after the property")?;
        self.skip()?;
        let literal = self.pos;
        self.pos += self
            .rest()
            .bytes()
            .take_while(|b| !b.is_ascii_whitespace() && !matches!(*b, b';' | b'}' | b'/'))
            .count();
        let span = literal..self.pos;
        rule.style
            .set(property, &self.source[span.clone()])
            .map_err(|message| {
                let at = if message == UNKNOWN {
                    start..start + property.len()
                } else {
                    span.clone()
                };
                Diagnostic::new(self.source, at, message)
            })?;
        self.skip()?;
        self.expect(';', "expected ';' after a literal")?;
        if self.editable {
            rule.values.insert(
                property.to_owned(),
                Declaration {
                    name: start..start + property.len(),
                    colon,
                    literal: span,
                    semicolon: self.pos - 1,
                },
            );
        }
        Ok(())
    }
}

/// Parse atomically. Reject unsupported syntax even in an overridden declaration.
pub fn parse(source: &str) -> Result<Sheet, Diagnostic> {
    let mut rules = BTreeMap::new();
    parse_into(source, &mut rules, &mut Budget::default(), true)?;
    Ok(Sheet {
        source: Some(source.to_owned()),
        rules,
    })
}

/// Validate the complete source and report whether it declares any property.
/// Explicit default values count. Empty layers remain valid for composition.
pub fn has_declarations(source: &str) -> Result<bool, Diagnostic> {
    let mut budget = Budget::default();
    parse_into(source, &mut BTreeMap::new(), &mut budget, false)?;
    Ok(budget.declarations > 0)
}

/// Resolve one bare ID. Use [resolve] once for multiple lookups.
pub fn cascade(layers: [&str; 5], id: &str) -> Result<Style, Diagnostic> {
    check_id(id)?;
    Ok(resolve(layers)?.style(id))
}

/// Parse framework, global, plugin, element and user once into a read-only sheet.
/// Empty layers are allowed. Each layer must contain complete rules and comments.
/// All IDs share a single parse budget. The result retains no source text.
pub fn resolve(layers: [&str; 5]) -> Result<Sheet, Diagnostic> {
    let mut rules = BTreeMap::new();
    let mut budget = Budget::default();
    for (index, source) in layers.into_iter().enumerate() {
        parse_into(source, &mut rules, &mut budget, false).map_err(|error| Diagnostic {
            layer: Some(index),
            ..error
        })?;
    }
    Ok(Sheet {
        source: None,
        rules,
    })
}

#[derive(Default)]
struct Budget {
    bytes: usize,
    blocks: usize,
    declarations: usize,
}

// All supported selectors have equal specificity. Applying declarations to
// the same rule in layer order preserves every property a later layer omits.
fn parse_into(
    source: &str,
    rules: &mut BTreeMap<String, Rule>,
    budget: &mut Budget,
    editable: bool,
) -> Result<(), Diagnostic> {
    check_size(source)?;
    budget.bytes += source.len();
    if budget.bytes > MAX_CASCADE_BYTES {
        return Err(Diagnostic::new(
            source,
            0..source.len(),
            "KSS cascade exceeds 1 MiB",
        ));
    }
    let mut parser = Parser {
        source,
        pos: 0,
        editable,
    };
    parser.skip()?;
    while !parser.rest().is_empty() {
        budget.blocks += 1;
        if budget.blocks > MAX_RULES {
            return Err(parser.error("too many KSS rules"));
        }
        parser.expect('#', "expected an exact ID selector")?;
        let id = parser.ident()?;
        parser.skip()?;
        parser.expect('{', "expected '{' after the ID")?;
        let rule = rules.entry(id.to_owned()).or_default();
        parser.skip()?;
        while !parser.rest().starts_with('}') {
            if parser.rest().is_empty() {
                return Err(parser.error("expected '}' to close the rule"));
            }
            budget.declarations += 1;
            if budget.declarations > MAX_DECLARATIONS {
                return Err(parser.error("too many KSS declarations"));
            }
            parser.declaration(rule)?;
            parser.skip()?;
        }
        if editable {
            rule.close = parser.pos;
        }
        parser.pos += 1;
        parser.skip()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declarations_require_actual_properties_and_a_valid_whole_sheet() {
        for text in ["", "/* #fps{x:1px;} */", "#fps{} #keys{ /* x:1px; */ }"] {
            assert!(!has_declarations(text).unwrap());
            assert!(parse(text).is_ok());
        }
        assert!(has_declarations("#custom { x: 0px; } #custom {}").unwrap());
        assert!(has_declarations("#fps { x: 0px; } #keys { color: ; }").is_err());
    }

    #[test]
    fn resolved_lookups_share_a_read_only_sheet_without_cross_layer_spans() {
        let layers = [
            "#fps{x:4px;} #keys{y:6px;} #other{opacity:.5;}",
            "#keys{color:#ca91;}",
            "#fps{padding:1px;}",
            "#fps{x:7px;} #keys{padding:4px;}",
            "#keys{y:0;} #fps{color:#abc;}",
        ];
        let resolved = resolve(layers).unwrap();
        assert_eq!(resolved.style("fps").x, 7.0);
        assert_eq!(resolved.style("keys").color, [204, 170, 153, 17]);
        assert_eq!(resolved.style("keys").y, 0.0);
        assert_eq!(resolved.style("other").opacity, 0.5);
        assert_eq!(resolved.style("missing"), Style::default());
        assert!(resolved.source.is_none());
        assert!(resolved.rules.values().all(|r| r.values.is_empty()));
        assert!(resolved.edit("keys", "color", "#111").is_err());
        let exported = parse(&resolved.portable()).unwrap();
        for id in ["fps", "keys"] {
            assert_eq!(exported.style(id), resolved.style(id));
        }
        assert_eq!(exported.style("other"), Style::default());
    }

    #[test]
    fn cascade_merges_per_property_with_explicit_defaults() {
        let layers = [
            "#fps { x: 5px; padding: 3px; opacity: .2; color: #123; }",
            "#fps { x: 10px; y: -2px; font-size: 24px; }",
            "#fps { x: 15px; border-radius: 6px; background: #abcd; }",
            "#fps { x: 20px; color: #0f0; } #keys { opacity: .5; }",
            "#fps { x: 25px; opacity: 1; } #fps { x: 0; font-size: 16px; }",
        ];
        assert_eq!(
            cascade(layers, "fps").unwrap(),
            Style {
                y: -2.0,
                padding: 3.0,
                border_radius: 6.0,
                color: [0, 255, 0, 255],
                background: [170, 187, 204, 221],
                ..Style::default()
            }
        );
        assert_eq!(cascade(layers, "keys").unwrap().opacity, 0.5);
        assert_eq!(cascade(layers, "absent").unwrap(), Style::default());
    }

    #[test]
    fn cascade_reports_layer_local_error_even_when_overridden() {
        let layers = [
            "",
            "",
            "/* 雲 */\n#fps { opacity: 2; }",
            "",
            "#fps { opacity: 1; }",
        ];
        let error = cascade(layers, "fps").unwrap_err();
        assert_eq!(resolve(layers).unwrap_err(), error);
        assert_eq!(error.layer, Some(2));
        assert_eq!(&layers[2][error.span.clone()], "2");
        assert_eq!(error.line, 2);
        assert!(error.to_string().starts_with("plugin 2:"));
        assert_eq!(parse(layers[2]).unwrap_err().layer, None);
    }

    #[test]
    fn cascade_charges_work_across_all_layers_before_deduplication() {
        let spaces = " ".repeat(MAX_BYTES);
        let blocks = "#a{}".repeat(MAX_RULES / 4);
        let declarations = format!("#a{{{}}}", "x:0;".repeat(MAX_DECLARATIONS / 4));
        for (layer, extra) in [(spaces, " "), (blocks, "#a{}"), (declarations, "#a{x:0;}")] {
            let mut layers = [layer.as_str(); 5];
            layers[4] = "";
            assert!(cascade(layers, "a").is_ok());
            layers[4] = extra;
            assert_eq!(cascade(layers, "a").unwrap_err().layer, Some(4));
            assert_eq!(resolve(layers).unwrap_err().layer, Some(4));
        }
    }

    #[test]
    fn portable_export_is_explicit_and_contains_no_source_fragments() {
        let source = r"/* C:\private\name */
            #FPS { color: #123456; } #private_name { x: 321px; }
            #keys { color: #FFF; }
            #fps { x: 987px; color: #f00; }
            #fps { x: +00.0px; color: #fff; /* secret */ }";
        let output = parse(source).unwrap().portable();
        let defaults = "x: 0px; y: 0px; padding: 0px; border-radius: 0px; font-size: 16px; \
                        opacity: 1; color: #ffffffff; background: #00000000;";
        assert_eq!(
            output,
            format!("#fps {{ {defaults} }}\n#keys {{ {defaults} }}\n")
        );
        assert_eq!(parse("").unwrap().portable(), output);
    }

    #[test]
    fn selective_export_uses_only_the_requested_resolved_values() {
        let sheet = resolve([
            "#fps{x:-2.5px;color:#abc8;} #keys{font-size:20px;}",
            "/* private */ #hidden{opacity:.3;} #keys{background:#10203040;}",
            "#fps{padding:3px;} #keys{y:44px;}",
            "#fps{opacity:.75;}",
            "#fps{color:#def;} #keys{border-radius:2px;}",
        ])
        .unwrap();
        let fps = "#fps { x: -2.5px; y: 0px; padding: 3px; border-radius: 0px; \
                   font-size: 16px; opacity: 0.75; color: #ddeeffff; background: #00000000; }\n";
        let keys = "#keys { x: 0px; y: 44px; padding: 0px; border-radius: 2px; \
                    font-size: 20px; opacity: 1; color: #ffffffff; background: #10203040; }\n";
        assert_eq!(sheet.portable_for("fps").as_deref(), Some(fps));
        assert_eq!(sheet.portable_for("keys").as_deref(), Some(keys));
        assert_eq!(sheet.portable(), format!("{fps}{keys}"));
    }

    #[test]
    fn absent_reviewed_ids_export_defaults_and_custom_ids_are_never_interpolated() {
        let sheet = parse("#FPS{x:8px;} #private{color:#abcd;}").unwrap();
        for id in ["fps", "keys"] {
            let line = sheet.portable_for(id).unwrap();
            assert_eq!(
                line,
                format!(
                    "#{id} {{ x: 0px; y: 0px; padding: 0px; border-radius: 0px; \
                 font-size: 16px; opacity: 1; color: #ffffffff; background: #00000000; }}\n"
                )
            );
        }
        for id in [
            "",
            "FPS",
            "private",
            "#fps",
            " keys",
            "keys\n",
            "fps{} #private",
        ] {
            assert_eq!(sheet.portable_for(id), None);
        }
    }

    #[test]
    fn portable_styles_round_trip_alpha_limits_and_tiny_decimals() {
        let input = format!(
            "#keys {{ opacity: {}; font-size: {}px; background: #0012aB03; color: #abc0; }}
             #fps {{ x: -16384px; y: -{}px; padding: 0.1px; border-radius: 3.25px;
                     font-size: 256px; opacity: .875; color: #fe19; background: #abcdef; }}",
            f32::from_bits(1),
            f64::from(f32::MIN_POSITIVE),
            f32::from_bits(7)
        );
        let sheet = parse(&input).unwrap();
        let output = sheet.portable();
        let imported = parse(&output).unwrap();
        for id in ["fps", "keys"] {
            assert_eq!(sheet.style(id), imported.style(id));
        }
        assert_eq!(imported.portable(), output);
    }

    #[test]
    fn resolves_each_property_in_source_order() {
        let sheet = parse(
            "#_hud-2 { x: -16px; y: +.5px; padding: 2px; border-radius: 3px; color: #f00; }
             #_HUD-2 { color: #555; }
             #_hud-2 { opacity: 0; opacity: .75; color: #fCf8; font-size: 20px; background: #01020304; }"
        ).unwrap();
        assert_eq!(
            sheet.style("_hud-2"),
            Style {
                x: -16.0,
                y: 0.5,
                padding: 2.0,
                border_radius: 3.0,
                font_size: 20.0,
                opacity: 0.75,
                color: [255, 204, 255, 136],
                background: [1, 2, 3, 4],
            }
        );
        assert_eq!(sheet.style("_HUD-2").color, [85, 85, 85, 255]);
        assert_eq!(sheet.style("unseen"), Style::default());
    }

    #[test]
    fn edits_only_the_winner_preserving_comments_and_line_endings() {
        let text = "/* 雲 */\r\n#fps { color: #fff; }\r\n#fps/**/{color:#222;color /* keep */: /* x */#abcdef/**/;}\r\n#keys{color:#abcdef;}";
        let edited = parse(text).unwrap().edit("fps", "color", "#1A3").unwrap();
        assert_eq!(edited, text.replacen("#abcdef", "#1A3", 1));
        let sheet = parse(&edited).unwrap();
        assert_eq!(sheet.style("fps").color, [17, 170, 51, 255]);
        assert_eq!(sheet.style("keys").color, [171, 205, 239, 255]);
    }

    #[test]
    fn missing_values_and_ids_round_trip() {
        let text = "#fps{x:0;}/* end */\r\n";
        let added = parse(text).unwrap().edit("fps", "y", "-1px").unwrap();
        let edited = parse(&added)
            .unwrap()
            .edit("keys", "padding", "4px")
            .unwrap();
        assert!(edited.contains("/* end */\r\n#keys"));
        let sheet = parse(&edited).unwrap();
        assert_eq!(sheet.style("fps").y, -1.0);
        assert_eq!(sheet.style("keys").padding, 4.0);
        assert_eq!(sheet.style("keys").y, 0.0);
    }

    #[test]
    fn refuses_edit_injection_even_when_the_result_would_parse() {
        let sheet = parse("#fps{x:1px;}").unwrap();
        assert!(sheet.edit("fps", "x", "2px; y: 7px").is_err());
        assert!(sheet.edit("fps", "x", "2px /* hidden */").is_err());
        assert!(sheet.edit("fps", "x: 1px; y", "3px").is_err());
        assert!(sheet.edit("other {y: 7px;} #fps", "x", "3px").is_err());
        assert!(sheet.edit("", "x", "0").is_err());
        assert_eq!(sheet.style("fps").x, 1.0);
    }

    #[test]
    fn rejects_unsupported_or_malformed_input_without_partial_results() {
        for input in [
            "/* unfinished",
            "#fps{};",
            "#one, #two {}",
            "#fps:hover{}",
            ".fps{}",
            "# fps{}",
            "#3bad{}",
            "#a{",
            "#a{foo:0;}",
            "#a { x 2px; }",
            "#a{x:0}",
            "#a{y: 2 px;}",
            "#a{x:1/**/px;}",
            "#a{x:9%;}",
            "#a{opacity:1px;}",
            "#a{color:#12;}",
            "#a{color:#éF;}",
            "#a{color:# +a;}",
            "#a{color:#12zz;}",
            "#a{x:1.px;}",
            "#a{x:.px;}",
            "#a{x:--1px;}",
            "#a{x:1e2px;}",
            "#a{x:NaNpx;}",
            "#a{font-size:0;}",
            "#a{font-size:257px;}",
            "#a{padding:-1px;}",
            "#a{border-radius:-.25px;}",
            "#a{x:16385px;}",
            "#a{opacity:1.01; opacity:1;}",
            "#a{opacity:-.1;}",
            "#a{color:;}",
            "#a{background:url(remote);}",
            "@import \"f\";",
            "#a{ action: quit; }",
        ] {
            assert!(parse(input).is_err(), "{input}");
        }
    }

    #[test]
    fn decimal_rounding_cannot_hide_out_of_range_inputs() {
        assert!(parse("#fps { opacity: 1.000000000000000001; }").is_err());
        assert!(parse("#fps { x: -16384.00000000000000001px; }").is_err());
        assert!(parse("#fps { opacity: .999999999999999999; x: -16384.00px; }").is_ok());
    }

    #[test]
    fn error_spans_cover_utf8_tokens_and_eof() {
        let text = "/* 🐦 */\r\n#fps { color: 雲; }";
        let error = parse(text).unwrap_err();
        assert_eq!(&text[error.span.clone()], "雲");
        assert_eq!((error.line, error.column), (2, 15));
        let unknown = "#x{network: 0;}";
        assert_eq!(&unknown[parse(unknown).unwrap_err().span], "network");
        let eof = "#x{x:0;";
        assert_eq!(parse(eof).unwrap_err().span, eof.len()..eof.len());
    }

    #[test]
    fn charges_source_rule_and_declaration_budgets_before_deduplication() {
        let limit = " ".repeat(MAX_BYTES);
        assert!(parse(&limit).unwrap().edit("a", "x", "1px").is_err());
        assert!(parse(&(limit + " ")).is_err());
        let rules = "#a{}".repeat(MAX_RULES);
        assert!(parse(&rules).unwrap().edit("a", "x", "0").is_ok());
        assert!(parse(&(rules + "#a{}")).is_err());
        let declarations = format!("#a{{{}}}", "x:0;".repeat(MAX_DECLARATIONS));
        let sheet = parse(&declarations).unwrap();
        assert!(sheet.edit("a", "x", "1px").is_ok());
        assert!(sheet.edit("a", "y", "1px").is_err());
    }
}
