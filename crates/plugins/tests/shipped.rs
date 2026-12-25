//! Runs the built client plugins. Build them first with tools/build-client-plugins.py.
use kestrel_plugins::{
    Guest, Row, Shown, folder,
    live::{BAD, Effect, Game, Item, Kind, News, Place, Slot, Sound, Text, WARN},
};
use std::{collections::BTreeMap, path::Path, time::Instant};

fn all() -> Option<BTreeMap<String, Guest>> {
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/plugins/client");
    let (found, problems) = folder(&[&built]);
    assert!(problems.is_empty(), "{problems:?}");
    if found.is_empty() {
        eprintln!("SKIPPED: the client plugins are not built.");
        return None;
    }
    let ready = |(about, bytes): (kestrel_plugins::About, Vec<u8>)| {
        let guest = Guest::new(about.clone(), &bytes);
        (
            about.id.clone(),
            guest.unwrap_or_else(|e| panic!("{}: {e}", about.id)),
        )
    };
    Some(found.into_iter().map(ready).collect())
}
fn defaults(guest: &Guest, game: &mut Game) {
    for (i, s) in guest.about.settings.iter().enumerate().take(24) {
        game.settings[i] = s.number(&s.default);
    }
}
fn run(all: &mut BTreeMap<String, Guest>, id: &str, game: &Game) -> Shown {
    let guest = all.get_mut(id).unwrap();
    let mut game = *game;
    defaults(guest, &mut game);
    guest.update(&game).unwrap_or_else(|e| panic!("{id}: {e}"))
}
fn texts(shown: &Shown) -> Vec<&str> {
    let text = |r| match r {
        &Row::Text { ref value, .. } | &Row::Item { ref value, .. } => value.as_str(),
        Row::Effect { value, .. } => value,
        Row::Key { name, .. } | Row::Mark { name, .. } => name,
        _ => "",
    };
    shown.rows.iter().map(text).collect()
}

#[test]
fn every_plugin_answers_in_every_kind_of_situation() {
    let Some(mut all) = all() else { return };
    let mut full = Game::default();
    full.always.now = i32::MAX;
    full.always.memory = 9000;
    full.player.x = -29_999_999.9;
    full.player.yaw = -123_456.;
    full.items.effects = [Effect {
        id: 1,
        level: 200,
        seconds: i32::MAX,
        name: Text::new("Speed"),
    }; 16];
    full.items.armor = [Item {
        id: 310,
        kind: 0,
        count: 1,
        left: -5,
        whole: 363,
        name: Text::new("Helmet"),
    }; 4];
    full.items.slots = [Slot {
        id: 262,
        kind: 0,
        count: 64,
    }; 36];
    full.fight.hits = i32::MAX;
    full.fight.reach = f32::NAN;
    full.server.on = 1;
    let (mut slowest, mut name) = (0, String::new());
    for (id, guest) in &mut all {
        for held in [0, 1] {
            for game in [Game::default(), full, Game::default()] {
                let mut game = Game {
                    held: [held; 24],
                    ..game
                };
                defaults(guest, &mut game);
                let begin = Instant::now();
                let shown = guest.update(&game).unwrap_or_else(|e| panic!("{id}: {e}"));
                let took = begin.elapsed().as_micros();
                if took > slowest {
                    (slowest, name) = (took, id.clone());
                }
                let changes = guest.about.changes.iter();
                assert!(
                    shown
                        .changes
                        .keys()
                        .all(|c| changes.clone().any(|a| a == c)),
                    "{id}"
                );
            }
        }
    }
    eprintln!(
        "{} plugins. The slowest update took {slowest} us, in {name}.",
        all.len()
    );
}

