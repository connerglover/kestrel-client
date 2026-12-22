# Themes

The launcher has no look of its own. Everything on screen comes from a theme: layout, colors, text, pictures, animation, shortcuts and which pages exist. The Kestrel design is one theme that comes with the launcher, and it loads through the same code as yours.

## Make one

1. Open Settings, then Theme, and choose **Copy** next to any theme.
2. Choose **Open themes folder** and edit `theme.kui` in the new folder with any text editor.
3. Save. The launcher shows the change right away. If there is a mistake, the last working version stays up and a message gives the line and column.

If a theme ever hides the way out, press **Ctrl+Shift+Backspace** to return to the Kestrel theme.

To check a theme without opening it, run `kestrel-launcher --check FOLDER`. To draw it to a picture, run `kestrel-launcher --theme "my/NAME" --capture out.png`.

## A small theme

```
theme { api: 1  name: "Tiny" }
window { width: 700  height: 440 }

state count = 0
let green = #3a8a3e

part Big(name) {
  row {
    padding: [14, 30]  radius: 10
    fill: hover ? mix(green, #ffffff, 0.15) : green
    scale: pressed ? 0.97 : 1
    animate fill 140ms
    animate scale 300ms spring
    text { text: name  size: 20  weight: 700 }
  }
}

screen launcher {
  fill: #202020  color: #ffffff  align: center  justify: center  gap: 16  drag: true
  text { text: "Hello, " + player }
  row { on click { play() }  Big(running ? "Playing" : "Play") }
}
```

## Files

A theme is a folder with `theme.kui` and any fonts (`.ttf`, `.otf`) and pictures (`.png`, `.jpg`) it uses. Paths stay inside the folder. Themes are data: they can't run programs, open other files or use the network. Extra behavior belongs in plugins.

| Declaration | Meaning |
|---|---|
| `theme { api: 1 name: "..." author: "..." }` | Required details |
| `window { width height min_width min_height blur }` | Window size. `blur: true` asks for the system's frosted glass |
| `font "File.ttf"` | Adds a font. The first one becomes the default |
| `state name = value` | Something that changes while the launcher runs |
| `saved state name = value` | The same, but kept for next time |
| `let name = value` | A named value, worked out again whenever something changes |
| `part Name(a, b) { }` | A reusable piece. It sees its own values and the theme's names |
| `screen launcher { }` | What the launcher shows |
| `key "ctrl+k" { }` | A shortcut |

## Elements

`box` and `column` stack their contents, `row` puts them side by side. `text`, `icon`, `image` and `input` show content.

| Group | Properties |
|---|---|
| Size | `width` `height` `min_width` `max_width` `min_height` `max_height` `aspect` `grow` `shrink`. Use numbers or percentages |
| Layout | `padding` `margin` `gap` `align` `justify` `self` `wrap` `scroll` `clip`. Four sides are `[top, right, bottom, left]` |
| Placement | `absolute: true` with `left` `top` `right` `bottom` |
| Surface | `fill` `fill2` `angle` `radius` `border` `border_color` `shadow` `shadow_color` `shadow_y` `opacity` |
| Glass | `glass` is the blur strength. It blurs whatever is behind the element. `saturate` adjusts its color |
| Movement | `x` `y` `scale` |
| Text | `text` `size` `weight` `color` `font` `line` `spacing` `text_align` `wrap` |
| Icon | `path` (SVG path data) `view` `stroke`. A stroke of 0 fills the shape |
| Image | `source` `fit` `zoom` `focus_x` `focus_y` |
| Input | `bind` (a state) `placeholder` `limit` `autofocus` |
| Use | `label` `disabled` `drag` `modal` `default` `ring` `ring_width` |

`color`, `size`, `weight`, `font` and `ring` pass down to everything inside. `label` names a control for keyboard and assistive use. `modal` keeps focus inside a dialog. `default` is what Enter activates from a text field.

## Rules

- `if test { } else { }` and `each item in list { }` work anywhere inside an element. `each` also gives you `index`.
- `on click { }` runs actions. Other events are `submit`, `change`, `slide`, `outside`, `swipe_left` and `swipe_right`.
- `on slide { }` makes a slider. Inside it, `at` is the pointer's place from 0 to 1. Set `value` and `step` so that the arrow keys work too.
- `set name = value` changes a state. Anything else in an event is one of the launcher's actions below.
- `hover`, `pressed`, `focus` and `primed` describe the element they are used in. `primed` is true for the `default` element Enter would activate.
- `animate fill, x 200ms spring` eases those properties whenever they change. Choices are `smooth`, `out`, `linear` and `spring`.
- `enter 300ms { opacity: 0 y: 10 }` sets where a new element starts.
- `width`, `height` and `time` are the window size and a running clock. Using `time` keeps the launcher drawing.
- Functions: `mix` `alpha` `min` `max` `clamp` `round` `floor` `abs` `sin` `mod` `len` `lower` `upper` `first` `contains` `pick`.

