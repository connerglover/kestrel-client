//! Drawings made of lines and circles, such as a crosshair. Their code is a `v`, then for
//! each mark a letter and its numbers. Places run from 0 to 30 across the 15 by 15 points
//! of an older drawing, so the middle is at 15.
use crate::about::{GRID, code, drawn};

/// The number of the last place.
const END: u8 = 2 * GRID as u8;
const LETTERS: &[u8; END as usize + 1] = b"0123456789abcdefghijklmnopqrstu";
/// The most marks in one drawing. Eight strokes in all four quarters make 32.
const MOST: usize = 48;
/// The drawings to begin with from before there were lines, in the order of the new ones.
const OLD: [&str; 12] = [
    "000000000400080010002000001e3c000002000400080010000000000",
    "000000000000080010002000400ff8010002000400080000000000000",
    "0000000000000000000020004003e0010002000000000000000000000",
    "000000000000000000000000000080000000000000000000000000000",
    "000000001f0063010106030802100420086030404063007c000000000",
    "000000001f0063010106030802108420086030404063007c000000000",
    "000000000000000000000000001e3c000002000400080010000000000",
    "000000000000808082008800000000000008802080808000000000000",
    "000000000000000000000000000080028008802080808000000000000",
    "00000000ffe10042008401080210042008401080210043ff800000000",
    "00000000e0e1004200800000000000000000008021004383800000000",
    "000000000400140044010404041004101010401100140010000000000",
];

pub type Place = (u8, u8);
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// Both ends. The same one twice is a dot.
    Line(Place, Place),
    /// Its middle and how far it reaches.
    Circle(Place, u8),
    /// A part of a circle around the middle of the drawing: how far it reaches, where it
    /// begins and how long it is, both in sixteenths. It begins at the right and goes down.
    Arc(u8, u8, u8),
}
use Mark::{Arc, Circle, Line};

pub fn read(text: &str) -> Option<Vec<Mark>> {
    let mut all = Vec::new();
    let mut left = text.strip_prefix('v')?.bytes();
    while let Some(kind) = left.next() {
        let mut n = || {
            let c = left.next()?;
            LETTERS.iter().position(|l| *l == c).map(|n| n as u8)
        };
        all.push(match kind {
            b'l' => line((n()?, n()?), (n()?, n()?)),
            b'o' => Circle((n()?, n()?), n().filter(|r| *r > 0)?),
            b'a' => Arc(
                n().filter(|r| *r > 0)?,
                n().filter(|s| *s < 16)?,
                n().filter(|l| (1..16).contains(l))?,
            ),
            _ => return None,
        });
    }
    (all.len() <= MOST).then_some(all)
}
pub fn write(all: &[Mark]) -> String {
    let mut text = String::from("v");
    for mark in all {
        let (kind, numbers) = match *mark {
            Line(a, b) => ('l', vec![a.0, a.1, b.0, b.1]),
            Circle(m, r) => ('o', vec![m.0, m.1, r]),
            Arc(r, from, long) => ('a', vec![r, from, long]),
        };
        text.push(kind);
        text.extend(numbers.iter().map(|n| char::from(LETTERS[usize::from(*n)])));
    }
    text
}
/// The code as it is kept, or nothing if it isn't one. One of the older drawings to begin
/// with becomes the smooth one in its place.
pub fn fit(text: &str, choices: &[String]) -> Option<String> {
    let new = OLD.iter().position(|o| *o == text);
    let new = new.and_then(|i| choices.get(i));
    if let Some(new) = new.filter(|n| n.starts_with('v')) {
        return Some(new.clone());
    }
    if let Some(all) = read(text) {
        return Some(write(&all));
    }
    drawn(text).map(|p| code(&p))
}