#[test]
fn readouts_say_what_happened() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    game.always.now = 5000;
    game.always.fps = 240;
    (game.always.hour, game.always.minute) = (13, 5);
    assert_eq!(texts(&run(&mut all, "fps", &game)), ["240"]);
    assert_eq!(texts(&run(&mut all, "clock", &game)), ["1:05 PM"]);

    // Clicks from before the plugin started don't count.
    game.keys.attacks = 50;
    assert_eq!(texts(&run(&mut all, "cps", &game)), ["0 | 0"]);
    for _ in 0..6 {
        game.always.now += 100;
        game.keys.attacks += 1;
        run(&mut all, "cps", &game);
    }
    assert_eq!(texts(&run(&mut all, "cps", &game)), ["6 | 0"]);
    game.always.now += 1500;
    assert_eq!(texts(&run(&mut all, "cps", &game)), ["0 | 0"]);

    // The block you stand in is always the lower one.
    (game.player.x, game.player.y, game.player.z) = (-0.5, 64., 12.9);
    assert_eq!(
        texts(&run(&mut all, "coordinates", &game)),
        ["S", "", "+", "-1", "64", "12", ""]
    );
    for (yaw, way) in [
        (0., "South"),
        (90., "West"),
        (-90., "East"),
        (540., "North"),
        (359., "South"),
    ] {
        game.player.yaw = yaw;
        assert_eq!(texts(&run(&mut all, "direction", &game)), [way]);
    }

    run(&mut all, "speed", &game);
    for _ in 0..5 {
        game.always.now += 200;
        game.player.x += 0.8;
        game.player.z += 0.6;
        run(&mut all, "speed", &game);
    }
    assert_eq!(texts(&run(&mut all, "speed", &game)), ["5.0"]);

    run(&mut all, "combo", &game);
    run(&mut all, "reach", &game);
    game.fight.hits += 2;
    game.fight.reach = 2.875;
    assert_eq!(texts(&run(&mut all, "combo", &game)), ["2"]);
    assert_eq!(texts(&run(&mut all, "reach", &game)), ["2.88"]);
    game.fight.hurts += 1;
    assert_eq!(texts(&run(&mut all, "combo", &game)), ["0"]);

    game.items.armor[0] = Item {
        id: 310,
        kind: 0,
        count: 1,
        left: 100,
        whole: 363,
        name: Text::new(""),
    };
    game.items.slots[3] = Slot {
        id: 262,
        kind: 0,
        count: 40,
    };
    game.items.slots[9] = Slot {
        id: 262,
        kind: 0,
        count: 64,
    };
    game.items.slots[10] = Slot {
        id: 373,
        kind: 16421,
        count: 1,
    };
    // A drinkable potion of Swiftness is not a healing potion.
    game.items.slots[11] = Slot {
        id: 373,
        kind: 8194,
        count: 1,
    };
    game.items.effects[0] = Effect {
        id: 1,
        level: 2,
        seconds: 65,
        name: Text::new("Speed"),
    };
    assert_eq!(texts(&run(&mut all, "armor", &game)), ["100"]);
    assert_eq!(texts(&run(&mut all, "supplies", &game)), ["104", "1"]);
    let effect = Row::Effect {
        id: 1,
        name: "Speed II".into(),
        value: "1:05".into(),
        tint: None,
    };
    assert_eq!(run(&mut all, "effects", &game).rows, [effect]);

    assert!(run(&mut all, "ping", &game).rows.is_empty());
    (game.server.on, game.server.ping) = (1, 43);
    assert_eq!(texts(&run(&mut all, "ping", &game)), ["43 ms"]);
}

#[test]
fn a_graph_shows_slow_frames() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    assert!(run(&mut all, "frame_graph", &game).rows.is_empty());
    game.always.fps = 200;
    // Five milliseconds each, and one slow frame in the third second.
    for i in 0..800 {
        game.always.now = i * 5;
        let time = if i == 500 { 24. } else { 5. };
        game.frames.times[game.frames.count as usize % game.frames.times.len()] = time;
        game.frames.count += 1;
        run(&mut all, "frame_graph", &game);
    }
    let shown = run(&mut all, "frame_graph", &game);
    assert_eq!(texts(&shown), ["", "200", "24"]);
    let Row::Bars(bars) = &shown.rows[0] else {
        panic!("no bars");
    };
    let slow: Vec<_> = bars.iter().filter(|b| b.1).collect();
    assert_eq!((bars.len(), slow.len()), (60, 1));
    assert_eq!(slow[0].0, 1.);
}

