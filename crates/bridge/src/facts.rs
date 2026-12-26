//! Arranges what the F3 screen says, by the settings in plugins/client/debug.rs.
use kestrel_plugins::{About, Kind};
use serde_json::{Map, Value as Json, json};

const YES: &str = "#55ff55";
const FAIR: &str = "#ffff55";
const NO: &str = "#ff5555";

/// The number that a text starts with, or 0.
fn number(text: &str) -> f64 {
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.');
    text[..end.unwrap_or(text.len())].parse().unwrap_or(0.)
}

/// One line, as `runs` and also in its two halves, so that a theme can translate the name.
fn line(name: &str, tint: &Json, value: Vec<Json>) -> Json {
    let mut runs = vec![json!({"text": format!("{name}: "), "color": tint})];
    runs.extend(value.iter().cloned());
    json!({"runs": runs, "wide": 1, "name": name, "tint": tint, "value": value})
}

/// Put the add-on's `facts` in groups on both sides, and take away what covers them. `own` is
/// what only Kestrel knows. A fact has the id of the switch that shows it.
pub fn arrange(
    game: &mut Json,
    about: &About,
    set: &dyn Fn(&str) -> Json,
    own: Vec<(&str, String)>,
) {
    let Some(Json::Object(mut facts)) = game["debug"]
        .as_object_mut()
        .and_then(|d| d.remove("facts"))
    else {
        return;
    };
    if let Some(all) = game.as_object_mut() {
        for (setting, part) in [("hide_board", "board"), ("hide_boss", "boss")] {
            if set(setting) == true {
                all.remove(part);
            }
        }
    }
    if set("lines") != "In groups" {
        return;
    }
    facts.extend(
        own.into_iter()
            .map(|(id, text)| (id.to_string(), text.into())),
    );
    let ids = about
        .settings
        .iter()
        .filter_map(|s| s.id.strip_suffix("_side"));
    let mut groups: Vec<_> = ids
        .map(|id| (set(&format!("{id}_place")).as_f64().unwrap_or(0.), id))
        .collect();
    // Groups with the same place stay in their usual order.
    groups.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for (_, id) in groups {
        let side = match set(&format!("{id}_side")).as_str() {
            Some("Left") => &mut left,
            Some("Right") => &mut right,
            _ => continue,
        };
        let lines = group(id, about, set, &facts);
        if !lines.is_empty() && !side.is_empty() && set("spaces") == true {
            side.push(json!({"runs": [], "wide": 0}));
        }
        side.extend(lines);
    }
    game["debug"]["left"] = left.into();
    game["debug"]["right"] = right.into();
}

