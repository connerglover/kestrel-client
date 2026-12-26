//! Arranging whole elements, such as those of a HUD: which plugin each belongs to,
//! where it stands, and what the panel beside it shows.
use crate::{
    Editor, Out,
    canvas::Start,
    source::{Doc, Splice, quote, sorted},
};
use kestrel_interface::{Theme, Ui, Value, syntax::Thing, ui::Area};
use std::rc::Rc;

/// How far from the window's edge things go by themselves.
const EDGE: f32 = 8.;
/// Room between an element and the panel beside it.
const BESIDE: f32 = 18.;
const PANEL: f32 = 300.;

/// An element that stands on the page by itself.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Owned {
    pub at: usize,
    pub name: String,
    /// The plugin whose switch shows it, or nothing.
    pub plugin: String,
    /// The player made it.
    pub mine: bool,
    hidden: bool,
    together: String,
}

fn text(doc: &Doc, i: usize, prop: &str) -> Option<String> {
    let value = doc.part_of(&doc.value(doc.prop(i, prop)?)).trim();
    Some(value.trim_matches('"').to_string())
}
/// The plugin in a condition such as `plugins.fps.on`, `on.on` after `let on = plugins.fps`,
/// or `shows` after `let shows = plugins.fps.on and more`.
fn plugin(doc: &Doc, test: &str, at: usize) -> Option<String> {
    let word = |s: &str| -> String {
        let end = s.find(|c: char| !c.is_alphanumeric() && c != '_');
        s[..end.unwrap_or(s.len())].into()
    };
    if let Some((_, rest)) = test.split_once("plugins.") {
        return Some(word(rest)).filter(|w| !w.is_empty());
    }
    let Some((name, _)) = test.split_once(".on") else {
        let set = format!("let {} = ", test.trim());
        let line = doc.text[doc.text[..at].rfind(&set)?..].lines().next()?;
        let rest = line.split_once("plugins.")?.1;
        return Some(word(rest)).filter(|w| !w.is_empty());
    };
    let name = name
        .rsplit(|c: char| !c.is_alphanumeric() && c != '_')
        .next()?;
    let set = format!("let {name} = plugins.");
    let from = doc.text[..at].rfind(&set)? + set.len();
    Some(word(&doc.text[from..])).filter(|w| !w.is_empty())
}
/// Everything with a name that no other element holds.
fn owned(doc: &Doc, first: Option<&Doc>) -> Vec<Owned> {
    let named = |doc: &Doc| -> Vec<(usize, String)> {
        let mut out = Vec::new();
        for (i, spot) in doc.spots().iter().enumerate() {
            if !matches!(spot.what, Thing::Element { .. }) {
                continue;
            }
            let top = doc.home(i);
            let top = top.is_some_and(|h| matches!(doc.spots()[h].what, Thing::Screen { .. }));
            if let Some(name) = text(doc, i, "label").filter(|_| top) {
                out.push((i, name));
            }
        }
        out
    };
    let known = first.map(named).unwrap_or_default();
    let all = named(doc).into_iter().map(|(i, name)| {
        let mut around = std::iter::successors(doc.parent(i), |p| doc.parent(*p));
        let plugin = around.find_map(|p| match &doc.spots()[p].what {
            Thing::If { test, .. } => plugin(doc, doc.part_of(test), test.start),
            _ => None,
        });
        Owned {
            at: doc.spots()[i].all.start,
            mine: first.is_some() && known.iter().all(|k| k.1 != name),
            plugin: plugin.unwrap_or_default(),
            hidden: text(doc, i, "hidden").is_some_and(|h| h == "true"),
            together: text(doc, i, "together").unwrap_or_default(),
            name,
        }
    });
    all.collect()
}

/// Whether a setting is the scale of its plugin's element. Keystrokes also have a
/// `size` for something smaller.
fn is_scale(c: &Value) -> bool {
    let id = c.field("id").text();
    id.ends_with(".look_size") || (id.ends_with(".size") && &*c.field("label").text() == "Scale")
}
fn num(n: f32) -> Value {
    f64::from(n).into()
}
/// Which third of the room something is in. Whatever is nearest holds it.
fn third(a: [f32; 2], room: f32) -> usize {
    let middle = a[0] + a[1] / 2.;
    usize::from(middle >= room / 3.) + usize::from(middle > room * 2. / 3.)
}
fn sides(a: &Area) -> [[f32; 2]; 2] {
    [[a.x, a.w], [a.y, a.h]]
}

