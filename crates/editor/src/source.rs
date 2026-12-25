//! A theme's file while someone edits it. Every change replaces a small piece
//! of its text, so comments, formulas and layout stay as their author left them.
use kestrel_interface::{
    Contract, Theme, Value,
    syntax::{self, Spot, Thing},
};
use std::{io, ops::Range, rc::Rc};

const HISTORY: usize = 100;

pub type Result<T> = std::result::Result<T, String>;
pub type Read = Box<dyn Fn(&str) -> io::Result<Vec<u8>>>;
/// Text to put in place of a range.
pub type Splice = (Range<usize>, String);

/// One version of the file.
#[derive(Clone)]
pub struct Doc {
    pub text: Rc<str>,
    pub theme: Rc<Theme>,
    /// Where the selected things start.
    pub picked: Vec<usize>,
    /// Which version of the host's own settings goes with it.
    pub outside: u64,
}

pub struct Draft {
    pub now: Doc,
    pub read: Read,
    contract: Contract,
    /// The version before a change that is still going on.
    base: Option<Doc>,
    past: Vec<Doc>,
    next: Vec<Doc>,
}

/// Where a position ends up after some changes.
pub fn moved(at: usize, splices: &[Splice]) -> usize {
    let mut by = 0isize;
    for (range, text) in splices {
        if at >= range.end {
            by += text.len() as isize - range.len() as isize;
        } else if at > range.start {
            by -= (at - range.start) as isize;
        }
    }
    (at as isize + by).max(0) as usize
}

pub fn number(n: f64) -> String {
    let n = (n * 100.).round() / 100.;
    // Avoid "-0".
    (n + 0.).to_string()
}
pub fn quote(text: &str) -> String {
    let safe = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", safe.replace(['\n', '\r'], " "))
}

/// A number or formula with something added to it.
pub fn offset(value: &str, by: f64) -> String {
    let value = value.trim();
    match syntax::plain(value) {
        Some(Value::Num(n)) => return number((n + by).round()),
        Some(Value::Null) | None if value.is_empty() => return number(by.round()),
        _ => {}
    }
    // Add to what an earlier move left behind.
    for (sign, factor) in [(" + ", 1.), (" - ", -1.)] {
        if let Some((first, last)) = value.rsplit_once(sign)
            && let Ok(n) = last.parse::<f64>()
            && syntax::plain(first).is_none()
            && syntax::choices(first).is_ok_and(|c| c.len() == 1)
        {
            let total = (n * factor + by).round();
            return match total {
                0. => first.into(),
                t if t < 0. => format!("{first} - {}", number(-t)),
                t => format!("{first} + {}", number(t)),
            };
        }
    }
    let by = by.round();
    let simple = value
        .chars()
        .all(|c| c.is_alphanumeric() || "_./* ".contains(c));
    let value = if simple || (by == 0.) {
        value.to_string()
    } else {
        format!("({value})")
    };
    match by {
        0. => value,
        b if b < 0. => format!("{value} - {}", number(-b)),
        b => format!("{value} + {}", number(b)),
    }
}

/// The separate values in a formula, each with the tests that lead to it.
pub fn leaves(value: &str) -> Vec<(Vec<String>, Range<usize>)> {
    fn walk(
        all: &str,
        at: Range<usize>,
        tests: Vec<String>,
        out: &mut Vec<(Vec<String>, Range<usize>)>,
    ) {
        let text = &all[at.clone()];
        let list = syntax::choices(text).unwrap_or_default();
        if list.len() < 2 || out.len() > 8 {
            // Look inside one pair of parentheses around everything.
            if let Some(inner) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')'))
                && syntax::choices(inner).is_ok_and(|c| c.len() > 1)
            {
                return walk(all, at.start + 1..at.end - 1, tests, out);
            }
            out.push((tests, at));
            return;
        }
        for (test, value) in list {
            let mut tests = tests.clone();
            tests.push(test.map_or("otherwise".into(), |t| text[t].to_string()));
            walk(
                all,
                at.start + value.start..at.start + value.end,
                tests,
                out,
            );
        }
    }
    let start = value.len() - value.trim_start().len();
    let mut out = Vec::new();
    walk(
        value,
        start..value.trim_end().len().max(start),
        Vec::new(),
        &mut out,
    );
    out
}

