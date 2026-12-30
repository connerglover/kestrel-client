# Plugins

A plugin adds one thing to the game, such as a click counter, a zoom key or another crosshair. Kestrel's own are in [plugins/client](../plugins/client), and yours work the same way.

A plugin sees the parts of the game that its description names and answers with lines to show and values to change. It can't open files, use the network, run programs, read chat or move, aim or click for you. Chat search, notes, screenshots, PvP stats and profile switching belong to Kestrel itself and are not plugins. The theme decides what its lines look like.

# Install one

Drop its `.wasm` file on the launcher, or open Plugins and choose Add a plugin. The launcher checks it, says what it can see and change, and asks before adding it. It is copied to the `plugins` folder in Kestrel's data folder. A game that is open takes it over within a second.

You can also drop the file on the game's window. A new plugin stays off there until you turn it on under Plugins.

The plugin's page in the launcher has a Remove button and lists up to five earlier versions. **Go back to this** uses one of them again and keeps the current one in its place. An update that can see or change more than before is off until you turn it on again.

Every profile has its own choices. They are kept in `plugins.json`, which the launcher and the game share. Switching profiles inside the game switches the plugins too. The arrow beside Play starts the game without plugins, and the launcher offers that after a crash. Such a game ignores all choices and changes none of them.

# Sources

A source is a JSON file that lists plugins. Anyone can put one online. Kestrel comes with none and doesn't review them.

In the launcher, open Sources, choose Add a source and enter its address. Its page lists its plugins with Download buttons. A downloaded plugin stays off until you turn it on. Removing a source keeps the plugins you got from it.

Kestrel contacts a source only when you add it, choose Check for updates or download something. A download has to match the size limit, SHA-256, id and access that the source lists. That shows it is the file the source meant, not that it is safe. An update that can see or change more than before is turned off until you turn it on again.

To make one, put your built plugins in a folder and run:

```
python tools/plugin-source.py FOLDER --name "My plugins" --note "What they are for." --author You
```

Put the folder online with the `source.json` it wrote, such as in a GitHub repository, and share the address of `source.json`. To try it first, enter the file's full path as the address. After building a plugin again, run the same command. The version of each changed plugin goes up.

```json
{
  "kestrel": 1,
  "name": "My plugins",
  "note": "What they are for.",
  "plugins": [{
    "id": "low_health", "name": "Low health", "note": "Warns you when your health is low.",
    "author": "You", "version": "1.0.0", "file": "low_health.wasm",
    "sha256": "…", "reads": ["player"], "changes": []
  }]
}
```

`file` is a file beside the source or an `https://` address. The plugins in [`plugins/extra`](../plugins/extra) are examples that don't come with Kestrel.

# Write one

```rust
#![no_std]

const LIMIT: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "low_health", "name": "Low health", "note": "Warns you when your health is low.", "group": "HUD", "reads": ["player"], "settings": [
    {"id": "limit", "label": "Warn below", "kind": "slider", "default": 6.0, "min": 1, "max": 20, "step": 1, "unit": " health"}
]}"##,
    () = (),
    |_, g, out| {
        if g.player.health < g.num(LIMIT) {
            out.row("Health", g.player.health as i32);
        }
    }
);
```

The three parts are the description, what the plugin remembers and what it starts as, and the code that runs on every update. [combo.rs](../plugins/client/combo.rs) remembers something and [zoom.rs](../plugins/client/zoom.rs) uses a key.

Build it with Rust and its `wasm32-unknown-unknown` library:

```
python -B tools/build-client-plugins.py --source low_health.rs --out built
```

Without `--source` the command builds all of Kestrel's own.

## Try it while you write it

In the launcher, open Plugins and choose a file under **Make your own**. The page loads each build as soon as it is there and shows what the plugin answers, its messages, and the time and memory it needs. Choose between playing, fighting and a lost server, and set the health and ping it sees.

The plugin is also added and turned on, so an open game follows along. When a new build doesn't start, the last working one keeps running. What a plugin remembers starts over with each build.

# Description

