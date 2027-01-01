//! Everything of Sparrow's store, drawn by the store's own tools, and what of it belongs to the
//! player. The server of Online Play says what does, and this computer remembers it.
use serde::Deserialize;
use serde_json::Value as Json;
use std::{io, path::Path, sync::LazyLock};

/// Beside the profiles.
const OWNED: &str = "cosmetics.json";
/// What a player can have on the main menu without buying it: the bird, or nobody.
pub const BIRD: &str = "Sparrow";
pub const NOBODY: &str = "Nobody";

#[derive(Debug, Deserialize)]
pub struct Cosmetic {
    pub id: String,
    /// As in the store: Hat, Face, Wings, Back, Shoulder pet, Companion, Menu pet, Cape or Emote.
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub free: bool,
    /// A small PNG of it, as base64.
    #[serde(default)]
    picture: String,
    /// A menu pet in three poses side by side, 54 by 50 each.
    #[serde(default)]
    flight: String,
    /// In the format of Horizon's docs/cosmetics.md.
    pub model: Json,
}
impl Cosmetic {
    pub fn picture(&self) -> Vec<u8> {
        bytes(&self.picture)
    }
    pub fn flight(&self) -> Vec<u8> {
        bytes(&self.flight)
    }
    /// How long an emote goes on, in seconds.
    pub fn seconds(&self) -> f64 {
        let emote = &self.model["emote"];
        if emote["loop"] == true {
            10.
        } else {
            emote["length"].as_f64().unwrap_or(60.) / 20.
        }
    }
    /// Everybody has it, or this one bought it.
    pub fn is_of(&self, owned: &[String]) -> bool {
        self.free || owned.contains(&self.id)
    }
}
static ALL: LazyLock<Vec<Cosmetic>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../looks/cosmetics.json")).expect("the tests read it")
});
pub fn all() -> &'static [Cosmetic] {
    &ALL
}
pub fn get(id: &str) -> Option<&'static Cosmetic> {
    ALL.iter().find(|c| c.id == id)
}
/// The menu pet of this name.
pub fn pet(name: &str) -> Option<&'static Cosmetic> {
    let mut pets = ALL.iter().filter(|c| c.kind == "Menu pet");
    pets.find(|c| c.name == name)
}
/// The pet on the main menu by the setting for it, if it belongs to the player.
pub fn chosen(setting: &str, owned: &[String]) -> Option<&'static Cosmetic> {
    pet(setting).filter(|p| p.is_of(owned))
}

/// The ids of what was bought, as the server said it last.
// shortcut: one list for the computer, until several accounts on one should not share menu pets
pub fn owned(home: &Path) -> Vec<String> {
    let file = std::fs::read(home.join(OWNED)).unwrap_or_default();
    serde_json::from_slice(&file).unwrap_or_default()
}
pub fn set_owned(home: &Path, ids: &[String]) -> io::Result<()> {
    super::write_whole(&home.join(OWNED), &serde_json::to_vec(ids)?)
}

/// Base64 as our own tools write it. Anything else ends it.
fn bytes(text: &str) -> Vec<u8> {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut out, mut held, mut bits) = (Vec::with_capacity(text.len() * 3 / 4), 0, 0);
    for n in text
        .bytes()
        .map_while(|b| LETTERS.iter().position(|l| *l == b))
    {
        (held, bits) = ((held << 6 | n) & 0xffff, bits + 6);
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_cosmetic_can_be_read_and_capes_are_free() {
        for c in all() {
            assert_eq!(c.model["id"], *c.id);
            assert_eq!(c.free, c.kind == "Cape", "{}", c.id);
            assert_eq!(c.picture().starts_with(b"\x89PNG"), c.kind != "Emote");
            // The end of a PNG, so nothing got lost on the way.
            assert_eq!(
                c.flight().ends_with(b"IEND\xaeB`\x82"),
                c.kind == "Menu pet"
            );
        }
        assert_eq!(bytes("c3BhcnJvdw=="), b"sparrow");
    }
    #[test]
    fn a_menu_pet_shows_only_if_it_was_bought() {
        let home = tempfile::tempdir().unwrap();
        assert!(chosen("Bat", &owned(home.path())).is_none());
        set_owned(home.path(), &["menu_pet_bat".into(), "hat_nest".into()]).unwrap();
        let mine = owned(home.path());
        assert_eq!(chosen("Bat", &mine).unwrap().id, "menu_pet_bat");
        assert!(chosen("Phoenix", &mine).is_none() && chosen("Nest", &mine).is_none());
        assert!(chosen(BIRD, &mine).is_none());
    }
}
