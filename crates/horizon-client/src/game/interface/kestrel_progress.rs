//! The page about progress in Sparrow's menu: the advancements as trees, and everything that the
//! game counts. For 1.8.9 `mod/src/kestrel/Records.java` tells the same.
use super::{Game, Screen, advancements::text_of, stats_screen::MAIN};
use horizon_client::{advancements::Frame, items::ItemStack, text::Text};
use kestrel_seam::{self as seam, News};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

/// What was told last, and until when the answer of a server may still come.
#[derive(Default)]
struct Told {
    last: String,
    next: Option<Instant>,
    until: Option<Instant>,
    /// Which half to go to. A menu that opens starts at its first page, so only a frame later.
    page: Option<(&'static str, bool)>,
}
thread_local! {
    static TOLD: RefCell<Told> = RefCell::default();
}

/// Counted in thousands.
fn say(count: i32) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}
/// `minecraft:old_growth_birch_taiga` as words.
fn words(id: &str) -> String {
    let short = id.rsplit([':', '/']).next().unwrap_or(id).replace('_', " ");
    let mut all = short.chars();
    let first = all.next().map(|c| c.to_ascii_uppercase());
    first.into_iter().chain(all).collect()
}
/// How the counts of an item read below its name.
fn how(counts: [i32; 4]) -> String {
    let names = ["mined", "crafted", "used", "worn out"];
    let some = names.iter().zip(counts).filter(|(_, n)| *n > 0);
    words(&some.map(|(name, n)| format!("{name} {}", say(n))).collect::<Vec<_>>().join(", "))
}
/// Where the look puts a row or column. It goes by the window that 1.8.9 has for its one tree,
/// 19.3 wide and 15.5 high with a margin, so another tree is stretched to that.
fn place(at: f32, all: f32, whole: f32, margin: f32) -> f32 {
    (at + 0.5) / all.max(1.) * whole - margin
}

