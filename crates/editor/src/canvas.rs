//! Selecting, moving, resizing and drawing on the page itself.
use crate::{
    Editor, Hand, Mods, ROW,
    source::{Result, number, offset},
};
use kestrel_interface::{
    Ui, Value,
    ui::{Area, Key, Layer, Turn},
};
use std::collections::HashMap;

const NEAR: f32 = 6.;
const HEADER: f32 = 80.;
const LEFT: f32 = 262.;
/// How wide a ruler is.
const RULER: f32 = 18.;
const RIGHT: f32 = 268.;
const BAR: [f32; 2] = [560., 92.];
const HOLDERS: [&str; 3] = ["box", "row", "column"];

/// An element as it was when a change to its place or size began.
#[derive(Clone)]
pub struct Start {
    key: Key,
    area: Area,
    frame: Area,
    across: bool,
    scale: f32,
    own: f32,
    free: bool,
    /// How its container and it are rotated.
    around: Turn,
    turn: Turn,
    texts: HashMap<&'static str, String>,
}
#[derive(Clone)]
pub enum Drag {
    /// The button is down, but nothing has moved yet.
    Press {
        start: [f32; 2],
        hit: bool,
    },
    Move {
        start: [f32; 2],
        from: Vec<Start>,
    },
    /// Something its container arranges, on its way to another place.
    Flow {
        key: Key,
    },
    Size {
        start: [f32; 2],
        hand: [i8; 2],
        from: Vec<Start>,
    },
    Scrub {
        id: String,
        start: [f32; 2],
        from: f64,
    },
    Pan {
        start: [f32; 2],
        from: [f32; 2],
    },
    Draw {
        start: [f32; 2],
    },
    Around {
        start: [f32; 2],
    },
    Row {
        layer: usize,
        start: [f32; 2],
        moving: bool,
    },
}
/// Where something would land.
#[derive(Clone)]
pub struct Drop {
    into: Key,
    before: Option<Key>,
    line: Area,
}

/// Hue, then saturation and darkness, each from 0 to 1.
pub fn to_spot([r, g, b, _]: [f32; 4]) -> (f32, [f32; 2]) {
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let d = most - least;
    let hue = if d == 0. {
        0.
    } else if most == r {
        ((g - b) / d).rem_euclid(6.)
    } else if most == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    let full = if most == 0. { 0. } else { d / most };
    (hue / 6., [full, 1. - most])
}
pub fn from_spot(hue: f32, [full, dark]: [f32; 2], see: f32) -> [f32; 4] {
    let v = 1. - dark;
    let one = |n: f32| {
        let k = (n + hue * 6.).rem_euclid(6.);
        v - v * full * k.min(4. - k).clamp(0., 1.)
    };
    [one(5.), one(3.), one(1.), see]
}

fn between(a: [f32; 2], b: [f32; 2]) -> Area {
    Area {
        x: a[0].min(b[0]),
        y: a[1].min(b[1]),
        w: (a[0] - b[0]).abs(),
        h: (a[1] - b[1]).abs(),
    }
}
fn far(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) > 3.
}
fn grown(a: Area, by: f32) -> Area {
    Area {
        x: a.x - by,
        y: a.y - by,
        w: a.w + 2. * by,
        h: a.h + 2. * by,
    }
}

/// Turn a point around another one.
fn spin([x, y]: [f32; 2], [cx, cy]: [f32; 2], degrees: f32) -> [f32; 2] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (x, y) = (x - cx, y - cy);
    [cx + cos * x - sin * y, cy + sin * x + cos * y]
}
fn middle(a: Area) -> [f32; 2] {
    [a.x + a.w / 2., a.y + a.h / 2.]
}
fn under(l: &Layer, p: [f32; 2]) -> bool {
    l.area.contains(l.turn.back(p))
}

