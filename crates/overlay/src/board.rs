//! The keyboard and mouse with what every key does, for the page about controls.
use kestrel_interface::Value;
use kestrel_plugins::panel::key_name;

/// The keys of an American keyboard, row by row: the game's number for a key
/// and how wide it is. A number of 0 is a gap.
const ROWS: [&[(i32, f64)]; 6] = [
    &[
        (1, 1.),
        (0, 1.),
        (59, 1.),
        (60, 1.),
        (61, 1.),
        (62, 1.),
        (0, 0.5),
        (63, 1.),
        (64, 1.),
        (65, 1.),
        (66, 1.),
        (0, 0.5),
        (67, 1.),
        (68, 1.),
        (87, 1.),
        (88, 1.),
    ],
    &[
        (41, 1.),
        (2, 1.),
        (3, 1.),
        (4, 1.),
        (5, 1.),
        (6, 1.),
        (7, 1.),
        (8, 1.),
        (9, 1.),
        (10, 1.),
        (11, 1.),
        (12, 1.),
        (13, 1.),
        (14, 2.),
        (0, 0.25),
        (210, 1.),
        (199, 1.),
        (201, 1.),
    ],
    &[
        (15, 1.5),
        (16, 1.),
        (17, 1.),
        (18, 1.),
        (19, 1.),
        (20, 1.),
        (21, 1.),
        (22, 1.),
        (23, 1.),
        (24, 1.),
        (25, 1.),
        (26, 1.),
        (27, 1.),
        (43, 1.5),
        (0, 0.25),
        (211, 1.),
        (207, 1.),
        (209, 1.),
    ],
    &[
        (58, 1.75),
        (30, 1.),
        (31, 1.),
        (32, 1.),
        (33, 1.),
        (34, 1.),
        (35, 1.),
        (36, 1.),
        (37, 1.),
        (38, 1.),
        (39, 1.),
        (40, 1.),
        (28, 2.25),
    ],
    &[
        (42, 2.25),
        (44, 1.),
        (45, 1.),
        (46, 1.),
        (47, 1.),
        (48, 1.),
        (49, 1.),
        (50, 1.),
        (51, 1.),
        (52, 1.),
        (53, 1.),
        (54, 2.75),
        (0, 1.25),
        (200, 1.),
    ],
    &[
        (29, 1.5),
        (0, 1.25),
        (56, 1.25),
        (57, 6.25),
        (184, 1.25),
        (0, 1.25),
        (0, 0.75),
        (157, 1.5),
        (0, 0.25),
        (203, 1.),
        (208, 1.),
        (205, 1.),
    ],
];
/// Left, right, middle and the two at the side.
const MOUSE: [i32; 5] = [-100, -99, -98, -97, -96];
/// What Minecraft doesn't let anyone change.
const FIXED: &[(i32, &str)] = &[(1, "Menu"), (59, "Hide HUD"), (61, "Debug info")];

fn short(code: i32) -> String {
    let name = match code {
        -100 => "Left",
        -99 => "Right",
        -98 => "Mid",
        -97 => "4",
        -96 => "5",
        1 => "Esc",
        14 => "Back",
        29 | 157 => "Ctrl",
        42 | 54 => "Shift",
        56 | 184 => "Alt",
        58 => "Caps",
        199 => "Home",
        201 => "PgUp",
        209 => "PgDn",
        210 => "Ins",
        211 => "Del",
        _ => return key_name(code),
    };
    name.into()
}

/// Minecraft's longer names, for the little room on a key. Other languages
/// keep theirs.
fn brief(label: &str) -> &str {
    match label {
        "Walk Forwards" => "Forward",
        "Walk Backwards" => "Back",
        "Strafe Left" => "Left",
        "Strafe Right" => "Right",
        "Inventory" => "Items",
        "Take Screenshot" => "Picture",
        "Toggle Perspective" => "View",
        "Toggle Fullscreen" => "Full screen",
        "Open Command" => "Type /",
        "Attack/Destroy" => "Attack",
        "Use Item/Place Block" => "Use",
        _ => label,
    }
}

