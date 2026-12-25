//! Changing the parts of one element that stands on the page by itself.
use crate::{
    Editor, PLACE,
    canvas::HOLDERS,
    source::{Splice, sorted},
};
use kestrel_interface::{Ui, Value, syntax::Thing};

impl Editor {
    /// The element whose parts are changed.
    pub(crate) fn scope(&self) -> Option<usize> {
        let name = self.within.as_ref()?;
        let at = self.owned.1.iter().find(|o| o.name == *name)?.at;
        self.layers.iter().position(|l| l.at == at && !l.part)
    }
    pub(crate) fn in_scope(&self, i: usize) -> bool {
        let scope = self.scope();
        self.within.is_none() || Some(i) == scope || self.above(i).any(|a| Some(a) == scope)
    }
    pub(crate) fn go_in(&mut self, name: Option<String>) {
        self.own();
        let chosen = self.picked().first().map(|i| self.layers[*i].at);
        let shown = |at: usize| self.layers.iter().any(|l| l.at == at && l.shown);
        let all = &self.owned.1;
        let own = all.iter().find(|o| Some(o.at) == chosen);
        let own = own.or_else(|| all.iter().find(|o| shown(o.at)));
        let Some(name) = name.or_else(|| own.map(|o| o.name.clone())) else {
            return;
        };
        let Some(own) = all.iter().find(|o| o.name == name).cloned() else {
            return;
        };
        self.some |= !shown(own.at);
        // Something that is off would leave an empty page.
        self.turn(&own, true);
        let at = self.own().iter().find(|o| o.name == name);
        let at = at.map_or(own.at, |o| o.at);
        self.settle();
        (self.simple, self.within) = (false, Some(name));
        self.sized.clear();
        self.side.clear();
        (self.fit, self.scroll) = (true, 0.);
        self.select_at(at);
    }
    pub(crate) fn go_out(&mut self, ui: &mut Ui) {
        self.settle();
        let at = self.scope().map(|i| self.layers[i].at);
        (self.simple, self.within) = (true, None);
        (self.trying, self.paint, self.border) = (false, None, None);
        ui.calm = true;
        self.tool = "move".into();
        match at {
            Some(at) => self.select_at(at),
            None => self.select(&[]),
        }
    }
    /// What can be edited here, for the list above the layers.
    pub(crate) fn places(&self) -> Value {
        let one = |id: String, name: &str, here: bool| {
            Value::map([
                ("id", id.as_str().into()),
                ("name", name.into()),
                ("here", here.into()),
            ])
        };
        if self.windowed || self.simple {
            return Value::List(Default::default());
        }
        let Some(own) = &self.within else {
            let list = [("hud", "HUD", false), ("menus", "Menus", true)];
            return { list }
                .map(|(id, name, here)| one(id.into(), name, here))
                .into_iter()
                .collect();
        };
        let all = self.owned.1.iter();
        all.map(|o| one(o.name.clone(), &self.title(o), o.name == *own))
            .chain([one("menus".into(), "Menus", false)])
            .collect()
    }

    /// Give the chosen element's part to it alone, if other elements use it too. Then a
    /// change to one number on the HUD leaves the others as they are.
    pub(crate) fn make_own(&mut self, ui: &mut Ui) {
        if self.within.is_none() {
            return;
        }
        // Every round takes care of one part, from the outside in.
        for _ in 0..12 {
            self.fresh(ui);
            let (Some(scope), Some(main)) = (self.scope(), self.main()) else {
                return;
            };
            let mut line: Vec<_> = self.above(main).take_while(|a| *a != scope).collect();
            line.reverse();
            let doc = &self.draft.now;
            let shared = line.iter().find_map(|p| {
                let call = doc
                    .find(self.layers[*p].at)
                    .filter(|_| self.layers[*p].part)?;
                let Thing::Part { name, .. } = &doc.spots()[call].what else {
                    return None;
                };
                let of = doc.definition(name).filter(|_| doc.uses(name) > 1)?;
                Some((doc.spots()[call].all.start, name.to_string(), of))
            });
            let Some((call, name, of)) = shared else {
                return;
            };
            let all = doc.spots()[of].all.clone();
            let base = name.split("_own").next().unwrap_or(&name);
            let new = (1..).map(|n| format!("{base}_own{n}"));
            let new = { new }
                .find(|n| doc.definition(n).is_none())
                .unwrap_or_default();
            let text = doc.part_of(&all).replacen(&name, &new, 1);
            let splices = sorted(vec![
                (call..call + name.len(), new),
                (all.end..all.end, format!("\n{text}")),
            ]);
            // The page looks the same afterwards, so the way to the element does too.
            let mut way = Vec::new();
            let mut at = Some(main).filter(|m| *m != scope);
            while let Some(i) = at.filter(|i| *i != scope) {
                way.push(self.beside(i).iter().position(|b| *b == i));
                at = self.layers[i].parent;
            }
            self.draft.begin();
            if let Err(e) = self.change(&splices) {
                return self.say(e);
            }
            self.fresh(ui);
            self.own();
            let mut at = self.scope();
            for step in way.into_iter().rev() {
                at = at.and_then(|i| self.below(i).nth(step?));
            }
            let Some(i) = at else { return };
            self.draft.now.picked = vec![self.layers[i].at];
            self.keys = vec![self.layers[i].key];
            self.trace(ui);
        }
    }