| Field | Value |
| --- | --- |
| `id` | Up to 32 lowercase letters, digits and `_`. Kestrel's own names are taken |
| `name` `note` `group` | Its name, one sentence about it and the heading it is listed under |
| `words` | Optional. What else people call it, so that the search finds it by those names too, such as `media music spotify` |
| `version` `author` | Optional. Shown when adding it and in the list of earlier versions |
| `versions` | Optional. The versions of Minecraft it is for, such as `["1.8.9"]`. In the others it isn't there. Without it, the plugin is for `1.8.9` and `26.4.1`. A setting can have it too, and is only shown there |
| `reads` | What it needs to see. The rest stays 0 |
| `changes` | What it can change. Other changes are ignored |
| `settings` | Up to 160, in the order the code counts them. The code gets the first 24. The rest are for what Kestrel itself draws |
| `look` | Which look settings it has. See below |
| `on` | `true` when it starts turned on |
| `sizes` | It has a widget for the pause menu, in these sizes: `small`, `wide` and `large`, its usual one first |
| `screen` | A screen of its own. See [below](#a-screen-of-its-own) |
| `colors` | One sentence about what its colors mean. With it the player can choose one color instead |
| `unit` | The unit of its number, such as `ms`. It gives the player a switch that hides units |
| `nameless` | `true` when the name of its number starts hidden, because the unit or the value says enough |
| `quick` | `true` to run 120 times a second, for lines that move with the view |

A setting has an `id`, `label`, `kind`, `default` and an optional `note`. `under` puts a heading above it. `needs` hides it while it would do nothing: the `id` of an earlier toggle that has to be on, such as `["hold"]`, or of an earlier choice and which of its choices count, such as `["fill", "One side", "The block"]`.

| Kind | Needs | In code |
| --- | --- | --- |
| `toggle` | | `g.on(n)` |
| `slider` | `min` `max` `step`, optional `unit` | `g.num(n)` |
| `choice` | `choices` | `g.choice(n)`, counted from 0 |
| `color` | A default such as `"#ff4d4d"` | `g.num(n)` |
| `drawing` | `choices` with the codes of drawings to begin with, and a default. [sketch.rs](../crates/plugins/src/sketch.rs) says how lines, circles and arcs are written. It fills the crosshair when its shape is 7, so it only suits a crosshair | |
| `text` | A default, which can be empty. Up to 100 letters | Only for Kestrel's own plugins, since `g` holds numbers |
| `key` | A [key number](../crates/plugins/src/panel.rs), or 0 for none | `g.held(n)` |

A plugin only says what it shows. Its letters, colors, corners and border come from the theme of the HUD that the player chose, or from a look of its own that they gave it. Every plugin in the groups HUD, Movement and SkyBlock also gets the same settings: a scale, whether the name shows and, with `unit`, whether the unit shows. Kestrel adds them, so the plugin does nothing for it. `"look": ["size"]` keeps only some of `size` `word`, for a plugin whose number has no name.

Every number on the HUD is a name, a number and a unit, such as Ping, 42 and ms, or Frame rate, 240 and FPS. Send the three apart with `out.measure`. A unit is never the name, and never part of the number.

A theme reads every setting of a plugin in `plugins.ID.opt`, such as `plugins.keystrokes.opt.gap`. A setting that is only about drawing needs no code in the plugin.

# What it can see

[live.rs](../crates/sdk/src/live.rs) lists every field.

| `reads` | In code | Holds |
| --- | --- | --- |
| Always there | `g.always` | Frames per second, the date and time, and memory use |
| `keys` | `g.keys` | Movement keys, clicks |
| `player` | `g.player` | Position, direction, health, food, armor, movement |
| `items` | `g.items` | What you hold, wear and carry, and your effects. `g.extra` has how many you have of the items the player named, armor protection, and `g.got.points` the experience you collected |
| `world` | `g.world` | Time, weather, light, biome, resource pack |
| `server` | `g.server` | Address, ping, player count |
| `fight` | `g.fight` | Your hits, hits on you, and the reach of your last hit |
| `aim` | `g.aim` | Whether you aim at a player you can see and reach. `g.act` has the same for any other creature, and how far a bow is drawn |
| `frames` | `g.frames` | How long each of the last 120 frames took |
| `card` | `g.card` | Name, load, heat and memory of the graphics card. What its driver doesn't say is -1 |
| `places` | `g.places` | Up to 16 places you marked in your notes, nearest first |
| `wheel` | `g.wheel` | How far the mouse wheel turned |
| `sounds` | `g.heard` | Up to 8 sounds you could hear in the last ten seconds, with the side they came from. On Hypixel without the side |
| `block` | `g.block` | The block you look at, whether your tool can harvest it and how far it is broken |
| `creatures` | `g.around` | How many of each kind of creature you see. No players |
| `duel` | `g.duel` | What fights go by since Minecraft 1.9: attack charge, shield, totems, how far you fell and which items have to wait. All 0 in 1.8.9 |
| `sky` | `g.sky` | What Hypixel SkyBlock shows about you: health and mana, coins, pet, skill, commissions, slayer, dungeon, garden, timers and drops. Kestrel reads the text and passes on only the values. `on` is 0 anywhere else. Most plugins of this group are only a name and settings: what they do is in `crates/sky`, which other plugins can't use |
| `news` | `g.news` | The last short message from Kestrel, such as the totals after a match |

It never learns who other players are or where they are. `aim` is a yes or no about the player under your crosshair, within your own reach and not invisible.

Unless the player turns off "Keep to servers' rules", on Hypixel `aim` and `g.act.creature` are always no and `g.aim.off` is set. Its [rules](https://support.hypixel.net/hc/en-us/articles/6472550754962) forbid what they don't clearly allow, and a crosshair that reacts to players is not on the list. The servers are in `NO_AIM` in [book.rs](../crates/bridge/src/book.rs).

# What it can show and change

| Call | Shows |
| --- | --- |
| `out.row(label, value)` | A line of text |
| `out.row_in(tint, label, value)` | The same in a color, or in the theme's with `None` |
| `out.measure(tint, name, number, unit)` | A number with its name and unit |
| `out.key(name, down)` | A key that lights up |
| `out.key_note(name, down, note)` | The same, with text below its name |
| `out.item(id, kind, left, value)` | An item with a text beside it. `left` is its remaining use, from 0 to 1 |
| `out.item_measure(id, kind, left, number, unit)` | The same with a number and its unit |
| `out.effect(id, name, value)` | An effect with its icon |
| `out.effect_in(tint, id, name, value)` | The same with its value in a color |
| `out.slot(id, kind, count)` | A stack in a grid. An `id` of 0 is an empty place |
| `out.mark(at, kind, name)` | A word on a line, such as on a compass. `at` runs from 0 to 1 |
| `out.bars(values)` | Bars from 0 to 1, each with whether it stands out |
| `out.button(name)` | A button, in the pause menu and on a screen |
| `out.set(change, value)` | Nothing. It changes the game while the plugin keeps saying so |

`Fixed(number, decimals)` and `Clock(seconds)` write numbers as `3.06` and `1:27`. `grade(value, steps)` says how good a number is, from `GOOD` over `WARN` to `BAD`. Those three go wherever a color does. The player's theme decides how they look, so they fit it. A color of your own such as `0xff8000` is made lighter or darker when it couldn't be read on the player's background.

[about.rs](../crates/plugins/src/about.rs) has every change with its lowest and highest value. A value outside them is moved to the nearest one.

# Widgets for the pause menu

A plugin in the group `Pause menu` shows there instead of on the HUD. The player adds it with Edit widgets. `g.clicked("Add")` is true once after that button was used. [counter.rs](../plugins/extra/counter.rs) is a whole one, and the game shows it under Edit widgets, Make your own.

What plays on the computer isn't given to plugins.

A plugin in another group gets a widget with `sizes`. What it says after `out.widget()` shows there, and what it said before that on the HUD.

# A screen of its own

`"screen": {"icon": "clock", "width": 400, "height": 470, "key": "open"}` gives a plugin a screen. `key` is the `id` of a setting of the kind `key`, and opens and closes it. The quick menu lists it too, and so does the plugin's page. The width is 280 to 1000 and the height 160 to 700. Narrow windows make it smaller. The icons are in `ICONS` in [about.rs](../crates/plugins/src/about.rs).

The frame is always Kestrel's, with the plugin's name and author on it, so that no plugin can pose as the game or as Kestrel. Its settings are on a second page. What the plugin says after `out.screen()` shows there. `g.open()` says whether anyone is looking.

| Call | Shows |
| --- | --- |
| `out.tab(name, open)` | One of a few pages. `g.clicked(name)` when it is chosen |
| `out.huge(text)` `out.note(text)` | One large line, and a sentence |
| `out.nothing(text)` | What it says while there is nothing yet |
| `out.main_button(name)` | The button for the main step |
| `out.careful_button(name, question, text)` | A button that asks first |
| `out.field(hint, button)` | A text field. `g.typed(button)` is what was sent, up to 96 bytes |
| `out.check(id, name, done)` | Something to tick off. `g.checked()` and `g.deleted()` give the `id` |
| `out.head(names)` `out.line(tint, values)` | A table, with numbers on the right |
| `out.chart(name, values)` | Bars with a name above them |

Tabs, a large line, buttons and a field at the start stay at the top. The rest scrolls.

Whole ones: [laps.rs](../plugins/extra/laps.rs) is a stopwatch with a widget, [to_do.rs](../plugins/extra/to_do.rs) has a field and ticks, and [fights.rs](../plugins/extra/fights.rs) has pages, a table and a chart. Plugins can't save anything yet, so the list in To do is gone when the game closes.

# Limits

When a new version wants to see or change more than the one in use, Kestrel asks the player first and keeps the old one until then.

A plugin is one file of up to 512 KB that uses up to 8 MB of memory and shows up to 64 lines. It runs 20 times a second, or 120 times when it uses keys or is `quick`. One that takes too long or fails is turned off with a message, and the game goes on.

Some servers don't allow freelook and similar features. Check the rules where you play.
