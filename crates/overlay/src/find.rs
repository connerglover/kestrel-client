//! The menu's search. It ranks pages, settings, worlds, servers and keys.
use kestrel_interface::{Value, Words};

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
        "View",
        "look graphics video display preset camera freezing freezes freeze stutter shaders slow lag laggy performance fps faster",
    ),
    ("world", "World", "render distance weather time particles"),
    (
        "speed",
        "Speed",
        "video display screen measure performance fps lag laggy slow faster stutter frames recommended",
    ),
    (
        "pad",
        "Controller",
        "gamepad joystick xbox playstation sticks buttons",
    ),
    ("controls", "Controls", "keys keybinds bindings mouse"),
    (
        "sound",
        "Sound",
        "volume quiet quieter loud louder mute audio",
    ),
    ("chat", "Chat", "messages"),
    ("player", "Skin", "player cape character sleeves"),
    ("packs", "Resource packs", "textures texture pack"),
    (
        "general",
        "Menus",
        "general language reset theme style familiar edit menus",
    ),
    (
        "access",
        "Accessibility",
        "narrator voice colorblind blind vision disability",
    ),
    ("plugins", "Every plugin", "mods addons modules"),
    (
        "profile",
        "Profiles",
        "switch profile backup restore account rename duplicate",
    ),
    (
        "hud",
        "HUD",
        "mods plugins overlay arrange edit move scale size",
    ),
    (
        "theme",
        "Theme of the HUD",
        "style color colour font letters corners border background",
    ),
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
    /// The launcher's profiles are here.
    pub profiles: bool,
    /// The language that the player sees, to search in it as well as in English.
    pub language: Option<&'a Words>,
}

/// The page where a group of settings is, by the name the menu gives it.
fn place(page: &Value) -> String {
    match &*page.field("id").text() {
        "sound_mix" | "sound_home" => "Sound".into(),
        "home" | "general_game" => "Menus".into(),
        "pad_buttons" | "pad_motion" | "pad_shake" | "pad_screen" | "pad_wheel" => {
            "Controller".into()
        }
        "access_color" | "access_voice" => "Accessibility".into(),
        _ => page.field("label").text().to_string(),
    }
}

/// Settings and plugins by their ids, for the quick menu. What isn't there
/// right now is left out.
pub fn pick(ids: &[String], all: &Places) -> Value {
    let hit = |kind: &str, title: &str, note: String, item: &Value| {
        Value::map([
            ("kind", kind.into()),
            ("title", item.field(title).text().as_ref().into()),
            ("note", note.as_str().into()),
            ("item", item.clone()),
        ])
    };
    let same = |v: &Value, id: &str| *v.field("id").text() == *id;
    let one = |id: &String| {
        let pages = all.shader.field("pages");
        let pages = pages.list().iter().map(|p| ("View, ", p));
        for (before, page) in pages.chain(all.options.list().iter().map(|p| ("", p))) {
            let controls = page.field("controls");
            if let Some(c) = controls.list().iter().find(|c| same(c, id)) {
                let note = format!("{before}{}", place(page));
                return Some(hit("control", "label", note, c));
            }
        }
        let rest = id.strip_prefix("plugin.")?;
        let (name, setting) = rest.split_once('.').unwrap_or((rest, ""));
        let plugin = all.plugins.list().iter().find(|p| same(p, name))?;
        if setting.is_empty() {
            return Some(hit("plugin", "name", "Plugin".into(), plugin));
        }
        let settings = plugin.field("settings");
        let c = settings.list().iter().find(|c| same(c, id))?;
        Some(hit(
            "control",
            "label",
            plugin.field("name").text().to_string(),
            c,
        ))
    };
    ids.iter().filter_map(one).collect()
}

pub fn find(query: &str, all: &Places) -> Value {
    let mut query = words(query);
    query.retain(|w| !FILLER.contains(&&**w));
    let mut found: Vec<(usize, Value)> = Vec::new();
    let mut add = |text: String, kind: &str, title: &str, note: String, item: &Value| {
        let own = all
            .language
            .map(|l| l.say(&title.into()))
            .unwrap_or_default();
        if let Some(miss) = miss(&query, &format!("{text} {own}")) {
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
            "profile" => all.profiles,
            _ => true,
        };
        if here {
            let text = format!("{title} {text}");
            add(text, "page", title, "Page".into(), &(*id).into());
        }
    }
    for pack in all.shader.field("packs").list() {
        let title = name(pack, "label");
        let more = match &*pack.field("id").text() {
            "competitive" => "pvp fullbright lag laggy slow freezing freeze stutter fps faster",
            "classic" => "original vanilla minecraft lag slow performance fps faster",
            "photoreal" => "realistic real",
            _ => "",
        };
        let text = format!("{title} shader look preset {more}");
        add(text, "look", &title, "Shader".into(), pack);
    }
    let pages = all.shader.field("pages");
    let pages = pages.list().iter().map(|p| ("View, ", p));
    for (before, page) in pages.chain(all.options.list().iter().map(|p| ("", p))) {
        let place = place(page);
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
        let text = format!(
            "{title} plugin mod {} {}",
            name(plugin, "note"),
            name(plugin, "words")
        );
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
            profiles: false,
            language: None,
        };
        let titles = |all: &Places, q: &str| -> Vec<String> {
            let found = find(q, all);
            let list = found.list().iter();
            list.map(|f| f.field("title").text().to_string()).collect()
        };
        assert_eq!(titles(&all, "my game keeps freezing"), ["View"]);
        assert_eq!(titles(&all, "MUSIC volume"), ["Music"]);
        assert_eq!(titles(&all, "sky"), ["Skyreach"]);
        assert!(titles(&all, "seed").contains(&"Create a world".to_string()));
        assert!(titles(&all, "the").is_empty() && titles(&all, "xyzzy").is_empty());
        let german = Words::of("de");
        all.language = german.as_deref();
        assert_eq!(titles(&all, "Bedienungshilfen"), ["Accessibility"]);
        assert_eq!(titles(&all, "music"), ["Music"]);
        all.home = false;
        assert!(titles(&all, "sky").is_empty());
        assert!(titles(&all, "profile").is_empty());
        all.profiles = true;
        assert_eq!(titles(&all, "switch profile"), ["Profiles"]);

        let named = |id: &str| Value::map([("id", id.into()), ("label", "Size".into())]);
        let page = Value::map([
            ("label", "Display".into()),
            ("controls", [named("gui")].into_iter().collect()),
        ]);
        let plugin = Value::map([
            ("id", "fps".into()),
            ("name", "Frames".into()),
            ("words", "performance media".into()),
            ("settings", [named("plugin.fps.size")].into_iter().collect()),
        ]);
        let (options, plugins) = ([page].into_iter().collect(), [plugin].into_iter().collect());
        all.options = &options;
        all.plugins = &plugins;
        assert_eq!(titles(&all, "media"), ["Frames"], "By another name");
        let ids = [
            "plugin.fps.size",
            "gone",
            "plugin.gone",
            "gui",
            "plugin.fps",
        ];
        let picked = pick(&ids.map(String::from), &all);
        let shown = picked.list().iter();
        let shown: Vec<_> = shown
            .map(|h| ["kind", "title", "note"].map(|f| h.field(f).text().to_string()))
            .collect();
        assert_eq!(
            shown,
            [
                ["control", "Size", "Frames"],
                ["control", "Size", "Display"],
                ["plugin", "Frames", "Plugin"]
            ]
        );
    }
}