/// The same line, whichever end it began at.
fn line(a: Place, b: Place) -> Mark {
    Line(a.min(b), a.max(b))
}
fn turned(mark: Mark) -> Mark {
    let turn = |p: Place| (END - p.1, p.0);
    match mark {
        Line(a, b) => line(turn(a), turn(b)),
        Circle(m, r) => Circle(turn(m), r),
        Arc(r, from, long) => Arc(r, (from + 4) % 16, long),
    }
}
/// How far a place is from the ink of a mark.
fn away(mark: Mark, p: Place) -> f32 {
    let at = |p: Place| (f32::from(p.0), f32::from(p.1));
    let (x, y) = at(p);
    let round = |m: (f32, f32), r: u8| ((x - m.0).hypot(y - m.1) - f32::from(r)).abs();
    match mark {
        Line(a, b) => {
            let (a, b) = (at(a), at(b));
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let along = ((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1.);
            let along = along.clamp(0., 1.);
            (x - a.0 - along * dx).hypot(y - a.1 - along * dy)
        }
        Circle(m, r) => round(at(m), r),
        Arc(r, ..) => round((f32::from(END) / 2., f32::from(END) / 2.), r),
    }
}

/// A stroke that is being drawn: what was there before it, and where it began.
#[derive(Clone, Debug)]
pub struct Stroke {
    pub before: Vec<Mark>,
    pub from: Place,
}
impl Stroke {
    /// The drawing with the pointer at `to`. Without moving, it wipes what is there.
    pub fn to(&self, to: Place, circle: bool, mirror: bool) -> Vec<Mark> {
        let sides = |p: Place| {
            let all = [
                p,
                (END - p.0, p.1),
                (p.0, END - p.1),
                (END - p.0, END - p.1),
            ];
            all.into_iter().take(if mirror { 4 } else { 1 })
        };
        let mut all = self.before.clone();
        if to == self.from {
            // Only the nearest one, and of those the last that was drawn.
            let nearest = |p: Place| {
                let near = self.before.iter().rev().filter(|m| away(**m, p) <= 1.);
                near.min_by(|a, b| away(**a, p).total_cmp(&away(**b, p)))
            };
            let gone: Vec<_> = sides(to).filter_map(nearest).collect();
            all.retain(|m| !gone.contains(&m));
            if all.len() < self.before.len() {
                return all;
            }
        }
        let far = |a: u8, b: u8| f32::from(a.abs_diff(b));
        let r = far(to.0, self.from.0).hypot(far(to.1, self.from.1));
        for (a, b) in sides(self.from).zip(sides(to)) {
            let new = if circle {
                Circle(a, (r.round() as u8).clamp(1, END / 2))
            } else {
                line(a, b)
            };
            if !all.contains(&new) {
                all.push(new);
            }
        }
        if all.len() > MOST {
            self.before.clone()
        } else {
            all
        }
    }
}

/// A quarter turn to the right.
pub fn turn(all: &[Mark]) -> Vec<Mark> {
    all.iter().map(|m| turned(*m)).collect()
}

/// Lines through the points of an older drawing.
pub fn smooth(points: &[bool]) -> Option<Vec<Mark>> {
    let on = |x: i32, y: i32| {
        let side = 0..GRID as i32;
        side.contains(&x) && side.contains(&y) && points[(y * GRID as i32 + x) as usize]
    };
    // Points that touch at a corner only belong together without another way around it.
    let joined = |x: i32, y: i32, dx: i32, dy: i32| {
        on(x, y) && on(x + dx, y + dy) && (dx * dy == 0 || !on(x + dx, y) && !on(x, y + dy))
    };
    let place = |x: i32, y: i32| (2 * x as u8 + 1, 2 * y as u8 + 1);
    let mut all = Vec::new();
    for at in 0..(GRID * GRID) as i32 {
        let (x, y) = (at % GRID as i32, at / GRID as i32);
        let ways = [(1, 0), (0, 1), (1, 1), (-1, 1)];
        for (dx, dy) in ways {
            if !joined(x, y, dx, dy) || joined(x - dx, y - dy, dx, dy) {
                continue;
            }
            let (mut a, mut b) = (x, y);
            while joined(a, b, dx, dy) {
                (a, b) = (a + dx, b + dy);
            }
            all.push(line(place(x, y), place(a, b)));
        }
        let near = |(dx, dy): (i32, i32)| joined(x, y, dx, dy) || joined(x - dx, y - dy, dx, dy);
        if on(x, y) && !ways.into_iter().any(near) {
            all.push(line(place(x, y), place(x, y)));
        }
    }
    (all.len() <= MOST).then_some(all)
}

/// The path of an icon that is 15 wide, to be drawn with a pen.
pub fn path(all: &[Mark]) -> String {
    let half = |n: u8| f32::from(n) / 2.;
    let middle = f32::from(END) / 4.;
    let bow = |r: f32, from: f32, long: f32| {
        let at = |turn: f32| {
            let turn = turn * std::f32::consts::TAU / 16.;
            (middle + turn.cos() * r, middle + turn.sin() * r)
        };
        let ((x, y), (to_x, to_y)) = (at(from), at(from + long));
        let large = u8::from(long > 8.);
        format!("M{x:.3} {y:.3}A{r} {r} 0 {large} 1 {to_x:.3} {to_y:.3}")
    };
    let one = |m: &Mark| match *m {
        // A line without a length would vanish.
        Line(a, b) if a == b => format!("M{} {}h0.01", half(a.0), half(a.1)),
        Line(a, b) => format!("M{} {}L{} {}", half(a.0), half(a.1), half(b.0), half(b.1)),
        Circle(m, r) => {
            let (x, y, r) = (half(m.0), half(m.1), half(r));
            let (left, right) = (x - r, x + r);
            format!("M{left} {y}A{r} {r} 0 1 1 {right} {y}A{r} {r} 0 1 1 {left} {y}Z")
        }
        Arc(r, from, long) => bow(half(r), from.into(), long.into()),
    };
    all.iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_read_and_anything_else_is_refused() {
        let all = [
            Line((15, 5), (15, 11)),
            Line((15, 15), (15, 15)),
            Circle((15, 15), 10),
            Arc(12, 1, 2),
        ];
        let text = write(&all);
        assert_eq!(text, "vlf5fblffffoffaac12");
        assert_eq!(read(&text).unwrap(), all);
        assert_eq!(read("v").unwrap(), []);
        for wrong in [
            "", "l0000", "vl000", "vlz000", "vq000", "voff0", "vaag1", "vaa00", "vé",
        ] {
            assert_eq!(read(wrong), None, "{wrong}");
            assert_eq!(fit(wrong, &[]), None, "{wrong}");
        }
        assert_eq!(read(&format!("v{}", "lffff".repeat(49))), None);
        // Four quarter turns end where they began.
        let round = (0..4).fold(all.to_vec(), |all, _| turn(&all));
        assert_eq!(round, all);
    }

    #[test]
    fn strokes_follow_the_pointer_and_wipe() {
        let begin = |before: &[Mark], from| Stroke {
            before: before.to_vec(),
            from,
        };
        let one = begin(&[], (3, 15));
        assert_eq!(one.to((3, 15), false, false), [Line((3, 15), (3, 15))]);
        let both = one.to((9, 15), false, true);
        assert_eq!(both, [Line((3, 15), (9, 15)), Line((21, 15), (27, 15))]);
        assert_eq!(begin(&both, (5, 15)).to((5, 15), false, true), []);
        assert_eq!(begin(&both, (5, 15)).to((5, 15), false, false).len(), 1);
        // From the end of a line another one goes on.
        assert_eq!(begin(&both, (9, 15)).to((9, 20), false, false).len(), 3);
        let ring = begin(&[], (15, 15)).to((15, 25), true, true);
        assert_eq!(ring, [Circle((15, 15), 10)]);
        assert_eq!(begin(&ring, (25, 15)).to((25, 15), false, false), []);
        // Where a circle touches a line, only the nearer one goes.
        let touch = [Circle((15, 15), 6), Line((3, 15), (10, 15))];
        let left = begin(&touch, (9, 15)).to((9, 15), false, false);
        assert_eq!(left, touch[..1]);
        let left = begin(&touch, (9, 14)).to((9, 14), false, false);
        assert_eq!(left, touch[1..]);
        let full = vec![Circle((15, 15), 3); MOST];
        assert_eq!(begin(&full, (1, 1)).to((4, 4), false, false), full);
    }

    #[test]
    fn points_become_the_lines_through_them() {
        let lines = |i: usize| smooth(&drawn(OLD[i]).unwrap()).unwrap();
        assert_eq!(lines(1), [Line((15, 7), (15, 23)), Line((7, 15), (23, 15))]);
        assert_eq!(lines(3), [Line((15, 15), (15, 15))]);
        assert_eq!(lines(7).len(), 4);
        assert!(lines(7).contains(&Line((7, 7), (11, 11))));
        assert_eq!(lines(11).len(), 4);
        // Every second point of the whole field is too much.
        let dots: Vec<_> = (0..GRID * GRID)
            .map(|i| (i % GRID) & 1 == 0 && (i / GRID) & 1 == 0)
            .collect();
        assert_eq!(smooth(&dots), None);
    }
}