impl Doc {
    pub fn spots(&self) -> &[Spot] {
        &self.theme.file.spots
    }
    pub fn part_of(&self, range: &Range<usize>) -> &str {
        self.text.get(range.clone()).unwrap_or_default()
    }
    /// The element or used part that starts here.
    pub fn find(&self, at: usize) -> Option<usize> {
        let shown = |s: &Spot| matches!(s.what, Thing::Element { .. } | Thing::Part { .. });
        let first = self.spots().partition_point(|s| s.all.start < at);
        let same = self.spots()[first..]
            .iter()
            .take_while(|s| s.all.start == at);
        same.enumerate()
            .find(|(_, s)| shown(s))
            .map(|(i, _)| first + i)
    }
    /// Everything directly inside.
    pub fn kids(&self, i: usize) -> impl DoubleEndedIterator<Item = usize> + '_ {
        let depth = self.spots()[i].depth;
        let rest = &self.spots()[i + 1..];
        let count = rest.iter().take_while(|s| s.depth > depth).count();
        (i + 1..i + 1 + count).filter(move |k| self.spots()[*k].depth == depth + 1)
    }
    pub fn parent(&self, i: usize) -> Option<usize> {
        let depth = self.spots()[i].depth;
        (0..i).rev().find(|p| self.spots()[*p].depth < depth)
    }
    /// The element, part or screen that this is written in.
    pub fn home(&self, i: usize) -> Option<usize> {
        let mut at = self.parent(i)?;
        while matches!(self.spots()[at].what, Thing::If { .. } | Thing::Each { .. }) {
            at = self.parent(at)?;
        }
        Some(at)
    }
    /// Include the condition or list around something when it holds nothing else.
    pub fn item(&self, mut i: usize) -> usize {
        while let Some(p) = self.parent(i) {
            let alone = match &self.spots()[p].what {
                Thing::If { inner, .. } => inner.len() == 1,
                Thing::Each { .. } => true,
                _ => false,
            };
            let shown =
                |k: &usize| !matches!(self.spots()[*k].what, Thing::Rule | Thing::Let { .. });
            if !alone || self.kids(p).filter(shown).count() != 1 {
                break;
            }
            i = p;
        }
        i
    }
    pub fn inner(&self, i: usize) -> Option<Range<usize>> {
        match &self.spots()[i].what {
            Thing::Element { inner, .. }
            | Thing::Definition { inner, .. }
            | Thing::Screen { inner, .. }
            | Thing::Each { inner } => Some(inner.clone()),
            _ => None,
        }
    }
    pub fn definition(&self, part: &str) -> Option<usize> {
        self.spots()
            .iter()
            .position(|s| matches!(&s.what, Thing::Definition { name, .. } if **name == *part))
    }
    pub fn uses(&self, part: &str) -> usize {
        let used = |s: &&Spot| matches!(&s.what, Thing::Part { name, .. } if **name == *part);
        self.spots().iter().filter(used).count()
    }
    /// The last place directly inside an element that sets a property.
    pub fn prop(&self, i: usize, prop: &str) -> Option<usize> {
        self.kids(i)
            .rev()
            .find(|k| matches!(&self.spots()[*k].what, Thing::Prop { name, .. } if *name == prop))
    }
    /// The property written at `at`, if it belongs to element `i`.
    pub fn prop_at(&self, i: usize, prop: &str, at: Option<usize>) -> Option<usize> {
        let traced = at.and_then(|at| {
            let first = self.spots().partition_point(|s| s.all.start < at);
            let spot = self.spots().get(first)?;
            let right = matches!(&spot.what, Thing::Prop { name, .. } if *name == prop);
            (right && spot.all.start == at && self.home(first) == Some(i)).then_some(first)
        });
        traced.or_else(|| self.prop(i, prop))
    }
    pub fn value(&self, prop: usize) -> Range<usize> {
        match &self.spots()[prop].what {
            Thing::Prop { value, .. } | Thing::Let { value, .. } => value.clone(),
            _ => 0..0,
        }
    }

    fn line_start(&self, at: usize) -> usize {
        self.text[..at].rfind('\n').map_or(0, |n| n + 1)
    }
    fn indent(&self, at: usize) -> usize {
        let line = &self.text[self.line_start(at)..];
        line.len() - line.trim_start_matches(' ').len()
    }
    fn leads_line(&self, at: usize) -> bool {
        self.text[self.line_start(at)..at].trim().is_empty()
    }
    /// A piece of the text with its lines after the first moved to `indent`.
    fn lifted(&self, range: &Range<usize>, indent: usize) -> String {
        shift(self.part_of(range), self.indent(range.start), indent)
    }

    pub fn set(&self, i: usize, name: &str, at: Option<usize>, value: &str) -> Splice {
        if let Some(p) = self.prop_at(i, name, at) {
            return (self.value(p), value.into());
        }
        let first = |k: &usize| matches!(self.spots()[*k].what, Thing::Prop { .. });
        if let Some(last) = self.kids(i).take_while(first).last() {
            let end = self.spots()[last].all.end;
            return (end..end, format!("  {name}: {value}"));
        }
        let inner = self.inner(i).unwrap_or(0..0);
        let start = inner.start;
        let body = self.part_of(&inner);
        let text = if body.trim().is_empty() {
            return (inner, format!(" {name}: {value} "));
        } else if body.starts_with(['\n', '\r']) {
            let indent = self.indent(self.spots()[i].all.start) + 2;
            format!("\n{}{name}: {value}", " ".repeat(indent))
        } else {
            format!(" {name}: {value} ")
        };
        (start..start, text)
    }
    pub fn unset(&self, i: usize, name: &str, at: Option<usize>) -> Option<Splice> {
        let p = self.prop_at(i, name, at)?;
        Some(self.cut(self.spots()[p].all.clone()))
    }
    /// Take something out along with the space around it.
    pub fn cut(&self, range: Range<usize>) -> Splice {
        let text = &self.text;
        let rest = &text[range.end..];
        let after = rest.len() - rest.trim_start_matches([' ', '\t']).len();
        let next = rest[after..].chars().next();
        let ends_line = matches!(next, None | Some('\n' | '\r'));
        if ends_line && self.leads_line(range.start) {
            let start = self.line_start(range.start);
            let end = text[range.end..]
                .find('\n')
                .map_or(text.len(), |n| range.end + n + 1);
            return (start..end, String::new());
        }
        if ends_line || next == Some('}') {
            let start = text[..range.start].trim_end_matches([' ', '\t']).len();
            let end = range.end + if ends_line { after } else { 0 };
            return (start..end, String::new());
        }
        (range.start..range.end + after, String::new())
    }

    /// Put an element into a container, before one of its items or at the end.
    /// `text` has its first line's indentation removed.
    pub fn insert(&self, container: usize, before: Option<usize>, text: &str) -> Splice {
        let inner = self.inner(container).unwrap_or(0..0);
        if let Some(b) = before {
            let at = self.spots()[b].all.start;
            let text = shift(text, 0, self.indent(at));
            let gap = if self.leads_line(at) {
                format!("\n{}", " ".repeat(self.indent(at)))
            } else {
                "  ".into()
            };
            return (at..at, format!("{text}{gap}"));
        }
        let body = self.part_of(&inner);
        let end = inner.start + body.trim_end().len();
        if !body.contains('\n') {
            let at = end.max(inner.start);
            let text = shift(text, 0, self.indent(inner.start));
            let tail = if body.trim().is_empty() || at == inner.end {
                " "
            } else {
                ""
            };
            let lead = if body.trim().is_empty() { " " } else { "  " };
            return (at..at, format!("{lead}{text}{tail}"));
        }
        let kids = self.kids(container).map(|k| self.spots()[k].all.start);
        let indent = kids
            .filter(|k| self.leads_line(*k))
            .map(|k| self.indent(k))
            .next_back();
        let indent = indent.unwrap_or(self.indent(self.spots()[container].all.start) + 2);
        // A comment may end the last line, so go behind that line.
        let at = self.text[end..]
            .find('\n')
            .map_or(end, |n| end + n)
            .min(inner.end);
        let text = shift(text, 0, indent);
        (at..at, format!("\n{}{text}", " ".repeat(indent)))
    }

    /// The text of an element, ready to be put somewhere else.
    pub fn lift(&self, i: usize) -> String {
        self.lifted(&self.spots()[i].all, 0)
    }

    pub fn move_to(
        &self,
        i: usize,
        container: usize,
        before: Option<usize>,
    ) -> Result<Vec<Splice>> {
        let i = self.item(i);
        let all = self.spots()[i].all.clone();
        let into = &self.spots()[container].all;
        if into.start >= all.start && into.end <= all.end {
            return Err("Something can't go inside itself.".into());
        }
        let kids: Vec<_> = self.kids(container).collect();
        let place = kids.iter().position(|k| *k == i);
        if before == Some(i)
            || (place.is_some() && before == place.and_then(|p| kids.get(p + 1)).copied())
        {
            return Ok(Vec::new());
        }
        let cut = self.cut(all.clone());
        let mut put = self.insert(container, before, &self.lift(i));
        if put.0.start > cut.0.start && put.0.start <= cut.0.end {
            put.0 = cut.0.end..cut.0.end;
        }
        Ok(sorted(vec![cut, put]))
    }
    pub fn copy_after(&self, i: usize, text: &str) -> Splice {
        let i = self.item(i);
        let all = &self.spots()[i].all;
        let indent = self.indent(all.start);
        let gap = if self.leads_line(all.start) {
            format!("\n{}", " ".repeat(indent))
        } else {
            "  ".into()
        };
        (all.end..all.end, format!("{gap}{}", shift(text, 0, indent)))
    }

    /// Put neighbors into a new container.
    pub fn wrap(&self, list: &[usize], kind: &str) -> Result<Splice> {
        let mut list: Vec<_> = list.iter().map(|i| self.item(*i)).collect();
        list.sort_unstable();
        list.dedup();
        let (Some(first), Some(last)) = (list.first(), list.last()) else {
            return Err("Choose something first.".into());
        };
        let parent = self.parent(*first);
        let between = parent.map(|p| {
            let all = self.kids(p).filter(|k| k >= first && k <= last);
            all.count()
        });
        if between != Some(list.len()) {
            return Err("Only things next to each other can be grouped.".into());
        }
        let all = self.spots()[*first].all.start..self.spots()[*last].all.end;
        let indent = self.indent(all.start);
        let pad = " ".repeat(indent + 2);
        let body = self.lifted(&all, indent + 2);
        let end = " ".repeat(indent);
        Ok((all, format!("{kind} {{\n{pad}gap: 8\n{pad}{body}\n{end}}}")))
    }
    /// Take a container away and keep what is in it.
    pub fn unwrap(&self, i: usize) -> Result<Splice> {
        let shown = |k: &usize| {
            use Thing::{Each, Element, If, Part};
            matches!(
                self.spots()[*k].what,
                Element { .. } | Part { .. } | If { .. } | Each { .. }
            )
        };
        let kids: Vec<_> = self.kids(i).filter(shown).collect();
        if kids.is_empty() || !matches!(self.spots()[i].what, Thing::Element { .. }) {
            return Err("There is nothing in here to take out.".into());
        }
        let all = self.spots()[i].all.clone();
        let indent = self.indent(all.start);
        let gap = format!("\n{}", " ".repeat(indent));
        let list: Vec<_> = kids
            .iter()
            .map(|k| self.lifted(&self.spots()[*k].all, indent))
            .collect();
        Ok((all, list.join(&gap)))
    }
}

