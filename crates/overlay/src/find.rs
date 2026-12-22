//! The menu's search. It ranks pages, settings, worlds, servers and keys.
use kestrel_interface::Value;

const SHOWN: usize = 40;
/// Words that say nothing about what someone is looking for.
const FILLER: &[&str] = &[
    "a",
    "an",
    "the",
    "my",
    "is",
    "are",
    "it",
    "its",
    "i",
    "to",
    "too",
    "in",
    "on",
    "of",
    "so",
    "and",
    "or",
    "for",
    "with",
    "me",
    "make",
    "makes",
    "want",
    "how",
    "do",
    "does",
    "can",
    "game",
    "minecraft",
    "please",
    "very",
    "more",
    "less",
    "turn",
    "change",
    "set",
    "keeps",
    "keep",
];
/// A page's id, its name, and other words people use for it.
const PAGES: &[(&str, &str, &str)] = &[
    ("worlds", "Worlds", "singleplayer create new seed saves"),
    ("servers", "Servers", "multiplayer join address"),
    ("here", "This world", "seed lan difficulty rules"),
    (
        "look",
        "Look",
        "freezing freezes freeze stutter graphics shaders slow lag laggy performance fps faster preset",
    ),
    ("display", "Display", "video graphics"),
    ("controls", "Controls", "keys keybinds bindings mouse"),
    (
        "sound",
        "Sound",
        "volume quiet quieter loud louder mute audio",
    ),
    ("chat", "Chat", "messages"),
    ("player", "Player", "skin cape character"),
    ("packs", "Resource packs", "textures texture pack"),
    ("general", "General", "language reset"),
    ("plugins", "Plugins", "mods addons modules hud overlay"),
];

fn words(text: &str) -> Vec<String> {
    let text = text.to_lowercase();
    let parts = text.split(|c: char| !c.is_alphanumeric() && c != '\'');
    parts.filter(|w| !w.is_empty()).map(Into::into).collect()
}

/// How far `text` is from the search. Nothing when no word matches.
fn miss(query: &[String], text: &str) -> Option<usize> {
    let text = words(text);
    let near = query
        .iter()
        .filter(|q| text.iter().any(|w| w.starts_with(&***q)));
    let near = near.count();
    let same = query.iter().filter(|q| text.contains(q)).count();
    (near > 0).then_some((query.len() - near) * 10 + query.len() - same)
}

/// Everything the search can look through.
pub struct Places<'a> {
    pub options: &'a Value,
    pub shader: &'a Value,
    pub worlds: &'a Value,
    pub servers: &'a Value,
    pub keys: &'a Value,
    pub plugins: &'a Value,
    /// No world is open, so worlds and servers can be started.
    pub home: bool,
}

pub fn find(query: &str, all: &Places) -> Value {
    let mut query = words(query);
    query.retain(|w| !FILLER.contains(&&**w));
    let mut found: Vec<(usize, Value)> = Vec::new();
    let mut add = |text: String, kind: &str, title: &str, note: String, item: &Value| {
        if let Some(miss) = miss(&query, &text) {
            let hit = Value::map([
                ("kind", kind.into()),
                ("title", title.into()),
                ("note", note.as_str().into()),
                ("item", item.clone()),
            ]);
            found.push((miss, hit));
        }
    };
    let name = |v: &Value, field: &str| v.field(field).text().to_string();
    if all.home {
        for w in all.worlds.list() {
            let title = name(w, "name");
            add(format!("{title} world"), "world", &title, "World".into(), w);
        }
        for s in all.servers.list() {
            let title = name(s, "name");
            let text = format!("{title} server {}", s.field("address").text());
            add(text, "server", &title, "Server".into(), s);
        }
        let text = "create new world seed superflat amplified".into();
        let note = "Choose its type, seed and rules".into();
        add(text, "create", "Create a world", note, &Value::Null);
    }
    for (id, title, text) in PAGES {
        let here = match *id {
            "worlds" | "servers" => all.home,
            "here" => !all.home,
            _ => true,
        };
        if here {
            let text = format!("{title} {text}");
            add(text, "page", title, "Page".into(), &(*id).into());
        }
    }
    for look in all.shader.field("presets").list() {
        let title = name(look, "label");
        let more = match &*look.field("id").text() {
            "potato" => "lag laggy slow freezing freezes freeze stutter performance fps faster",
            "competitive" => "pvp fullbright",
            _ => "",
        };
        let text = format!("{title} look preset {more}");
        add(text, "look", &title, "Look".into(), look);
    }
    let pages = all.shader.field("pages");
    let pages = pages.list().iter().map(|p| ("Look, ", p));
    for (before, page) in pages.chain(all.options.list().iter().map(|p| ("", p))) {
        let place = match &*page.field("id").text() {
            "display_old" => "Display".into(),
            "sound_mix" => "Sound".into(),
            "general" | "general_game" => "General".into(),
            _ => name(page, "label"),
        };
        for c in page.field("controls").list() {
            let title = name(c, "label");
            let sound = if place == "Sound" { "volume mute" } else { "" };
            let text = format!("{title} {before}{place} {sound} {}", c.field("find").text());
            add(text, "control", &title, format!("{before}{place}"), c);
        }
    }
    for group in all.keys.list() {
        for key in group.field("keys").list() {
            let title = name(key, "label");
            let text = format!("{title} key controls {}", group.field("label").text());
            add(text, "key", &title, "Controls".into(), key);
        }
    }
    for plugin in all.plugins.list() {
        let title = name(plugin, "name");
        let text = format!("{title} plugin mod {}", name(plugin, "note"));
        add(text, "plugin", &title, "Plugins".into(), plugin);
        for c in plugin.field("settings").list() {
            let label = name(c, "label");
            let place = format!("Plugins, {title}");
            add(format!("{title} {label}"), "control", &label, place, c);
        }
    }
    found.sort_by_key(|f| f.0);
    // Keep the results that miss as few words as the best one.
    let best = found.first().map_or(0, |f| f.0 / 10);
    let kept = found.into_iter().filter(|f| f.0 / 10 == best);
    kept.take(SHOWN).map(|f| f.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_questions_find_the_right_place() {
        let control =
            |label: &str, find: &str| Value::map([("label", label.into()), ("find", find.into())]);
        let page = Value::map([
            ("id", "sound".into()),
            ("label", "Sound".into()),
            ("controls", [control("Music", "")].into_iter().collect()),
        ]);
        let options: Value = [page].into_iter().collect();
        let world = Value::map([("name", "Skyreach".into())]);
        let worlds: Value = [world].into_iter().collect();
        let none = Value::Null;
        let mut all = Places {
            options: &options,
            shader: &none,
            worlds: &worlds,
            servers: &none,
            keys: &none,
            plugins: &none,
            home: true,
        };
        let titles = |all: &Places, q: &str| -> Vec<String> {
            let found = find(q, all);
            let list = found.list().iter();
            list.map(|f| f.field("title").text().to_string()).collect()
        };
        assert_eq!(titles(&all, "my game keeps freezing"), ["Look"]);
        assert_eq!(titles(&all, "MUSIC volume"), ["Music"]);
        assert_eq!(titles(&all, "sky"), ["Skyreach"]);
        assert!(titles(&all, "seed").contains(&"Create a world".to_string()));
        assert!(titles(&all, "the").is_empty() && titles(&all, "xyzzy").is_empty());
        all.home = false;
        assert!(titles(&all, "sky").is_empty());
    }
}
