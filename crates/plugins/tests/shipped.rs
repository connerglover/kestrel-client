//! Runs the built client plugins. Build them first with tools/build-client-plugins.py.
use kestrel_plugins::{
    Guest, Row, Shown, folder,
    live::{BAD, Effect, Game, Item, Kind, News, Place, Sky, Slot, Sound, Text, WARN},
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
    assert_eq!(texts(&run(&mut all, "ping", &game)), ["43"]);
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
    assert_eq!(texts(&card), ["RTX 5070 Ti", "41"]);
    game.card.heat = 63.;
    let card = run(&mut all, "graphics_card", &game);
    assert_eq!(texts(&card), ["RTX 5070 Ti", "41", "63"]);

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
    let ping = with(&mut all, "ping", &game, &[("shades", 1.)]);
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
    // Experience has a line, and more lines than fit wait for their turn.
    game.got.points = 7;
    assert_eq!(texts(&run(&mut all, "pickups", &game)), ["+7"]);
    for i in 0..8 {
        game.items.slots[10 + i] = slot(280 + i as i32, 0, 2 + i as i32);
    }
    let six = ["+6", "+5", "+4", "+3", "+2", "+7"];
    assert_eq!(texts(&run(&mut all, "pickups", &game)), six);
    game.always.now = 9500;
    assert_eq!(texts(&run(&mut all, "pickups", &game)), ["+9", "+8", "+7"]);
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

/// Numbers that look random and are the same each time.
struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 >> 8
    }
    fn of(&mut self, most: i32) -> i32 {
        (self.next() % most as u64) as i32
    }
    fn yes(&mut self) -> bool {
        self.of(2) == 1
    }
    fn part(&mut self) -> f32 {
        self.of(1001) as f32 / 1000.
    }
    fn pick<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.of(all.len() as i32) as usize]
    }
}
/// Something else happens in the game, of the kind that could happen.
fn play(game: &mut Game, dice: &mut Dice) {
    const THINGS: [(i32, i32); 21] = [
        (0, 0),
        (1, 0),
        (35, 14),
        (264, 0),
        (265, 0),
        (266, 0),
        (332, 0),
        (344, 0),
        (385, 0),
        (388, 0),
        (261, 0),
        (262, 0),
        (276, 0),
        (282, 0),
        (310, 0),
        (322, 0),
        (322, 1),
        (346, 0),
        (364, 0),
        (368, 0),
        (373, 16421),
    ];
    let a = &mut game.always;
    let gap = dice.pick(&[20, 100, 400, 1500, 6000, 20_000]);
    a.now += gap;
    a.fps = dice.of(300);
    game.got.points += 1;
    (a.year, a.month, a.day) = (2026, 1 + dice.of(12), 1 + dice.of(28));
    (a.weekday, a.hour, a.minute, a.second) = (dice.of(7), dice.of(24), dice.of(60), dice.of(60));
    (a.memory, a.memory_most) = (dice.of(4096), 4096);
    let k = &mut game.keys;
    for key in [
        &mut k.forward,
        &mut k.left,
        &mut k.back,
        &mut k.right,
        &mut k.jump,
        &mut k.sneak,
        &mut k.sprint,
        &mut k.attack,
        &mut k.use_item,
    ] {
        *key = dice.yes().into();
    }
    k.attacks += dice.of(4);
    k.uses += dice.of(4);
    let p = &mut game.player;
    p.x += f64::from(dice.part() * 4. - 2.);
    p.y = f64::from(dice.part() * 256.);
    p.z += f64::from(dice.part() * 4. - 2.);
    p.yaw = dice.part() * 360. - 180.;
    p.pitch = dice.part() * 180. - 90.;
    (p.health, p.health_most) = (dice.of(21) as f32, 20.);
    p.hunger = dice.of(21);
    p.saturation = dice.part() * 20.;
    p.dimension = dice.of(3) - 1;
    for one in [
        &mut p.ground,
        &mut p.sprinting,
        &mut p.sneaking,
        &mut p.flying,
        &mut p.riding,
        &mut p.water,
    ] {
        *one = u8::from(dice.of(4) == 0);
    }
    let item = |dice: &mut Dice| {
        let (id, kind) = dice.pick(&THINGS);
        let whole = if matches!(id, 261 | 276 | 310 | 346) {
            363
        } else {
            0
        };
        Item {
            id,
            kind,
            count: if whole > 0 { 1 } else { 1 + dice.of(64) },
            left: if whole > 0 { 1 + dice.of(whole) } else { 0 },
            whole,
            name: Text::new("Thing"),
        }
    };
    let hand = &mut game.items.hand;
    if hand.count > 1 && dice.of(3) > 0 {
        hand.count -= 1;
        game.keys.use_item = 1;
    } else {
        *hand = item(dice);
        game.items.chosen = dice.of(9);
    }
    for one in &mut game.items.armor {
        *one = item(dice);
    }
    let still = dice.yes();
    for slot in game.items.slots.iter_mut().filter(|_| !still) {
        let (id, kind) = dice.pick(&THINGS);
        let count = if id == 0 { 0 } else { dice.pick(&[1, 8, 40]) };
        *slot = Slot { id, kind, count };
    }
    for (i, one) in game.items.effects.iter_mut().enumerate() {
        *one = Effect {
            id: if dice.yes() { 1 + i as i32 } else { 0 },
            level: 1 + dice.of(3),
            seconds: dice.pick(&[2, 8, 25, 300, 40_000]),
            name: Text::new(["Speed", "Haste", "Strength"][i % 3]),
        };
    }
    let w = &mut game.world;
    w.age += gap / 50;
    w.time = dice.of(24000);
    w.raining = dice.yes().into();
    (w.light, w.entities, w.chunks) = (dice.of(16), dice.of(200), dice.of(400));
    w.biome = Text::new("Plains");
    w.pack = Text::new("Faithful");
    let s = &mut game.server;
    (s.on, s.ping, s.players) = (u8::from(dice.of(4) > 0), dice.of(400), dice.of(100));
    s.address = Text::new("play.example.net");
    let f = &mut game.fight;
    f.hits += i32::from(dice.yes());
    f.hurts += i32::from(dice.of(6) == 0);
    f.reach = dice.part() * 3.;
    game.aim.player = dice.yes().into();
    game.act.creature = dice.yes().into();
    game.act.bow = if dice.yes() { dice.part() } else { 0. };
    for _ in 0..dice.of(30) {
        let at = game.frames.count as usize % game.frames.times.len();
        game.frames.times[at] = dice.pick(&[4., 6., 9., 40.]);
        game.frames.count += 1;
    }
    game.card.load = dice.part() * 100.;
    game.card.heat = dice.part() * 100.;
    (game.card.used, game.card.whole) = (dice.part() * 8., 8.);
    game.card.name = Text::new("RTX 5070 Ti");
    for place in &mut game.places.list[..3] {
        *place = Place {
            x: dice.of(1000) - 500,
            y: 64,
            z: dice.of(1000) - 500,
            name: Text::new("Village"),
        };
    }
    if dice.of(3) == 0 {
        game.news.count += 1;
        game.news.kind = 1 + dice.of(2);
        game.news.text = Text::new("Match won. 4 hits, longest combo 3");
    }
    game.wheel.turned += dice.of(5) - 2;
    game.pressed.open = dice.yes().into();
    for (i, sound) in game.heard.list.iter_mut().enumerate() {
        let names = ["mob.cow.say", "step.grass", "dig.stone", "random.explode"];
        *sound = Sound {
            name: Text::new(names[i % 4]),
            side: dice.part() * 360. - 180.,
            far: dice.pick(&[0., 3., 14.]),
            age: dice.of(10_000),
        };
    }
    let b = &mut game.block;
    (b.id, b.item, b.kind) = dice.pick(&[(0, 0, 0), (1, 1, 0), (17, 17, 1)]);
    b.name = Text::new(if b.id == 0 { "" } else { "Oak Wood" });
    b.broken = if dice.yes() { dice.part() } else { 0. };
    b.seconds = dice.pick(&[-1., 0.4, 7.5]);
    b.drops = dice.yes().into();
    (b.x, b.y, b.z) = (dice.of(100), dice.of(100), dice.of(100));
    for (i, one) in game.extra.counted.iter_mut().enumerate().take(3) {
        *one = Slot {
            id: 262 + i as i32,
            kind: 0,
            count: dice.of(3),
        };
    }
    game.extra.guard = dice.of(81);
    for one in &mut game.around.list {
        *one = Kind {
            count: 1 + dice.of(9),
            name: Text::new("Cow"),
        };
    }
    game.land.map = dice.yes().into();
    for held in &mut game.held {
        *held = dice.yes().into();
    }
    // Their own, so that what comes before stays as it was.
    let dice = &mut Dice(game.always.now as u64 ^ 0x9e37_79b9_7f4a_7c15);
    let d = &mut game.duel;
    d.charge = if dice.of(4) == 0 {
        0.
    } else {
        (d.charge + 0.1).min(1.)
    };
    (d.critical, d.raised) = (dice.of(2) as u8, dice.of(2) as u8);
    (d.gliding, d.wings) = (dice.of(2) as u8, dice.of(2) as u8);
    (d.fell, d.smash) = (dice.part() * 20., dice.of(2) as f32 * 14.);
    d.saved = dice.of(3);
    let mut some = |id: i32| Slot {
        id: id * dice.of(2),
        kind: 0,
        count: dice.of(5),
    };
    (d.shield, d.totems, d.rockets) = (some(5001), some(5002), some(401));
    for (i, one) in d.others.iter_mut().enumerate() {
        (one.count, one.name) = (dice.of(3), Text::new(["Ada", "Bo", "Cy", "Di"][i]));
    }
    for (i, one) in d.waits.iter_mut().enumerate() {
        (one.id, one.whole) = (5001 + i as i32, 5.);
        one.left = dice.of(2) as f32 * dice.part() * 5.;
    }
    skyblock(&mut game.sky, dice);
}
fn skyblock(s: &mut Sky, dice: &mut Dice) {
    s.on = 1;
    s.island = Text::new(dice.pick(&["Garden", "Garden", "Hub"]));
    s.area = Text::new("Village");
    (s.date, s.time) = (Text::new("Late Winter 26th"), Text::new("9:50pm"));
    (s.health, s.health_most, s.defense) = (1 + dice.of(1000), 1000, 1 + dice.of(500));
    (s.mana, s.mana_most, s.overflow) = (dice.of(500), 500, dice.of(2) * 200);
    s.purse = 1e6 + s.purse % 1e6 + f64::from(dice.of(5000));
    (s.bits, s.copper, s.motes) = (1 + dice.of(5000), dice.of(100), dice.of(100));
    (s.level, s.level_part) = (123, dice.part());
    (s.pet, s.pet_level, s.pet_part) = (Text::new("Yeti"), 87, dice.pick(&[1., 0.5]));
    s.skill = Text::new("Mining");
    if dice.of(4) > 0 {
        s.skills += 1;
        (s.skill_have, s.skill_need) = (s.skill_have + 50., 1e6);
        (s.skill_gain, s.skill_part) = (50., dice.part());
    }
    if dice.yes() {
        s.abilities += 1;
        (s.ability, s.ability_mana) = (Text::new("Instant Transmission"), 20);
    }
    (s.fuel, s.fuel_most, s.rift) = (dice.of(3000), 3000, dice.of(400));
    s.tasks[0].name = Text::new("Titanium Miner");
    s.tasks[0].part = dice.pick(&[0.3, 1.]);
    s.powders[0] += dice.of(500);
    (s.slayer, s.slayer_tier) = (Text::new("Revenant Horror"), 4);
    s.slayer_state = s.slayer_state % 3 + 1;
    (s.slayer_have, s.slayer_need) = (dice.of(2400), 2400);
    s.slain += i32::from(s.slayer_state == 3);
    (s.floor, s.passed, s.score) = (Text::new("F7"), dice.of(900), dice.of(320));
    (s.cleared, s.secrets) = (dice.part(), dice.part());
    (s.crypts, s.deaths) = (dice.of(8), dice.of(3));
    (s.puzzles, s.puzzles_done) = (3, dice.of(4));
    (s.pests, s.pest_wait) = (dice.of(6), dice.of(200));
    (s.visitors, s.next_visitor) = (dice.of(6), dice.of(300));
    (s.contest, s.contest_left) = (Text::new("Wheat, Cactus"), 1 + dice.of(1200));
    s.contest_on = dice.of(2) as u8;
    (s.event.name, s.event.left) = (Text::new("Spooky Festival"), 1 + dice.of(9000));
    s.event_on = dice.of(2) as u8;
    (s.forges[0].name, s.forges[0].left) = (Text::new("Drill Motor"), dice.of(2) * 500);
    (s.cookie, s.potion) = (dice.of(7200), dice.of(7200));
    if dice.of(3) == 0 {
        s.drop.count += 1;
        (s.drop.name, s.drop.find) = (Text::new("Revenant Viscera"), dice.of(300));
        s.drop.rare = dice.of(2) as u8;
    }
}