/// Move the lines after the first from one indentation to another.
fn shift(text: &str, from: usize, to: usize) -> String {
    let mut out = String::new();
    for (n, line) in text.lines().enumerate() {
        if n > 0 {
            out.push('\n');
            let have = line.len() - line.trim_start_matches(' ').len();
            if !line.trim().is_empty() {
                out.push_str(&" ".repeat((have + to).saturating_sub(from)));
            }
            out.push_str(line.trim_start_matches(' '));
        } else {
            out.push_str(line);
        }
    }
    out
}
pub fn sorted(mut splices: Vec<Splice>) -> Vec<Splice> {
    splices.sort_by_key(|s| (s.0.start, s.0.end));
    // Removing neighbors claims the space between them twice.
    for i in 1..splices.len() {
        let end = splices[i - 1].0.end;
        let next = &mut splices[i];
        if next.0.start >= end {
            continue;
        }
        if next.1.is_empty() {
            next.0 = end..next.0.end.max(end);
        } else if splices[i - 1].1.is_empty() {
            splices[i - 1].0.end = splices[i].0.start;
        }
    }
    splices
}

impl Draft {
    pub fn new(text: &str, read: Read, contract: Contract, old: Option<&Theme>) -> Result<Self> {
        let theme = Theme::from_source(text, &read, contract, old)?;
        Ok(Self {
            now: Doc {
                text: text.into(),
                theme: Rc::new(theme),
                picked: Vec::new(),
                outside: 0,
            },
            read,
            contract,
            base: None,
            past: Vec::new(),
            next: Vec::new(),
        })
    }
    fn check(&self, text: &str) -> Result<Rc<Theme>> {
        let theme = Theme::from_source(text, &self.read, self.contract, Some(&self.now.theme))?;
        let same = |a: &Theme, b: &Theme| a.file.screens.iter().all(|s| b.has_screen(&s.0));
        if !same(&self.now.theme, &theme) {
            return Err("Every screen has to stay.".into());
        }
        Ok(Rc::new(theme))
    }
    /// Start a change that takes several steps, such as a drag.
    pub fn begin(&mut self) {
        if self.base.is_none() {
            self.base = Some(self.now.clone());
        }
    }
    /// Note that this change also gives the host's settings a new version. False if it
    /// already did.
    pub fn outside(&mut self, version: u64) -> bool {
        let first = { self.base.as_ref() }.is_none_or(|b| b.outside == self.now.outside);
        if first {
            self.now.outside = version;
        }
        first
    }
    pub fn going(&self) -> bool {
        self.base.is_some()
    }
    /// Finish it as one step to undo. Returns whether anything changed.
    pub fn end(&mut self) -> bool {
        let Some(base) = self.base.take() else {
            return false;
        };
        if base.text == self.now.text && base.outside == self.now.outside {
            return false;
        }
        self.past.push(base);
        if self.past.len() > HISTORY {
            self.past.remove(0);
        }
        self.next.clear();
        true
    }
    pub fn give_up(&mut self) {
        if let Some(base) = self.base.take() {
            self.now = base;
        }
    }
    /// Change the text. A change that breaks the file is refused and does nothing.
    pub fn apply(&mut self, splices: &[Splice]) -> Result<()> {
        let mut text = String::with_capacity(self.now.text.len() + 64);
        let mut at = 0;
        for (range, new) in splices {
            if range.start < at {
                return Err("These changes get in each other's way.".into());
            }
            text.push_str(&self.now.text[at..range.start]);
            text.push_str(new);
            at = range.end;
        }
        text.push_str(&self.now.text[at..]);
        if *text == *self.now.text {
            return Ok(());
        }
        let theme = self.check(&text)?;
        self.now = Doc {
            text: text.into(),
            theme,
            picked: self.now.picked.iter().map(|p| moved(*p, splices)).collect(),
            outside: self.now.outside,
        };
        Ok(())
    }
    /// Take over the whole text, such as after someone changed the file elsewhere.
    pub fn replace(&mut self, text: &str) -> Result<()> {
        let theme = self.check(text)?;
        self.begin();
        self.now = Doc {
            text: text.into(),
            theme,
            picked: Vec::new(),
            outside: self.now.outside,
        };
        self.end();
        Ok(())
    }
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.next.is_empty()
    }
    pub fn undo(&mut self) -> bool {
        self.give_up();
        let Some(old) = self.past.pop() else {
            return false;
        };
        self.next.push(std::mem::replace(&mut self.now, old));
        true
    }
    pub fn redo(&mut self) -> bool {
        self.give_up();
        let Some(new) = self.next.pop() else {
            return false;
        };
        self.past.push(std::mem::replace(&mut self.now, new));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTRACT: Contract = Contract {
        data: &["on"],
        actions: &[("go", 0)],
    };
    const TEXT: &str = r##"theme { api: 1  name: "Test" }
let ink = #ffffff
part Chip(name) { row { height: 20  text { text: name } } }
screen main {
  // Keep this comment.
  row {
    gap: 8  padding: 4 // and this one
    text { text: "One" }
    if on { box { width: 10  height: on ? 4 : 8 } }
    Chip("Two")
  }
}
"##;
    fn draft(text: &str) -> Draft {
        let read = |_: &str| Err(io::ErrorKind::NotFound.into());
        Draft::new(text, Box::new(read), CONTRACT, None).unwrap()
    }
    fn at(d: &Draft, text: &str) -> usize {
        d.now.find(d.now.text.find(text).unwrap()).unwrap()
    }

    #[test]
    fn properties_change_in_place() {
        let mut d = draft(TEXT);
        let row = at(&d, "row {\n");
        d.apply(&[d.now.set(row, "gap", None, "12")]).unwrap();
        d.apply(&[d.now.set(row, "radius", None, "6")]).unwrap();
        assert!(
            d.now
                .text
                .contains("gap: 12  padding: 4  radius: 6 // and this one")
        );
        let cut = d.now.unset(row, "gap", None).unwrap();
        d.apply(&[cut]).unwrap();
        assert!(d.now.text.contains("\n    padding: 4  radius: 6 //"));
        let bad = d.now.set(row, "radius", None, "nothing_here");
        assert!(d.apply(&[bad]).is_err());
        assert!(
            d.now.text.contains("radius: 6"),
            "A refused change does nothing"
        );
    }

    #[test]
    fn elements_move_copy_and_group() {
        let mut d = draft(TEXT);
        let (row, one) = (at(&d, "row {\n"), at(&d, "text { text: \"One\""));
        d.begin();
        d.now.picked = vec![d.now.spots()[one].all.start];
        d.apply(&d.now.move_to(one, row, None).unwrap()).unwrap();
        assert!(d.end());
        let text = d.now.text.clone();
        assert!(
            text.contains("    Chip(\"Two\")\n    text { text: \"One\" }\n  }"),
            "{text}"
        );
        assert!(d.undo() && *d.now.text == *TEXT && d.redo());

        // The condition around the box goes with it.
        let boxed = at(&d, "box {");
        let chip = at(&d, "Chip(\"Two\")");
        let row = at(&d, "row {\n");
        let last = d.now.kids(row).last();
        d.apply(&d.now.move_to(boxed, row, last).unwrap()).unwrap();
        assert!(
            d.now.text.contains("Chip(\"Two\")\n    if on { box"),
            "{}",
            d.now.text
        );
        assert!(d.now.move_to(row, row, None).is_err());
        let _ = chip;

        let (a, b) = (at(&d, "Chip(\"Two\")"), at(&d, "box {"));
        d.apply(&[d.now.wrap(&[a, b], "column").unwrap()]).unwrap();
        assert!(
            d.now.text.contains("column {\n      gap: 8\n      Chip"),
            "{}",
            d.now.text
        );
        let column = at(&d, "column {");
        d.apply(&[d.now.unwrap(column).unwrap()]).unwrap();
        assert!(!d.now.text.contains("column"));

        let one = at(&d, "text { text: \"One\"");
        d.apply(&[d.now.copy_after(one, &d.now.lift(one))]).unwrap();
        assert_eq!(d.now.text.matches("\"One\"").count(), 2);
        assert!(d.now.text.contains("// Keep this comment."));
    }

    #[test]
    fn formulas_stay_when_something_is_added() {
        assert_eq!(offset("12", 5.), "17");
        assert_eq!(offset("side", 5.), "side + 5");
        assert_eq!(offset("side + 5", -8.), "side - 3");
        assert_eq!(offset("side - 3", 3.), "side");
        assert_eq!(offset("on ? 46 : 12", 4.), "(on ? 46 : 12) + 4");
        assert_eq!(offset("(on ? 46 : 12) + 4", 4.), "(on ? 46 : 12) + 8");
        assert_eq!(offset("width / 2 - 12", 2.), "width / 2 - 10");
        let value = "main ? (hover ? #ffffff : ink) : clear";
        let all = leaves(value);
        let shown: Vec<_> = all
            .iter()
            .map(|l| (l.0.join(", "), &value[l.1.clone()]))
            .collect();
        let expect = [
            ("main, hover", "#ffffff"),
            ("main, otherwise", "ink"),
            ("otherwise", "clear"),
        ];
        assert_eq!(shown, expect.map(|(a, b)| (a.to_string(), b)));
    }
}