    /// Put something new into whatever is chosen.
    pub(crate) fn add_inside(&mut self, ui: &mut Ui, kind: &str) {
        self.make_own(ui);
        let what = match kind {
            "text" => "text { text: \"Text\" }",
            "picture" => {
                "image { source: \"\"  pack: \"items/diamond\"  width: 16  height: 16  crisp: true }"
            }
            _ => "box { width: 40  height: 24  fill: #27323f }",
        };
        let own = self.main().or_else(|| self.scope());
        let holds = |i: &usize| !self.layers[*i].part && HOLDERS.contains(&self.layers[*i].kind);
        let line = own
            .into_iter()
            .flat_map(|i| std::iter::once(i).chain(self.above(i)));
        let into = { line }.find(holds).map(|i| self.layers[i].at);
        self.once(|e| {
            let doc = &e.draft.now;
            let into = into.and_then(|a| doc.find(a)).or_else(|| e.screen());
            let splice = doc.insert(into.ok_or("There is no screen here.")?, None, what);
            let at = splice.0.start + splice.1.len() - splice.1.trim_start().len();
            e.change(&[splice])?;
            e.select_at(at);
            Ok(())
        });
    }

    /// The first version of the element being edited, if it is different now.
    pub(crate) fn as_it_came(&self) -> Option<(usize, String)> {
        let first = &self.first.as_ref()?.now;
        let at = self.layers[self.scope()?].at;
        let doc = &self.draft.now;
        let own = doc.find(at)?;
        let name = doc.part_of(&doc.value(doc.prop(own, "label")?));
        let same = |i: &usize| {
            matches!(first.spots()[*i].what, Thing::Element { .. }) && { first.prop(*i, "label") }
                .is_some_and(|p| first.part_of(&first.value(p)) == name)
        };
        let old = (0..first.spots().len()).find(same)?;
        let text = first.lift(old);
        // Its place and scale are not a part of it.
        let plain = |doc: &crate::source::Doc, i: usize| -> Vec<String> {
            let kids = doc.kids(i).filter(|k| {
                !matches!(&doc.spots()[*k].what, Thing::Prop { name, .. } if PLACE.contains(name) || matches!(*name, "locked" | "together"))
            });
            kids.map(|k| doc.lift(k)).collect()
        };
        (plain(first, old) != plain(doc, own)).then_some((own, text))
    }
    pub(crate) fn part_back(&mut self) {
        let Some((own, text)) = self.as_it_came() else {
            return;
        };
        self.once(|e| {
            let doc = &e.draft.now;
            let at = doc.spots()[own].all.start;
            let kept = PLACE.iter().chain(&["locked", "together"]).map(|p| {
                let value = doc
                    .prop(own, p)
                    .map(|v| doc.part_of(&doc.value(v)).to_string());
                (*p, value)
            });
            let kept: Vec<_> = kept.collect();
            e.change(&[(doc.spots()[own].all.clone(), text)])?;
            for (name, value) in kept {
                let doc = &e.draft.now;
                let i = doc.find(at).ok_or("It can't be put back.")?;
                let splice: Option<Splice> = match value {
                    Some(v) => Some(doc.set(i, name, None, &v)),
                    None => doc.unset(i, name, None),
                };
                e.change(&Vec::from_iter(splice))?;
            }
            // The parts that only it had are of no use now.
            loop {
                let doc = &e.draft.now;
                let left = doc.spots().iter().find_map(|s| match &s.what {
                    Thing::Definition { name, .. }
                        if name.contains("_own") && doc.uses(name) == 0 =>
                    {
                        Some(doc.cut(s.all.clone()))
                    }
                    _ => None,
                });
                match left {
                    Some(cut) => e.change(&[cut])?,
                    None => break,
                }
            }
            Ok(())
        });
        self.own();
        let name = self.within.clone();
        if let Some(at) = self
            .owned
            .1
            .iter()
            .find(|o| Some(&o.name) == name.as_ref())
            .map(|o| o.at)
        {
            self.select_at(at);
        }
    }
}