/// Settings that the plugin itself doesn't use, because the theme or Sparrow reads them.
/// Next to each is a piece of the code that does.
const ELSEWHERE: &[(&str, &str, &str, &str)] = &[
    ("chat", "slide", HUD, "chat.opt.slide"),
    ("experience", "moves", HUD, "p.opt.moves"),
    ("item_name", "glide", HUD, "named.opt.glide"),
    ("pickups", "mirror", HUD, "p.opt.mirror"),
    ("pickups", "name", HOST, "on(\"name\")"),
    ("pickups", "rare", HOST, "on(\"rare\")"),
    ("debug", "own_back", HUD, "own.own_back"),
    ("debug", "back_color", HUD, "own.back_color"),
    ("debug", "back_strength", HUD, "own.back_strength"),
    ("debug", "shadow", HUD, "own.shadow"),
    ("debug", "slide", HUD, "facts.opt.slide"),
    ("debug", "lines", FACTS, "set(\"lines\")"),
    ("debug", "spaces", FACTS, "set(\"spaces\")"),
    ("debug", "hide_board", FACTS, "\"hide_board\""),
    ("debug", "hide_boss", FACTS, "\"hide_boss\""),
    ("debug", "group", FACTS, "strip_suffix(\"_side\")"),
    // The tests of facts.rs have the lines of each group.
    ("debug", "mc_", FACTS, "strip_suffix"),
    ("debug", "fps_", FACTS, "strip_suffix"),
    ("debug", "gfx_", FACTS, "strip_suffix"),
    ("debug", "srv_", FACTS, "strip_suffix"),
    ("debug", "pos_", FACTS, "strip_suffix"),
    ("debug", "chk_", FACTS, "strip_suffix"),
    ("debug", "loc_", FACTS, "strip_suffix"),
    ("debug", "ent_", FACTS, "strip_suffix"),
    ("debug", "snd_", FACTS, "strip_suffix"),
    ("debug", "hlp_", FACTS, "strip_suffix"),
    ("debug", "sys_", FACTS, "strip_suffix"),
    ("debug", "aim_", FACTS, "strip_suffix"),
    ("sky_hud", "corner", HUD, "block.opt.corner"),
    ("sky_hud", "rest", HUD, "block.opt.rest"),
    ("sky_map", "wide", HOST, "value(about, \"wide\")"),
    ("sky_mines", "wide", HOST, "value(about, \"wide\")"),
    ("sky_warps", "wide", HOST, "value(about, \"wide\")"),
    ("hotbar", "slide", HUD, "p.opt.slide"),
    ("hunger", "rich", HUD, "p.opt.rich"),
    ("tablist", "lines", HUD, "tablist.opt.lines"),
    ("tablist", "heads", HUD, "tablist.opt.heads"),
    ("tablist", "own", HUD, "tablist.opt.own"),
    ("scoreboard", "color", HUD, "p.opt.color"),
    ("scoreboard", "back", HUD, "p.opt.back"),
    ("armor", "across", HUD, "armor.opt.across"),
    ("armor", "shades", HUD, "p.opt.shades"),
    ("block_info", "bar", HUD, "p.opt.bar"),
    (
        "boss_bar",
        "bar",
        HUD,
        "if p.opt.bar { box { absolute: true  left: 0  top: 10 * s",
    ),
    ("coordinates", "across", HUD, "coordinates.opt.across"),
    ("effects", "pictures", HUD, "p.opt.pictures"),
    ("keystrokes", "arrows", HUD, "p.opt.arrows"),
    ("keystrokes", "gap", HUD, "p.opt.gap"),
    ("map", "across", HUD, "map.opt.across"),
    ("map", "wide", HUD, "map.opt.wide"),
    ("map", "turn", HUD, "map.opt.turn"),
    ("now_playing", "cover", HUD, "p.opt.cover"),
    ("now_playing", "artist", HUD, "p.opt.artist"),
    ("now_playing", "progress", HUD, "p.opt.progress"),
    ("now_playing", "paused", HUD, "now_playing.opt.paused"),
    ("picture", "wide", HUD, "picture.opt.wide"),
    ("picture", "strength", HUD, "picture.opt.strength"),
    ("picture", "sharp", HUD, "picture.opt.sharp"),
    ("picture", "file", HOST, "value(a, \"file\")"),
    ("crosshair", "drawing", HOST, "value(a, \"drawing\")"),
    ("item_counter", "items", HOST, "value(a, \"items\")"),
    ("own_text", "line_1", HOST, "\"line_1\""),
    ("own_text", "line_2", HOST, "\"line_2\""),
    ("own_text", "line_3", HOST, "\"line_3\""),
    ("discord", "server", HOST, "value(a, \"server\")"),
    ("discord", "app", HOST, "value(a, \"app\")"),
    ("discord", "skyblock", HOST, "value(a, \"skyblock\")"),
    ("replays", "servers", HOST, "is(\"servers\")"),
    ("replays", "worlds", HOST, "is(\"worlds\")"),
    ("replays", "keep", HOST, "value(a, \"keep\")"),
    ("replays", "clip", SAYS, "key(\"clip\")"),
    ("play_again", "again", SAYS, "key(\"again\")"),
    ("invites", "accept", SAYS, "key(\"accept\")"),
    ("invites", "decline", SAYS, "key(\"decline\")"),
    ("good_game", "ends", SAYS, "on(\"ends\")"),
    ("good_game", "end", SAYS, "words(\"end\")"),
    ("good_game", "begins", SAYS, "on(\"begins\")"),
    ("good_game", "begin", SAYS, "words(\"begin\")"),
    ("good_game", "wait", SAYS, "value(\"wait\")"),
    ("good_game", "tips", SAYS, "on(\"tips\")"),
    ("quick_messages", "text_", SAYS, "text_{n}"),
    ("quick_messages", "key_", SAYS, "key_{n}"),
    ("hypixel", "open", HOST, "fn openers"),
    ("hypixel", "pages", HYPIXEL, "is(\"pages\")"),
    ("hypixel", "layouts", HYPIXEL, "is(\"layouts\")"),
    ("hypixel", "short", HYPIXEL, "is(\"short\")"),
    ("hypixel", "ends", HYPIXEL, "is(\"ends\")"),
    ("hypixel", "remember", HYPIXEL, "is(\"remember\")"),
];
const FACTS: &str = "crates/bridge/src/facts.rs";
const HYPIXEL: &str = "crates/sky/src/hypixel/mod.rs";
const HUD: &str = "themes/kestrel/hud.kui";
const HOST: &str = "crates/bridge/src/host.rs";
const SAYS: &str = "crates/bridge/src/says.rs";

