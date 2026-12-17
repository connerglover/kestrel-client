use super::*;
use std::collections::VecDeque;

const MAX_HISTORY: usize = 100;
const MAX_HISTORY_BYTES: usize = 16 * 1024 * 1024;

/// Transactional, standalone user-layer editor. Call edit for complete text
/// transactions and set at the end of a gesture. Persist only source().
#[derive(Debug)]
pub struct Editor {
    source: String,
    sheet: Sheet,
    invalid: Option<(String, Diagnostic)>,
    undo: VecDeque<String>,
    redo: Vec<String>,
    history_bytes: usize,
}

impl Editor {
    pub fn new(source: &str) -> Result<Self, Diagnostic> {
        let sheet = Sheet::parse(source)?;
        Ok(Self {
            source: source.into(),
            sheet,
            invalid: None,
            undo: VecDeque::new(),
            redo: Vec::new(),
            history_bytes: 0,
        })
    }

    /// Last successfully parsed source, ready to save.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Text under edit. Invalid drafts within the byte limit retain their bytes.
    pub fn draft(&self) -> &str {
        self.invalid.as_ref().map_or(&self.source, |(s, _)| s)
    }
    pub fn diagnostic(&self) -> Option<&Diagnostic> {
        self.invalid.as_ref().map(|(_, d)| d)
    }
    pub fn discard_draft(&mut self) {
        self.invalid = None;
    }
    pub fn style(&self, id: &str, pressed: bool) -> Style {
        self.sheet.resolve(id, pressed)
    }

    /// Oversize documents fail before copying and leave the previous draft intact.
    pub fn edit(&mut self, source: &str) -> Result<(), Diagnostic> {
        let sheet = match Sheet::parse(source) {
            Ok(sheet) => sheet,
            Err(e) => {
                if source.len() <= MAX_SOURCE_BYTES {
                    self.invalid = Some((source.to_owned(), e.clone()));
                }
                return Err(e);
            }
        };
        self.commit(source.to_owned(), sheet);
        Ok(())
    }

    fn commit(&mut self, source: String, sheet: Sheet) {
        self.invalid = None;
        if source == self.source {
            return;
        }
        self.sheet = sheet;
        self.history_bytes += self.source.len();
        self.undo
            .push_back(std::mem::replace(&mut self.source, source));
        self.redo.clear();
        while self.undo.len() > MAX_HISTORY
            || self.history_bytes + self.source.len() > MAX_HISTORY_BYTES
        {
            self.history_bytes -= self.undo.pop_front().expect("nonempty history").len();
        }
    }

    /// Patch only a winning, unshared value, or append an ID override.
    /// Never let an untrusted control inject another declaration or selector.
    pub fn set(
        &mut self,
        id: &str,
        pressed: bool,
        property: &str,
        value: &str,
    ) -> Result<(), Diagnostic> {
        self.set_many(id, pressed, &[(property, value)])
    }

    /// A single swatch edits the first gradient stop. A uniform radius control
    /// edits the top-left of an asymmetric shape. Use set to replace either
    /// compound property outright.
    pub fn set_visual(
        &mut self,
        id: &str,
        pressed: bool,
        property: &str,
        value: &str,
    ) -> Result<(), Diagnostic> {
        let Some(p @ (Property::Background | Property::Radius)) = Property::parse(property) else {
            return self.set(id, pressed, property, value);
        };
        if self.invalid.is_some() || !parser::valid_id(id) || value.len() > MAX_SOURCE_BYTES {
            return self.set(id, pressed, property, value);
        }
        let old = self.sheet.winner(id, pressed, p).map(|d| d.value);
        let next = match (old, parser::value(p, value)?) {
            (Some(Value::Gradient(gradient)), Value::Color(_)) => {
                let [r, g, b, a] = gradient.end;
                format!(
                    "linear-gradient({}deg, {value}, #{r:02x}{g:02x}{b:02x}{a:02x})",
                    gradient.angle
                )
            }
            (Some(Value::Radii(corners)), Value::Radii(input))
                if corners != [corners[0]; 4] && input == [input[0]; 4] =>
            {
                let [_, tr, br, bl] = corners;
                format!("{}px {tr}px {br}px {bl}px", input[0])
            }
            _ => return self.set(id, pressed, property, value),
        };
        self.set(id, pressed, property, &next)
    }

    /// Group related values, such as both axes of one drag, into one parse,
    /// one history entry and one all-or-nothing change.
    pub fn set_many(
        &mut self,
        id: &str,
        pressed: bool,
        fields: &[(&str, &str)],
    ) -> Result<(), Diagnostic> {
        if let Some(d) = self.diagnostic() {
            return Err(d.clone());
        }
        let bad = |msg| Diagnostic::new("", Layer::User, 0..0, msg);
        if !parser::valid_id(id) {
            return Err(bad("invalid element identifier"));
        }
        let mut expected = BTreeMap::new();
        let mut patches = Vec::new();
        let mut extra = String::new();
        let mut bytes = 0;
        for &(property, value) in fields {
            let p = Property::parse(property).ok_or_else(|| bad("unknown property"))?;
            bytes += value.len();
            if bytes > MAX_SOURCE_BYTES {
                return Err(bad("value byte limit exceeded"));
            }
            if expected.insert(p, parser::value(p, value)?).is_some() {
                return Err(bad("duplicate property in edit"));
            }
            let old = self.sheet.winner(id, pressed, p);
            if let Some(d) = old.filter(|d| d.single_target && d.pressed == pressed) {
                patches.push((d.span.clone(), value));
            } else {
                extra.push_str(&format!(" {property}: {value};"));
            }
        }
        let mut next = self.source.clone();
        // Work backwards so the original spans of earlier fields stay valid.
        patches.sort_by_key(|(span, _)| std::cmp::Reverse(span.start));
        for (span, value) in patches {
            next.replace_range(span, value);
        }
        if !extra.is_empty() {
            let newline = if next.contains("\r\n") { "\r\n" } else { "\n" };
            if !next.is_empty() && !next.ends_with('\n') {
                next.push_str(newline);
            }
            let state = if pressed { ":pressed" } else { "" };
            next.push_str(&format!("#{id}{state} {{{extra} }}{newline}"));
        }
        let sheet = Sheet::parse(&next)?;
        for (property, value) in expected {
            if sheet.winner(id, pressed, property).map(|d| d.value) != Some(value) {
                return Err(bad("visual edit did not resolve to requested value"));
            }
        }
        self.commit(next, sheet);
        Ok(())
    }
    /// Invalid text must be repaired or explicitly discarded before history navigation.
    pub fn undo(&mut self) -> bool {
        if self.invalid.is_some() {
            return false;
        }
        let Some(previous) = self.undo.pop_back() else {
            return false;
        };
        self.history_bytes -= previous.len();
        self.sheet = Sheet::parse(&previous).expect("validated history");
        self.redo
            .push(std::mem::replace(&mut self.source, previous));
        true
    }

    pub fn redo(&mut self) -> bool {
        if self.invalid.is_some() {
            return false;
        }
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.history_bytes += self.source.len();
        self.sheet = Sheet::parse(&next).expect("validated history");
        self.undo
            .push_back(std::mem::replace(&mut self.source, next));
        true
    }
}
