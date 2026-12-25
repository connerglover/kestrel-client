//! Which of Kestrel's shaders a player uses, in the options file that the game and
//! the launcher share. A look is a preset of a shader pack, or the player's own.
use crate::own::CAMERA;
use serde_json::{Map, Value as Json};
use std::{fs, path::Path};

pub const SCHEMA: u64 = 2;
/// What a new player starts with.
pub const FIRST: (&str, &str) = ("classic", "fancy");
/// Kestrel's own shaders, by the names of their folders. No two have a preset of
/// the same name, so that name alone says which one it is.
pub const PACKS: [&str; 5] = ["competitive", "classic", "enhanced", "fantasy", "photoreal"];

/// The shader that one of Kestrel's presets belongs to, and its step from 1 to 4.
pub fn pack_of(preset: &str) -> Option<(&'static str, Option<u32>)> {
    if ["fast", "fancy"].contains(&preset) {
        return Some((FIRST.0, None));
    }
    let name = preset.trim_end_matches(|c: char| c.is_ascii_digit());
    let pack = PACKS.into_iter().find(|p| *p == name)?;
    Some((pack, preset[name.len()..].parse().ok()))
}
/// The preset to start one of Kestrel's shaders with.
pub fn usual(pack: &str) -> Option<&'static str> {
    Some(match pack {
        "competitive" => "competitive",
        "classic" => FIRST.1,
        "enhanced" => "enhanced2",
        "fantasy" => "fantasy2",
        "photoreal" => "photoreal2",
        _ => return None,
    })
}
/// Whether Minecraft's own picture is what a look shows.
pub fn plain(preset: &str) -> bool {
    matches!(pack_of(preset), Some(("competitive" | "classic", _)))
}
fn word(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}
/// What to call one of the presets.
pub fn name(preset: &str) -> String {
    match pack_of(preset) {
        Some((pack, Some(step))) => format!("{} {step}", word(pack)),
        Some((pack, None)) if pack != preset => format!("{} {preset}", word(pack)),
        _ => word(preset),
    }
}

fn text<'a>(all: &'a Map<String, Json>, key: &str) -> Option<&'a str> {
    all.get(key).and_then(Json::as_str)
}
/// The look in use: its id and what it is called.
pub fn now(all: &Map<String, Json>) -> (String, String) {
    let id = text(all, "preset").unwrap_or(FIRST.1);
    let own = all.get("own").and_then(Json::as_array);
    let own = own.into_iter().flatten().find(|o| o["id"] == *id);
    let label = own.and_then(|o| o["label"].as_str()).map(String::from);
    (id.into(), label.unwrap_or_else(|| name(id)))
}
/// Where the changes to a look wait while another one is in use.
pub fn key(pack: &str, look: &str) -> String {
    if pack_of(look).is_some() || look.starts_with("own-") {
        look.into()
    } else {
        format!("{pack}/{look}")
    }
}
/// Use another of Kestrel's presets. What the player changed about the look before
/// waits for its return, and the camera stays.
pub fn swap(all: &mut Map<String, Json>, look: &str) {
    let Some((pack, _)) = pack_of(look) else {
        return;
    };
    let before = text(all, "preset").unwrap_or(FIRST.1).to_string();
    if look == before {
        return;
    }
    let old = text(all, "pack").unwrap_or(FIRST.0).to_string();
    all.insert("pack".into(), pack.into());
    all.insert("preset".into(), look.into());
    let edits = all.get_mut("shader").and_then(Json::as_object_mut);
    let edits = edits.map(std::mem::take).unwrap_or_default();
    let (mut now, edits): (Map<_, _>, Map<_, _>) = edits
        .into_iter()
        .partition(|(id, _)| CAMERA.contains(&&**id));
    let mut part = |key: &str, change: &mut dyn FnMut(&mut Map<String, Json>)| {
        let part = all.entry(key).or_insert_with(|| Map::new().into());
        if let Some(part) = part.as_object_mut() {
            change(part);
        }
    };
    part("last", &mut |last| {
        last.insert(old.clone(), before.clone().into());
    });
    part("looks", &mut |looks| {
        if !edits.is_empty() {
            looks.insert(key(&old, &before), edits.clone().into());
        }
        if let Some(Json::Object(earlier)) = looks.remove(look) {
            now.extend(earlier);
        }
    });
    all.insert("shader".into(), now.into());
}