#[test]
fn every_choice_of_every_setting_does_something() {
    use kestrel_plugins::Kind as Control;
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/plugins/client");
    let (found, _) = folder(&[&built]);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (id, setting, file, piece) in ELSEWHERE {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        assert!(text.contains(piece), "Nothing reads {id}.{setting}.");
    }
    // Sparrow does the work of most SkyBlock plugins itself, each in one file.
    let engine = std::fs::read_dir(root.join("crates/sky/src/features")).unwrap();
    let engine = engine.map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap());
    let engine: Vec<_> = engine.collect();
    // What several of them have in common.
    let common = ["ctx", "lib", "net"]
        .map(|f| std::fs::read_to_string(root.join(format!("crates/sky/src/{f}.rs"))).unwrap());
    let mut dead = Vec::new();
    for (about, bytes) in found {
        let work = engine.iter().find(|text| {
            let id = format!("\"{}\"\n", about.id);
            text.contains(&id)
        });
        let own = |s: &&kestrel_plugins::Setting| !s.id.starts_with("look_");
        for (at, s) in about.settings.iter().enumerate().filter(|s| own(&s.1)) {
            let numbered = |id: &str| id.ends_with('_') && s.id.starts_with(id);
            let read =
                |e: &&(&str, &str, &str, &str)| e.0 == about.id && (e.1 == s.id || numbered(e.1));
            if ELSEWHERE.iter().any(|e| read(&e)) {
                continue;
            }
            let word = format!("\"{}\"", s.id);
            if work.is_some_and(|text| {
                let mut all = common.iter().chain([text]);
                all.any(|t| t.contains(&word))
            }) {
                continue;
            }
            let middle = ((s.min + s.max) / 2. / s.step.max(1e-9)).round() * s.step;
            let pairs: Vec<(f32, f32, String)> = match s.kind {
                Control::Choice => {
                    let n = s.choices.len();
                    let next = |i: usize| (i as f32, ((i + 1) % n) as f32, s.choices[i].clone());
                    (0..n).map(next).collect()
                }
                Control::Slider => vec![
                    (s.min as f32, middle as f32, "low".into()),
                    (middle as f32, s.max as f32, "high".into()),
                ],
                Control::Color => vec![(255., 16711680., "color".into())],
                Control::Toggle => vec![(0., 1., "on".into())],
                // A key counts while it is held, whichever it is.
                Control::Key => vec![(0., 1., "held".into())],
                Control::Drawing | Control::Text => vec![],
            };
            // The code of a plugin gets no more settings than these.
            if pairs.is_empty() || at >= 24 {
                dead.push(format!("{}.{} words", about.id, s.id));
                continue;
            }
            for (one, other, name) in pairs {
                let new = || Guest::new(about.clone(), &bytes).unwrap();
                let (mut a, mut b) = (new(), new());
                let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
                let mut game = Game::default();
                game.always.now = 5000;
                let alive = (0..1500).find(|turn| {
                    let turn = *turn;
                    if turn % 25 == 0 {
                        for (i, s) in about.settings.iter().enumerate().take(24) {
                            let keep = turn < 400 || dice.of(3) == 0;
                            game.settings[i] = match s.kind {
                                _ if keep => s.number(&s.default),
                                Control::Toggle => dice.of(2) as f32,
                                Control::Choice => dice.of(s.choices.len() as i32) as f32,
                                Control::Slider => {
                                    s.min as f32 + dice.part() * (s.max - s.min) as f32
                                }
                                _ => dice.of(16_777_216) as f32,
                            };
                        }
                    }
                    play(&mut game, &mut dice);
                    let with = |guest: &mut Guest, value: f32| {
                        let mut game = game;
                        if s.kind == Control::Key {
                            game.held[at] = value as u8;
                        } else {
                            game.settings[at] = value;
                        }
                        guest.update(&game)
                    };
                    let (a, b) = (with(&mut a, one), with(&mut b, other));
                    if let Err(e) = a.as_ref().and(b.as_ref()) {
                        dead.push(format!("{}: {e}", about.id));
                        return true;
                    }
                    a != b
                });
                // The first ones leave every other setting as it comes.
                if alive.is_some_and(|t| t >= 400) && s.needs.is_empty() {
                    dead.push(format!("{}.{} {name}, alone", about.id, s.id));
                }
                if alive.is_none() {
                    dead.push(format!("{}.{} {name}", about.id, s.id));
                }
            }
        }
    }
    assert!(dead.is_empty(), "These do nothing: {dead:#?}");
}