fn group(
    id: &str,
    about: &About,
    set: &dyn Fn(&str) -> Json,
    facts: &Map<String, Json>,
) -> Vec<Json> {
    let tint = set(&format!("{id}_label"));
    let usual = set(&format!("{id}_value"));
    let mut lines = Vec::new();
    let switches = about.settings.iter().filter(|s| s.kind == Kind::Toggle);
    for s in switches.filter(|s| s.id.starts_with(id) && set(&s.id) == true) {
        let one = |value: &Json| match value {
            Json::Bool(true) => vec![json!({"text": "Yes", "color": YES})],
            Json::Bool(false) => vec![json!({"text": "No", "color": NO})],
            Json::Array(three) => {
                let axis = |(n, name): (&Json, &str)| {
                    let own = set(&format!("{id}_{name}"));
                    let color = if own.is_string() { &own } else { &usual };
                    let gap = if name == "x" { "" } else { " " };
                    json!({"text": format!("{gap}{}", n.as_str().unwrap_or_default()), "color": color})
                };
                three.iter().zip(["x", "y", "z"]).map(axis).collect()
            }
            _ => {
                let text = value.as_str().unwrap_or_default();
                let n = number(text);
                let color = match &*s.id {
                    "fps_now" | "fps_low" if set("fps_shades") == true => set(match n {
                        60.0.. => "fps_good",
                        30.0.. => "fps_fair",
                        _ => "fps_poor",
                    }),
                    "sys_memory" if set("sys_shades") == true => match n {
                        90.0.. => NO,
                        70.0.. => FAIR,
                        _ => YES,
                    }
                    .into(),
                    _ => usual.clone(),
                };
                vec![json!({"text": text, "color": color})]
            }
        };
        match facts.get(&s.id) {
            // What a block is set to, each with the name that the game has for it.
            Some(Json::Object(states)) => {
                lines.extend(states.iter().map(|(name, v)| line(name, &tint, one(v))));
            }
            Some(value) => lines.push(line(&s.label, &tint, one(value))),
            None => {}
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, path::Path};

    fn about() -> About {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let source = std::fs::read_to_string(root.join("plugins/client/debug.rs")).unwrap();
        let text = source.split("r##\"").nth(1).unwrap();
        serde_json::from_str(text.split("\"##").next().unwrap()).unwrap()
    }
    fn said(side: &Json) -> Vec<String> {
        let one = |l: &Json| {
            let runs = l["runs"].as_array().unwrap().iter();
            runs.map(|r| r["text"].as_str().unwrap()).collect()
        };
        side.as_array().unwrap().iter().map(one).collect()
    }

    #[test]
    fn groups_follow_their_settings() {
        let about = about();
        let run = |changed: &[(&str, Json)]| {
            let changed: BTreeMap<_, _> = changed.iter().cloned().collect();
            let set = |id: &str| {
                let usual = || about.setting(id).map_or(Json::Null, |s| s.default.clone());
                changed.get(id).cloned().unwrap_or_else(usual)
            };
            let mut game = json!({"board": 1, "boss": 1, "debug": {"left": ["old"], "right": [], "facts": {
                "fps_now": "42 FPS", "pos_block": ["-3", "64", "9"], "pos_speed": "1.00 blocks/s",
                "sys_memory": "93%, 930 of 1000 MB", "aim_name": "minecraft:lever",
                "aim_states": {"facing": "up", "powered": false}}}});
            arrange(
                &mut game,
                &about,
                &set,
                vec![("gfx_shader", "Enhanced".into())],
            );
            assert!(game["debug"].get("facts").is_none());
            game
        };
        let usual = run(&[]);
        assert!(usual.get("board").is_none() && usual.get("boss").is_none());
        let left = &usual["debug"]["left"];
        let lines = [
            "Frame rate: 42 FPS",
            "",
            "Shader: Enhanced",
            "",
            "Block: -3 64 9",
        ];
        assert_eq!(said(left), lines);
        assert_eq!(left[0]["value"][0]["color"], FAIR);
        assert_eq!(left[4]["value"][1]["color"], "#55ff55");
        let right = &usual["debug"]["right"];
        let lines = [
            "Memory: 93%, 930 of 1000 MB",
            "",
            "Name: minecraft:lever",
            "facing: up",
            "powered: No",
        ];
        assert_eq!(said(right), lines);
        assert_eq!(right[0]["value"][0]["color"], NO);

        let other = run(&[
            ("hide_board", false.into()),
            ("spaces", false.into()),
            ("pos_place", 1.into()),
            ("pos_x", "#010203".into()),
            ("fps_now", false.into()),
            ("gfx_side", "Right".into()),
            ("aim_side", "Hidden".into()),
        ]);
        assert_eq!(other["board"], 1);
        assert_eq!(said(&other["debug"]["left"]), ["Block: -3 64 9"]);
        assert_eq!(other["debug"]["left"][0]["value"][0]["color"], "#010203");
        assert_eq!(said(&other["debug"]["right"])[0], "Shader: Enhanced");
        assert_eq!(said(&other["debug"]["right"]).len(), 2);

        let first = run(&[("pos_place", 1.into())]);
        assert_eq!(said(&first["debug"]["left"])[0], "Block: -3 64 9");
        let plain = run(&[("lines", "Minecraft's own".into())]);
        assert_eq!(plain["debug"]["left"], json!(["old"]));
    }

    /// Every switch for a line needs something that fills it.
    #[test]
    fn every_line_has_a_source() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |f: &str| std::fs::read_to_string(root.join(f)).unwrap();
        let all = read("mod/src/kestrel/Facts.java")
            + &read("crates/bridge/src/host.rs")
            + &read("crates/bridge/src/speed.rs");
        let about = about();
        let groups: Vec<_> = { about.settings.iter() }
            .filter_map(|s| s.id.strip_suffix("_side"))
            .collect();
        assert_eq!(groups.len(), about.setting("group").unwrap().choices.len());
        for s in about.settings.iter().filter(|s| s.kind == Kind::Toggle) {
            let line =
                s.id.split_once('_')
                    .is_some_and(|(g, _)| groups.contains(&g));
            let other = ["fps_shades", "sys_shades", "sys_half"].contains(&&*s.id);
            assert!(
                !line || other || all.contains(&format!("\"{}\"", s.id)),
                "{}",
                s.id
            );
        }
    }
}
