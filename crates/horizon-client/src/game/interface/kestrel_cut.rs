//! The outline of what the player selected with WorldEdit, as in Sparrow's `Cut.java`. A server
//! with WorldEdit tells it to clients that ask. Without the plugin nothing is asked.
use super::{Game, kestrel_changes::change};
use horizon_client::gizmos::Gizmos;
use horizon_protocol::packets::{configuration::CustomPayload, play::Serverbound};
use std::cell::RefCell;

pub(in crate::game) const CHANNEL: &str = "worldedit:cui";

#[derive(Debug)]
struct Cut {
    asked: bool,
    /// The lowest and highest corner. NaN until the server said it.
    low: [f64; 3],
    high: [f64; 3],
    middle: [f64; 3],
}
impl Default for Cut {
    fn default() -> Self {
        Self {
            asked: false,
            low: [f64::NAN; 3],
            high: [f64::NAN; 3],
            middle: [f64::NAN; 3],
        }
    }
}
impl Cut {
    fn clear(&mut self) {
        (self.low, self.high) = ([f64::NAN; 3], [f64::NAN; 3]);
    }
    fn grow(&mut self, at: [f64; 3]) {
        for (i, n) in at.into_iter().enumerate().filter(|(_, n)| !n.is_nan()) {
            // Both leave out what isn't a number.
            self.low[i] = self.low[i].min(n);
            self.high[i] = self.high[i].max(n);
        }
    }
    /// One line of WorldEdit's protocol. Shapes other than boxes get the box around them.
    fn say(&mut self, line: &str) {
        let words: Vec<&str> = line.split('|').collect();
        let numbers: Vec<f64> = words.iter().map(|w| w.parse().unwrap_or(f64::NAN)).collect();
        const NONE: f64 = f64::NAN;
        match (words[0], &numbers[1..]) {
            ("s", _) => self.clear(),
            // The first corner of a box begins it again, and the second one follows.
            ("p", [which, x, y, z, ..]) => {
                let at = [*x, *y, *z];
                if *which == 0. {
                    self.middle = at;
                }
                if *which <= 1. {
                    self.clear();
                    self.grow(self.middle);
                }
                self.grow(at);
            }
            ("p2", [_, x, z, ..]) => self.grow([*x, NONE, *z]),
            ("mm", [low, high, ..]) => (self.low[1], self.high[1]) = (*low, *high),
            ("cyl", [x, _, z, wide, long, ..]) => {
                self.grow([x - wide, NONE, z - long]);
                self.grow([x + wide, NONE, z + long]);
            }
            ("e", [which, x, y, z, ..]) => {
                if *which == 0. {
                    self.middle = [*x, *y, *z];
                } else {
                    let [a, b, c] = self.middle;
                    self.grow([a - x, b - y, c - z]);
                    self.grow([a + x, b + y, c + z]);
                }
            }
            _ => {}
        }
    }
}
thread_local! {
    static CUT: RefCell<Cut> = RefCell::default();
}

/// The server sent something for the channel.
pub(in crate::game) fn heard(data: &[u8]) {
    let line = String::from_utf8_lossy(&data[..data.len().min(1024)]);
    CUT.with_borrow_mut(|c| c.say(&line));
}
pub(super) fn draw(g: &mut Gizmos) {
    // Black can't be told from "off", so it is counted from 1.
    let Some(color) = change("selection").filter(|n| *n > 0.) else {
        return;
    };
    let color = color as u32 - 1;
    let (low, high) = CUT.with_borrow(|c| (c.low, c.high));
    if low.iter().chain(&high).any(|n| !n.is_finite()) {
        return;
    }
    let (low, high) = (low.map(|n| n - 0.01), high.map(|n| n + 1.01));
    // Weaker where something is in front of it.
    g.cuboid_on_top(low, high, 0x4000_0000 | color, 2.);
    g.cuboid(low, high, 0xe600_0000 | color, 2.);
}

impl Game<'_> {
    /// Tell the server once that this client can show it.
    pub(super) fn kestrel_cuts(&mut self) {
        let server = self.remote.as_ref().is_some_and(|r| r.external_server);
        if !server || self.title.is_some() {
            CUT.set(Cut::default());
            return;
        }
        let on = change("selection").is_some_and(|n| n > 0.);
        if !on || CUT.with_borrow_mut(|c| std::mem::replace(&mut c.asked, true)) {
            return;
        }
        for (channel, text) in [("minecraft:register", CHANNEL), (CHANNEL, "v|3")] {
            self.send(Serverbound::CustomPayload(CustomPayload {
                channel: channel.into(),
                data: text.into(),
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_and_shapes_make_a_box() {
        let mut c = Cut::default();
        c.say("p|0|5|60|5|1");
        c.say("p|1|1|64|9|80");
        assert_eq!((c.low, c.high), ([1., 60., 5.], [5., 64., 9.]));
        // Another second corner doesn't keep the one before.
        c.say("p|1|6|60|6|4");
        assert_eq!((c.low, c.high), ([5., 60., 5.], [6., 60., 6.]));
        c.say("s|ellipsoid");
        c.say("e|0|10|70|10");
        assert!(c.low[0].is_nan());
        c.say("e|1|2|3|4");
        assert_eq!((c.low, c.high), ([8., 67., 6.], [12., 73., 14.]));
        c.say("p|nonsense");
        c.say("");
        assert_eq!(c.low, [8., 67., 6.]);
    }
}