#[test]
fn every_change_reaches_the_game() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut code = String::new();
    for file in std::fs::read_dir(root.join("mod/src/kestrel")).unwrap() {
        code += &std::fs::read_to_string(file.unwrap().path()).unwrap();
    }
    code += &std::fs::read_to_string(root.join(HOST)).unwrap();
    for (name, ..) in kestrel_plugins::about::CHANGES {
        // Sparrow reads whether a plugin speaks from its description alone.
        // Only 26.4.1 has another hand, and its own code reads these.
        let known = *name == "speaks"
            || name.starts_with("other_")
            || code.contains(&format!("\"{name}\""));
        assert!(known, "Nothing carries out {name}.");
    }
}

#[test]
fn plugins_for_newer_fights_say_what_counts() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    game.duel.charge = 0.42;
    assert_eq!(texts(&run(&mut all, "attack_charge", &game)), ["42"]);
    (game.duel.charge, game.duel.critical) = (1., 1);
    let full = run(&mut all, "attack_charge", &game);
    assert_eq!(texts(&full), ["100", "Critical"]);

    // Without one there is nothing to say.
    assert!(run(&mut all, "shield", &game).rows.is_empty());
    game.duel.shield = Slot {
        id: 442,
        kind: 0,
        count: 1,
    };
    assert_eq!(texts(&run(&mut all, "shield", &game)), ["Ready"]);
    let wait = &mut game.duel.waits[0];
    (wait.id, wait.left, wait.whole) = (442, 2.5, 5.);
    assert_eq!(texts(&run(&mut all, "shield", &game)), ["2.5"]);
    assert_eq!(texts(&run(&mut all, "waits", &game)), ["2.5"]);

    assert!(run(&mut all, "totems", &game).rows.is_empty());
    game.duel.totems = Slot {
        id: 449,
        kind: 0,
        count: 3,
    };
    (game.duel.others[0].name, game.duel.others[0].count) = (Text::new("Ada"), 2);
    assert_eq!(texts(&run(&mut all, "totems", &game)), ["3", "2"]);

    game.duel.fell = 6.;
    assert!(run(&mut all, "mace", &game).rows.is_empty());
    game.duel.smash = 18.;
    assert_eq!(texts(&run(&mut all, "mace", &game)), ["6.0", "18.0"]);
    game.duel.gliding = 1;
    assert!(run(&mut all, "mace", &game).rows.is_empty());
}

