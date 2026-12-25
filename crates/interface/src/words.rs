//! Interface text in other languages. Themes, plugins and Kestrel itself are written in
//! English. What a screen shows is looked up here right before it is drawn, so nothing
//! that a theme compares or sends ever changes.
use crate::syntax::Name;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// Code, own name, and the file with English and translated text. `{}` stands for
/// something that changes, such as a number, in the same order in both.
pub const LANGUAGES: &[(&str, &str, &str)] = &[
    ("de", "Deutsch", include_str!("words/de.txt")),
    ("es", "Español", include_str!("words/es.txt")),
    ("fr", "Français", include_str!("words/fr.txt")),
    ("pt", "Português do Brasil", include_str!("words/pt.txt")),
];
/// How much is remembered before starting over.
const LIMIT: usize = 4096;

pub struct Words {
    exact: HashMap<&'static str, &'static str>,
    /// Text with something in it, by how much of it is fixed, longest first.
    open: Vec<(&'static str, &'static str)>,
    seen: RefCell<HashMap<Name, Name>>,
}

/// The pairs in a language's file: English, a tab and the translation. A line break in
/// the text is written as \n.
pub fn pairs(file: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    file.lines().filter_map(|l| l.split_once('\t'))
}

impl Words {
    /// The words for a code such as "de" or "de_AT". English and unknown ones have none.
    pub fn of(code: &str) -> Option<Rc<Self>> {
        let code = code.get(..2)?.to_ascii_lowercase();
        let (.., file) = LANGUAGES.iter().find(|l| l.0 == code)?;
        Some(Rc::new(Self::read(file)))
    }

    fn read(file: &'static str) -> Self {
        let (mut open, exact): (Vec<_>, Vec<_>) = pairs(file).partition(|p| p.0.contains("{}"));
        open.sort_by_key(|p| std::cmp::Reverse(p.0.len() - 2 * p.0.matches("{}").count()));
        Self {
            exact: exact.into_iter().collect(),
            open,
            seen: RefCell::default(),
        }
    }

    pub fn say(&self, text: &Name) -> Name {
        if let Some(known) = self.seen.borrow().get(text) {
            return known.clone();
        }
        let said: Name = self
            .find(text, 2)
            .map_or_else(|| text.clone(), |t| t.replace("\\n", "\n").into());
        let mut seen = self.seen.borrow_mut();
        if seen.len() >= LIMIT {
            seen.clear();
        }
        seen.insert(text.clone(), said.clone());
        said
    }

    /// `deep` is how often something that changes may itself be made of parts.
    fn find(&self, text: &str, deep: u8) -> Option<String> {
        if !text.contains(char::is_alphabetic) {
            return None;
        }
        if let Some(said) = self.exact.get(text) {
            return Some(said.to_string());
        }
        if deep == 0 {
            return None;
        }
        let whole = self.open.iter().find_map(|(from, to)| {
            let found = holes(from, text)?;
            // "{} of {}" is for "3 of 5", not for every sentence with "of" in it.
            let fixed = from.replace("{}", "");
            let loose = from.starts_with("{}") && fixed.trim().len() < 5;
            let fits = |t: &&str| t.contains(char::is_numeric) || self.find(t, deep - 1).is_some();
            if loose && !found.iter().all(|t| fits(&t)) {
                return None;
            }
            let mut found = found.into_iter();
            let mut out = String::new();
            for (i, piece) in to.split("{}").enumerate() {
                if i > 0 {
                    let part = found.next()?;
                    match self.find(part, deep - 1) {
                        Some(said) => out += &said,
                        None => out += part,
                    }
                }
                out += piece;
            }
            Some(out)
        });
        whole.or_else(|| {
            // Labels put a name and its value side by side.
            let (name, value) = text.split_once(", ")?;
            let said = [name, value].map(|t| self.find(t, deep - 1));
            if said.iter().all(Option::is_none) {
                return None;
            }
            let [a, b] = said;
            Some(format!(
                "{}, {}",
                a.as_deref().unwrap_or(name),
                b.as_deref().unwrap_or(value)
            ))
        })
    }
}

/// What stands where the pattern has `{}`, if the rest is the same.
fn holes<'a>(pattern: &str, text: &'a str) -> Option<Vec<&'a str>> {
    let mut pieces = pattern.split("{}");
    let mut rest = text.strip_prefix(pieces.next()?)?;
    let mut found = Vec::new();
    let mut pieces = pieces.peekable();
    while let Some(piece) = pieces.next() {
        let end = match pieces.peek() {
            None => rest.strip_suffix(piece)?.len(),
            Some(_) => rest.find(piece)?,
        };
        if end == 0 {
            return None;
        }
        found.push(&rest[..end]);
        rest = &rest[end + piece.len()..];
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_found_whole_or_by_its_parts() {
        let words = Words::read(
            "Play\tSpielen\n{} of {}\t{} von {}\n{} of {} worlds\t{} von {} Welten\nDelete {}?\t{} löschen?\nWorld\tWelt\nOne\\nTwo\tEins\\nZwei\n",
        );
        let say = |t: &str| words.say(&t.into()).to_string();
        assert_eq!(say("Play"), "Spielen");
        assert_eq!(say("3 of 12 worlds"), "3 von 12 Welten");
        assert_eq!(say("Delete World?"), "Welt löschen?");
        assert_eq!(say("Delete Élan?"), "Élan löschen?");
        assert_eq!(say("Field of view"), "Field of view");
        assert_eq!(say("World, Élan"), "Welt, Élan");
        for same in [
            "play",
            "Delete ?",
            "of worlds",
            "12:30",
            "",
            "Something else",
        ] {
            assert_eq!(say(same), same);
        }
        // From what is remembered.
        assert_eq!(say("3 of 12 worlds"), "3 von 12 Welten");
    }

    #[test]
    fn languages_go_by_their_first_letters() {
        assert!(Words::of("de_AT").is_some() && Words::of("PT_br").is_some());
        assert!(
            Words::of("en_US").is_none() && Words::of("").is_none() && Words::of("ä").is_none()
        );
    }

    #[test]
    fn translations_keep_what_changes() {
        for (code, _, file) in LANGUAGES {
            let mut known = std::collections::HashSet::new();
            for line in file.lines() {
                let (from, to) = line
                    .split_once('\t')
                    .unwrap_or_else(|| panic!("{code}: {line}"));
                let count = |t: &str| (t.matches("{}").count(), t.matches("\\n").count());
                assert_eq!(count(from), count(to), "{code}: {line}");
                assert!(
                    !to.trim().is_empty() && !to.contains('\t'),
                    "{code}: {line}"
                );
                assert!(!from.contains("{}{}"), "{code}: {line}");
                assert!(known.insert(from), "{code} has this twice: {from}");
            }
        }
    }
}
