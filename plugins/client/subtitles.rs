// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::Sound;

const STAY: usize = 0;
const SIDE: usize = 1;
const STEPS: usize = 2;
const BLOCKS: usize = 3;
/// Closer than this it has no direction worth telling.
const NEAR: f32 = 2.;

/// How the names of a creature's sounds begin. The first that fits counts.
const CREATURES: &[(&str, &str)] = &[
    ("mob.zombiepig.", "Zombie pigman"),
    ("mob.zombie.", "Zombie"),
    ("mob.guardian.elder.", "Elder guardian"),
    ("mob.guardian.", "Guardian"),
    ("mob.horse.donkey.", "Donkey"),
    ("mob.horse.", "Horse"),
    ("mob.enderdragon.", "Ender dragon"),
    ("mob.endermen.", "Enderman"),
    ("mob.irongolem.", "Iron golem"),
    ("mob.magmacube.", "Magma cube"),
    ("mob.bat.", "Bat"),
    ("mob.blaze.", "Blaze"),
    ("mob.cat.", "Cat"),
    ("mob.chicken.", "Chicken"),
    ("mob.cow.", "Cow"),
    ("mob.creeper.", "Creeper"),
    ("mob.ghast.", "Ghast"),
    ("mob.pig.", "Pig"),
    ("mob.rabbit.", "Rabbit"),
    ("mob.sheep.", "Sheep"),
    ("mob.silverfish.", "Silverfish"),
    ("mob.skeleton.", "Skeleton"),
    ("mob.slime.", "Slime"),
    ("mob.spider.", "Spider"),
    ("mob.villager.", "Villager"),
    ("mob.wither.", "Wither"),
    ("mob.wolf.", "Wolf"),
    ("game.player.", "Player"),
    ("game.hostile.", "Monster"),
    ("game.neutral.", "Creature"),
];
const OTHERS: &[(&str, &str)] = &[
    ("game.tnt.primed", "TNT hisses"),
    ("creeper.primed", "Creeper hisses"),
    ("random.explode", "Explosion"),
    ("random.bowhit", "Arrow lands"),
    ("random.bow", "Bow or throw"),
    ("random.successful_hit", "Arrow hits"),
    ("random.break", "Item breaks"),
    ("random.chestopen", "Chest opens"),
    ("random.chestclosed", "Chest closes"),
    ("random.door_open", "Door opens"),
    ("random.door_close", "Door closes"),
    ("random.anvil", "Anvil"),
    ("random.click", "Click"),
    ("random.wood_click", "Click"),
    ("random.drink", "Drinking"),
    ("random.eat", "Eating"),
    ("random.burp", "Burp"),
    ("random.fizz", "Fizz"),
    ("random.splash", "Splash"),
    ("random.levelup", "Level up"),
    ("random.orb", "Experience"),
    ("random.pop", "Item picked up"),
    ("game.potion.smash", "Potion breaks"),
    ("fire.ignite", "Fire is lit"),
    ("fire.", "Fire"),
    ("item.fireCharge", "Fire charge"),
    ("fireworks.launch", "Rocket starts"),
    ("fireworks.", "Fireworks"),
    ("liquid.lava", "Lava"),
    ("liquid.water", "Water"),
    ("minecart.", "Minecart"),
    ("note.", "Note block"),
    ("portal.", "Portal"),
    ("records.", "Music disc"),
    ("tile.piston.", "Piston"),
    ("ambient.weather.rain", "Rain"),
    ("ambient.weather.thunder", "Thunder"),
    ("ambient.cave.", "Cave"),
];

fn is(id: &str, any: &[&str]) -> bool {
    any.iter().any(|a| id.contains(a))
}
fn said(id: &str, steps: bool, blocks: bool) -> Option<(&'static str, &'static str)> {
    let first = |all: &[(&str, &'static str)]| all.iter().find(|c| id.starts_with(c.0)).map(|c| c.1);
    if id.starts_with("step.") {
        return steps.then_some(("Footsteps", ""));
    }
    if id.starts_with("dig.") {
        return blocks.then_some(("Block", ""));
    }
    let Some(who) = first(CREATURES) else {
        return first(OTHERS).map(|name| (name, ""));
    };
    let walks = [".step", ".walk", ".gallop", ".soft", ".wood", ".hop"];
    if is(id, &[".death", ".die", ".kill", "zpigdeath"]) {
        Some((who, " dies"))
    } else if is(id, &[".hurt", ".hit", "zpighurt"]) {
        Some((who, " is hurt"))
    } else if is(id, &[".swim"]) {
        Some((who, " swims"))
    } else if is(id, &walks) && !id.starts_with("mob.zombie.") || id.ends_with(".step") {
        steps.then_some((who, " walks"))
    } else {
        Some((who, ""))
    }
}
fn side(s: &Sound) -> &'static str {
    match s.side {
        _ if s.far < NEAR => "",
        a if (-45. ..45.).contains(&a) => "Ahead",
        a if (45. ..135.).contains(&a) => "Right",
        a if (-135. ..-45.).contains(&a) => "Left",
        _ => "Behind",
    }
}

kestrel_sdk::plugin!(
    r##"{"id": "subtitles", "name": "Subtitles", "note": "Shows what you hear, and from which side.", "words": "captions sounds hearing deaf accessibility", "group": "HUD", "reads": ["sounds"], "settings": [
    {"id": "stay", "label": "Stay for", "kind": "slider", "default": 3.0, "min": 1, "max": 8, "step": 1, "unit": " s"},
    {"id": "side", "label": "Where it comes from", "kind": "toggle", "default": true, "note": "Not on servers that forbid such help."},
    {"id": "steps", "label": "Footsteps", "kind": "toggle", "default": false},
    {"id": "blocks", "label": "Blocks", "kind": "toggle", "default": false, "note": "When they are placed or broken."}
]}"##,
    () = (),
    |_, g, out| {
        let mut shown = [("", ""); 8];
        for (at, s) in g.heard.list.iter().enumerate() {
            if s.name.str().is_empty() || s.age as f32 > g.num(STAY) * 1000. {
                continue;
            }
            let Some(words) = said(s.name.str(), g.on(STEPS), g.on(BLOCKS)) else {
                continue;
            };
            if shown.contains(&words) {
                continue;
            }
            shown[at] = words;
            let side = if g.on(SIDE) { side(s) } else { "" };
            out.row(side, format_args!("{}{}", words.0, words.1));
        }
    }
);