#[test]
fn a_compass_points_to_places() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    // The game counts from south, and this looks a little west of north.
    game.player.yaw = 172.;
    let shown = run(&mut all, "compass", &game);
    let marks = |shown: &Shown| -> Vec<_> {
        let mark = |r: &Row| match r {
            Row::Mark { at, kind, name } => Some((format!("{kind} {name}"), *at)),
            _ => None,
        };
        shown.rows.iter().filter_map(mark).collect()
    };
    let all_marks = marks(&shown);
    assert!(all_marks.contains(&("here 352°".into(), 0.5)));
    let at = |name: &str| all_marks.iter().find(|m| m.0 == name).map(|m| m.1);
    assert!(at("way NE").unwrap() > 0.5 && at("way NW").unwrap() < 0.5);
    assert!(at("way S").is_none());

    let guest = all.get_mut("compass").unwrap();
    defaults(guest, &mut game);
    game.settings[2] = 1.;
    game.places.list[0] = Place {
        x: 100,
        y: 64,
        z: -100,
        name: Text::new("Village"),
    };
    let shown = guest.update(&game).unwrap();
    // Northeast is 45 degrees, 53 to the right of here.
    let place = marks(&shown).pop().unwrap();
    assert_eq!(place.0, "place Village");
    assert!((place.1 - (0.5 + 53. / 150.)).abs() < 0.01, "{}", place.1);
}

#[test]
fn the_bag_the_card_and_messages_show_what_there_is() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    game.items.slots[9] = Slot {
        id: 262,
        kind: 0,
        count: 64,
    };
    let bag = run(&mut all, "inventory", &game).rows;
    assert_eq!(bag.len(), 27);
    let arrows = Row::Slot {
        id: 262,
        kind: 0,
        count: 64,
    };
    assert_eq!(bag[0], arrows);

    assert!(run(&mut all, "graphics_card", &game).rows.is_empty());
    game.card.name = Text::new("RTX 5070 Ti");
    (game.card.load, game.card.heat) = (41.4, -1.);
    let card = run(&mut all, "graphics_card", &game);
    assert_eq!(texts(&card), ["RTX 5070 Ti", "41%"]);
    game.card.heat = 63.;
    let card = run(&mut all, "graphics_card", &game);
    assert_eq!(texts(&card), ["RTX 5070 Ti", "41%", "63 °C"]);

    game.items.armor[1] = Item {
        id: 311,
        kind: 0,
        count: 1,
        left: 100,
        whole: 528,
        name: Text::new(""),
    };
    game.always.now = 1000;
    assert!(run(&mut all, "notifications", &game).rows.is_empty());
    game.items.armor[1].left = 74;
    let low = run(&mut all, "notifications", &game);
    assert_eq!(texts(&low), ["Your chestplate is at 14%"]);
    game.always.now += 1000;
    game.news = News {
        count: 1,
        kind: 1,
        text: Text::new("Match won. 4 hits, longest combo 3"),
    };
    assert_eq!(texts(&run(&mut all, "notifications", &game)).len(), 2);
    game.always.now += 3500;
    let later = run(&mut all, "notifications", &game);
    assert_eq!(texts(&later), ["Match won. 4 hits, longest combo 3"]);
    game.always.now += 1000;
    assert!(run(&mut all, "notifications", &game).rows.is_empty());
}