#[test]
fn skyblock_plugins_say_what_counts() {
    let Some(mut all) = all() else { return };
    let mut game = Game::default();
    let ids: Vec<_> = all
        .keys()
        .filter(|id| id.starts_with("sky_"))
        .cloned()
        .collect();
    assert_eq!(ids.len(), 43 + 5);
    // Outside of SkyBlock none of them shows, whatever else is there.
    skyblock(&mut game.sky, &mut Dice(7));
    game.sky.on = 0;
    for id in &ids {
        assert!(run(&mut all, id, &game).rows.is_empty(), "{id}");
    }
    let mut game = Game::default();
    game.sky.on = 1;
    game.sky.purse = 1_234_567.;
    assert_eq!(texts(&run(&mut all, "sky_coins", &game)), ["1.23M"]);
    game.sky.purse += 60_000.;
    game.always.now = 120_000;
    let coins = run(&mut all, "sky_coins", &game);
    assert_eq!(texts(&coins), ["1.29M", "60.0k", "1.80M"]);

    let s = &mut game.sky;
    (s.slayer, s.slayer_state) = (Text::new("Sven Packmaster"), 1);
    (s.slayer_have, s.slayer_need, s.slayer_tier) = (4, 10, 4);
    let slayer = |all: &mut _, game: &Game| run(all, "sky_slayer", game);
    assert_eq!(texts(&slayer(&mut all, &game)), ["6 left", "IV"]);
    game.sky.slayer_state = 2;
    slayer(&mut all, &game);
    game.always.now += 12_300;
    assert_eq!(texts(&slayer(&mut all, &game)), ["Boss", "IV", "12.3"]);
    (game.sky.slayer_state, game.sky.slain) = (3, 1);
    assert_eq!(
        texts(&slayer(&mut all, &game)),
        ["Slain", "IV", "12.3", "1"]
    );

    (game.sky.floor, game.sky.score) = (Text::new("F7"), 301);
    let shown = run(&mut all, "sky_dungeon", &game);
    assert_eq!(texts(&shown)[0], "301 S+");
    game.sky.forges[0].name = Text::new("Drill Motor");
    assert_eq!(texts(&run(&mut all, "sky_timers", &game)), ["Ready"]);
}

