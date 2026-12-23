//! What the player writes down about a world or server, and the places they mark.
use kestrel_interface::Value;
use kestrel_plugins::live::{self, Places, Text};
use kestrel_store::Kept;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

const FILE: &str = "notes.json";
/// Letters in a note, letters in a name and places for one world.
const LONG: usize = 4000;
const NAME: usize = 24;
const MARKS: usize = 100;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Mark {
    name: String,
    at: [i32; 3],
    /// 0 is the Overworld, -1 the Nether and 1 the End.
    #[serde(default)]
    dimension: i32,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Page {
    name: String,
    text: String,
    marks: Vec<Mark>,
}
/// By `world/FOLDER` or `server/ADDRESS`.
type Pages = BTreeMap<String, Page>;

pub struct Notes {
    kept: Kept<Pages>,
}

/// Where the player is. Notes, stats and screenshots go by it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Here {
    pub key: String,
    pub name: String,
    /// The address, unless it is a world of the player's own.
    pub server: Option<String>,
}

fn clean(name: &str, most: usize) -> String {
    let plain = name.chars().filter(|c| !c.is_control());
    plain.take(most).collect::<String>().trim().into()
}

impl Notes {
    pub fn open(home: &Path) -> (Self, Option<String>) {
        let (kept, problem) = Kept::open(&home.join(FILE), "Your notes");
        (Self { kept }, problem)
    }
    pub fn save(&mut self) -> Result<(), String> {
        self.kept.save()
    }
    fn page(&mut self, id: &str, here: Option<&Here>) -> Option<&mut Page> {
        self.kept.changed = true;
        if let Some(here) = here.filter(|h| h.key == id) {
            let page = self.kept.value.entry(id.into()).or_default();
            // Worlds and servers can get other names.
            page.name = here.name.clone();
            return Some(page);
        }
        self.kept.value.get_mut(id)
    }
    pub fn write(&mut self, id: &str, text: &str, here: Option<&Here>) {
        if let Some(page) = self.page(id, here) {
            page.text = text.chars().take(LONG).collect();
        }
    }
    /// Mark where the player stands. Answers what to say about it.
    pub fn mark(
        &mut self,
        name: &str,
        at: [i32; 3],
        dimension: i32,
        here: &Here,
    ) -> Result<String, String> {
        let page = self
            .page(&here.key, Some(here))
            .ok_or("Open a world first.")?;
        if page.marks.len() >= MARKS {
            return Err("There is no room for more places here. Remove one first.".into());
        }
        let mut name = clean(name, NAME);
        if name.is_empty() {
            name = (1..)
                .map(|i| format!("Place {i}"))
                .find(|n| !page.marks.iter().any(|m| m.name == *n))
                .unwrap_or_default();
        }
        page.marks.push(Mark {
            name,
            at,
            dimension,
        });
        let [x, y, z] = at;
        Ok(format!("Marked at {x}, {y}, {z}."))
    }
    pub fn unmark(&mut self, id: &str, which: usize) {
        if let Some(page) = self.page(id, None)
            && which < page.marks.len()
        {
            page.marks.remove(which);
        }
    }
    /// The places in this dimension for the plugins, nearest first.
    pub fn near(&self, here: &Here, at: [i32; 3], dimension: i32) -> Places {
        let marks = self.kept.value.get(&here.key).map(|p| &p.marks[..]);
        let mut marks: Vec<_> = marks
            .unwrap_or_default()
            .iter()
            .filter(|m| m.dimension == dimension)
            .collect();
        let far = |m: &&Mark| {
            let by = |i: usize| (i64::from(m.at[i]) - i64::from(at[i])).pow(2);
            by(0) + by(2)
        };
        marks.sort_by_key(far);
        let mut places = Places::default();
        for (place, m) in places.list.iter_mut().zip(marks) {
            *place = live::Place {
                x: m.at[0],
                y: m.at[1],
                z: m.at[2],
                name: Text::new(&m.name),
            };
        }
        places
    }
    /// What themes see. The world that is open comes first, also without notes.
    pub fn data(&self, here: Option<&Here>) -> Value {
        let one = |id: &str, name: &str, page: &Page| {
            let marks = page.marks.iter().enumerate().map(|(i, m)| {
                let [x, y, z] = m.at;
                let place = match m.dimension {
                    0 => "",
                    -1 => ", the Nether",
                    1 => ", the End",
                    _ => ", another dimension",
                };
                Value::map([
                    ("index", (i as f64).into()),
                    ("name", m.name.as_str().into()),
                    ("at", format!("{x}, {y}, {z}{place}").as_str().into()),
                ])
            });
            Value::map([
                ("id", id.into()),
                ("name", name.into()),
                ("text", page.text.as_str().into()),
                ("marks", marks.collect()),
            ])
        };
        let none = Page::default();
        let all = &self.kept.value;
        let first = here.map(|h| one(&h.key, &h.name, all.get(&h.key).unwrap_or(&none)));
        let rest = all.iter().filter(|(id, p)| {
            let empty = p.text.trim().is_empty() && p.marks.is_empty();
            here.is_none_or(|h| h.key != **id) && !empty
        });
        let rest = rest.map(|(id, p)| one(id, &p.name, p));
        Value::map([
            ("here", here.map_or("", |h| &h.key).into()),
            ("places", first.into_iter().chain(rest).collect()),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_belong_to_a_world_and_come_back() {
        let dir = tempfile::tempdir().unwrap();
        let valley = Here {
            key: "world/Valley".into(),
            name: "Valley".into(),
            server: None,
        };
        let (mut n, _) = Notes::open(dir.path());
        n.write(&valley.key, "Bring string.", Some(&valley));
        let said = n.mark("", [112, 71, -340], 0, &valley).unwrap();
        assert_eq!(said, "Marked at 112, 71, -340.");
        n.mark(" Village\t", [10, 70, 10], 0, &valley).unwrap();
        n.mark("Fort", [0, 60, 0], -1, &valley).unwrap();
        // Nobody can write about a place they never were.
        n.write("world/Gone", "?", Some(&valley));
        n.save().unwrap();

        let (mut n, problem) = Notes::open(dir.path());
        assert!(problem.is_none());
        let near = n.near(&valley, [0, 64, 0], 0);
        let names: Vec<_> = near.list.iter().map(|p| p.name.str()).collect();
        assert_eq!(names[..3], ["Village", "Place 1", ""]);
        let other = Here {
            key: "server/summit.example".into(),
            name: "Summit".into(),
            server: Some("summit.example".into()),
        };
        let data = n.data(Some(&other));
        let places = data.field("places");
        let names: Vec<_> = { places.list().iter() }
            .map(|p| p.field("name").text().to_string())
            .collect();
        assert_eq!(names, ["Summit", "Valley"]);
        let marks = places.list()[1].field("marks");
        assert_eq!(&*marks.list()[2].field("at").text(), "0, 60, 0, the Nether");
        n.unmark(&valley.key, 0);
        n.unmark(&valley.key, 9);
        assert_eq!(n.near(&valley, [0; 3], 0).list[1].name.str(), "");
    }
}