#[test]
fn a_crosshair_reacts_only_where_it_may() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    let mut names = |game: &Game| -> Vec<_> {
        let on = [("player", 3.), ("creature", 1.), ("bow", 1.), ("hit", 1.)];
        let shown = with(&mut all, "crosshair", game, &on);
        let reactions = ["tint", "grow", "spread", "mark"];
        let names = shown.changes.into_keys();
        names
            .filter(|n| {
                reactions
                    .iter()
                    .any(|r| n.strip_prefix("crosshair_") == Some(*r))
            })
            .collect()
    };
    assert!(names(&game).is_empty());
    game.aim.player = 1;
    assert_eq!(names(&game), ["crosshair_grow", "crosshair_tint"]);
    game.aim.player = 0;
    game.act.creature = 1;
    assert_eq!(names(&game), ["crosshair_tint"]);
    (game.act.creature, game.act.bow) = (0, 0.5);
    game.always.now += 50;
    assert_eq!(names(&game), ["crosshair_spread"]);
    game.act.bow = 0.;
    game.always.now += 100;
    assert!(names(&game).is_empty());
    game.fight.hits += 1;
    assert_eq!(names(&game), ["crosshair_mark"]);
    game.always.now += 300;
    assert!(names(&game).is_empty());
    game.fight.hits += 1;
    (game.aim.player, game.aim.off) = (1, 1);
    assert!(names(&game).is_empty());
}

#[test]
fn switches_follow_presses_and_not_holding() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    let mut on = Vec::new();
    for key in [0, 1, 1, 0, 0, 1, 0] {
        game.keys.sprint = key;
        on.push(
            run(&mut all, "sprint", &game)
                .changes
                .contains_key("sprint"),
        );
    }
    assert_eq!(on, [false, true, true, true, true, false, false]);

    game.held[0] = 1;
    for _ in 0..60 {
        game.always.now += 16;
        run(&mut all, "zoom", &game);
    }
    let zoom = run(&mut all, "zoom", &game).changes["zoom"];
    assert!((zoom - 4.).abs() < 0.05, "{zoom}");
    game.held[0] = 0;
    for _ in 0..60 {
        game.always.now += 16;
        run(&mut all, "zoom", &game);
    }
    assert!(run(&mut all, "zoom", &game).changes.is_empty());

    let mut watch = Vec::new();
    for (held, now) in [
        (0, 1000),
        (1, 1000),
        (0, 4500),
        (1, 6000),
        (0, 9000),
        (1, 9500),
    ] {
        game.held[0] = held;
        game.always.now = now;
        watch.push(texts(&run(&mut all, "stopwatch", &game))[0].to_string());
    }
    assert_eq!(
        watch,
        ["0:00.0", "0:00.0", "0:03.5", "0:05.0", "0:05.0", "0:00.0"]
    );
}

/// With some of its settings changed, by their names.
fn with(all: &mut BTreeMap<String, Guest>, id: &str, game: &Game, set: &[(&str, f32)]) -> Shown {
    let guest = all.get_mut(id).unwrap();
    let mut game = *game;
    defaults(guest, &mut game);
    for (name, value) in set {
        let at = guest.about.settings.iter().position(|s| s.id == *name);
        game.settings[at.unwrap()] = *value;
    }
    guest.update(&game).unwrap()
}