/// Every number is written the same way: a name, the number and its unit, each by itself.
#[test]
fn numbers_names_and_units_are_told_apart() {
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/plugins/client");
    let (found, _) = folder(&[&built]);
    let unit = |word: &str| {
        matches!(
            word,
            "ms" | "FPS"
                | "CPS"
                | "XP"
                | "s"
                | "%"
                | "°"
                | "°C"
                | "GB"
                | "MB"
                | "blocks"
                | "block"
                | "mana"
                | "blocks/s"
                | "Blocks/s"
        )
    };
    let mut seen = std::collections::BTreeSet::new();
    for (about, bytes) in found {
        let mut guest = Guest::new(about.clone(), &bytes).unwrap();
        let (mut dice, mut game) = (Dice(7), Game::default());
        for _ in 0..200 {
            for (i, s) in about.settings.iter().enumerate().take(24) {
                game.settings[i] = match s.kind {
                    kestrel_plugins::Kind::Toggle => 1.,
                    kestrel_plugins::Kind::Choice => dice.of(s.choices.len() as i32) as f32,
                    _ => s.number(&s.default),
                };
            }
            play(&mut game, &mut dice);
            let shown = guest.update(&game).unwrap();
            for row in &shown.rows {
                let (label, value, own) = match row {
                    Row::Text {
                        label, value, unit, ..
                    } => (label.as_str(), value, unit),
                    Row::Item { value, unit, .. } => ("", value, unit),
                    _ => continue,
                };
                let id = &about.id;
                assert!(
                    !unit(label),
                    "{id} calls its number {label}, which is a unit"
                );
                let ends = value.chars().next().is_some_and(|c| c.is_ascii_digit())
                    && (value.ends_with(['%', '°'])
                        || value.rsplit_once(' ').is_some_and(|(_, w)| unit(w)));
                assert!(!ends, "{id} has a unit inside {value}");
                if !own.is_empty() {
                    assert!(unit(own), "{id} has the new unit {own}");
                    seen.insert(id.clone());
                    // Lists of things have no switches for this, only readouts do.
                    let named = about.setting("look_label").is_some();
                    let only = id == "direction";
                    assert!(
                        !named || only || !about.unit.is_empty(),
                        "{id} needs its unit in its description"
                    );
                }
            }
        }
        assert!(
            about.unit.is_empty() || seen.contains(&about.id),
            "{} never shows its unit",
            about.id
        );
    }
    for id in [
        "fps",
        "ping",
        "cps",
        "speed",
        "reach",
        "memory",
        "graphics_card",
        "build_limit",
    ] {
        assert!(seen.contains(id), "{id} in {seen:?}");
    }
}
