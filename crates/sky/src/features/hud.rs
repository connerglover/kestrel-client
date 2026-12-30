//! What the SkyBlock HUD shows only for a moment, and the stats that are not bars.
use super::pre::*;

#[derive(Default)]
pub struct Hud {
    area: String,
}
impl Feature for Hud {
    fn id(&self) -> &'static str {
        "sky_hud"
    }
    fn tick(&mut self, c: &mut Ctx) {
        let area = c.seen.area();
        if self.area != area && !area.is_empty() {
            let first = self.area.is_empty();
            self.area = area.into();
            if c.on("banner") && !first && c.once(area, 60.) {
                c.alert_with(area, WHITE, "");
            }
        }
        let s = &c.seen.sky;
        let least = c.num("low") / 100.;
        if s.health_most > 0 && s.health > 0 && least > 0. {
            let part = f64::from(s.health) / f64::from(s.health_most);
            if part < least {
                let strong = ((1. - part / least) * 110.) as u32 + 30;
                c.out.shown.tint = strong << 24 | 0xc0_0000;
            }
        }
    }
}

#[derive(Default)]
pub struct Stats {
    power: f64,
    arrows: Option<(String, f64)>,
}
/// Behind the number of stacks above the hotbar.
const STACKS: &[(char, &str)] = &[
    ('ᝐ', "Dominus"),
    ('⁑', "Hydra Strike"),
    ('҉', "Fervor"),
    ('⚶', "Hellfire"),
    ('Ѫ', "Vampire"),
];
impl Feature for Stats {
    fn id(&self) -> &'static str {
        "sky_stats"
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        let mut found = Vec::new();
        for (_, thing) in menu.all() {
            for (name, line) in [
                ("power", "Accessory Power: "),
                ("power", "Magical Power: "),
                ("tuning", "Selected Power: "),
            ] {
                if let Some(value) = thing.line(line) {
                    found.push((name, value.to_string()));
                }
            }
            if menu.title.ends_with("Thaumaturgy") && thing.name == "Stats Tuning" {
                let from = thing
                    .lore
                    .iter()
                    .position(|l| l.starts_with("Your tuning:"));
                let all: Vec<_> = from
                    .map_or(&[][..], |i| &thing.lore[i + 1..])
                    .iter()
                    .map(|l| l.trim())
                    .take_while(|l| l.starts_with('+'))
                    .collect();
                if !all.is_empty() {
                    found.push(("tunings", all.join(" ")));
                }
            }
        }
        for (name, value) in found {
            if c.kept()[name] != value {
                c.kept()[name] = value.into();
            }
        }
    }
    fn tick(&mut self, c: &mut Ctx) {
        self.power = text::num(c.kept()["power"].as_str().unwrap_or("")).unwrap_or(0.);
        // The arrow in the last place of the hotbar tells what the quiver has.
        let arrow = c.seen.bag.iter().flatten().find_map(|t| {
            let line = t.line("Active Arrow: ")?;
            let l = like(line, "* (*)")?;
            Some((l[0].to_string(), text::num(l[1])?))
        });
        if arrow.is_some() {
            self.arrows = arrow;
        }
        if let Some((kind, n)) = self.arrows.clone() {
            let least = c.num("arrows");
            if n < least && c.once("arrows", 300.) {
                c.alert(format!("Only {} {kind}s left", long(n)), WARN);
            }
        }
    }
    fn chat(&mut self, _: &mut Ctx, text: &str) {
        if let Some(l) = like(text, "QUIVER! You have run out of *s!") {
            self.arrows = Some((l[0].into(), 0.));
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        let seen = c.seen;
        let number = |name: &str| text::num(seen.line(name));
        if c.on("speed")
            && let Some(n) = number("Speed:")
        {
            row(out, "Speed", format!("{n:.0}%"));
        }
        let me = &seen.sky;
        if c.on("tough") && me.health > 0 {
            let all = f64::from(me.health) * (1. + f64::from(me.defense) / 100.);
            row(out, "Effective health", long(all));
        }
        if c.on("cold")
            && let Some(n) = number("Cold:").filter(|n| *n != 0.)
        {
            let n = n.abs();
            let tint = if n >= 75. {
                BAD_ROW
            } else if n >= 50. {
                WARN_ROW
            } else {
                None
            };
            tinted(out, tint, "Cold", format!("{n:.0}"));
        }
        if c.on("pressure") {
            let line = seen.line("Pressure:");
            let one = if line.is_empty() {
                seen.sign("❍").filter(|_| seen.bar.contains("Pressure"))
            } else {
                text::num(line)
            };
            if let Some(n) = one.filter(|n| *n > 0.) {
                let tint = if n >= 80. {
                    BAD_ROW
                } else if n >= 50. {
                    WARN_ROW
                } else {
                    None
                };
                tinted(out, tint, "Pressure", format!("{n:.0}%"));
            }
        }
        if c.on("wind")
            && let Some(i) = seen.board.iter().position(|l| l.trim() == "Wind Compass")
        {
            let line = seen.board.get(i + 1).map_or("", |l| l.trim());
            if !line.is_empty() {
                row(out, "Wind", line);
            }
        }
        for (setting, name, line) in [
            ("soulflow", "Soulflow", "Soulflow:"),
            ("bank", "Bank", "Bank:"),
            ("gems", "Gems", "Gems:"),
        ] {
            let value = seen.line(line).trim_matches(|c: char| !c.is_alphanumeric());
            if c.on(setting) && !value.is_empty() {
                row(out, name, value);
            }
        }
        if c.on("quiver")
            && let Some((kind, n)) = &self.arrows
        {
            tinted(out, (*n < 100.).then_some(live_warn()), kind, long(*n));
        }
        let kept = c.kept().clone();
        if c.on("power") && self.power > 0. {
            let stone = kept["tuning"].as_str().unwrap_or("");
            row(
                out,
                "Magical power",
                format!("{} {stone}", long(self.power)).trim(),
            );
        }
        if c.on("tunings")
            && let Some(all) = kept["tunings"].as_str()
        {
            row(out, "Tuning", all);
        }
        let mayor = &c.prices.election["mayor"];
        if c.on("mayor")
            && let Some(name) = mayor["name"].as_str()
        {
            row(out, "Mayor", name);
            if let Some(name) = mayor["minister"]["name"].as_str() {
                let perk = mayor["minister"]["perk"]["name"].as_str().unwrap_or("");
                row(
                    out,
                    "Minister",
                    format!("{name}, {perk}").trim_end_matches(", "),
                );
            }
        }
        if c.on("party") {
            for name in seen.part("Party:") {
                row(out, "", name);
            }
        }
        if c.on("stacks") {
            for (sign, name) in STACKS {
                if let Some(n) = seen.sign(&sign.to_string()) {
                    tinted(
                        out,
                        (n >= 10.).then_some(live_good()),
                        name,
                        format!("{n:.0}"),
                    );
                }
            }
        }
    }
}
fn live_warn() -> i32 {
    kestrel_plugins::live::WARN
}
fn live_good() -> i32 {
    kestrel_plugins::live::GOOD
}
#[cfg(test)]
mod tests {
    use crate::tests::*;
    use serde_json::json;

    #[test]
    fn defense_makes_health_last_longer() {
        let mut t = Try::new(&["sky_stats"]);
        t.set("sky_stats", "tough", json!(true));
        t.sky.seen().sky.health = 2000;
        t.sky.seen().sky.defense = 400;
        assert!(
            t.tick()
                .rows("sky_stats")
                .iter()
                .any(|l| l.contains("10,000"))
        );
    }
}