#[test]
fn readouts_follow_their_settings() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    let tint = |shown: &Shown| match shown.rows.last() {
        Some(Row::Text { tint, .. } | Row::Effect { tint, .. }) => *tint,
        _ => None,
    };
    // Slow frames show in the lowest percent only.
    (game.always.now, game.always.fps) = (600, 240);
    game.frames.count = 100;
    game.frames.times[..100].fill(4.);
    game.frames.times[50..60].fill(20.);
    let fps = with(&mut all, "fps", &game, &[("low", 1.), ("shades", 1.)]);
    assert_eq!(texts(&fps), ["240", "50"]);
    assert_eq!(tint(&fps), Some(WARN));

    (game.server.on, game.server.ping) = (1, 320);
    let ping = with(&mut all, "ping", &game, &[("shades", 1.), ("unit", 0.)]);
    assert_eq!((texts(&ping), tint(&ping)), (vec!["320"], Some(BAD)));

    (game.player.x, game.player.z, game.player.yaw) = (-17., 40.5, 180.);
    game.world.biome = Text::new("Forest");
    let place = [("nether", 1.), ("part", 1.), ("y", 0.)];
    let place = with(&mut all, "coordinates", &game, &place);
    let shown = ["N", "", "-", "-17", "40", "15 8", "-3 5", "Forest"];
    assert_eq!(texts(&place), shown);
    assert_eq!(tint(&place), Some(0x8fdc78));

    game.world.time = 13500;
    let day = with(&mut all, "day", &game, &[("time", 1.)]);
    assert_eq!(texts(&day), ["1", "7:30 PM"]);

    let effect = |id, level, seconds| Effect {
        id,
        level,
        seconds,
        name: Text::new("Speed"),
    };
    game.items.effects[0] = effect(1, 2, 3000);
    game.items.effects[1] = effect(3, 12, 3);
    let sorted = [("order", 1.), ("names", 0.)];
    let effects = with(&mut all, "effects", &game, &sorted);
    let names = effects.rows.iter().map(|r| match r {
        Row::Effect { name, .. } => name.as_str(),
        _ => "",
    });
    assert_eq!(names.collect::<Vec<_>>(), ["12", "II"]);
    assert_eq!(texts(&effects), ["0:03", "Long"]);
    let effects = with(&mut all, "effects", &game, &[("long", 0.)]);
    assert_eq!(tint(&effects), Some(BAD));

    game.items.hand = Item {
        id: 261,
        kind: 0,
        count: 1,
        left: 192,
        whole: 384,
        name: Text::new(""),
    };
    let arrows = Slot {
        id: 262,
        kind: 0,
        count: 40,
    };
    (game.items.slots[3], game.items.slots[30]) = (arrows, arrows);
    let armor = with(&mut all, "armor", &game, &[("wear", 2.)]);
    assert_eq!(texts(&armor), ["192/384", "80"]);
}

#[test]
fn the_wheel_changes_the_zoom_only_while_it_is_on() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    let mut zoom = |game: &mut Game| {
        game.always.now += 100;
        with(&mut all, "zoom", game, &[("smooth", 0.)]).changes
    };
    game.wheel.turned = 5;
    assert!(zoom(&mut game).is_empty());
    game.held[0] = 1;
    let on = zoom(&mut game);
    assert_eq!(
        (on["zoom"], on["zoom_wheel"], on["zoom_slow"]),
        (4., 1., 1.)
    );
    game.wheel.turned += 1;
    assert!((zoom(&mut game)["zoom"] - 4.8).abs() < 0.01);
    game.held[0] = 0;
    assert!(zoom(&mut game).is_empty());
    game.held[0] = 1;
    assert_eq!(zoom(&mut game)["zoom"], 4.);
}

#[test]
fn keystrokes_count_clicks_below_the_buttons() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    game.always.now = 5000;
    run(&mut all, "keystrokes", &game);
    (game.keys.attacks, game.keys.uses) = (3, 1);
    let guest = all.get_mut("keystrokes").unwrap();
    defaults(guest, &mut game);
    let mut notes = |game: &Game| -> Vec<_> {
        let rows = guest.update(game).unwrap().rows;
        let note = |r: &Row| match r {
            Row::Key { name, note, .. } if name == "attack" || name == "use" => Some(note.clone()),
            _ => None,
        };
        rows.iter().filter_map(note).collect()
    };
    assert_eq!(notes(&game), ["3 CPS", "1 CPS"]);
    // Only the left one, without the word, and nothing while it is 0.
    (game.settings[1], game.settings[2], game.settings[3]) = (1., 0., 0.);
    assert_eq!(notes(&game), ["3", ""]);
    game.always.now = 6500;
    assert_eq!(notes(&game), ["", ""]);
}

#[test]
fn supplies_count_the_blocks_like_the_one_in_the_hand() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    let stone = Slot {
        id: 1,
        kind: 0,
        count: 40,
    };
    game.items.slots[..2].fill(stone);
    game.items.slots[2] = Slot { kind: 1, ..stone };
    (game.items.hand.id, game.items.hand.count) = (1, 40);
    let shown = with(&mut all, "supplies", &game, &[("held", 1.)]);
    assert_eq!(texts(&shown), ["80"]);
    assert!(run(&mut all, "supplies", &game).rows.is_empty());
}