struct Use {
    code: i32,
    id: String,
    label: String,
    group: String,
    key: String,
    changed: bool,
    twin: String,
}

/// Every key of the game and of plugins that are on, in one list.
pub fn flat(keys: &Value, plugins: &Value) -> Value {
    let all = uses(keys, plugins).into_iter().map(|u| {
        Value::map([
            ("id", u.id.as_str().into()),
            ("label", u.label.as_str().into()),
            ("group", u.group.as_str().into()),
            ("code", f64::from(u.code).into()),
        ])
    });
    all.collect()
}

fn uses(keys: &Value, plugins: &Value) -> Vec<Use> {
    let mut all = Vec::new();
    for group in keys.list() {
        for key in group.field("keys").list() {
            all.push(Use {
                code: key.field("code").num().unwrap_or(0.) as i32,
                id: key.field("id").text().to_string(),
                label: key.field("label").text().to_string(),
                group: group.field("label").text().to_string(),
                key: key.field("key").text().to_string(),
                changed: key.field("changed").truthy(),
                twin: String::new(),
            });
        }
    }
    for plugin in plugins.list().iter().filter(|p| p.field("on").truthy()) {
        let name = plugin.field("name").text().to_string();
        let settings = plugin.field("settings");
        let of = settings
            .list()
            .iter()
            .filter(|s| &*s.field("kind").text() == "key");
        for key in of {
            let label = key.field("label").text();
            all.push(Use {
                code: key.field("code").num().unwrap_or(0.) as i32,
                id: key.field("id").text().to_string(),
                label: if &*label == "Key" {
                    name.clone()
                } else {
                    format!("{name}, {label}")
                },
                group: "Plugins".into(),
                key: key.field("text").text().to_string(),
                changed: key.field("changed").truthy(),
                twin: String::new(),
            });
        }
    }
    let known: Vec<_> = all.iter().map(|u| (u.code, u.label.clone())).collect();
    for (i, one) in all.iter_mut().enumerate().filter(|(_, u)| u.code != 0) {
        let others = known
            .iter()
            .enumerate()
            .filter(|(n, k)| *n != i && k.0 == one.code);
        one.twin = others
            .map(|(_, k)| k.1.as_str())
            .collect::<Vec<_>>()
            .join(", ");
    }
    all
}
fn cap(code: i32, at: f64, wide: f64, all: &[Use]) -> Value {
    let fixed = FIXED.iter().find(|f| f.0 == code).map(|f| f.1);
    let mut on = all.iter().filter(|u| u.code == code);
    let first = on.next().map(|u| brief(&u.label));
    let groups: Vec<_> = all
        .iter()
        .filter(|u| u.code == code)
        .map(|u| Value::from(u.group.as_str()))
        .collect();
    let many = groups.len() + usize::from(fixed.is_some());
    Value::map([
        ("code", f64::from(code).into()),
        ("at", at.into()),
        ("wide", wide.into()),
        ("name", short(code).as_str().into()),
        ("full", key_name(code).as_str().into()),
        ("use", fixed.or(first).unwrap_or_default().into()),
        ("fixed", fixed.is_some().into()),
        ("clash", (many > 1).into()),
        ("groups", groups.into_iter().collect()),
    ])
}

