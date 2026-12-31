//! Keeps the server's menus, scoreboards and messages in one file on this computer, so that pages
//! can be made for what Kestrel doesn't know yet. Only while the player wants it. Nothing is sent,
//! and names of players, what they say and what the player carries are left out.
use super::{games::GAMES, people::is_name};
use crate::{Menu, text::is};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

const MENUS: usize = 400;
const LINES: usize = 3000;
/// Seconds between two times that it is written.
const EVERY: f64 = 10.;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    menus: BTreeMap<String, Value>,
    boards: BTreeMap<String, Vec<String>>,
    titles: BTreeSet<String>,
    said: BTreeSet<String>,
}
#[derive(Default)]
pub struct Recorder {
    file: PathBuf,
    kept: Option<Kept>,
    new: bool,
    saved: f64,
}
impl Recorder {
    pub fn new(folder: &Path) -> Self {
        Self {
            file: folder.join("hypixel-seen.json"),
            ..Self::default()
        }
    }
    fn kept(&mut self) -> &mut Kept {
        self.kept.get_or_insert_with(|| {
            let old = std::fs::read(&self.file).ok();
            old.and_then(|o| serde_json::from_slice(&o).ok())
                .unwrap_or_default()
        })
    }
    pub fn menu(&mut self, menu: &Menu, names: &[String]) {
        let title = tidy(&menu.title, names);
        let slot = |(i, t): (usize, &crate::Thing)| {
            // The head of a player has their name.
            let game = GAMES.iter().any(|g| g.name == t.name);
            let own = t.kind == "player_head" && !game && super::people::who(&t.name).is_some();
            let name = if own {
                "Player".into()
            } else {
                tidy(&t.name, names)
            };
            let lore: Vec<_> = t.lore.iter().map(|l| tidy(l, names)).collect();
            json!({"slot": i, "kind": t.kind, "name": name, "lore": lore, "count": t.count})
        };
        let slots: Value = menu.all().map(slot).collect();
        let all = &mut self.kept().menus;
        if all.get(&title) != Some(&slots) && (all.len() < MENUS || all.contains_key(&title)) {
            all.insert(title, slots);
            self.new = true;
        }
    }
    pub fn board(&mut self, title: &str, lines: &[String], names: &[String]) {
        let lines: Vec<_> = lines.iter().map(|l| tidy(l, names)).collect();
        // One of each kind is enough, and numbers change all the time.
        let key = format!("{title}\n{}", lines.join("\n"));
        let key: String = key.chars().filter(|c| !c.is_ascii_digit()).collect();
        let all = &mut self.kept().boards;
        if all.len() < MENUS && !all.contains_key(&key) {
            all.insert(key, lines);
            self.new = true;
        }
    }
    pub fn title(&mut self, text: &str, names: &[String]) {
        let text = tidy(text, names);
        let all = &mut self.kept().titles;
        self.new |= all.len() < LINES && all.insert(text);
    }
    /// A message without a player who wrote it, line by line.
    pub fn said(&mut self, line: &str, names: &[String]) {
        // Where friends are comes for each of them after they were asked for. The other one repeats
        // a command, which the player wrote.
        if line.is_empty() || speaks(line) || is(line, "* is in *") || is(line, "*<--[HERE]") {
            return;
        }
        let line = tidy(line, names);
        let line = line.replace(|c: char| c.is_ascii_digit(), "0");
        let all = &mut self.kept().said;
        self.new |= all.len() < LINES && all.insert(line);
    }
    pub fn save(&mut self, now: f64, at_once: bool) {
        if !self.new || !at_once && now - self.saved < EVERY {
            return;
        }
        self.saved = now;
        let bytes = self
            .kept
            .as_ref()
            .and_then(|k| serde_json::to_vec_pretty(k).ok());
        if let Some(bytes) = bytes {
            // It is tried again with the next thing that is new.
            _ = kestrel_store::write_whole(&self.file, &bytes);
        }
        self.new = false;
    }
}
/// Whether this is something a person wrote, which is nobody else's business.
fn speaks(line: &str) -> bool {
    let from = [
        "From ",
        "To ",
        "Party > ",
        "Guild > ",
        "Officer > ",
        "Co-op > ",
    ];
    if from.iter().any(|f| line.starts_with(f)) || is(line, "[SHOUT]*") {
        return true;
    }
    let Some((before, _)) = line.split_once(": ") else {
        return false;
    };
    // Ranks and levels stand around the name: [312✫] [MVP+] Robin [TAG]: hi
    let mut rest = before.to_string();
    while let (Some(a), Some(b)) = (rest.find('['), rest.find(']'))
        && a < b
    {
        rest.replace_range(a..=b, "");
    }
    // "Winner: Robin" looks the same, and is lost with it.
    is_name(rest.trim()) || rest.contains('>')
}
/// Without the names of players.
fn tidy(text: &str, names: &[String]) -> String {
    let mut out = String::new();
    let mut word = String::new();
    let put = |word: &mut String, out: &mut String| {
        // A rank stands before a name, also of somebody far away.
        if out.ends_with("] ") && is_name(word) {
            out.push_str(if names.first() == Some(word) {
                "You"
            } else {
                "Player"
            });
            word.clear();
            return;
        }
        match names.iter().position(|n| n == word) {
            Some(0) => out.push_str("You"),
            Some(_) => out.push_str("Player"),
            None => out.push_str(word),
        }
        word.clear();
    };
    for c in text.trim().chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            put(&mut word, &mut out);
            out.push(c);
        }
    }
    put(&mut word, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_is_named_or_quoted() {
        let folder = tempfile::tempdir().unwrap();
        let names = ["Robin", "Wren_7", "Finch"].map(String::from);
        let mut r = Recorder::new(folder.path());
        r.said("Wren_7 was knocked into the void by Robin.", &names);
        r.said("[312✫] [MVP+] Stranger: meet me at my house", &names);
        r.said("Party > [VIP] Wren_7: hello there", &names);
        r.said("From [MVP+] Stranger: hello there", &names);
        r.said("[MVP++] Stranger joined the lobby!", &names);
        r.said("Stranger is in SkyBlock", &names);
        r.said("party transfer Stranger<--[HERE]", &names);
        r.board("BED WARS", &["Kills: 1".into(), "Finch".into()], &names);
        r.board("BED WARS", &["Kills: 2".into(), "Finch".into()], &names);
        let head = crate::Thing {
            kind: "player_head".into(),
            name: "[MVP+] Stranger".into(),
            ..Default::default()
        };
        let slots = vec![Some(std::sync::Arc::new(head))];
        r.menu(
            &Menu {
                title: "Friends".into(),
                slots,
            },
            &names,
        );
        r.save(20., true);
        let file = std::fs::read_to_string(folder.path().join("hypixel-seen.json")).unwrap();
        for word in ["Robin", "Wren", "Finch", "Stranger", "hello", "house"] {
            assert!(!file.contains(word), "{word}");
        }
        assert!(file.contains("Player was knocked into the void by You."));
        let again: Kept = serde_json::from_str(&file).unwrap();
        assert_eq!((again.boards.len(), again.said.len()), (1, 2));
    }
}