## What the launcher provides

| Data | Contents |
|---|---|
| `player` `dark` `calm` | Player name, dark appearance, reduced motion |
| `profile` `profiles` | `id` `index` `name` `plugins` |
| `plugins` | `id` `name` `note` `on` |
| `servers` | `id` `name` `address` |
| `client` | `"java"` for the official game with Kestrel added, `"rust"` for any other build |
| `build` `builds` | `id` `name` `note` `options` `terminal` `ready` `official`. The official game is downloaded from Mojang |
| `download` | `on` and `percent` while the official game is being prepared. `running` is true then too |
| `themes` | `id` `name` `note` `here` |
| `settings.after` | `"hide"`, `"stay"` or `"close"` when the game starts |
| `running` `notice` `notice_log` `blur` `maximized` | Current situation. Show `notice` somewhere, since errors arrive there |

Actions: `play()` `join(server)` `profile_use(id)` `profile_step(n)` `profile_add(name)` `profile_remove(id)` `plugin_set(id, on)` `server_add(name, address)` `server_remove(id)` `client_use("java" or "rust")` `build_add()` `build_use(id)` `build_remove(id)` `build_options(id, text)` `build_terminal(id, on)` `player_set(name)` `setting(name, value)` `theme_use(id)` `theme_copy(id)` `themes_open()` `log_open()` `notice_clear()` `window_minimize()` `window_maximize()` `window_close()`.

## In-game menus

A theme can also have a `game.kui` with a screen called `game`. It replaces the pause menu, settings and death screen. The launcher passes a personal theme's folder to the game. Without the file, the game uses [Kestrel's](../themes/kestrel/game.kui).

| Data | Contents |
| --- | --- |
| `status` | `ready`, `paused`, `dead`, `terminal` or `save_failed` |
| `message` | Something to tell the player, or empty |
| `world` | `player`, `mode`, `seed` |
| `options` | Pages of game settings, each with `id`, `label` and `controls` |
| `shader` | `on`, `changed`, `preset`, `presets`, `packs`, `pages` |
| `calm` | Reduced motion |
| `more` | The game has a menu of its own, which `more()` opens |
| `looks` | Kestrel draws the world, so shader choices have an effect |

A control has `id`, `label`, `kind`, `on`, `text`, `at`, `step` and `choices`.

Actions: `resume`, `respawn`, `quit`, `save`, `discard`, `more`, `option_press(id)`, `option_choose(id, value)`, `option_slide(id, at)`, `shader_pack(id)`, `shader_preset(id)`, `options_reset`.

# HUD

`hud.kui` with a screen called `hud` is what shows while playing. It has no actions. Without the file, the game uses [Kestrel's](../themes/kestrel/hud.kui). `on` says whether a plugin or situation provides that value.

| Data | Contents |
| --- | --- |
| `fps` | `on`, `value` |
| `keys` | `on`, `forward`, `left`, `back`, `right`, `jump` |
| `place` | `x`, `y`, `z`, `facing` |
| `server` | `on`, `address`, `ping` |
| `calm` | Reduced motion |

# Game builds

**Minecraft 1.8.9** is always in the list. The launcher gets it from Mojang the first time and adds Kestrel to it as it starts. See [the real game](real-game.md).

The launcher's **Java** and **Rust** switch picks what Play starts. Java is Minecraft 1.8.9. Rust is the build you used last out of the ones you added.

A build is any game program on this computer. Settings keeps its location, so Play always starts the newest version after you rebuild it in place. Its output goes to `logs` in the launcher's data folder. Turn on **Open a terminal** for a build that takes typed commands. Its output then appears in that terminal instead.

One program can appear several times with different options. To add or update a build by name, run:

```
kestrel-launcher --add-build "Survival" path\to\game.exe --options "--guest" --terminal
```

Close the launcher first, since an open launcher saves its own copy of the list.

Each build starts in its own folder with its launch options. `{player}`, `{profile}` and `{server}` in the options are replaced with the current values. The `KESTREL_LAUNCH` environment variable also names a JSON file that a build can read:

```json
{
  "schema": 1,
  "player": "Robin",
  "profile": { "id": 1, "name": "Default" },
  "plugins": ["fps", "keystrokes"],
  "server": { "name": "Summit", "address": "summit.example" }
}
```

`server` is `null` when Play was used. A build that ignores this file still starts, but it won't know the chosen player, plugins or server.