#[test]
fn subtitles_name_what_was_heard_and_its_side() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    let sound = |name: &str, side, far, age| Sound {
        name: Text::new(name),
        side,
        far,
        age,
    };
    game.heard.list[0] = sound("mob.cow.hurt", 90., 5., 10);
    game.heard.list[1] = sound("game.tnt.primed", 170., 5., 10);
    game.heard.list[2] = sound("random.bowhit", -90., 5., 10);
    // Under the player's own feet, too old, unknown, and footsteps.
    game.heard.list[3] = sound("random.pop", 0., 0.5, 10);
    game.heard.list[4] = sound("random.explode", 0., 5., 9000);
    game.heard.list[5] = sound("server.jingle", 0., 5., 10);
    game.heard.list[6] = sound("mob.zombie.step", 0., 5., 10);
    let shown = run(&mut all, "subtitles", &game);
    let rows: Vec<_> = { shown.rows.iter() }
        .map(|r| match r {
            Row::Text { label, value, .. } => format!("{label}: {value}"),
            _ => String::new(),
        })
        .collect();
    let heard = [
        "Right: Cow is hurt",
        "Behind: TNT hisses",
        "Left: Arrow lands",
        ": Item picked up",
    ];
    assert_eq!(rows, heard);
}

#[test]
fn the_block_indicator_names_the_block_and_warns_about_the_tool() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    assert!(run(&mut all, "block_info", &game).rows.is_empty());
    game.block.id = 49;
    game.block.item = 49;
    game.block.name = Text::new("Obsidian");
    game.block.seconds = 250.;
    game.block.broken = 0.25;
    let shown = run(&mut all, "block_info", &game);
    assert_eq!(texts(&shown), ["Obsidian", "Needs another tool", ""]);
    game.block.drops = 1;
    game.block.broken = 0.;
    assert_eq!(texts(&run(&mut all, "block_info", &game)), ["Obsidian"]);
}

#[test]
fn picked_up_items_add_up_and_worn_tools_are_no_change() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    let slot = |id, kind, count| Slot { id, kind, count };
    game.items.slots[0] = slot(4, 0, 10);
    game.items.slots[1] = slot(257, 3, 1);
    assert!(run(&mut all, "pickups", &game).rows.is_empty());
    game.items.slots[0].count = 14;
    game.items.slots[1].kind = 4;
    assert_eq!(texts(&run(&mut all, "pickups", &game)), ["+4"]);
    game.items.slots[2] = slot(4, 0, 2);
    game.items.slots[3] = slot(262, 0, 1);
    assert_eq!(texts(&run(&mut all, "pickups", &game)), ["+1", "+6"]);
    // Using them up isn't worth a line unless the player wants it.
    game.items.slots[0].count = 1;
    assert_eq!(texts(&run(&mut all, "pickups", &game)), ["+1", "+6"]);
    game.always.now = 5000;
    assert!(run(&mut all, "pickups", &game).rows.is_empty());
}

#[test]
fn warnings_ring_once_and_color_the_corners() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    game.player.health = 20.;
    let sound = [("health_sound", 2.)];
    let shown = with(&mut all, "warnings", &game, &sound);
    assert!(shown.rows.is_empty() && shown.changes.is_empty());
    game.player.health = 3.;
    let shown = with(&mut all, "warnings", &game, &sound);
    assert_eq!(texts(&shown), ["Low health"]);
    assert_eq!(shown.changes["ring"], 2.);
    assert!((0.3..0.6).contains(&shown.changes["edge_red"]));
    game.always.now = 1000;
    let shown = with(&mut all, "warnings", &game, &sound);
    assert!(!shown.changes.contains_key("ring"));
}

#[test]
fn a_map_and_a_list_of_creatures_show_only_where_they_may() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    assert!(run(&mut all, "map", &game).rows.is_empty());
    assert!(run(&mut all, "creatures", &game).rows.is_empty());
    game.land.map = 1;
    game.around.list[0] = Kind {
        count: 12,
        name: Text::new("Pig"),
    };
    assert_eq!(run(&mut all, "map", &game).rows.len(), 1);
    assert_eq!(texts(&run(&mut all, "creatures", &game)), ["12"]);
}