impl Editor {
    /// Something that belongs to the host, such as `plugins`, `hud` and `fonts`.
    pub fn fact(&mut self, name: &'static str, value: Value) {
        self.facts.insert(name, value);
    }
    /// Files for a font that this computer may not have.
    pub fn letters(&mut self, family: &str, files: Vec<Vec<u8>>) {
        self.chrome.set_font(family, files);
    }
    /// The screen to show instead of the window's own, in pixels.
    pub fn screen_size(&self) -> Option<[u32; 2]> {
        let (w, h) = self.sized.split_once('x').filter(|_| self.simple)?;
        Some([w.trim().parse().ok()?, h.trim().parse().ok()?])
    }
    /// Whether to show what only appears sometimes.
    pub fn examples(&self) -> bool {
        self.some
    }
    /// While this key is down nothing snaps.
    pub fn alt(&mut self, down: bool) {
        self.alt = down;
    }
    /// Ask the host for a change. It is undone together with the file's.
    pub(crate) fn ask(&mut self, name: &str, args: Vec<Value>) {
        self.draft.begin();
        if self.draft.outside(self.count + 1) {
            self.count += 1;
        }
        let n = self.draft.now.outside;
        self.out.push(Out::Do(n, name.into(), args));
    }
    pub(crate) fn own(&mut self) -> &[Owned] {
        let theme: &Rc<Theme> = &self.draft.now.theme;
        if !self
            .owned
            .0
            .as_ref()
            .is_some_and(|old| Rc::ptr_eq(old, theme))
        {
            let first = self.first.as_ref().map(|f| &f.now);
            self.owned = (Some(theme.clone()), owned(&self.draft.now, first));
        }
        &self.owned.1
    }
    fn owned_at(&self, at: usize) -> Option<&Owned> {
        self.owned.1.iter().find(|o| o.at == at)
    }
    pub(crate) fn owned_of(&self, layer: usize) -> Option<&Owned> {
        self.owned_at(self.layers.get(layer)?.at)
    }
    /// What the host says about a plugin.
    fn plugin(&self, id: &str) -> Value {
        let all = self.facts.get("plugins").map_or(&[][..], Value::items);
        let found = all.iter().find(|p| &*p.field("id").text() == id);
        found.cloned().unwrap_or_default()
    }
    /// The setting for the scale of a plugin's element.
    fn scale_of(&self, plugin: &str) -> Value {
        let about = self.plugin(plugin);
        let settings = about.field("settings");
        let is = |c: &&Value| is_scale(c);
        settings
            .items()
            .iter()
            .find(is)
            .cloned()
            .unwrap_or_default()
    }
    /// What to call an element: like its plugin, if that has no other elements.
    pub(crate) fn title(&self, o: &Owned) -> String {
        let name = self.plugin(&o.plugin).field("name").text();
        let same = self.owned.1.iter().filter(|x| x.plugin == o.plugin);
        if name.is_empty() || same.count() > 1 {
            o.name.clone()
        } else {
            name.to_string()
        }
    }
    fn on(&self, o: &Owned) -> bool {
        !o.hidden && (o.plugin.is_empty() || self.plugin(&o.plugin).field("on").truthy())
    }
    /// Those that move together with some elements, and the elements themselves.
    pub(crate) fn with_others(&self, list: &[usize]) -> Vec<usize> {
        let sets: Vec<_> = list
            .iter()
            .filter_map(|i| Some(&self.owned_of(*i)?.together))
            .filter(|t| !t.is_empty())
            .collect();
        let joined = |i: &usize| {
            self.owned_of(*i)
                .is_some_and(|o| sets.contains(&&o.together))
                && self.layers[*i].shown
        };
        let rest = self.tops().into_iter().filter(joined);
        let mut all: Vec<_> = list.iter().copied().chain(rest).collect();
        all.sort_unstable();
        all.dedup();
        all
    }
    /// Say something that undoing takes back.
    pub(crate) fn tell(&mut self, note: impl Into<String>) {
        self.note = (note.into(), self.now + 4.5);
        self.offers = true;
    }

