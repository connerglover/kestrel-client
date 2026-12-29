//! Rooms of the Catacombs: which one the player is in, and how it is turned.
//!
//! How a room is told apart, and the list in `data/rooms.json`, are from Odin, Copyright (c) 2025
//! odtheking, under the BSD 3-Clause License in `data/LICENSE-Odin`.
use crate::seen::{Cell, World};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct About {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub shape: String,
    cores: Vec<i32>,
    pub crypts: i32,
    pub max_secrets: i32,
}
static ALL: LazyLock<HashMap<i32, About>> = LazyLock::new(|| {
    let all: Vec<About> = serde_json::from_str(include_str!("../data/rooms.json"))
        .expect("It is part of the program.");
    let each = |r: About| r.cores.clone().into_iter().map(move |c| (c, r.clone()));
    all.into_iter().flat_map(each).collect()
});
/// How a room is turned, by the corner with blue clay on its roof.
const TURNS: [[i32; 2]; 4] = [[15, 15], [-15, -15], [15, -15], [-15, 15]];

#[derive(Clone, Debug, PartialEq)]
pub struct Room {
    pub about: About,
    /// Its places in the six by six grid.
    pub cells: Vec<[i32; 2]>,
    pub top: i32,
    /// Which of `TURNS`, and that corner, once its blocks are there.
    turn: Option<(usize, [i32; 2])>,
}
impl Room {
    /// A place in the world as one in the room, however the room is turned.
    pub fn within(&self, [x, y, z]: Cell) -> Option<Cell> {
        let (turn, [cx, cz]) = self.turn?;
        let (x, z) = (x - cx, z - cz);
        Some(match turn {
            0 => [-x, y, -z],
            1 => [x, y, z],
            2 => [z, y, -x],
            _ => [-z, y, x],
        })
    }
    pub fn real(&self, [x, y, z]: Cell) -> Option<Cell> {
        let (turn, [cx, cz]) = self.turn?;
        let (x, z) = match turn {
            0 => (-x, -z),
            1 => (x, z),
            2 => (-z, x),
            _ => (z, -x),
        };
        Some([cx + x, y, cz + z])
    }
}
#[derive(Default)]
pub struct Rooms {
    pub all: Vec<Room>,
    /// Places whose blocks no room in the list has.
    odd: HashSet<[i32; 2]>,
    pub here: Option<usize>,
}
/// The place in the grid.
pub fn spot([x, _, z]: Cell) -> Option<[i32; 2]> {
    let at = [(x + 201) >> 5, (z + 201) >> 5];
    at.iter().all(|n| (0..6).contains(n)).then_some(at)
}
/// Java's number for a text, which the list has.
fn hash(text: &str) -> i32 {
    text.encode_utf16()
        .fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c)))
}
/// A number for the blocks in the middle, and the highest of them.
fn core(world: &dyn World, [x, z]: [i32; 2]) -> Option<(i32, i32)> {
    let (x, z) = (x * 32 - 185, z * 32 - 185);
    let mut text = String::new();
    let (mut top, mut bedrock) = (None, 0);
    for y in (12..=140).rev() {
        let block = world.block([x, y, z]);
        if block.name.is_empty() {
            return None;
        }
        if top.is_none() {
            if block.none() || block.name == "gold_block" {
                text.push('0');
                continue;
            }
            top = Some(y);
        }
        if block.none() && bedrock >= 2 && y < 69 {
            (0..y - 11).for_each(|_| text.push('0'));
            break;
        }
        if block.name == "bedrock" {
            bedrock += 1;
        } else {
            bedrock = 0;
            if ["oak_planks", "trapped_chest", "chest"].contains(&&*block.name) {
                continue;
            }
        }
        text += &format!("Block{{minecraft:{}}}", block.name);
    }
    Some((hash(&text), top?))
}
impl Rooms {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn room(&self) -> Option<&Room> {
        self.all.get(self.here?)
    }
    pub fn at(&self, spot: [i32; 2]) -> Option<&Room> {
        self.all.iter().find(|r| r.cells.contains(&spot))
    }
    /// Look at the room the player is in, and the ones they were in before.
    pub fn look(&mut self, world: &dyn World, me: Cell) {
        self.here = None;
        let Some(spot) = spot(me) else {
            return;
        };
        if self.at(spot).is_none() && !self.odd.contains(&spot) {
            let Some((core, top)) = core(world, spot) else {
                return;
            };
            match ALL.get(&core) {
                None => {
                    self.odd.insert(spot);
                }
                Some(about) => {
                    // Large rooms have several places in the grid, and each belongs to one room.
                    match self.all.iter_mut().find(|r| r.about == *about) {
                        Some(room) => {
                            room.cells.push(spot);
                            room.turn = None;
                        }
                        None => self.all.push(Room {
                            about: about.clone(),
                            cells: vec![spot],
                            top,
                            turn: None,
                        }),
                    }
                }
            }
        }
        self.here = self.all.iter().position(|r| r.cells.contains(&spot));
        let Some(room) = self.here.map(|i| &mut self.all[i]) else {
            return;
        };
        if room.turn.is_some() {
            return;
        }
        if room.about.name == "Fairy" {
            let [x, z] = room.cells[0];
            room.turn = Some((1, [x * 32 - 200, z * 32 - 200]));
            return;
        }
        // One corner of the whole room has blue clay on its roof, and it lies in one of its cells.
        for [x, z] in cells(room, world) {
            for (i, [dx, dz]) in TURNS.iter().enumerate() {
                let at = [x * 32 - 185 + dx, z * 32 - 185 + dz];
                if world.block([at[0], room.top, at[1]]).name == "blue_terracotta" {
                    room.turn = Some((i, at));
                    return;
                }
            }
        }
    }
}
/// All places of a room: those the player was in, and next to them the ones with the same blocks.
fn cells(room: &mut Room, world: &dyn World) -> Vec<[i32; 2]> {
    if room.about.shape != "1x1" {
        let mut i = 0;
        while i < room.cells.len() {
            let [x, z] = room.cells[i];
            for next in [[x + 1, z], [x - 1, z], [x, z + 1], [x, z - 1]] {
                let inside = next.iter().all(|n| (0..6).contains(n)) && !room.cells.contains(&next);
                if inside && core(world, next).is_some_and(|c| room.about.cores.contains(&c.0)) {
                    room.cells.push(next);
                }
            }
            i += 1;
        }
    }
    room.cells.clone()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{
        seen::Block,
        tests::{Blocks, block},
    };
    use std::collections::BTreeMap;

    #[test]
    fn places_turn_with_the_room() {
        let mut room = Room {
            about: About::default(),
            cells: vec![[0, 0]],
            top: 80,
            turn: None,
        };
        assert_eq!(room.real([1, 2, 3]), None);
        for turn in 0..4 {
            room.turn = Some((turn, [-170, -200]));
            let real = room.real([3, 70, 9]).unwrap();
            assert_eq!(room.within(real), Some([3, 70, 9]), "{turn}");
        }
    }
    #[test]
    fn a_room_is_known_by_its_middle() {
        assert_eq!(hash("ab"), 97 * 31 + 98);
        assert_eq!(spot([-185, 70, -153]), Some([0, 1]));
        assert_eq!(spot([20, 70, 20]), None);
        assert!(ALL.len() > 140 && ALL.values().any(|r| r.name == "Water Board"));
        // A world without blocks is not a room without a name.
        let mut rooms = Rooms::default();
        rooms.look(&Blocks(BTreeMap::new()), [-185, 70, -185]);
        assert!(rooms.odd.is_empty() && rooms.room().is_none());
        let mut all = BTreeMap::new();
        for y in 12..=140 {
            all.insert(
                [-185, y, -185],
                if y < 80 {
                    block("stone")
                } else {
                    Block {
                        name: "air".into(),
                        ..Block::default()
                    }
                },
            );
        }
        rooms.look(&Blocks(all), [-185, 70, -185]);
        assert_eq!(rooms.odd.len(), 1);
    }
}