/// `keys` is what the game says about its own keys, and `plugins` the list of
/// plugins, of which only those that are on have keys.
pub fn board(keys: &Value, plugins: &Value) -> Value {
    let all = uses(keys, plugins);
    let mut drawn: Vec<i32> = MOUSE.into();
    let mut rows: Vec<Value> = Vec::new();
    for row in ROWS {
        let (mut at, mut caps) = (0., Vec::new());
        for &(code, wide) in row {
            if code != 0 {
                drawn.push(code);
                caps.push(cap(code, at, wide, &all));
            }
            at += wide;
        }
        rows.push(caps.into_iter().collect());
    }
    let mut more: Vec<_> = all
        .iter()
        .map(|u| u.code)
        .filter(|c| *c != 0 && !drawn.contains(c))
        .collect();
    more.sort_unstable();
    more.dedup();
    let actions = all.iter().map(|u| {
        Value::map([
            ("id", u.id.as_str().into()),
            ("code", f64::from(u.code).into()),
            ("label", u.label.as_str().into()),
            ("group", u.group.as_str().into()),
            ("key", if u.code == 0 { "" } else { u.key.as_str() }.into()),
            ("changed", u.changed.into()),
            ("twin", u.twin.as_str().into()),
        ])
    });
    let mut groups: Vec<&str> = Vec::new();
    for one in &all {
        if !groups.contains(&one.group.as_str()) {
            groups.push(&one.group);
        }
    }
    let caps = rows.iter().flat_map(|r| r.list().to_vec());
    let others = MOUSE.iter().chain(&more).map(|c| cap(*c, 0., 1., &all));
    Value::map([
        ("keys", caps.chain(others).collect()),
        ("rows", rows.into_iter().collect()),
        (
            "mouse",
            MOUSE.iter().map(|c| cap(*c, 0., 1., &all)).collect(),
        ),
        ("more", more.iter().map(|c| cap(*c, 0., 1., &all)).collect()),
        ("actions", actions.collect()),
        ("groups", groups.into_iter().map(Value::from).collect()),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_shows_everything_it_does() {
        let key = |id: &str, code: f64| {
            Value::map([
                ("id", id.into()),
                ("label", id.into()),
                ("key", "x".into()),
                ("code", code.into()),
            ])
        };
        let group = |name: &str, all: Vec<Value>| {
            Value::map([("label", name.into()), ("keys", all.into_iter().collect())])
        };
        let keys: Value = [
            group("Movement", vec![key("jump", 57.), key("sneak", 0.)]),
            group("Other", vec![key("far", 71.), key("pick", -98.)]),
        ]
        .into_iter()
        .collect();
        let zoom = Value::map([
            ("id", "plugin.zoom.key".into()),
            ("label", "Key".into()),
            ("kind", "key".into()),
            ("text", "Space".into()),
            ("code", 57f64.into()),
        ]);
        let plugin = |on: bool| {
            [Value::map([
                ("name", "Zoom".into()),
                ("on", on.into()),
                ("settings", [zoom.clone()].into_iter().collect()),
            ])]
            .into_iter()
            .collect::<Value>()
        };
        let find = |all: &Value, code: f64| {
            let rows = all.field("rows");
            let caps = rows.list().iter().flat_map(|r| r.list().to_vec());
            caps.into_iter()
                .find(|c| c.field("code").num().unwrap_or(0.) == code)
                .unwrap()
        };
        let all = board(&keys, &plugin(true));
        let space = find(&all, 57.);
        assert_eq!(
            (&*space.field("use").text(), space.field("clash").truthy()),
            ("jump", true)
        );
        assert_eq!(
            &*all.field("actions").list()[0].field("twin").text(),
            "Zoom"
        );
        assert!(
            !find(&board(&keys, &plugin(false)), 57.)
                .field("clash")
                .truthy()
        );
        // A key that isn't drawn still shows, and one without a key belongs nowhere.
        assert_eq!(all.field("more").list().len(), 1);
        assert_eq!(&*all.field("mouse").list()[2].field("use").text(), "pick");
        assert_eq!(&*all.field("actions").list()[1].field("key").text(), "");
        // Every row of the keyboard ends where the others do.
        for (row, wide) in [(0, 15.), (1, 18.25), (2, 18.25), (5, 18.25)] {
            assert_eq!(
                ROWS[row].iter().map(|k| k.1).sum::<f64>(),
                wide,
                "row {row}"
            );
        }
    }
}