    /// Set or remove properties of elements wherever they are in the file.
    fn write_all(&mut self, sets: &[(usize, &'static str, Option<String>)]) {
        self.once(|e| {
            let doc = &e.draft.now;
            let one =
                |(at, name, value): &(usize, &'static str, Option<String>)| -> Option<Splice> {
                    let i = doc.find(*at)?;
                    match value {
                        Some(v) => Some(doc.set(i, name, None, v)),
                        None => doc.unset(i, name, None),
                    }
                };
            let splices = sets.iter().filter_map(one).collect();
            e.change(&sorted(splices))
        });
    }
    pub(crate) fn turn(&mut self, o: &Owned, on: bool) {
        self.draft.begin();
        if o.hidden && on {
            self.write_all(&[(o.at, "hidden", None)]);
        }
        if o.plugin.is_empty() {
            if !on {
                self.write_all(&[(o.at, "hidden", Some("true".into()))]);
            }
        } else if self.plugin(&o.plugin).field("on").truthy() != on {
            self.ask("plugin_set", vec![o.plugin.as_str().into(), on.into()]);
        }
    }
    fn picked_owned(&self) -> Vec<Owned> {
        let list = self.picked();
        list.iter()
            .filter_map(|i| self.owned_of(*i).cloned())
            .collect()
    }

    /// One of the arranging commands. False if it is another one.
    pub(crate) fn arrange_act(&mut self, ui: &mut Ui, name: &str) -> bool {
        match name {
            "off" => {
                let list = self.picked_owned();
                list.iter().for_each(|o| self.turn(o, false));
                match &list[..] {
                    [] => {}
                    [one] => self.tell(format!("{} is off.", self.title(one))),
                    all => self.tell(format!("{} are off.", all.len())),
                }
                self.select(&[]);
            }
            "locks" => {
                let list = self.picked();
                let to = !list.iter().all(|i| self.layers[*i].locked);
                let at = list.iter().map(|i| self.layers[*i].at);
                let sets: Vec<_> = at
                    .map(|a| (a, "locked", to.then(|| "true".into())))
                    .collect();
                self.write_all(&sets);
            }
            "join" => {
                let used: Vec<_> = self.own().iter().map(|o| o.together.clone()).collect();
                let free = (1..)
                    .map(|n| format!("group {n}"))
                    .find(|n| !used.contains(n));
                let to = quote(&free.unwrap_or_default());
                let at = self.picked().into_iter().map(|i| self.layers[i].at);
                let sets: Vec<_> = at.map(|a| (a, "together", Some(to.clone()))).collect();
                self.write_all(&sets);
            }
            "apart" => {
                let sets: Vec<_> = self
                    .picked_owned()
                    .into_iter()
                    .map(|o| o.together)
                    .collect();
                let in_one = |o: &&Owned| !o.together.is_empty() && sets.contains(&o.together);
                let all: Vec<_> = self.own().iter().filter(in_one).map(|o| o.at).collect();
                let sets: Vec<_> = all.into_iter().map(|a| (a, "together", None)).collect();
                self.write_all(&sets);
            }
            "select_all" => {
                let all = self.tops().into_iter();
                let all: Vec<_> = all.filter(|i| self.layers[*i].shown).collect();
                self.select(&all);
            }
            "bigger" | "smaller" => self.grow(if name == "bigger" { 1. } else { -1. }),
            "own_delete" => {
                let name = self.picked_owned().first().map(|o| self.title(o));
                self.delete();
                self.tell(format!("{} is deleted.", name.unwrap_or_default()));
            }
            "places" => {
                let sets: Vec<_> = self
                    .own()
                    .iter()
                    .flat_map(|o| [(o.at, "together", None), (o.at, "locked", None)])
                    .collect();
                self.draft.begin();
                self.write_all(&sets);
                self.reset(true);
                self.sizes_back(true);
                self.ask("option_reset", vec!["hud.scale".into()]);
                self.tell("Everything is back in its place.");
            }
            "copy_look" => {
                if let [one] = &self.picked_owned()[..] {
                    let name = self.title(one);
                    self.say(format!("Copied how {name} looks."));
                    self.copied = Some((one.plugin.clone(), name));
                }
            }
            "paste_look" => {
                let Some((from, _)) = self.copied.clone() else {
                    return true;
                };
                for o in self.picked_owned() {
                    if !o.plugin.is_empty() && o.plugin != from {
                        self.ask(
                            "hud_copy",
                            vec![from.as_str().into(), o.plugin.as_str().into()],
                        );
                    }
                }
            }
            "examples" => self.some = !self.some,
            "close" => {
                self.side.clear();
                self.select(&[]);
            }
            _ => match name.split_once('_') {
                Some(("align", to)) => self.align(ui, to),
                Some(("add", kind)) if self.simple => self.make(kind),
                _ => return false,
            },
        }
        true
    }
    /// Put the scales that plugins keep back to 100%.
    pub(crate) fn sizes_back(&mut self, all: bool) {
        let list = if all {
            self.own().to_vec()
        } else {
            self.picked_owned()
        };
        for o in list {
            let c = self.scale_of(&o.plugin);
            if c.field("changed").truthy() {
                self.ask("option_reset", vec![c.field("id")]);
            }
        }
    }
    /// The switch in the list, or a click on a name there.
    pub(crate) fn card(&mut self, n: usize, open: bool) {
        let Some(o) = self.own().get(n).cloned() else {
            return;
        };
        let on = self.on(&o);
        if !open {
            return self.turn(&o, !on);
        }
        self.turn(&o, true);
        self.side.clear();
        let shown = self.layers.iter().any(|l| l.at == o.at && l.shown);
        self.some |= !shown && on;
        // The change above may have moved it.
        let at = self.own().get(n).map_or(o.at, |o| o.at);
        self.select_at(at);
    }
    fn grow(&mut self, steps: f32) {
        let Some(o) = self.picked_owned().pop() else {
            return;
        };
        let c = self.scale_of(&o.plugin);
        if let (Some(at), Some(step)) = (c.field("at").num(), c.field("step").num()) {
            // Letters made of pixels only grow in whole ones, so less would often do nothing.
            let to = (at + 5. * step * f64::from(steps)).clamp(0., 1.);
            self.ask("option_slide", vec![c.field("id"), to.into()]);
        } else if let Some(i) = self.main() {
            let now = self.layers[i].scale;
            self.scale_to(now + 0.25 * steps);
        }
    }
    /// Make the chosen element so many times as large as it was when `from` began.
    pub(crate) fn grow_to(&mut self, from: &Start, times: f32) {
        let plugin = self.picked_owned().pop().map(|o| o.plugin);
        let c = plugin.map(|p| self.scale_of(&p)).unwrap_or_default();
        if !c.field("id").truthy() {
            return self.scale_to(from.own * times);
        }
        let to = (from.set * times * 20.).round() / 20.;
        self.ask(
            "option_type",
            vec![c.field("id"), format!("{to}").as_str().into()],
        );
    }
    /// The scale of a layer's plugin when a drag begins.
    pub(crate) fn scale_now(&self, layer: usize) -> f32 {
        let c = self.owned_of(layer).map(|o| self.scale_of(&o.plugin));
        let text = c
            .map(|c| c.field("text").text().to_string())
            .unwrap_or_default();
        text.trim_end_matches(['x', '%']).parse().unwrap_or(1.)
    }

    /// Something new of the player's own, in the middle of the screen.
    fn make(&mut self, kind: &str) {
        let names: Vec<_> = self.own().iter().map(|o| o.name.clone()).collect();
        let name = (1..).map(|n| match n {
            1 => format!("My {kind}"),
            n => format!("My {kind} {n}"),
        });
        let name = { name }.find(|n| !names.contains(n)).unwrap_or_default();
        let what = match kind {
            "text" => "text: \"Text\"  size: 16",
            "picture" => {
                "width: 32  height: 32  fill: #1a222c  image { source: \"\"  pack: \"items/diamond\"  width: 32  height: 32  crisp: true }"
            }
            _ => "width: 80  height: 48  fill: #1a222cb3  pixel: 2  radius: 2",
        };
        let tag = if kind == "text" { "text" } else { "box" };
        let text = format!(
            "{tag} {{ label: {}  absolute: true  left: 50%  x: -50%  top: height / 2 + 40  {what} }}",
            quote(&name)
        );
        self.once(|e| {
            let doc = &e.draft.now;
            let screen = e.screen().ok_or("There is no screen here.")?;
            let splice = doc.insert(screen, None, &text);
            let at = splice.0.start + splice.1.len() - splice.1.trim_start().len();
            e.change(&[splice])?;
            e.select_at(at);
            Ok(())
        });
        self.side.clear();
    }

    // Places

    fn align(&mut self, ui: &mut Ui, to: &str) {
        self.fresh(ui);
        let list = self.picked();
        let all = list.iter().map(|i| self.layers[*i].area);
        let Some(all) = all.reduce(|a, b| a.join(&b)) else {
            return;
        };
        let (axis, part) = match to {
            "left" => (0, 0.),
            "center" => (0, 0.5),
            "right" => (0, 1.),
            "top" => (1, 0.),
            "middle" => (1, 0.5),
            _ => (1, 1.),
        };
        let from = self.starts(ui, &list);
        let [from_edge, room] = sides(&all)[axis];
        self.once(|e| {
            for s in &from {
                let [now, len] = sides(&s.area)[axis];
                let mut by = [0.; 2];
                by[axis] = from_edge + (room - len) * part - now;
                e.move_all(std::slice::from_ref(s), by)?;
            }
            Ok(())
        });
    }
    /// Move the chosen element to one of nine places, below or above what is there.
    pub(crate) fn put_spot(&mut self, ui: &mut Ui, across: usize, down: usize) {
        self.fresh(ui);
        let Some(own) = self.main() else { return };
        let a = self.layers[own].area;
        let [w, h] = self.page;
        let put = |third: usize, len: f32, room: f32| match third {
            0 => EDGE,
            1 => (room - len) / 2.,
            _ => room - len - EDGE,
        };
        let mut to = Area {
            x: put(across, a.w, w),
            y: put(down, a.h, h),
            ..a
        };
        if down != 1 {
            let tops = self.tops().into_iter();
            let others = tops.filter(|i| *i != own && self.layers[*i].shown);
            let mut others: Vec<_> = others.map(|i| self.layers[i].area).collect();
            others.sort_by(|a, b| a.y.total_cmp(&b.y));
            if down == 2 {
                others.reverse();
            }
            for o in others.iter().filter(|o| o.h < h / 2.) {
                if o.x < to.x + to.w && to.x < o.x + o.w && o.y < to.y + to.h && to.y < o.y + o.h {
                    to.y = if down == 0 {
                        o.y + o.h + 2.
                    } else {
                        o.y - to.h - 2.
                    };
                }
            }
        }
        let list = self.with_others(&[own]);
        let from = self.starts(ui, &list);
        self.once(|e| e.move_all(&from, [to.x - a.x, to.y - a.y]));
    }
    /// Set how far the chosen element is from the edge that holds it.
    pub(crate) fn go_to(&mut self, ui: &mut Ui, across: bool, typed: &str) {
        let Ok(to) = typed.trim().replace(',', ".").parse::<f32>() else {
            return self.say("That is not a number, so the place stays.");
        };
        self.fresh(ui);
        let Some(own) = self.main() else { return };
        let axis = usize::from(!across);
        let (_, now, sign) = self.held(own)[axis];
        let mut by = [0.; 2];
        by[axis] = (to.round() - now) * sign;
        let list = self.with_others(&[own]);
        let from = self.starts(ui, &list);
        self.once(|e| e.move_all(&from, by));
    }
    /// For each axis the third it is in, its distance to that edge or the middle, and
    /// which way a larger distance goes.
    fn held(&self, i: usize) -> [(usize, f32, f32); 2] {
        let ends = sides(&self.layers[i].area);
        [0, 1].map(|axis| {
            let ([at, len], room) = (ends[axis], self.page[axis]);
            match third(ends[axis], room) {
                0 => (0, at.round(), 1.),
                1 => (1, (at + len / 2. - room / 2.).round(), 1.),
                _ => (2, (room - at - len).round(), -1.),
            }
        })
    }
    /// Such as "248 from the left, 158 from the top".
    pub(crate) fn whereabouts(&self, i: usize) -> String {
        let words = [["left", "middle", "right"], ["top", "middle", "bottom"]];
        let [a, b] = [0, 1].map(|axis| {
            let (third, far, _) = self.held(i)[axis];
            format!("{far} from the {}", words[axis][third])
        });
        format!("{a}, {b}")
    }

    /// Find a place for the bar and the panel that covers little.
    pub(crate) fn park(&mut self) {
        self.own();
        if !self.draft.now.picked.is_empty() {
            self.side.clear();
        }
        if self.drag.is_some() {
            return;
        }
        let [w, h] = self.window;
        let bar = self.panel("bar").unwrap_or(Area {
            x: 0.,
            y: 0.,
            w: 520.,
            h: 48.,
        });
        let under = |a: &Area| a.x < (w + bar.w) / 2. && a.x + a.w > (w - bar.w) / 2.;
        let shown = self.tops().into_iter().filter(|i| self.layers[*i].shown);
        let mut tops: Vec<_> = shown.map(|i| self.outline(&self.layers[i])).collect();
        tops.sort_by(|a, b| a.y.total_cmp(&b.y));
        let mut y = 8.;
        for a in tops
            .iter()
            .filter(|a| a.y < h / 3. && a.h < h / 2. && under(a))
        {
            if a.y < y + bar.h && a.y + a.h > y {
                y = a.y + a.h + 10.;
            }
        }
        // Without room below it, covering something is better.
        let y = if y > h / 3. { 8. } else { y };
        self.bar = y;

        let chosen = self.picked().into_iter().filter(|i| self.layers[*i].shown);
        let around = chosen.map(|i| self.outline(&self.layers[i]));
        let around = around.reduce(|a, b| a.join(&b));
        let high = self.panel("beside").map_or(240., |a| a.h);
        let low = |x: f32| {
            let below = x < (w + bar.w) / 2. + 8. && x + PANEL > (w - bar.w) / 2. - 8.;
            if below { y + bar.h + 8. } else { 8. }
        };
        let (x, wanted) = match around {
            Some(a) if a.x + a.w + BESIDE + PANEL < w => (a.x + a.w + BESIDE, a.y),
            Some(a) if a.x - BESIDE - PANEL > 0. => (a.x - BESIDE - PANEL, a.y),
            Some(a) if a.x + a.w / 2. < w / 2. => (w - PANEL - 8., a.y),
            Some(a) => (8., a.y),
            None => (w - PANEL - 8., 0.),
        };
        let least = low(x);
        self.beside = [x, wanted.min(h - high - 8.).max(least), h - least - 8.];
    }

    // What the panels show

    pub(crate) fn arrange_data(&mut self) -> Vec<(&'static str, Value)> {
        self.own();
        let list = self.picked();
        let moving = matches!(
            self.drag,
            Some(crate::Drag::Move { .. } | crate::Drag::Size { .. })
        );
        let names = |all: &[usize]| -> String {
            let all: Vec<_> = all.iter().map(|i| self.name(*i).0).collect();
            all.join(", ")
        };
        let elements = self.owned.1.iter().enumerate().map(|(n, o)| {
            let about = self.plugin(&o.plugin);
            let group = match () {
                () if o.mine => "Yours",
                () if o.plugin.is_empty() || about.field("group").text() == "Game HUD".into() => {
                    "Minecraft"
                }
                () => "Kestrel",
            };
            let find = format!("{} {}", self.title(o), about.field("find").text());
            Value::map([
                ("n", (n as f64).into()),
                ("name", self.title(o).as_str().into()),
                ("find", find.as_str().into()),
                ("on", self.on(o).into()),
                ("group", group.into()),
            ])
        });
        let elements = elements.collect();
        let one = match list[..] {
            [i] => self.one(i, &names),
            _ => Value::Null,
        };
        let many = if list.len() > 1 {
            let sets: Vec<_> = list
                .iter()
                .map(|i| self.owned_of(*i).map_or("", |o| &o.together))
                .collect();
            let joined = !sets[0].is_empty() && sets.iter().all(|s| *s == sets[0]);
            Value::map([
                ("count", (list.len() as f64).into()),
                ("names", names(&list).as_str().into()),
                ("joined", joined.into()),
                ("locked", list.iter().all(|i| self.layers[*i].locked).into()),
            ])
        } else {
            Value::Null
        };
        let [x, y, high] = self.beside;
        let fact = |name: &str| self.facts.get(name).cloned().unwrap_or_default();
        let point = |[x, y]: [f32; 2]| Value::map([("x", num(x)), ("y", num(y))]);
        vec![
            ("elements", elements),
            ("one", one),
            ("many", many),
            ("side", self.side.as_str().into()),
            ("some", self.some.into()),
            (
                "bar",
                Value::map([("y", num(self.bar)), ("away", moving.into())]),
            ),
            (
                "beside",
                Value::map([("x", num(x)), ("y", num(y)), ("high", num(high))]),
            ),
            ("menu", self.menu.map_or(Value::Null, point)),
            (
                "copied",
                self.copied.as_ref().map_or("", |c| c.1.as_str()).into(),
            ),
            ("offers", (self.offers && self.draft.can_undo()).into()),
            ("hud", fact("hud")),
            ("fonts", fact("fonts")),
            ("listening", fact("listening")),
        ]
    }
    fn one(&self, i: usize, names: &dyn Fn(&[usize]) -> String) -> Value {
        let l = &self.layers[i];
        let o = self.owned_of(i);
        let id = o.map_or("", |o| &o.plugin);
        let about = self.plugin(id);
        let own = |c: &&Value| !is_scale(c);
        let settings: Value = { about.field("settings") }
            .items()
            .iter()
            .filter(own)
            .cloned()
            .collect();
        let size = self.scale_of(id);
        let scale = match size.field("text").text() {
            t if t.is_empty() => format!("{}%", (l.scale * 100.).round()),
            _ => format!("{}%", (self.scale_now(i) * 100.).round()),
        };
        let held = self.held(i);
        let words = [["left", "middle", "right"], ["top", "middle", "bottom"]];
        let place = match (held[1].0, held[0].0) {
            (1, 1) => "Middle".into(),
            (v, h) => format!("{} {}", ["Top", "Middle", "Bottom"][v], words[0][h]),
        };
        let from = [0, 1].map(|a| format!("From the {}", words[a][held[a].0]));
        let far = [0, 1].map(|a| held[a].1.to_string());
        let mut others = self.with_others(&[i]);
        others.retain(|o| *o != i);
        let looks = matches!(
            &*about.field("group").text(),
            "HUD" | "Movement" | "Game HUD"
        );
        let its = self.facts.get("hud").map(|h| h.field("plugins").field(id));
        let given = self.facts.get("examples").map_or(&[][..], Value::items);
        // Plugins that the theme doesn't know share one element, which themes call this.
        let rest: Value = if o.is_some_and(|o| o.name == "Other plugins") {
            let all = self.facts.get("plugins").map_or(&[][..], Value::items);
            let group = |p: &&Value| matches!(&*p.field("group").text(), "HUD" | "Movement");
            let own = |p: &&Value| {
                let id = p.field("id").text();
                self.owned.1.iter().any(|o| *o.plugin == *id)
            };
            let shows = all
                .iter()
                .filter(|p| p.field("on").truthy() && group(p) && !own(p));
            shows.cloned().collect()
        } else {
            Value::Null
        };
        Value::map([
            ("rest", rest),
            ("name", self.name(i).0.as_str().into()),
            ("plugin", id.into()),
            ("author", about.field("author")),
            ("opens", about.field("opens")),
            ("switch", (!about.field("id").text().is_empty()).into()),
            ("settings", settings),
            ("mine", o.is_some_and(|o| o.mine).into()),
            ("locked", l.locked.into()),
            ("scale", scale.as_str().into()),
            ("place", place.as_str().into()),
            ("across", (held[0].0 as f64).into()),
            ("down", (held[1].0 as f64).into()),
            ("from_x", from[0].as_str().into()),
            ("from_y", from[1].as_str().into()),
            ("x", far[0].as_str().into()),
            ("y", far[1].as_str().into()),
            ("others", names(&others).as_str().into()),
            ("example", given.iter().any(|g| &*g.text() == id).into()),
            ("looks", looks.into()),
            ("its", its.unwrap_or_default()),
        ])
    }

    /// Choose whatever a drag over the page touched.
    pub(crate) fn touched(&self, around: &Area) -> Vec<usize> {
        let tops = self.tops().into_iter();
        tops.filter(|i| {
            let l = &self.layers[*i];
            let empty = l.area.w <= 0. || l.area.h <= 0.;
            l.shown && !empty && l.turn.around(&l.area).meets(around)
        })
        .collect()
    }
}
