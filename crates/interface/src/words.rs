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
        if let Some(said) = self.list(text) {
            return Some(said);
        }
        if deep == 0 {
            return None;
        }
        // Sentences that Kestrel puts one after the other.
        if let Some((first, rest)) = text.split_once(". ")
            && let Some(first) = self.find(&format!("{first}."), deep)
            && let Some(rest) = self.find(rest, deep)
        {
            return Some(format!("{first} {rest}"));
        }
        let whole = self.open.iter().find_map(|(from, to)| {
            let found = holes(from, text)?;
            // "{} of {}" is for "3 of 5", not for every sentence with "of" in it.
            let fixed = from.replace("{}", "");
            // The same goes for what Kestrel puts after "It can".
            let loose =
                from.starts_with("{}") && fixed.trim().len() < 5 || from.starts_with("It can");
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
            // Labels put a name and its values side by side.
            let parts: Vec<_> = text.split(", ").collect();
            let said: Vec<_> = parts.iter().map(|t| self.find(t, deep - 1)).collect();
            if parts.len() < 2 || said.iter().all(Option::is_none) {
                return None;
            }
            let parts = said.into_iter().zip(parts);
            let parts: Vec<_> = parts.map(|(s, t)| s.unwrap_or_else(|| t.into())).collect();
            Some(parts.join(", "))
        })
    }

    /// "One, another and a third", if all of them are known. They can have commas themselves.
    fn list(&self, text: &str) -> Option<String> {
        const BETWEEN: [&str; 2] = [", ", " and "];
        let next = |from: usize| {
            let ends = BETWEEN.iter().flat_map(move |b| {
                let found = text[from..].match_indices(b);
                found.map(move |(i, _)| (from + i, *b))
            });
            let mut ends: Vec<_> = ends.chain([(text.len(), "")]).collect();
            ends.sort_by_key(|e| std::cmp::Reverse(e.0));
            ends.into_iter().find_map(|(end, between)| {
                let part = &text[from..end];
                let said = self.exact.get(part).map(|s| s.to_string()).or_else(|| {
                    // The first one can begin a sentence.
                    let small = recased(part, |c| c.to_lowercase().collect());
                    let said = (from == 0).then(|| self.exact.get(&*small)).flatten()?;
                    Some(recased(said, |c| c.to_uppercase().collect()))
                })?;
                Some((said, end, between))
            })
        };
        let (mut out, mut at) = (String::new(), 0);
        loop {
            let (said, end, between) = next(at)?;
            out += &said;
            match between {
                "" => return Some(out),
                " and " => out += &format!(" {} ", self.exact.get("and")?),
                _ => out += between,
            }
            at = end + between.len();
        }
    }
}

/// The text with another first letter.
fn recased(text: &str, how: impl Fn(char) -> String) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(how).unwrap_or_default();
    first + letters.as_str()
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
    fn sentences_and_lists_are_found_by_their_parts() {
        let words = Words::of("de").unwrap();
        let say = |t: &str| words.say(&t.into()).to_string();
        assert_eq!(
            say(
                "It can see when you move, jump and click, your own hits and your items and effects. It can change how the game looks. It can't play for you, open files or use the internet."
            ),
            "Es sieht deine Bewegungen, Sprünge und Klicks, deine eigenen Treffer und deine Gegenstände und Effekte. Es kann ändern, wie das Spiel aussieht. Es kann nicht für dich spielen, Dateien öffnen oder ins Internet."
        );
        assert_eq!(
            say("Your own hits and the block in front of you"),
            "Deine eigenen Treffer und den Block vor dir"
        );
        assert_eq!(
            say("Made 3 minutes ago, 4.2 MB"),
            "Vor 3 Minuten erstellt, 4.2 MB"
        );
        assert_eq!(say("December 22, 2025, 14:02"), "22. Dezember 2025, 14:02");
        assert_eq!(say("December 22, 14:02"), "22. Dezember, 14:02");
        assert_eq!(say("Yesterday, 14:02"), "Gestern, 14:02");
        for same in ["Elsewhere and yonder", "It can fly."] {
            assert_eq!(say(same), same);
        }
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