type Sets = Vec<(Key, &'static str, Option<String>)>;

impl Editor {
    pub(crate) fn page_area(&self) -> Area {
        Area {
            x: self.at[0],
            y: self.at[1],
            w: self.page[0] * self.zoom,
            h: self.page[1] * self.zoom,
        }
    }
    pub(crate) fn to_page(&self, p: [f32; 2]) -> [f32; 2] {
        [
            (p[0] - self.at[0]) / self.zoom,
            (p[1] - self.at[1]) / self.zoom,
        ]
    }
    fn to_window(&self, a: Area) -> Area {
        Area {
            x: a.x * self.zoom + self.at[0],
            y: a.y * self.zoom + self.at[1],
            w: a.w * self.zoom,
            h: a.h * self.zoom,
        }
    }
    /// Where a layer shows in the window, before it is rotated around its middle.
    fn outline(&self, l: &Layer) -> Area {
        self.to_window(l.turn.moved(&l.area))
    }
    /// Lines and numbers along the top and the left side of the canvas.
    pub(crate) fn rulers(&self) -> Value {
        if self.simple || self.trying {
            return Value::Null;
        }
        let left = if self.panels { LEFT - RULER - 8. } else { 0. };
        let steps = [5., 10., 20., 50., 100., 200., 500., 1000., 2000.];
        let wide = |s: &&f32| **s * self.zoom >= 56.;
        let step = *steps.iter().find(wide).unwrap_or(&5000.);
        let ticks = |from: f32, start: f32, end: f32| -> Value {
            let first = ((start - from) / self.zoom / step).ceil() as i32;
            let last = ((end - from) / self.zoom / step).floor() as i32;
            let tick = |n: i32| {
                let at = n as f32 * step;
                Value::map([
                    ("at", f64::from(from + at * self.zoom - start).into()),
                    ("text", number(at.into()).as_str().into()),
                ])
            };
            (first..=last).take(200).map(tick).collect()
        };
        let top = HEADER - RULER - 4.;
        let below = top + RULER;
        let beside = left + RULER;
        Value::map([
            ("left", f64::from(left).into()),
            ("top", f64::from(top).into()),
            ("size", f64::from(RULER).into()),
            ("across", ticks(self.at[0], beside, self.window[0])),
            ("down", ticks(self.at[1], below, self.window[1])),
        ])
    }
    pub(crate) fn zoom_to(&mut self, zoom: f32, around: Option<[f32; 2]>) {
        let p = around.unwrap_or(self.window.map(|n| n / 2.));
        let still = self.to_page(p);
        self.zoom = zoom.clamp(self.base * 0.1, self.base * 8.);
        self.at = [p[0] - still[0] * self.zoom, p[1] - still[1] * self.zoom];
        self.fit = false;
    }
    /// Decide where the page and the small toolbar go.
    pub(crate) fn look(&mut self) {
        if self.simple {
            (self.at, self.zoom) = ([0.; 2], self.base);
            return self.park();
        }
        if self.fit {
            let sides = if self.panels {
                [LEFT, RIGHT]
            } else {
                [RULER + 14., 16.]
            };
            let room = [
                (self.window[0] - sides[0] - sides[1]).max(80.),
                (self.window[1] - HEADER - 16.).max(80.),
            ];
            let most = (room[0] / self.page[0]).min(room[1] / self.page[1]);
            self.zoom = most.min(self.base).max(0.05);
            self.at = [
                sides[0] + (room[0] - self.page[0] * self.zoom) / 2.,
                HEADER + (room[1] - self.page[1] * self.zoom) / 2.,
            ];
        }
    }
    /// Put the toolbar where it covers the least, and never over the chosen part.
    fn park(&mut self) {
        if self.drag.is_some() {
            return;
        }
        let own = self.main();
        let parts: Vec<_> = self
            .tops()
            .into_iter()
            .filter(|i| self.layers[*i].shown)
            .map(|i| {
                (
                    if Some(i) == own { 50. } else { 1. },
                    self.outline(&self.layers[i]),
                )
            })
            .collect();
        let cost = |[x, y]: [f32; 2]| -> f32 {
            let over = parts.iter().map(|(k, r)| {
                let w = (x + BAR[0] + 8.).min(r.x + r.w) - (x - 8.).max(r.x);
                let h = (y + BAR[1] + 8.).min(r.y + r.h) - (y - 8.).max(r.y);
                k * w.max(0.) * h.max(0.)
            });
            over.sum()
        };
        let [w, h] = self.window;
        let fits = |b: [f32; 2]| b[0] + BAR[0] <= w && b[1] + BAR[1] <= h;
        if self.bar.is_some_and(|b| fits(b) && cost(b) == 0.) {
            return;
        }
        let (mut best, mut least) = ([8., 8.], f32::MAX);
        let mut y = 8.;
        while y <= (h - BAR[1] - 8.).max(8.) {
            for x in [(w - BAR[0]) / 2., 8., w - BAR[0] - 8.] {
                let aside = if x == (w - BAR[0]) / 2. { 0. } else { 6. };
                let c = cost([x, y]) + (y - h * 0.3).abs() * 0.02 + aside;
                if c < least {
                    (best, least) = ([x.max(0.), y], c);
                }
            }
            y += 14.;
        }
        self.bar = Some(best);
    }

    // Finding things

    /// Elements that nothing but the screen arranges.
    pub(crate) fn tops(&self) -> Vec<usize> {
        let all = 0..self.layers.len();
        all.filter(|i| !self.layers[*i].part && self.holder(*i).is_none())
            .collect()
    }
    /// The element that moves when this layer is dragged.
    pub(crate) fn movable(&self, i: usize) -> Option<usize> {
        if self.simple {
            let line = std::iter::once(i).chain(self.above(i));
            return line.filter(|l| !self.layers[*l].part).last();
        }
        let mut at = i;
        while self.layers[at].part {
            at = self.below(at).next()?;
        }
        Some(at)
    }
    fn index(&self, key: Key) -> Option<usize> {
        self.layers.iter().position(|l| l.key == key)
    }
    /// Everything at a point, from the outside in.
    fn line_at(&self, ui: &Ui, p: [f32; 2]) -> Vec<usize> {
        let inside = |l: &Layer| l.shown && !l.locked && !l.part && under(l, p);
        let seen = |l: &Layer| {
            let filled = ui.layer_value(l, "fill").color().is_some_and(|c| c[3] > 0.);
            !HOLDERS.contains(&l.kind)
                || filled
                || ui.layer_value(l, "glass").truthy()
                || ui.layer_value(l, "border").truthy()
                || ui.layer_value(l, "piece").truthy()
        };
        let all = &self.layers;
        let found = all.iter().rposition(|l| inside(l) && seen(l));
        let Some(i) = found.or_else(|| all.iter().rposition(inside)) else {
            return Vec::new();
        };
        let mut line: Vec<_> = std::iter::once(i).chain(self.above(i)).collect();
        line.reverse();
        line
    }
    /// What a click would select. Like in other design tools, it stays at the
    /// depth of the current selection until a double click goes further in.
    fn aim(&self, ui: &Ui, p: [f32; 2], deep: bool) -> Option<usize> {
        if self.simple {
            let near = |i: &usize| {
                let l = &self.layers[*i];
                l.shown && grown(l.area, NEAR).contains(l.turn.back(p))
            };
            // A small part stays within reach inside a large one.
            let size = |i: &usize| self.layers[*i].area.w * self.layers[*i].area.h;
            let tops = self.tops().into_iter().rev().filter(near);
            return tops.min_by(|a, b| size(a).total_cmp(&size(b)));
        }
        let line = self.line_at(ui, p);
        if deep {
            return line.last().copied();
        }
        let page = self.page[0] * self.page[1];
        let first = line.iter().position(|i| {
            let a = self.layers[*i].area;
            a.w * a.h < page * 0.6
        });
        let mut at = first.unwrap_or(line.len().saturating_sub(1));
        if let Some(own) = self.main() {
            if line.contains(&own) {
                return Some(own);
            }
            let scopes: Vec<_> = self.above(own).collect();
            let within = |i: &usize| self.layers[*i].parent.is_some_and(|p| scopes.contains(&p));
            at = at.max(line.iter().rposition(within).unwrap_or(0));
        }
        line.get(at).copied()
    }
    /// The grip of the selection at a point in the window.
    fn hand_at(&self, p: [f32; 2]) -> Option<[i8; 2]> {
        let list = self.picked();
        let [i] = list[..] else { return None };
        let l = &self.layers[i];
        if l.part || l.locked || !l.shown || self.tool != "move" {
            return None;
        }
        let a = self.outline(l);
        let a = if self.simple { grown(a, NEAR) } else { a };
        let p = spin(p, middle(a), -l.turn.degrees());
        let side = |v: f32, from: f32, len: f32| {
            if (v - from).abs() <= NEAR && (len > 18. || v <= from) {
                Some(-1)
            } else if (v - from - len).abs() <= NEAR && (len > 18. || v >= from + len) {
                Some(1)
            } else {
                (v > from && v < from + len).then_some(0)
            }
        };
        let hand = [side(p[0], a.x, a.w)?, side(p[1], a.y, a.h)?];
        let corner = hand[0] != 0 && hand[1] != 0;
        (hand != [0, 0] && (corner || !self.simple)).then_some(hand)
    }
    /// The layer in the left panel at a point, and how far down in its row.
    pub(crate) fn row_at(&self, p: [f32; 2]) -> Option<(usize, f32)> {
        let a = self.panel("layers").filter(|a| a.contains(p))?;
        let y = (p[1] - a.y + self.scroll) / ROW;
        self.rows().get(y as usize).map(|i| (*i, y.fract()))
    }

    // Changing places

    fn starts(&self, ui: &Ui) -> Vec<Start> {
        const KEEP: [&str; 10] = [
            "left", "right", "top", "bottom", "x", "y", "width", "height", "grow", "scale",
        ];
        let doc = &self.draft.now;
        let mut out: Vec<Start> = Vec::new();
        for i in self.picked().into_iter().filter_map(|i| self.movable(i)) {
            let l = &self.layers[i];
            if l.locked || out.iter().any(|s| s.key == l.key) {
                continue;
            }
            let (kind, frame, scale, around) = ui.layer_frame(l);
            let spot = doc.find(l.at);
            let texts = KEEP.iter().filter_map(|name| {
                let i = spot?;
                let p = doc.prop_at(i, name, ui.layer_source(l, name))?;
                Some((*name, doc.part_of(&doc.value(p)).to_string()))
            });
            out.push(Start {
                key: l.key,
                area: l.area,
                frame,
                across: kind == "row",
                scale: scale.max(0.01),
                own: l.scale.max(0.01),
                free: ui.layer_value(l, "absolute").truthy(),
                around,
                turn: l.turn,
                texts: texts.collect(),
            });
        }
        out
    }
    /// Set or remove properties one after another.
    fn assign(&mut self, sets: Sets) -> Result<()> {
        for (key, name, value) in sets {
            let Some(at) = self.index(key).map(|i| self.layers[i].at) else {
                continue;
            };
            let doc = &self.draft.now;
            let Some(i) = doc.find(at) else { continue };
            let pick = doc.picked.iter().position(|p| *p == at);
            let from = pick.and_then(|p| self.source(p, name));
            let splice = match value {
                Some(v) => Some(doc.set(i, name, from, &v)),
                None => doc.unset(i, name, from),
            };
            if let Some(splice) = splice {
                self.change(&[splice])?;
            }
        }
        Ok(())
    }
    /// Move along one axis while keeping the edge that something is held at.
    fn shift(&self, s: &Start, across: bool, by: f32, out: &mut Sets) {
        let [near, far, own] = if across {
            ["left", "right", "x"]
        } else {
            ["top", "bottom", "y"]
        };
        let (lo, len, from, total) = if across {
            (s.area.x, s.area.w, s.frame.x, s.frame.w)
        } else {
            (s.area.y, s.area.h, s.frame.y, s.frame.h)
        };
        if by == 0. {
            return;
        }
        let place = lo + by - from;
        if self.simple {
            let middle = place + len / 2.;
            // Whatever is nearest stays put when the window changes size.
            if middle < total / 3. {
                out.push((s.key, near, Some(number(f64::from(place.round())))));
                out.extend([(s.key, far, None), (s.key, own, None)]);
            } else if middle > total * 2. / 3. {
                out.push((
                    s.key,
                    far,
                    Some(number(f64::from((total - place - len).round()))),
                ));
                out.extend([(s.key, near, None), (s.key, own, None)]);
            } else {
                let off = f64::from((middle - total / 2.).round());
                let side = if across { "width" } else { "height" };
                let at = if off == 0. {
                    "50%".into()
                } else {
                    offset(&format!("{side} / 2"), off)
                };
                out.push((s.key, near, Some(at)));
                out.push((s.key, own, Some("-50%".into())));
                out.push((s.key, far, None));
            }
            return;
        }
        let by = f64::from(by / s.scale);
        let (a, b) = (s.texts.get(near), s.texts.get(far));
        let held =
            s.texts.get(own).is_some_and(|t| t.contains('%')) || a.is_some_and(|t| t.contains('%'));
        if held || (a.is_none() && b.is_none()) {
            out.push((
                s.key,
                near,
                Some(number(f64::from((place / s.scale).round()))),
            ));
            if held {
                out.push((s.key, own, None));
            }
            return;
        }
        out.extend(a.map(|t| (s.key, near, Some(offset(t, by)))));
        out.extend(b.map(|t| (s.key, far, Some(offset(t, -by)))));
    }
    fn move_all(&mut self, from: &[Start], by: [f32; 2]) -> Result<()> {
        let mut sets = Vec::new();
        for s in from {
            self.shift(s, true, by[0], &mut sets);
            self.shift(s, false, by[1], &mut sets);
        }
        self.assign(sets)
    }
    /// Give three or more parts the same space between them. The outer ones stay.
    pub(crate) fn spread(&mut self, ui: &mut Ui) {
        self.fresh(ui);
        let mut from = self.starts(ui);
        if from.len() < 3 {
            return self.say("Choose three or more parts first. Hold Shift to choose several.");
        }
        if !self.simple && !from.iter().all(|s| s.free) {
            return self.say("What holds these arranges them. Change its gap instead.");
        }
        let ends = |a: &Area, across: bool| if across { [a.x, a.w] } else { [a.y, a.h] };
        let room = |across: bool| {
            let all = from.iter().map(|s| s.area).reduce(|a, b| a.join(&b));
            let used: f32 = from.iter().map(|s| ends(&s.area, across)[1]).sum();
            all.map_or(0., |a| ends(&a, across)[1]) - used
        };
        let across = room(true) >= room(false);
        let gap = room(across) / (from.len() - 1) as f32;
        if gap < 0. {
            return self.say("There is no space between these. Move the outer ones apart first.");
        }
        from.sort_by(|a, b| ends(&a.area, across)[0].total_cmp(&ends(&b.area, across)[0]));
        let mut at = ends(&from[0].area, across)[0];
        let mut sets = Vec::new();
        for s in &from {
            let [now, size] = ends(&s.area, across);
            self.shift(s, across, at - now, &mut sets);
            at += size + gap;
        }
        self.once(|e| e.assign(sets));
        let words = ["three", "four", "five", "six", "seven", "eight", "nine"];
        let count = match words.get(from.len() - 3) {
            Some(word) => word.to_string(),
            None => from.len().to_string(),
        };
        self.say(format!("The {count} parts are {} apart.", gap.round()));
    }
    /// Pull a move onto nearby edges and middles, and show which.
    fn snap(&mut self, from: &[Start], mut by: [f32; 2]) -> [f32; 2] {
        self.guides.clear();
        let Some(all) = from.iter().map(|s| s.area).reduce(|a, b| a.join(&b)) else {
            return by;
        };
        let moving: Vec<_> = from.iter().map(|s| s.key).collect();
        let mut others = vec![from[0].frame];
        if let Some(i) = self.index(moving[0]) {
            let near = if self.simple {
                self.tops()
            } else {
                self.beside(i)
            };
            let near = near.into_iter().map(|i| &self.layers[i]);
            others.extend(
                near.filter(|l| l.shown && !moving.contains(&l.key))
                    .map(|l| l.area),
            );
        }
        let within = NEAR / self.zoom;
        for (axis, by) in by.iter_mut().enumerate() {
            let ends = |a: &Area| if axis == 0 { [a.x, a.w] } else { [a.y, a.h] };
            let lines = |a: &Area| {
                let [at, len] = ends(a);
                [at + len / 2., at, at + len]
            };
            let own = lines(&all).map(|v| v + *by);
            let mut best: Option<(f32, f32)> = None;
            for line in others.iter().flat_map(lines) {
                for v in own {
                    let d = line - v;
                    if d.abs() <= within && best.is_none_or(|b| d.abs() < b.0.abs()) {
                        best = Some((d, line));
                    }
                }
            }
            if let Some((d, line)) = best {
                *by += d;
                let whole = self.page;
                self.guides.push(if axis == 0 {
                    [line, 0., 0., whole[1]]
                } else {
                    [0., line, whole[0], 0.]
                });
            }
        }
        by
    }
    fn resize(&mut self, from: &[Start], hand: [i8; 2], by: [f32; 2]) -> Result<()> {
        let mut sets: Sets = Vec::new();
        for s in from {
            for (axis, side) in hand.into_iter().enumerate().filter(|h| h.1 != 0) {
                let across = axis == 0;
                let d = by[axis] * f32::from(side);
                let (size, len) = if across {
                    ("width", s.area.w)
                } else {
                    ("height", s.area.h)
                };
                let now = f64::from((len / s.own).round());
                let add = f64::from((d / s.own).round());
                let value = match s.texts.get(size) {
                    Some(t) if t.parse::<f64>().is_err() && !t.contains('%') => offset(t, add),
                    _ => number((now + add).max(1.)),
                };
                sets.push((s.key, size, Some(value)));
                if s.across == across && s.texts.contains_key("grow") {
                    sets.push((s.key, "grow", None));
                }
                let [near, far] = if across {
                    ["left", "right"]
                } else {
                    ["top", "bottom"]
                };
                let (a, b) = (s.texts.get(near), s.texts.get(far));
                if s.free && side < 0 && a.is_some() {
                    sets.extend(
                        a.map(|t| (s.key, near, Some(offset(t, f64::from(by[axis] / s.scale))))),
                    );
                } else if s.free && side > 0 && a.is_none() {
                    sets.extend(
                        b.map(|t| (s.key, far, Some(offset(t, f64::from(-by[axis] / s.scale))))),
                    );
                }
            }
        }
        self.assign(sets)
    }
    pub(crate) fn scale_to(&mut self, to: f32) {
        let to = (to.clamp(0.5, 2.) * 20.).round() / 20.;
        let keys: Vec<_> = self
            .picked()
            .into_iter()
            .filter_map(|i| self.movable(i))
            .map(|i| self.layers[i].key)
            .collect();
        let value = (to != 1.).then(|| number(f64::from(to)));
        self.once(|e| {
            e.assign(
                keys.into_iter()
                    .map(|k| (k, "scale", value.clone()))
                    .collect(),
            )
        });
    }
    pub(crate) fn place(&mut self, ui: &mut Ui, id: &str, new: f32, by: f32) {
        self.fresh(ui);
        let from = self.starts(ui);
        self.once(|e| {
            if matches!(id, "x" | "y") {
                let scale = from.first().map_or(1., |s| s.scale);
                return e.move_all(
                    &from,
                    if id == "x" {
                        [by * scale, 0.]
                    } else {
                        [0., by * scale]
                    },
                );
            }
            let across = id == "w";
            let mut sets: Sets = Vec::new();
            for s in &from {
                sets.push((
                    s.key,
                    if across { "width" } else { "height" },
                    Some(number(new.into())),
                ));
                if s.across == across && s.texts.contains_key("grow") {
                    sets.push((s.key, "grow", None));
                }
            }
            e.assign(sets)
        });
    }
    pub(crate) fn size_mode(&mut self, ui: &mut Ui, across: bool, mode: &str) {
        self.fresh(ui);
        let mut sets: Sets = Vec::new();
        for s in self.starts(ui) {
            let along = s.across == across && !s.free;
            let (size, len) = if across {
                ("width", s.area.w)
            } else {
                ("height", s.area.h)
            };
            let (value, grow) = match mode {
                "fill" if along => (None, Some("1".to_string())),
                "fill" => (Some("100%".into()), None),
                "fit" => (None, None),
                _ => (Some(number(f64::from((len / s.own).round()))), None),
            };
            sets.push((s.key, size, value));
            if along {
                sets.push((s.key, "grow", grow));
            } else if mode == "fit" && !s.free {
                sets.push((s.key, "self", Some("start".into())));
            }
        }
        self.once(|e| e.assign(sets));
    }
    /// Choose the edge that something keeps its distance to.
    pub(crate) fn hold(&mut self, axis: &str, to: &str) {
        let across = axis == "x";
        let [near, far, own] = if across {
            ["left", "right", "x"]
        } else {
            ["top", "bottom", "y"]
        };
        let mut sets: Sets = Vec::new();
        for i in self.picked().into_iter().filter_map(|i| self.movable(i)) {
            let l = &self.layers[i];
            let frame = self.holder(i).map_or(
                Area {
                    x: 0.,
                    y: 0.,
                    w: self.page[0],
                    h: self.page[1],
                },
                |p| self.layers[p].area,
            );
            let a = l.area;
            let (before, after) = if across {
                (a.x - frame.x, frame.x + frame.w - a.x - a.w)
            } else {
                (a.y - frame.y, frame.y + frame.h - a.y - a.h)
            };
            let n = |v: f32| Some(number(f64::from(v.round())));
            let (one, two, by) = match to {
                "middle" => (Some("50%".into()), None, Some("-50%".into())),
                "far" => (None, n(after), None),
                "both" => (n(before), n(after), None),
                _ => (n(before), None, None),
            };
            sets.extend([(l.key, near, one), (l.key, far, two), (l.key, own, by)]);
        }
        self.once(|e| e.assign(sets));
    }
    /// Take something out of its container's arrangement, or put it back.
    pub(crate) fn free(&mut self, ui: &mut Ui) {
        self.fresh(ui);
        let mut sets: Sets = Vec::new();
        for s in self.starts(ui) {
            if s.free {
                sets.extend(
                    ["absolute", "left", "right", "top", "bottom"].map(|p| (s.key, p, None)),
                );
            } else {
                let n = |v: f32| Some(number(f64::from((v / s.scale).round())));
                sets.push((s.key, "absolute", Some("true".into())));
                sets.push((s.key, "left", n(s.area.x - s.frame.x)));
                sets.push((s.key, "top", n(s.area.y - s.frame.y)));
            }
        }
        self.once(|e| e.assign(sets));
    }
    pub(crate) fn nudge(&mut self, ui: &mut Ui, by: [f32; 2]) {
        self.fresh(ui);
        let from = self.starts(ui);
        if from.is_empty() {
            return;
        }
        if from.iter().all(|s| s.free) {
            self.once(|e| e.move_all(&from, by));
        } else if (by[0] != 0.) == from[0].across {
            self.reorder(by[0] + by[1] > 0.);
        }
    }
    /// Lay the page out again if it changed since the last frame.
    pub(crate) fn fresh(&mut self, ui: &mut Ui) {
        if !std::rc::Rc::ptr_eq(ui.theme(), &self.draft.now.theme) {
            ui.change_theme(self.draft.now.theme.clone());
            ui.update(self.now, self.page);
            self.layers = ui.layers();
        }
    }

    // The pointer

    pub(crate) fn press_page(&mut self, ui: &mut Ui, at: [f32; 2], mods: Mods) {
        let again = self.now - self.clicked.0 < 0.4 && !far(at, self.clicked.1);
        self.clicked = (if again { f64::MIN } else { self.now }, at);
        let start = self.to_page(at);
        match &*self.tool {
            "hand" => {
                self.drag = Some(Drag::Pan {
                    start: at,
                    from: self.at,
                });
                return;
            }
            "move" => {}
            _ => {
                self.drag = Some(Drag::Draw { start });
                return;
            }
        }
        if let Some(hand) = self.hand_at(at).filter(|_| !again) {
            let from = self.starts(ui);
            self.draft.begin();
            self.drag = Some(Drag::Size {
                start: at,
                hand,
                from,
            });
            return;
        }
        if again && !self.simple {
            let line = self.line_at(ui, start);
            let own = self.main().and_then(|i| line.iter().position(|l| *l == i));
            let next = own.map_or(line.first(), |n| line.get(n + 1)).copied();
            match (next, own) {
                (Some(next), _) => self.select(&[next]),
                // The innermost thing opens its text instead.
                (None, Some(_)) => {
                    let field = self
                        .groups(ui)
                        .into_iter()
                        .flat_map(|g| g.1)
                        .find(|f| f.id.starts_with("p:text#"));
                    if let Some(field) = field {
                        self.type_in(&field);
                    }
                }
                _ => {}
            }
            return;
        }
        let hit = self.aim(ui, start, mods.ctrl);
        let list = self.picked();
        match hit {
            Some(i) if mods.shift => {
                let mut list = list;
                match list.iter().position(|l| *l == i) {
                    Some(n) => drop(list.remove(n)),
                    None => list.push(i),
                }
                self.select(&list);
            }
            Some(i) if !list.contains(&i) => self.select(&[i]),
            None if !self.simple => self.select(&[]),
            _ => {}
        }
        self.drag = Some(Drag::Press {
            start: at,
            hit: hit.is_some(),
        });
    }

    /// Follow the pointer with whatever is being dragged.
    pub(crate) fn pull(&mut self, ui: &mut Ui) {
        let (Some(at), Some(drag)) = (self.pointer, self.drag.clone()) else {
            return;
        };
        let by = |s: [f32; 2]| [(at[0] - s[0]) / self.zoom, (at[1] - s[1]) / self.zoom];
        match drag {
            Drag::Press { start, hit } if far(at, start) => {
                self.fresh(ui);
                let from = self.starts(ui);
                if hit && self.stays() {
                    self.drag = None;
                    return;
                }
                self.drag = if !hit {
                    Some(Drag::Around {
                        start: self.to_page(start),
                    })
                } else if !from.is_empty() && (self.simple || from.iter().all(|s| s.free)) {
                    self.draft.begin();
                    Some(Drag::Move { start, from })
                } else {
                    self.main().map(|i| Drag::Flow {
                        key: self.layers[i].key,
                    })
                };
                self.pull(ui);
            }
            Drag::Move { start, from } => {
                let around = from.first().map_or(0., |s| s.around.degrees());
                let by = self.snap(&from, spin(by(start), [0.; 2], -around));
                if let Err(e) = self.move_all(&from, by) {
                    self.say(e);
                }
            }
            Drag::Size { start, hand, from } => {
                // shortcut: a rotated element also shifts a little while its size changes,
                // since it turns around its middle; move it back if that gets in the way.
                let turn = from.first().map_or(0., |s| s.turn.degrees());
                let by = spin(by(start), [0.; 2], -turn);
                if self.simple {
                    if let Some(s) = from.first() {
                        // Something held in the middle grows on both sides.
                        let middle = s.texts.get("x").is_some_and(|t| t.contains('%'));
                        let d = by[0] * f32::from(hand[0]) * if middle { 2. } else { 1. };
                        self.scale_to(s.own * (s.area.w + d) / s.area.w.max(1.));
                    }
                } else if let Err(e) = self.resize(&from, hand, by) {
                    self.say(e);
                }
            }
            Drag::Scrub { id, start, from } => {
                let small = ["opacity", "scale", "line", "spacing", "zoom", "saturate"];
                let step = if small.iter().any(|s| id.contains(s)) {
                    0.01
                } else {
                    1.
                };
                let to = from + f64::from((at[0] - start[0]).round()) * step;
                self.draft.begin();
                self.fresh(ui);
                self.put(ui, &id, &number(to));
            }
            Drag::Pan { start, from } => {
                self.fit = false;
                self.at = [from[0] + at[0] - start[0], from[1] + at[1] - start[1]];
            }
            Drag::Flow { key } => {
                self.fresh(ui);
                self.drop = self.landing(ui, key, self.to_page(at));
            }
            Drag::Row {
                layer,
                start,
                moving,
            } if moving || far(at, start) => {
                self.drag = Some(Drag::Row {
                    layer,
                    start,
                    moving: true,
                });
                self.drop = self.row_landing(layer, at);
            }
            _ => {}
        }
    }
    fn landing(&self, ui: &Ui, key: Key, p: [f32; 2]) -> Option<Drop> {
        let own = self.index(key);
        let inside = |i: usize| Some(i) == own || self.above(i).any(|a| Some(a) == own);
        let c = (0..self.layers.len()).rev().find(|i| {
            let l = &self.layers[*i];
            let holds = l.shown && !l.part && !l.locked && HOLDERS.contains(&l.kind);
            holds && under(l, p) && !inside(*i)
        })?;
        let across = self.layers[c].kind == "row";
        let flows = |i: &usize| {
            let l = &self.layers[*i];
            let real = if l.part {
                self.below(*i).next()
            } else {
                Some(*i)
            };
            l.shown
                && Some(*i) != own
                && real.is_some_and(|r| !ui.layer_value(&self.layers[r], "absolute").truthy())
        };
        let kids: Vec<_> = self.below(c).filter(flows).collect();
        let middle = |i: usize| {
            let a = self.layers[i].area;
            if across {
                a.x + a.w / 2.
            } else {
                a.y + a.h / 2.
            }
        };
        let place = if across { p[0] } else { p[1] };
        let n = kids
            .iter()
            .position(|k| middle(*k) > place)
            .unwrap_or(kids.len());
        let frame = self.layers[c].area;
        let edge = |a: Area, end: bool| match (across, end) {
            (true, false) => a.x,
            (true, true) => a.x + a.w,
            (false, false) => a.y,
            (false, true) => a.y + a.h,
        };
        let v = match (n.checked_sub(1).map(|n| kids[n]), kids.get(n)) {
            (Some(a), Some(b)) => {
                (edge(self.layers[a].area, true) + edge(self.layers[*b].area, false)) / 2.
            }
            (Some(a), None) => edge(self.layers[a].area, true),
            (None, Some(b)) => edge(self.layers[*b].area, false),
            (None, None) => edge(frame, false),
        };
        let line = if across {
            Area {
                x: v,
                w: 0.,
                ..frame
            }
        } else {
            Area {
                y: v,
                h: 0.,
                ..frame
            }
        };
        Some(Drop {
            into: self.layers[c].key,
            before: kids.get(n).map(|k| self.layers[*k].key),
            line,
        })
    }
    fn row_landing(&self, own: usize, p: [f32; 2]) -> Option<Drop> {
        let (to, part) = self.row_at(p)?;
        if to == own || self.above(to).any(|a| a == own) {
            return None;
        }
        let l = &self.layers[to];
        let line = l.area;
        if !l.part && HOLDERS.contains(&l.kind) && (0.3..0.7).contains(&part) {
            return Some(Drop {
                into: l.key,
                before: None,
                line,
            });
        }
        let into = self.holder(to)?;
        let list = self.beside(to);
        let n = list.iter().position(|i| *i == to)? + usize::from(part >= 0.5);
        Some(Drop {
            into: self.layers[into].key,
            before: list.get(n).map(|i| self.layers[*i].key),
            line,
        })
    }
    fn land(&mut self, key: Key, to: Drop) {
        let locked = |k: Key| self.index(k).is_some_and(|i| self.layers[i].locked);
        if locked(key) || locked(to.into) {
            return self.say("This is locked. Unlock it to change it.");
        }
        let at = |e: &Self, k: Key| e.index(k).map(|i| e.layers[i].at);
        let (own, into) = (at(self, key), at(self, to.into));
        let before = to.before.and_then(|k| at(self, k));
        self.once(|e| {
            let doc = &e.draft.now;
            let (Some(own), Some(into)) = (
                own.and_then(|a| doc.find(a)),
                into.and_then(|a| doc.find(a)),
            ) else {
                return Err("This can't go there.".into());
            };
            // The neighbor may stand inside a condition or a list.
            let mut before = before.and_then(|a| doc.find(a));
            while let Some(b) = before.filter(|b| doc.parent(*b) != Some(into)) {
                before = doc.parent(b);
            }
            let text = doc.lift(doc.item(own));
            let splices = doc.move_to(own, into, before)?;
            if splices.is_empty() {
                return Ok(());
            }
            e.change(&splices)?;
            // Find it again by its text, near where it went.
            let put = splices
                .iter()
                .find(|s| !s.1.is_empty())
                .map_or(0, |s| crate::source::moved(s.0.start, &splices));
            let head = text.lines().next().unwrap_or_default();
            let from = put.saturating_sub(text.len() * 2 + 200);
            let from = e.draft.now.text.floor_char_boundary(from);
            let found = e.draft.now.text[from..]
                .match_indices(head)
                .map(|m| from + m.0)
                .filter(|a| *a <= put);
            if let Some(at) = found.last().filter(|a| e.draft.now.find(*a).is_some()) {
                e.select_at(at);
            }
            Ok(())
        });
    }

    pub(crate) fn let_go(&mut self, ui: &mut Ui) {
        let Some(drag) = self.drag.take() else { return };
        self.guides.clear();
        let end = self.pointer.map(|p| self.to_page(p));
        match drag {
            Drag::Flow { key } => {
                if let Some(to) = self.drop.take() {
                    self.land(key, to);
                }
            }
            Drag::Row {
                layer,
                moving: true,
                ..
            } => {
                if let Some(to) = self.drop.take() {
                    self.land(self.layers[layer].key, to);
                }
            }
            Drag::Draw { start } => {
                let area = between(start, end.unwrap_or(start));
                self.create(ui, start, area);
            }
            Drag::Around { start } => {
                let around = between(start, end.unwrap_or(start));
                let line = self.line_at(ui, start);
                let scope = line
                    .iter()
                    .rfind(|i| HOLDERS.contains(&self.layers[**i].kind))
                    .copied();
                let all = 0..self.layers.len();
                let list: Vec<_> = all
                    .filter(|i| {
                        let l = &self.layers[*i];
                        l.parent == scope
                            && l.shown
                            && !l.locked
                            && l.turn.around(&l.area).meets(&around)
                    })
                    .collect();
                self.select(&list);
            }
            _ => {}
        }
        self.drop = None;
    }

    /// Put a new element where someone clicked or drew.
    fn create(&mut self, ui: &mut Ui, at: [f32; 2], area: Area) {
        self.fresh(ui);
        let holder = (0..self.layers.len()).rev().find(|i| {
            let l = &self.layers[*i];
            l.shown && !l.part && !l.locked && HOLDERS.contains(&l.kind) && under(l, at)
        });
        let drawn = area.w > 6. && area.h > 6.;
        let (w, h) = if drawn {
            (area.w.round(), area.h.round())
        } else {
            (120., 80.)
        };
        let (kind, props) = match &*self.tool {
            "text" => ("text", "text: \"Text\"".to_string()),
            "icon" => ("icon", "path: \"M12 4l2.400 5 5.600.800-4 3.900 1 5.500-5-2.700-5 2.700 1-5.500-4-3.900 5.600-.800Z\"  width: 24  height: 24  stroke: 1.6".into()),
            "row" => ("row", format!("width: {w}  height: {h}  gap: 8  padding: 8  radius: 8  fill: #ffffff1f")),
            "column" => ("column", format!("width: {w}  height: {h}  gap: 8  padding: 8  radius: 8  fill: #ffffff1f")),
            _ => ("box", format!("width: {w}  height: {h}  radius: 8  fill: #ffffff33")),
        };
        // Join the arrangement if there is one. Otherwise stay where drawn.
        let line = holder
            .and_then(|_| self.landing(ui, 0, at))
            .filter(|d| d.before.is_some());
        let joins = holder.is_some_and(|h| {
            self.below(h)
                .any(|k| !ui.layer_value(&self.layers[k], "absolute").truthy())
        });
        let frame = holder.map_or([0.; 2], |h| [self.layers[h].area.x, self.layers[h].area.y]);
        let place = if joins {
            String::new()
        } else {
            format!(
                "absolute: true  left: {}  top: {}  ",
                (area.x - frame[0]).round(),
                (area.y - frame[1]).round()
            )
        };
        let text = format!("{kind} {{ {place}{props} }}");
        let into = holder.map(|h| self.layers[h].at);
        let before = line
            .and_then(|d| d.before)
            .and_then(|k| self.index(k))
            .map(|i| self.layers[i].at);
        self.once(|e| {
            let doc = &e.draft.now;
            let into = into.and_then(|a| doc.find(a)).or_else(|| e.screen());
            let into = into.ok_or("There is no screen here.")?;
            let mut before = before.and_then(|a| doc.find(a));
            while let Some(b) = before.filter(|b| doc.parent(*b) != Some(into)) {
                before = doc.parent(b);
            }
            let splice = doc.insert(into, before, &text);
            let at = splice.0.start + splice.1.len() - splice.1.trim_start().len();
            e.change(&[splice])?;
            e.select_at(at);
            Ok(())
        });
        self.tool = "move".into();
    }

    pub(crate) fn page_cursor(&self, at: [f32; 2]) -> Hand {
        let of = |hand: [i8; 2]| match hand {
            [0, _] => Hand::Down,
            [_, 0] => Hand::Across,
            [a, b] if a == b => Hand::Falling,
            _ => Hand::Rising,
        };
        match &self.drag {
            Some(Drag::Size { hand, .. }) => of(*hand),
            Some(Drag::Scrub { .. }) => Hand::Across,
            Some(Drag::Move { .. } | Drag::Flow { .. } | Drag::Pan { .. }) => Hand::Move,
            _ if self.tool == "hand" => Hand::Move,
            _ if self.tool != "move" => Hand::Cross,
            _ => self.hand_at(at).map_or(Hand::Plain, of),
        }
    }

    /// Outlines, grips and guides, in the window's own coordinates.
    pub(crate) fn marks(&self, ui: &Ui, picked: &[usize]) -> Value {
        let mut out: Vec<Value> = Vec::new();
        let turned = |out: &mut Vec<Value>, kind: &str, a: Area, text: &str, turn: f32| {
            out.push(Value::map([
                ("kind", kind.into()),
                ("turn", f64::from(turn).into()),
                ("x", f64::from(a.x).into()),
                ("y", f64::from(a.y).into()),
                ("w", f64::from(a.w).into()),
                ("h", f64::from(a.h).into()),
                ("text", text.into()),
            ]));
        };
        if !self.simple {
            turned(&mut out, "page", self.page_area(), "", 0.);
        }
        if self.trying {
            return out.into_iter().collect();
        }
        let mut add = |kind: &str, a: Area, text: &str, turn: f32| {
            turned(&mut out, kind, a, text, turn);
        };
        let turn = |i: usize| self.layers[i].turn.degrees();
        if self.simple {
            let place = |i: usize| grown(self.outline(&self.layers[i]), 5.);
            let tops = self.tops().into_iter();
            let tops: Vec<_> = tops.filter(|i| self.layers[*i].shown).collect();
            let over = self.pointer.filter(|p| !self.over_panel(*p));
            let over = over.and_then(|p| self.aim(ui, self.to_page(p), false));
            for i in tops.iter().filter(|i| !picked.contains(i)) {
                let a = place(*i);
                let name = self.name(*i).0;
                // Names stay away where they would cover another part.
                let wide = 12. + 7. * name.chars().count() as f32;
                let free = tops.iter().filter(|o| *o != i).all(|o| {
                    let b = place(*o);
                    b.x >= a.x + wide || b.x + b.w <= a.x || b.y >= a.y || b.y + b.h <= a.y - 18.
                });
                let name = if free || over == Some(*i) { &name } else { "" };
                add("part", a, name, turn(*i));
            }
        }
        let quiet = matches!(self.drag, None | Some(Drag::Press { .. }));
        if let Some(p) = self
            .pointer
            .filter(|p| quiet && self.tool == "move" && !self.over_panel(*p))
            && let Some(i) = self.aim(ui, self.to_page(p), false)
            && !picked.contains(&i)
            && !self.simple
        {
            add("over", self.outline(&self.layers[i]), "", turn(i));
        }
        if let Some((i, _)) = self.pointer.and_then(|p| self.row_at(p)).filter(|_| quiet)
            && self.layers[i].shown
            && !picked.contains(&i)
        {
            add("over", self.outline(&self.layers[i]), "", turn(i));
        }
        for i in picked {
            let l = &self.layers[*i];
            for twin in self
                .layers
                .iter()
                .filter(|t| t.at == l.at && t.key != l.key && t.shown)
            {
                add("twin", self.outline(twin), "", twin.turn.degrees());
            }
            if !l.shown {
                continue;
            }
            let a = self.outline(l);
            let a = if self.simple { grown(a, 5.) } else { a };
            let size = format!("{} by {}", l.area.w.round(), l.area.h.round());
            add(
                if l.part { "used" } else { "pick" },
                a,
                &if self.simple { self.name(*i).0 } else { size },
                turn(*i),
            );
            if picked.len() == 1
                && !l.part
                && !l.locked
                && !matches!(self.drag, Some(Drag::Move { .. }))
            {
                for (x, y) in [(0., 0.), (1., 0.), (0., 1.), (1., 1.)] {
                    let corner = [a.x + a.w * x, a.y + a.h * y];
                    let [x, y] = spin(corner, middle(a), turn(*i));
                    add("grip", Area { x, y, w: 0., h: 0. }, "", turn(*i));
                }
            }
        }
        for [x, y, w, h] in &self.guides {
            add(
                "guide",
                self.to_window(Area {
                    x: *x,
                    y: *y,
                    w: *w,
                    h: *h,
                }),
                "",
                0.,
            );
        }
        if let Some(d) = &self.drop {
            let row = matches!(self.drag, Some(Drag::Row { .. }));
            add(
                if row { "over" } else { "drop" },
                self.to_window(d.line),
                "",
                0.,
            );
        }
        if let (Some(Drag::Around { start } | Drag::Draw { start }), Some(p)) =
            (&self.drag, self.pointer)
        {
            add(
                "around",
                self.to_window(between(*start, self.to_page(p))),
                "",
                0.,
            );
        }
        out.into_iter().collect()
    }
}