impl Game<'_> {
    /// Ask the world or server, and tell what is known already.
    pub(super) fn kestrel_progress_check(&mut self) {
        self.load_advancements();
        self.kestrel_ask_stats();
        let now = Instant::now();
        TOLD.with_borrow_mut(|t| {
            *t = Told {
                next: Some(now),
                until: Some(now + Duration::from_secs(3)),
                ..Told::default()
            }
        });
    }
    /// Sparrow's page instead of the game's own screens, unless the player wants those.
    pub(super) fn kestrel_progress_opens(&mut self, statistics: bool) -> bool {
        if !seam::on() || seam::answer(|a| a.broken) || self.title.is_some() {
            return false;
        }
        if self.screen != Screen::Paused {
            self.set_screen(Screen::Paused);
            self.capture(false);
        }
        let show = if statistics { "Statistics" } else { "Achievements" };
        self.kestrel_progress_check();
        TOLD.with_borrow_mut(|t| t.page = Some((show, true)));
        true
    }
    /// Before a frame. A server answers a moment later, so it is looked up a few times.
    pub(super) fn kestrel_progress(&mut self) {
        let page = TOLD.with_borrow_mut(|t| {
            let (show, new) = t.page?;
            t.page = new.then_some((show, false));
            (!new).then_some(show)
        });
        if let Some(show) = page {
            super::kestrel_views::tell_set(json!({ "page": "progress", "show": show }));
        }
        let now = Instant::now();
        let due = TOLD.with_borrow_mut(|t| {
            let due = t.next.is_some_and(|n| n <= now);
            if due {
                let again = now + Duration::from_millis(500);
                t.next = t.until.is_some_and(|u| again < u).then_some(again);
            }
            due
        });
        if !due {
            return;
        }
        let all = json!({ "progress": self.kestrel_records() }).to_string();
        if TOLD.with_borrow(|t| t.last != all) {
            seam::with(|k| k.news(News::View(all.clone())));
            TOLD.with_borrow_mut(|t| t.last = all);
        }
    }

    fn kestrel_records(&mut self) -> Value {
        let (trees, achievements) = self.kestrel_trees();
        let done = achievements.iter().filter(|a| a["done"] == true).count();
        let main = self.kestrel_main().into_iter();
        let main = main.map(|[id, name, value]| json!({ "id": id, "name": name, "value": value }));
        let counted = self.stat_custom().into_iter();
        let rest = counted.filter(|(key, ..)| !MAIN.contains(key));
        let (went, rest): (Vec<_>, Vec<_>) = rest.partition(|(key, ..)| key.ends_with("_one_cm"));
        let list = |all: Vec<(&str, i32, String)>| {
            let some = all.into_iter().filter(|(_, count, _)| *count != 0);
            let one = |(key, count, value): (&str, i32, String)| {
                let name = Text::translate(&format!("stat.minecraft.{key}"), &[]).plain();
                json!({ "name": name, "value": value, "count": count })
            };
            some.map(one).collect::<Value>()
        };
        json!({
            "achievements": achievements, "trees": trees, "done": done, "total": achievements.len(),
            "main": main.collect::<Value>(), "went": list(went), "rest": list(rest),
            "items": self.kestrel_counted(), "mobs": self.kestrel_mobs(),
            "food": self.kestrel_gathered("minecraft:husbandry/balanced_diet"),
            "hunted": self.kestrel_gathered("minecraft:adventure/kill_all_mobs"),
        })
    }
    /// Each tree by itself, and the advancements of all of them.
    fn kestrel_trees(&mut self) -> (Vec<Value>, Vec<Value>) {
        let mut trees = Vec::new();
        let mut all: [Vec<Value>; 3] = Default::default();
        for (root, nodes) in self.adv_trees() {
            let list = &self.adv.tree.list;
            let Some(first) = &list[root].display else {
                continue;
            };
            let over = |f: fn(&(f32, f32)) -> f32| {
                let most = nodes.iter().map(|n| f(&n.at)).fold(f32::MIN, f32::max);
                let least = nodes.iter().map(|n| f(&n.at)).fold(f32::MAX, f32::min);
                (least, most - least + 1.)
            };
            let ((left, wide), (top, high)) = (over(|a| a.0), over(|a| a.1));
            let at = |i: usize| {
                let (x, y) = { nodes.iter().find(|n| n.which == i) }.map_or((left, top), |n| n.at);
                (place(x - left, wide, 19.3, 5.65), place(y - top, high, 15.5, 5.3))
            };
            let id = list[root].id.as_str();
            let mut done = 0;
            for n in &nodes {
                let one = &list[n.which];
                let Some(show) = &one.display else { continue };
                let has = self.adv.progress.done(one);
                let open = n.after.is_none_or(|a| self.adv.progress.done(&list[a]));
                let (row, column) = at(n.which);
                let mut entry = json!({
                    "id": one.id, "tree": id, "name": text_of(&show.title).plain(),
                    "text": text_of(&show.description).plain(), "done": has, "open": open,
                    "hard": show.frame == Frame::Challenge, "row": row, "column": column,
                    "after": "", "item": &*show.icon.item,
                });
                if let Some(after) = n.after
                    && let Some(shown) = &list[after].display
                {
                    let (row, column) = at(after);
                    entry["after"] = list[after].id.as_str().into();
                    entry["after_name"] = text_of(&shown.title).plain().into();
                    entry["after_row"] = row.into();
                    entry["after_column"] = column.into();
                }
                if !has && one.requirements.len() > 1 {
                    let left = self.kestrel_left(&one.id, 99);
                    if let (Some(entry), Value::Object(left)) = (entry.as_object_mut(), left) {
                        entry.extend(left);
                    }
                    entry["unit"] = "".into();
                }
                done += usize::from(has);
                all[if has { 0 } else { 2 - usize::from(open) }].push(entry);
            }
            trees.push(json!({
                "id": id, "name": text_of(&first.title).plain(), "item": &*first.icon.item,
                "rows": high, "done": done, "total": nodes.len(),
            }));
        }
        // Finished ones first, then what can be done next.
        (trees, all.into_iter().flatten().collect())
    }
    /// What an advancement with several parts still needs.
    fn kestrel_left(&self, id: &str, most: usize) -> Value {
        let tree = &self.adv.tree;
        let Some(one) = tree.by_id.get(id).and_then(|i| tree.list.get(*i)) else {
            return Value::Null;
        };
        let (have, all) = self.adv.progress.counts(one);
        let misses = |g: &&Vec<String>| !g.iter().any(|c| self.adv.progress.has(id, c));
        let name = |g: &Vec<String>| {
            let id = g.first().map_or("", |c| c.as_str());
            let short = id.rsplit(':').next().unwrap_or(id);
            let kinds = ["entity", "biome", "item", "block"].iter();
            let known = kinds.map(|k| self.translate_with_fallback(&format!("{k}.minecraft.{short}"), ""));
            known.into_iter().find(|n| !n.is_empty()).unwrap_or_else(|| words(id))
        };
        let mut left: Vec<_> = one.requirements.iter().filter(misses).map(name).collect();
        left.sort();
        let more = left.len().saturating_sub(most);
        left.truncate(most);
        json!({ "have": have, "all": all, "left_title": "Not yet", "left": left.join(", "), "more": more })
    }
    /// Kinds of food or monsters, which the game itself keeps as one advancement.
    fn kestrel_gathered(&self, id: &str) -> Value {
        self.kestrel_left(id, 4)
    }
    /// Every block and item that was mined, made, used or worn out.
    fn kestrel_counted(&self) -> Vec<Value> {
        let kinds = ["mined", "crafted", "used", "broken"];
        let one = |id: String| {
            let counts = kinds.map(|k| self.stat_item(k, &id).unwrap_or(0));
            let total: i32 = counts.iter().sum();
            if total == 0 {
                return None;
            }
            let item = self.items().get(&id);
            let kind = match item {
                Some(i) if i.block.is_some() => "Blocks",
                Some(i) if i.food.is_some() => "Food",
                Some(i) if i.max_damage > 0 => "Tools and armor",
                _ => "Other",
            };
            let mut entry = json!({
                "name": self.stack_hover_name(&ItemStack::new(&id, 1)), "kind": kind, "item": id,
                "total": total, "how": how(counts), "say": { "total": say(total) },
            });
            for (kind, n) in kinds.iter().zip(counts) {
                entry[*kind] = n.into();
                entry["say"][*kind] = say(n).into();
            }
            Some(entry)
        };
        self.stat_items().into_iter().filter_map(one).collect()
    }
    /// The eggs show how a creature looks.
    fn kestrel_mobs(&self) -> Vec<Value> {
        let one = |id: String| {
            let [killed, by] = ["killed", "killed_by"].map(|k| self.stats.get(k, &id));
            let name = Text::translate(&format!("entity.{}", id.replace(':', ".")), &[]).plain();
            let egg = format!("{id}_spawn_egg");
            let egg = self.items().get(&egg).map_or(String::new(), |_| egg);
            json!({ "id": 0, "item": egg, "name": name, "killed": killed, "by": by, "say": say(killed) })
        };
        self.stat_mobs().into_iter().map(one).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_names_read_like_words() {
        assert_eq!(say(1_234_567), "1,234,567");
        assert_eq!(say(999), "999");
        assert_eq!(words("minecraft:old_growth_taiga"), "Old growth taiga");
        assert_eq!(how([0, 2, 1000, 0]), "Crafted 2, used 1,000");
    }
    #[test]
    fn a_tree_fills_the_page() {
        let back = |at, all| (place(at, all, 19.3, 5.65) + 5.65) / 19.3;
        assert!((back(0., 4.) - 0.125).abs() < 1e-5 && (back(3., 4.) - 0.875).abs() < 1e-5);
    }
}
