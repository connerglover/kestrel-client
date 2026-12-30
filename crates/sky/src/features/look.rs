//! The player's own items look as they like. Nobody else sees it.
use super::pre::*;

pub struct Looks;
const PATTERNS: [&str; 18] = [
    "sentry",
    "vex",
    "wild",
    "coast",
    "dune",
    "wayfinder",
    "raiser",
    "shaper",
    "host",
    "ward",
    "silence",
    "tide",
    "snout",
    "rib",
    "eye",
    "spire",
    "flow",
    "bolt",
];
const MATERIALS: [&str; 11] = [
    "quartz",
    "iron",
    "netherite",
    "redstone",
    "copper",
    "gold",
    "emerald",
    "diamond",
    "lapis",
    "amethyst",
    "resin",
];
/// Such as `silence gold`, in any order.
fn trim(text: &str) -> Option<(&'static str, &'static str)> {
    let find = |all: &[&'static str]| {
        let mut words = text.split_whitespace();
        words.find_map(|w| all.iter().copied().find(|a| a.eq_ignore_ascii_case(w)))
    };
    Some((find(&PATTERNS)?, find(&MATERIALS)?))
}
fn held(c: &Ctx) -> Option<(String, String)> {
    let t = c.seen.held()?;
    (!t.uuid().is_empty()).then(|| (t.uuid().to_string(), t.name.clone()))
}
impl Feature for Looks {
    fn id(&self) -> &'static str {
        "sky_look"
    }
    fn tick(&mut self, c: &mut Ctx) {
        let all = c.room("looks").clone();
        for (id, one) in all {
            let word = |name: &str| one[name].as_str().unwrap_or("").to_string();
            let look = Look {
                name: word("name"),
                color: one["color"].as_u64().map(|n| n as u32),
                kind: word("kind"),
                skin: word("skin"),
                shines: one["shines"].as_bool(),
                trim: trim(&word("trim")),
            };
            c.look(id, look);
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        let count = c.room("looks").len();
        let Some((id, name)) = held(c) else {
            nothing(
                out,
                "Hold the item you want to change. Items that stack can't be changed.",
            );
            if count > 0 {
                row(out, "Items you changed", count);
            }
            return;
        };
        let now = c.room("looks").get(&id).cloned().unwrap_or_default();
        row(out, "In your hand", name);
        field(out, "Another name", "Name");
        field(
            out,
            "Looks like, such as diamond_sword or Necron's Helmet",
            "Picture",
        );
        field(out, "Color of leather, such as #3366ff", "Color");
        field(out, "Armor trim, such as silence gold", "Trim");
        button(
            out,
            if now["shines"] == true {
                "Don't shine"
            } else {
                "Shine"
            },
        );
        if !now.is_null() {
            button(out, "As it was");
        }
    }
    fn press(&mut self, c: &mut Ctx, button: &str, typed: &str) {
        let Some((id, _)) = held(c) else {
            return;
        };
        if button == "As it was" {
            c.room("looks").remove(&id);
            return;
        }
        let typed = typed.trim();
        let (part, value): (_, Value) = match button {
            "Name" => ("name", typed.chars().take(80).collect::<String>().into()),
            // One of SkyBlock's own items can be a head with a picture.
            "Picture" if c.facts.find(typed).is_some() => {
                let one = { c.facts.find(typed) }.and_then(|id| c.facts.item(id));
                let (mut kind, skin) = one
                    .map(|i| (i.kind.clone(), i.skin.clone()))
                    .unwrap_or_default();
                if !skin.is_empty() {
                    kind = "player_head".into();
                }
                let looks = c.room("looks").entry(id).or_insert_with(|| json!({}));
                (looks["kind"], looks["skin"]) = (kind.into(), skin.into());
                return;
            }
            "Picture" => {
                if let Some(one) = c.room("looks").get_mut(&id) {
                    one["skin"] = "".into();
                }
                let kind = typed.to_lowercase().replace(' ', "_");
                let kind = kind.trim_start_matches("minecraft:");
                if !kind.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    return;
                }
                ("kind", kind.into())
            }
            "Color" => match u32::from_str_radix(typed.trim_start_matches('#'), 16) {
                Ok(n) if n <= 0xff_ffff => ("color", n.into()),
                _ if typed.is_empty() => ("color", Value::Null),
                _ => {
                    c.say("A color is written like #3366ff.");
                    return;
                }
            },
            "Trim" if typed.is_empty() || trim(typed).is_some() => ("trim", typed.into()),
            "Trim" => {
                c.say("A trim is a pattern and a material, such as silence gold.");
                return;
            }
            "Shine" => ("shines", true.into()),
            "Don't shine" => ("shines", false.into()),
            _ => return,
        };
        let one = c.room("looks").entry(id).or_insert_with(|| json!({}));
        one[part] = value;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;

    #[test]
    fn an_item_gets_another_look() {
        let mut t = Try::new(&["sky_look"]);
        t.sky.seen().bag = vec![Some(std::sync::Arc::new(thing(
            "Sword",
            json!({"id": "SWORD", "uuid": "u"}),
            &[],
        )))];
        t.sky.press("sky_look", "Name", "Biter");
        t.sky.press("sky_look", "Color", "#0000ff");
        t.sky.press("sky_look", "Picture", "../secret");
        t.sky.press("sky_look", "Trim", "Gold silence");
        t.sky.press("sky_look", "Trim", "nothing");
        t.tick();
        let want = Look {
            name: "Biter".into(),
            color: Some(255),
            trim: Some(("silence", "gold")),
            ..Look::default()
        };
        assert_eq!(t.sky.shown().looks["u"], want);
        let hat = crate::facts::Item {
            kind: "skull".into(),
            skin: "abc".into(),
            ..Default::default()
        };
        t.sky.facts.items.insert("HAT".into(), hat);
        t.sky.facts.names.insert("old hat".into(), "HAT".into());
        t.sky.press("sky_look", "Picture", "Old Hat");
        t.tick();
        let look = &t.sky.shown().looks["u"];
        assert_eq!((&*look.kind, &*look.skin), ("player_head", "abc"));
        t.sky.press("sky_look", "Picture", "Diamond sword");
        t.tick();
        let look = &t.sky.shown().looks["u"];
        assert_eq!((&*look.kind, &*look.skin), ("diamond_sword", ""));
        t.sky.press("sky_look", "As it was", "");
        assert!(t.tick().sky.shown().looks.is_empty());
    }
}