/// Bring options from before there were five shaders to what they are now. Leaves
/// newer ones alone.
pub fn renew(all: &mut Map<String, Json>) {
    if all.get("schema").and_then(Json::as_u64).unwrap_or(1) >= SCHEMA {
        return;
    }
    all.insert("schema".into(), SCHEMA.into());
    let theirs = text(all, "pack").unwrap_or_default().to_string();
    // The presets of someone else's pack keep their names.
    let new = |old: &str| -> String {
        match old {
            "original" | "" => FIRST.1,
            "potato" if theirs.is_empty() => "fast",
            "balanced" if theirs.is_empty() => "enhanced2",
            "cinematic" if theirs.is_empty() => "enhanced3",
            "photoreal" if theirs.is_empty() => "photoreal3",
            _ => old,
        }
        .into()
    };
    let pack = |look: &str| match pack_of(look) {
        Some((pack, _)) if theirs.is_empty() || look == FIRST.1 => pack.to_string(),
        _ if theirs.is_empty() => FIRST.0.into(),
        _ => theirs.clone(),
    };
    let preset = new(text(all, "preset").unwrap_or_default());
    let mut now = pack(&preset);
    for own in all
        .get_mut("own")
        .and_then(Json::as_array_mut)
        .into_iter()
        .flatten()
        .filter_map(Json::as_object_mut)
    {
        let from = new(text(own, "from").unwrap_or_default());
        let of = pack(&from);
        if text(own, "id") == Some(&preset) {
            now.clone_from(&of);
        }
        own.insert("from".into(), from.into());
        own.insert("pack".into(), of.into());
    }
    if let Some(Json::Object(looks)) = all.get_mut("looks") {
        let old = std::mem::take(looks);
        looks.extend(old.into_iter().map(|(look, values)| {
            let look = new(&look);
            (key(&pack(&look), &look), values)
        }));
    }
    all.insert("pack".into(), now.into());
    all.insert("preset".into(), preset.into());
}
/// Keep a copy of an options file that `renew` is about to change.
pub fn keep_old(path: &Path) -> std::io::Result<()> {
    let copy = path.with_extension("before-shaders.json");
    let Ok(bytes) = fs::read(path) else {
        return Ok(());
    };
    let Ok(all) = serde_json::from_slice::<Map<String, Json>>(&bytes) else {
        return Ok(());
    };
    let new = all.get("schema").and_then(Json::as_u64).unwrap_or(1) >= SCHEMA;
    if !new && !copy.exists() {
        fs::copy(path, copy)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn map(v: Json) -> Map<String, Json> {
        serde_json::from_value(v).unwrap()
    }
    #[test]
    fn older_looks_find_their_shader() {
        let mut all = map(json!({
            "schema": 1, "pack": "", "preset": "own-1", "shader": {"fov": 90, "fog": 1},
            "looks": {"original": {"fullbright": 1}, "balanced": {"fog": 0.2}, "photoreal": {}},
            "own": [{"id": "own-1", "label": "Mine", "from": "cinematic", "values": {"bloom": 1}}]
        }));
        renew(&mut all);
        assert_eq!(
            (&all["pack"], &all["preset"]),
            (&json!("enhanced"), &json!("own-1"))
        );
        assert_eq!(all["own"][0]["from"], "enhanced3");
        assert_eq!(all["own"][0]["values"], json!({"bloom": 1}));
        assert_eq!(
            all["looks"],
            json!({"fancy": {"fullbright": 1}, "enhanced2": {"fog": 0.2}, "photoreal3": {}})
        );
        assert_eq!(now(&all).1, "Mine");
        let once = all.clone();
        renew(&mut all);
        assert_eq!(all, once);

        // Somebody else's pack keeps the names of its presets.
        let mut all =
            map(json!({"pack": "tiny", "preset": "balanced", "looks": {"cinematic": {"a": 1}}}));
        renew(&mut all);
        assert_eq!(
            (&all["pack"], &all["preset"]),
            (&json!("tiny"), &json!("balanced"))
        );
        assert_eq!(all["looks"], json!({"tiny/cinematic": {"a": 1}}));
        let mut all = map(json!({"pack": "tiny", "preset": "original"}));
        renew(&mut all);
        assert_eq!(
            (&all["pack"], &all["preset"]),
            (&json!("classic"), &json!("fancy"))
        );
    }
    #[test]
    fn changes_wait_for_their_look() {
        let mut all = map(
            json!({"schema": 2, "pack": "enhanced", "preset": "enhanced2", "shader": {"fov": 90, "fog": 1}}),
        );
        swap(&mut all, "photoreal1");
        assert_eq!(
            (&all["pack"], &all["shader"]),
            (&json!("photoreal"), &json!({"fov": 90}))
        );
        assert_eq!(all["last"], json!({"enhanced": "enhanced2"}));
        swap(&mut all, "enhanced2");
        assert_eq!(all["shader"], json!({"fov": 90, "fog": 1}));
        swap(&mut all, "nonsense");
        assert_eq!(now(&all), ("enhanced2".into(), "Enhanced 2".into()));
        assert_eq!(
            (name("fast"), name("competitive")),
            ("Classic fast".into(), "Competitive".into())
        );
    }
    #[test]
    fn the_old_file_is_kept_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kestrel-options.json");
        keep_old(&path).unwrap();
        fs::write(&path, r#"{"schema":1}"#).unwrap();
        keep_old(&path).unwrap();
        fs::write(&path, r#"{"schema":1,"x":1}"#).unwrap();
        keep_old(&path).unwrap();
        let copy = dir.path().join("kestrel-options.before-shaders.json");
        assert_eq!(fs::read_to_string(copy).unwrap(), r#"{"schema":1}"#);
    }
}
