# Themes

The launcher has no look of its own. Everything on screen comes from a theme: layout, colors, text, pictures, animation, shortcuts and which pages exist. The Sparrow design is one theme that comes with the launcher, and it loads through the same code as yours.

## Make one

1. Open Settings, then Theme, and choose **Copy** next to any theme.
2. Choose **Open themes folder** and edit `theme.kui` in the new folder with any text editor.
3. Save. The launcher shows the change right away. If there is a mistake, the last working version stays up and a message gives the line and column.

If a theme ever hides the way out, press **Ctrl+Shift+Backspace** to return to the Sparrow theme.

To check a theme without opening it, run `kestrel-launcher --check FOLDER`. To draw it to a picture, run `kestrel-launcher --theme "my/NAME" --capture out.png`.

## Edit it on screen

Choose **Edit this theme** in Settings, or press Ctrl+E. A theme that comes with Sparrow is copied first, so the original stays. The editor changes the same `theme.kui` that you can open in a text editor. Your comments and formulas stay, and a change made in either place shows in the other.

- Click to select, double-click to go further in, Ctrl+click for the innermost element, Shift+click to add. Drag to move, reorder or resize.
- V move, H move the canvas. The other tools draw a box, row, column, text or icon. Ctrl+wheel zooms and the middle button moves the canvas.
- Ctrl+Z and Ctrl+Y undo and redo. The arrow keys move by 1, or 10 with Shift.
- With nothing selected, the right side shows the theme's own colors and numbers.
- **Effects** has rotation, glow, mask, blend and a border picture. **Choose** next to a picture, or a picture dropped on the window, copies a PNG or JPEG of up to 4096 by 4096 into the theme's folder.
- The lock in the layers, or Ctrl+Shift+L, protects an element and everything in it from changes.
- With three or more elements selected, **Space evenly** makes the gaps between them equal.
- The buttons at the top left show the page in other window sizes. The rulers count in the page's own units.
- **Try it** lets you click through the page. What its buttons would do in the launcher is left out.
- Elements inside a part change everywhere the part is used.

### The HUD

**Edit HUD** in the quick menu or the settings arranges whole elements over the real game, or over the landscape of the main menu, where every plugin that is on shows an example. What the editor changes is saved at once, and Ctrl+Z also takes back switches, settings and themes.

- Drag an element to move it. It snaps to the edges, the middle and its neighbors, unless Alt is held. The corner changes its scale.
- Click an element for its settings, its scale and position, and its theme. Right-click has more, such as copying its look to another. Delete turns it off.
- Drag over several, or Ctrl+A, to line them up, space them evenly, keep them together, lock them or turn them off. Elements that stay together share a `together` name in `hud.kui`.
- **Plugins** turns elements on, and adds a text, picture or box of your own. **Theme** changes how the whole HUD looks.
- **Preview** shows the HUD on another screen, and what only appears sometimes. It changes nothing.
- **Parts** opens one element with everything above. If other elements use the same part, the first change gives this one a copy, so the others stay. The list at the top left has the other elements and the menus.

Ctrl+Shift+Backspace returns to the default theme if yours becomes unusable. The editor has its own look, so your theme can't break it. In the game it opens from **Parts** while you arrange the HUD, or with Ctrl+E on a menu page.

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
| `window { width height min_width min_height blur }` | Window size. `blur: true` asks for the system's frosted glass. `behind: true` asks for a picture of what the window covers |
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
| Surface | `fill` `fill2` `angle` `radius` `border` `border_color` `dash` `shadow` `shadow_color` `shadow_y` `opacity`. `dash` breaks the border into pieces of that length |
| Effects | `glow` is how far light reaches around the element, in `glow_color`. `rotate` turns it and its contents around its middle, in degrees. `mask` is `"rounded"` or `"circle"` and cuts the contents too. `blend` is `"add"` or `"multiply"`. Glass always blends normally |
| Border picture | `border_picture` is a picture whose corners keep their size while the rest fits the element. `edge` is how much of the picture's sides the corners take, in its pixels (16 without it). `edges: "repeat"` repeats the sides instead of stretching them |
| Glass | `glass` is the blur strength. It blurs whatever is behind the element. `saturate` adjusts its color. `bend` makes it a pane with a round edge that refracts what is behind: `bend` is its thickness, `bevel` the width of the round edge, `shine` the highlight and `fringe` the color split |
| Movement | `x` `y` `scale`. A percentage in `x` or `y` is of the element's own size, so `left: 50%  x: -50%` centers it |
| Text | `text` or `runs` `own` `size` `weight` `color` `font` `line` `spacing` `text_align` `wrap` `shadow`. `runs` is a list of pieces, each with `text` `color` and, if needed, `bold` `slanted` `under` `struck`. Pieces with `name: true` use `name_font`, a third larger, and `name_color`. `shadow` is how far down and right a copy lies, in `shadow_color`. With `shadow_tint: 0.25` the copy has each piece's own color, that much as bright. Themes are written in English, and Sparrow translates `text`, `label` and `placeholder` as it draws them. `own: true` keeps what a person named or wrote as it is, and `runs` always stay |
| Icon | `path` (SVG path data) `view` `stroke`. A stroke of 0 fills the shape |
| Image | `source` `fit` `zoom` `focus_x` `focus_y`. `cut: [x, y, width, height]` shows a part of the picture, measured as if the whole were `cut_of` wide (256 without it). `crisp: true` keeps its pixels sharp. `pack: "gui/widgets"` takes that picture from the player's resource pack, or from Minecraft, and shows `source` or `border_picture` when neither has it. This works in the HUD and the menus in the game |
| Input | `bind` (a state) `placeholder` `limit` `autofocus` `text_align`. `lines: true` takes several lines. `caret: "end"` starts after the text instead of selecting it |
| Use | `hidden` `piece` (a name the program looks for) `label` `disabled` `drag` `modal` `default` `ring` `ring_width` `locked` (only for the editor) |

`color`, `size`, `weight`, `font`, `ring` and `pixel` pass down to everything inside. With `pixel: 2`, corners go in steps of two pixels, as many as fit the `radius`. `label` names a control for keyboard and assistive use. `modal` keeps focus inside a dialog. `default` is what Enter activates from a text field. `autofocus` moves the keyboard to an element when it appears or when the value turns true.

## Rules

- `if test { } else { }` and `each item in list { }` work anywhere inside an element. `each` also gives you `index`.
- `on click { }` runs actions. Other events are `submit`, `change`, `leave`, `slide`, `outside`, `swipe_left` and `swipe_right`. A text field gets `leave` when the player goes somewhere else. A `modal` box gets `outside` when the player clicks beside it. If it doesn't cover the window, the click also reaches what is there, and the button that opened it closes it.
- `on slide { }` makes a slider. Inside it, `at` is the pointer's place from 0 to 1 and `down` is the same from top to bottom. Set `value` and `step` so that the arrow keys work too.
- `on carry { }` lets the player drag one entry of an `each` onto another, or move it with the arrow keys. Inside it, `over` is the place in the list it was carried to. With `animate x, y` the others glide out of the way.
- `set name = value` changes a state. Anything else in an event is one of the launcher's actions below.
- `hover`, `pressed`, `focus` and `primed` describe the element they are used in. `primed` is true for the `default` element Enter would activate.
- `animate fill, x 200ms spring` eases those properties whenever they change. Choices are `smooth`, `out`, `linear` and `spring`.
- `enter 300ms { opacity: 0 y: 10 }` sets where a new element starts.
- `flow: 200` makes everything inside an element take that many milliseconds to change by itself. What is new fades in unless it has an `enter`, what goes away fades out, and what gets another place or size moves there. Set it on the screen, and `flow: 0` on parts that should change at once. Absolute elements only move along while what they are in changes its size, so a slider's knob stays at the pointer. Nothing waits while the window is resized, something is dragged, or the player chose reduced motion.
- `width`, `height` and `time` are the window size and a running clock. Using `time` keeps the launcher drawing.
- `scroll: end` keeps showing the end while more is added, unless the player scrolled up. With `default: true` it also takes the wheel and the page keys while the pointer is elsewhere. In a box with a `max_height` a list also needs `min_height: 0`, so that it may be shorter than what is in it.
- `bind: name` on a scrolling element keeps its place, from 0 to 1, in a state. Setting the state scrolls. A state called `name_size` gets the share that fits, for drawing a scrollbar.
- Functions: `mix` `alpha` `min` `max` `clamp` `round` `floor` `ceil` `abs` `number` `sin` `mod` `len` `lower` `upper` `first` `contains` `pick` `filter` `sort` `toggle` `pack` `tint` `tones` `code`. `tint(at, strong, bright)` makes a color from its place on the color wheel, its strength and its brightness, each from 0 to 1. `tones(color)` lists the same three, and `code(color)` writes it as `#rrggbb`. `pack(list, columns)` gives each entry its place in a grid: `x` and `y` from its `wide` and `high`, and `lines`, how many the grid has. `filter(list, "name", text)` keeps the items whose `name` has the text in it. With a number, `true` or `false` instead of text, it keeps those that are exactly that. `sort(list, "name")` puts them in order by a field, words from A to Z and numbers from the largest down. `toggle(list, item)` is the list without the item, or with it if it wasn't in there, for what is folded open. `range(n)` is the list from 0 up to n, for at most 200.

## What the launcher provides

| Data | Contents |
|---|---|
| `player` `dark` `calm` `sounds` | Name of the player who is signed in, or else the chosen one, dark appearance, reduced motion, and whether the launcher clicks. The sounds come from the controls themselves, so every theme has them |
| `account` | `state` (`out`, `waiting` while the browser is open, or `in`) `id` `name` `face` (a picture, or empty) `guest` (the name used while signed out) `needed` (Play needs a sign-in first). Themes never see anything secret |
| `profile` `profiles` | `id` `index` `name` `plugins` `game` (its game settings in short) `look` `look_changed` `hud` (true once the player changed the HUD or menus) `theme` `account` `account_id` (both empty when it plays as whoever is signed in) `backups` (how many) `played` (such as `5 hours 2 minutes`, or empty) |
| `profile_names` | Every profile's name in lower case, to tell that a name is taken |
| `accounts` | Everyone who is signed in: `id` `name` `face` `here` (in use) |
| `places` | Worlds and servers to go back to, the latest first: `kind` (`world` or `server`) `world` (its folder) `server` (its id) `name` `note` `picture` (or empty) |
| `shots` | The latest three screenshots: `name` `picture` |
| `connections` | What the launcher sent out today, the latest first: `time` `who` `why`. It is kept for a week in `connections.json` on this computer |
| `update` | `version` `on` (this build has a place for updates) `busy` `looked` `next` (empty, or the newer `version` with `date` `notes` `skipped`) `ready` (it is here and waits for a restart) `before` (the version to change back to, or empty) |
| `flight` | The land outside, which follows the clock and the chosen version: `picture` `w` `h` `hour` (from 0 to 24), and `lands`, a small picture for each version, 1.8.9 first (empty while there is only one). It is only drawn while an image shows it. Use `crisp: true` |
| `opening` | The start screen: `on` (it covers the window) `picture` `w` `h` `open` (from 0 to 1, how far its light has opened). Only a theme that uses it and `flight` has a start screen. Bring the window in while `open` grows |
| `playing` | The world or server that the running game was started for, or empty |
| `plugins` | See [plugins in menus](#plugins-in-menus) |
| `sources` | `address` `name` `note` `updates` (how many) `plugins`. Those have `id` `name` `note` `author` `version` `sees` `on` `coming` (being downloaded) and `state`: `get`, `have`, `update`, or `other` when a plugin from elsewhere has its id |
| `versions` | Every version of the plugins the player added: `plugin` `file` (empty for the one in use) `name` `note` |
| `adding` | Empty, or the plugin file that was dropped or chosen: `problem` `file` `name` `note` `version` `author` `sees` `old` (the version it replaces) |
| `making` | Empty, or the plugin being written: `name` `file` `state` (`waiting`, `good`, `odd` or `bad`) `running` `again` `when` `problem` `values` (controls for its test data) `shows` `cost` `memory` `lines` (its messages) |
| `design` | Empty, or the shader settings designer. `open` is false with `packs` (`id` `name`), or true with `name` `changed` `page` `pages` (`name` `index` `here`) `items` (`id` `label` `note` `kind` `low` `high` `step` `choices` `when`) `shows` (the page as players see it) `switches` (`id` `name`) `last` (the setting added last) |
| `sources_busy` | True while sources are being read |
| `listening` | The setting that waits for a key |
| `servers` | `id` `name` `address` `status` (such as `12 of 100 playing, 34 ms`, after `servers_ask()`) |
| `rules` | Which profile the game picks: `on` and `list`, each with `id` `server` (empty for the player's own worlds) `world` and `world_name` (empty for all of them) `profile` `profile_id` |
| `client` | `"java"` for the official game with Sparrow added, `"rust"` for any other build |
| `build` `builds` | `id` `name` `note` `options` `terminal` `ready` `official`. The official game is downloaded from Mojang |
| `download` | `on` and `percent` while the official game is being prepared. `running` is true then too |
| `themes` | `id` `name` `note` `here` `own` (in the player's themes folder, so it can be shared) |
| `settings.menus` | Menus of the game, `"familiar"` or `"kestrel"` |
| `dropping` | Files are held over the window |
| `settings.after` | `"hide"`, `"stay"` or `"close"` when the game starts |
| `settings.daily` `settings.offer` | Back up the profile in use once a day, offer to start without plugins after a crash |
| `settings.languages` | What the launcher can speak, each with `id` `name` `on` |
| `settings.larger` | How large the launcher is: 100, 125 or 150 percent |
| `settings.updates` `settings.tests` | Look for a new version when the launcher opens, offer test versions |
| `settings.keep` | How many automatic backups to keep for each profile: 10, 30, or 0 for all |
| `setup` | `on` while the first setup should show, `look` (the shader: `competitive`, `classic`, `enhanced`, `fantasy` or `photoreal`, or empty), `best` (the one of these to recommend), `looks` (a picture of each of the five), `hud` (`Sparrow`, `Classic`, `Minecraft` or another theme of the HUD), `imported` (an import put settings in the profile) and `machine`: empty, or `name` `note` `strong` (has its own graphics card) `chunks` `frames` `frames_note` `same` (nothing would change) `rows` (as in the game's [`advice`](#in-game-menus)) |
| `controls` | The settings players change most, to show like the [options of a plugin](#plugins-in-menus) |
| `launchers` | `id` `name` `note` `there` (false once its folder turned out to be missing) of launchers to import from |
| `import` | `state`: empty, `looking`, `choose` (with `places`), `nothing`, `found` (with `parts`), `copying` or `over`. `from` `note` `places` (`id` `name` `note`) `parts` (`id` `name` `note` `on`). While copying: `title` `name` and `at`, from 0 to 1. `stopped` is true when it is over because the player stopped it |
| `file_kinds` | `id` `name` `count` (empty until it is known, or if there are none) |
| `packs` | Resource packs on Modrinth: `looking` `problem` `more` `mine` (how many came from there) `updating` and `rows`: `id` `name` `author` `note` `downloads` `picture` `have` `coming` |
| `files` | `kind` `count` `more` `total` `looking` `bin` (where deleted files go) `large` (the picture that `file_look` asked for, or empty) and `rows`: `id` `name` `note` `picture` (comes a few at a time, or empty) `fixed` (comes with Sparrow) `held` (what uses it) `world` (a world backup) `backup` `profile` `gone` (for a profile backup, as in `backups`) |
| `share` | Empty, or `name` and `parts` of the profile that is about to be saved as a file |
| `shared` | Empty, or a file someone shared: `problem`, or `name` `profile` (false for a theme) `size` `parts` `missing` `missing_names` (plugins the player doesn't have) |
| `news` `news_state` | Mojang's latest Java Edition news: `title` `date` `kind` (`release`, `snapshot` or `news`) `text` (paragraphs) `link`. The state is `loading`, `offline` or empty. The launcher only asks Mojang when the theme uses `news` |
| `desktop` | With `behind: true` on Windows: `picture` for an image's `source`, `x` `y` `w` `h` to place it, and `light`, the brightness behind the title bar from 0 to 1. The picture is taken when the window opens, gets focus or is dragged. It stays in memory and is never saved or sent |
| `backups` | `id` `profile` `gone` (its profile was deleted) `name` `why` (`made`, `update`, `restore`, `delete`, `daily`) `age` `size`, newest first |
| `backups_gone` `backups_broken` | How many backups belong to deleted profiles, and how many can't be read |
| `restore` | After `backup_look`: `backup` `to` (the profile) `damaged` `changes`, each with `name` and `note` |
| `damaged` | Empty, or what couldn't be read and was set aside |
| `settings.start` | How the official game starts here: `memory` (in gigabytes, 0 is Sparrow's choice) `automatic` (what Sparrow chooses, such as 2.5) `memories` (what this computer has enough for) `size` (empty is Minecraft's own) `sizes` `strong` with `cards` (whether it can be chosen) `gamemode` `overlay`, each with `has_` in front for whether this computer has it, `java` `environment` `through` |
| `crash` | Empty, or `profile` `safe` `minutes` `plugins` `names` (the plugins in one text) `reason` `advice` (both empty when nobody knows why) when the last game crashed. `plugins` were turned on since a game last closed normally |
| `launch` | Empty, or the start that launch control shows: `state` (`starting`, `open`, `stopped`, `forced` or `crashed`) `opened` (every step is done) `profile` `step` `seconds` `steps`, each with `name` `state` (`done`, `now`, `wait` or `bad`) `time`, and the log: `lines`, each with `time` `kind` (`plain`, `kestrel`, `warning` or `error`) `text`, `more` (earlier lines that don't show) `find` `show`. Builds that aren't the official game have no steps. A theme that uses `launch` gets its state `page` set to `"launch"` when a game starts, crashes or was stopped, and to `"home"` when it closed normally. Its state `log_find` is emptied at each start. The launcher then stays until the game is open before it hides. With `settings.launch` off, the page never opens by itself and the launcher hides right away |
| `running` `notice` `notice_act` `notice_log` `blur` `maximized` | Current situation. `notice_act` is the name of a button for the notice, `Undo` or `Show it`, or empty. Show `notice` somewhere, since errors arrive there |

Actions: `play()` `play_safe()` (without plugins) `play_with("java" or "rust")` (for one game) `join(server)` `world_play(folder)` `shot_show(index)` (in its folder) `shortcut("profile" or "server", id)` (on the desktop) `update_look()` `update_get()` `update_use()` (restarts) `update_back()` (restarts) `update_skip(version)` `start_set(name, value)` (one of `settings.start`) `report_save()` `report_share()` (puts the crash report on mclo.gs, so ask first) `sign_in()` (also adds another account) `sign_cancel()` `sign_out()` (the one in use) `account_use(id)` `account_remove(id)` `profile_use(id)` `profile_step(n)` `profile_add(name)` (a copy of the one in use) `profile_new(name)` (Sparrow's defaults) `profile_duplicate(id, name)` `profile_rename(id, name)` `profile_remove(id)` (keeps a last backup) `profile_erase(id)` (keeps none) `profile_account(id, account)` (`""` for whoever is signed in) `profile_copy(part, from, to)` (`"game"`, `"look"` or `"hud"`, and backs up first) `hud_reset(id)` `rules_use(on)` `rule_set(id, server, world, name, profile)` (0 for a new one. The world is its folder) `rule_remove(id)` `backup_make(profile)` `backup_look(backup, profile)` (fills `restore`) `backup_restore(backup, profile)` `backup_add(backup)` (as a new profile) `backup_remove(backup)` `backups_open()` `damaged_open()` `damaged_clear()` `crash_clear()` `plugin_set(id, on)` `plugin_reset(id)` `plugin_add()` `plugin_remove(id)` `source_add(address)` `source_remove(address)` `source_refresh()` `source_get(address, id)` `option_press(id)` `option_choose(id, choice)` `option_slide(id, at)` `option_type(id, text)` `option_reset(id)` `key_listen(id)` `server_add(name, address)` `server_remove(id)` `servers_ask()` `client_use("java" or "rust")` `build_add()` `build_use(id)` `build_remove(id)` `build_options(id, text)` `build_terminal(id, on)` `player_set(name)` `setting(name, value)` `theme_use(id)` `theme_copy(id)` `theme_edit()` `themes_open()` `theme_share(id)` `profile_share(id)` (fills `share`) `share_save()` `share_clear()` `shared_add()` (asks for a file and fills `shared`) `shared_take()` `shared_clear()` `tick(list, id)` (a part of `"import"`, `"share"` or `"shared"`) `import_from(id)` `import_folder()` `import_place(id)` `import_copy()` `import_stop()` `import_clear()` (copying goes on) `plugin_take()` and `plugin_leave()` (answer `adding`) `plugin_back(id, file)` `making_pick()` `making_stop()` `design_packs()` `design_new()` `design_open(id)` `design_page(index)` `design_page_add(name)` `design_page_remove()` `design_move(id, place)` `design_put(id, label, kind, low, high, step, choices, when)` `design_remove(id)` `design_save()` `design_close()` `design_file()` `packs_find(text)` (resource packs on Modrinth, which fills `packs`) `packs_more()` `pack_get(id)` `packs_update()` `files_show(kind)` `files_find(text)` `files_more()` `files_open()` `file_show(id)` `file_look(id)` (fills `files.large`) `file_open(id)` (a log) `file_delete(id)` `file_restore(id)` (a world backup) `setup_look(shader)` (a name such as `"enhanced"`) `setup_hud(name)` (`"Sparrow"`, `"Classic"` or `"Minecraft"`) `setup_speed()` `speed_use()` (the recommended settings, after a backup) `setup_done()` `log_open()` `launch_stop()` (cancels a start, or ends the game at once, so ask first when it is open) `launch_find(text)` `launch_show("all", "warnings" or "errors")` `launch_copy()` `link_open(address)` (Minecraft's own and well-known community sites only) `notice_act()` (does what the button says) `notice_clear()` `window_minimize()` `window_maximize()` `window_close()`.

## In-game menus

A theme can also have a `game.kui` with a screen called `game`. It replaces the main menu, worlds, servers, settings, pause menu and death screen. The launcher passes a personal theme's folder to the game. Without the file, the game uses [Sparrow's](../themes/kestrel/game.kui).

| Data | Contents |
| --- | --- |
| `status` | `home` (the main menu), `ready`, `paused`, `dead`, `terminal`, `save_failed`, `quick` ([the quick menu](#the-quick-menu)) or `view` ([a screen of the game](#screens-of-the-game)) |
| `message` `undo` | Something to tell the player, or empty. `undo` is the deleted world it is about, `server` for a removed server or `widget` for a removed widget |
| `world` | `player`, `mode`, `seed` |
| `options` | Pages of game settings, each with `id`, `label` and `controls` |
| `shader` | `on` (its effects show) `pack` `changed` `preset` `label` `own` `pages`, `packs` with `id` `label` `note` `plain` `on`, and `presets` with `id` `label` `on` `own` `changed` |
| `holding` | The slider being dragged, so a menu can move out of the way |
| `results` | What the search found: `kind`, `title`, `note` and `item`. The search text is the theme's own state called `query` |
| `favorites` `recent` | For the quick menu, in the same form as `results`. `favorite_ids` has only the ids |
| `home` `loading` `backdrop` | No world is open, the name of the world being opened, a picture of the last one |
| `stage` | The 3D place behind the main menu: `on` (the game draws it) `id` (the place shown or flown to) `state` (`fly` between places, `play` while going in, or empty) `veil` (`cloud` or `dark` while something has to be hidden, or empty) `light_top` `light_low` (the picture is bright at the top, or at the bottom left, so words there should be dark) |
| `places` | Worlds and servers played last, newest first: `id` `name` `note` `picture` `when` (you left 3 hours ago) `day` (today) |
| `light` | The dark that a lantern opens while something loads: `picture` `w` `h`, `at` (where the lantern is) and `slide`. Its middle is clear, so the world shows through |
| `flight` | The kestrel's flight through the hours of the day, as in the launcher: `picture` `w` `h`. For when there is no place to show |
| `mist` | What closes over the main menu while something has to be hidden: `picture` `w` `h`. Empty while the view is clear |
| `on_hud` | Whether the player edits the HUD in the main menu. Draw only the background then |
| `skins` | `all` (`name` `picture`), `worn` and `tried` (places in that list), `face`, `told` (a message), `busy`, `looking` (more are on the way). Empty until `skin_page()` |
| `worlds` | `id` `name` `mode` (`Damaged` when it can’t be read) `level` `type` `kind` `code` `cheats` `day` `when` `size` `seed` `picture` `star` (a favorite) `played` (time in it, such as `3 h 20 min`) `newest` (the one played last) |
| `trash` | Deleted worlds: `id` `name` `size`, and the days that are `left` |
| `servers` | `id` `name` `address` `state` (`wait`, `on`, `off` or empty) `note` `lines` (its message in color, as `runs`) `now` `count` (players on it) `find` (name and address, for `filter`) `ping` `packs` `icon` `picture` `day` `when` (both empty if the player never joined) `star` `played` |
| `keys` | Groups with `label` and `keys`: `id` `label` `key` `code` (its number) `twin` `changed`. `listening` is the one waiting for a key |
| `board` | The keyboard and mouse, only while `page` is `controls`. `rows` of keys with `code` `at` `wide` (in letter keys) `name` `full` `use` (what it does) `groups` `fixed` `clash`, then `mouse`, `more` (used keys that aren't drawn) and `keys` (all of them). `actions` has `id` `code` `label` `group` `key` `changed` `twin`, also those of plugins that are on, and `groups` their names. `key_put(id, code)` gives an action a key, or none with 0 |
| `pad` | The controller, only while `page` is `pad`. `on` `here` `name` `battery` (percent, or -1) `motion` `own` (settings of its own) `loose` (the measured dead zones in words), `all` connected ones (`id` `name`), the buttons `left` `right` `extra` and the parts of the radial menu `wheel` (each `id` `does` `what` `glyph`), `choices` in groups (`name` and `all`, each `what` `label`), `down` (which buttons are held, by `id`) and both `sticks` (`x` `y` from -1 to 1). A `glyph` has `name` or `path` (12 wide, `line` if it's drawn as one), `said`, `shape` (`round` `bar` `trigger`) and `tint` |
| `pad_line` | What the controller's buttons do in the open window, each with `glyph` and `text`. Empty while the player uses the mouse or keyboard |
| `pad_typing` | The rows of the keyboard on the screen while it is open. A key has `name` `on` (chosen) `wide` (in letter keys) and, if a button does the same, `glyph` |
| `packs` | `id` `name` `note` `folder` (inside the pack folder) `picture` `on` `warn` `fixed` |
| `languages` `speakers` | `id` `name` `on`. `speakers` are the sound devices, and an empty `id` is the computer's own choice |
| `here` | The open world: `server` `name` `mode`, then `level` `fixed` `seed` `cheats` `port` `rules` or `address` `players` `ping` `packs` (`Ask`, `Always` or `Never`). `death`, while the player is dead, has `cause` `score` `at` and `things` (`kept`, `there` or `empty`) |
| `progress` | After `progress_check()`: `done` `total` `achievements` (`id` `name` `text` `done` `open` `hard` `column` `row` `item` `data`, the one before it as `after` `after_name` `after_column` `after_row`, and for the one about biomes `have` `all` `left_title` `left` `more`), `main` (numbers that can stay on the HUD: `id` `name` `value`), `went` (ways to travel) and `rest` (`name` `value` `count`), `items` (`name` `kind` `mined` `crafted` `used` `broken` `total`, the same written out in `say`, `how` in a sentence, `item` `data`), `food` never eaten and creatures never `hunted`, and `mobs` (`id` `name` `killed` `by` `say`) |
| `maker` | After `maker_open(kind, code)`: `layers` `blocks` `height` for a flat world, or `groups` of controls for a customized one |
| `solid` | The player prefers a plain background over glass |
| `familiar` | The player wants the menus arranged like Minecraft's |
| `minecraft` | The version of Minecraft that runs, such as `1.8.9` |
| `hud` | [The theme of the HUD](#the-theme-of-the-hud) |
| `fonts` | Every font on this computer, each with `name` |
| `style` | `accent` `base` `deep` (Sparrow's colors, always the same) `creative` (`Items`, `Split` or `Inventory`) `classic` (the HUD looks like Minecraft's) |
| `profiles` | `id` `index` `name` `here` (in use) `look` `plugins` (how many are on) `account`. Empty when the game can't switch |
| `profile` | `id` and `name` of the one in use |
| `backups` `themes` | Backups of profiles, as in the launcher, and the themes the profile can use: `id` `name` `note` `here` |
| `safe` | This game was started without plugins |
| `rules` | `on`, `now` (the `id` of the profile in the rule for this server or world, or 0), `all` (the same for all own worlds) and `list`, each with `server`, `world` (its name) and `profile`. The launcher changes them |
| `shots` | `more` (how many aren't listed) and `list`: `id` `name` (the world or server) `day` `picture` |
| `replays` | `id` `name` (the world or server) `day` `note` (length and size) |
| `replay` | Empty, or the replay that plays behind the pause menu: `on` `name` `at` (0 to 1) `time` `whole` `paused` `busy` (it still jumps) `speed` `follow` (a player, or empty) `players` `views` (how many the camera path has) `along` (the camera flies along it) `filming` and `filmed` (0 to 1) |
| `shot_large` | A large picture after `shot_show(id)` |
| `notes` | `here` (the open place, or empty) and `places`: `id` `name` `text` `marks`, each with `index` `name` `at` |
| `accounts` | For the main menu, empty without the launcher: `list` with `id` `name` `here` and `face` (a whole skin), `waiting` while the browser is open, `busy`, `told` and `always` (the name the profile is set to) |
| `widgets` | Those of the pause menu, or of the main menu while that shows: `list` with `id` `name` `size` `sizes` (how many it has) `wide` `high` `plugin` and, for a plugin, `rows` like the HUD's. `more` and `plugins` can be added. `code` and `example` (`text` `deep`) show how to make one |
| `session` | `date` `time` `played` `went` `mined` `deaths` `fps` `frame` `memory` `card` `place` `biome` `day` `timer` `timing` |
| `app_data` | Empty, or the screen of the plugin that is open: `stopped` (why it was turned off) and `parts` with `top` (stays in place) and `rest` (scrolls). Each part has a `kind` (`tabs` `huge` `note` `nothing` `buttons` `field` `checks` `table` `chart` `facts` `things` `slots` or `spots`, whose items stand at `x` and `y` from 0 to 1) and `items` |
| `media` | Empty while nothing plays. `apps` (`id` `name` `on`) `title` `artist` `picture` `playing` `shuffle` `repeat` `at` `now` `whole` `volume`, and what the app allows: `can_play` `can_next` `can_previous` `can_seek` `can_shuffle` `can_repeat` |
| `stats` | `any`, and `today` `week` `all`, each with `any` `hits` `swings` `reach` `combo` `record` `servers` (`name` `matches` `won` `hits`) |
| `chat_log` | What `chat_find` found: `lines` (`id` `time` `text` `runs` `by` `mention` `face`), `kind`, `older` (there are more, for `chat_older()`), and `words` `players` `hidden` for hidden messages |
| `card` | Empty until a plugin asks about the graphics card. `heat` is false when its driver doesn't say |
| `speed` | Where the time goes: `ready` (enough was measured) `recording` `kept` (a recording can be saved) `fps` `ms` `low` `lowest` (the slowest 1% and 0.1%) `bars` (`high` from 0 to 1 and `slow`) `title` `note` `lower` (what the button would lower, or empty) `rows` (`name` `processor` `card`) `counts` `knows_card` |
| `advice` | Settings for this computer: `name` `note` `same` `saved` (a backup comes first) and `rows`: `name` `note` `value` `new` |
| `hypixel` | Only on Hypixel in 26.4.1 with its plugin: `games` (`id` `name` `note` `star` `mode` and `modes` with `name` `id`, `facts` with `name` `value`) `level` `party` (`name` `lead` `own`) `leads` `friends` (`name` `place` `with`, in the party) `listed` (somebody asked for the list) `asks` (`name` `party`) and `end`, how the last game went: `won` `game` `mode` `time` `counts` `earned` `again` |
| `online` | Only in 26.4.1. `there` (this build knows a server) `state` (`off` `asks` `on` `lost`) `why` `said`, the switches `seen` `place` `show` `open`, `look` (`cape` `hat` `wings` `shoulder` `companion`), `own` (`id` `name` `kind`, what the player has from the store, with a picture of the same name as the `id`) `friends` (`id` `name` `online` `party` `place` `with`) `asks` `blocked` `invites` `party` (`id` `name` `own`, the first one leads) `leads` and `went` (`name` `place`), somebody of the party who joined a server |
| `calm` | Reduced motion |
| `looks` | Sparrow draws the world, so shader choices have an effect |

A control has `id`, `label`, `kind`, `on`, `text`, `at`, `step`, `choices`, `note`, `warn`, `changed` and `idle`, which says that it does nothing until another setting changes. A game that does not share its worlds, keys or packs leaves those lists empty.

Actions: `resume`, `respawn`, `quit`, `save`, `discard`, `option_press(id)`, `option_choose(id, value)`, `option_slide(id, at)`, `shader_pack(id)`, `shader_preset(id)`, `options_reset`, `option_type(id, text)`, `option_reset(id)`, `favorite(id)`, `message_clear`, `copy(text, message)`, `exit`, `app_press(name, line, text)` (a button, tick or field on a plugin's screen), `app_again()` (starts a stopped plugin again), `app_press("hypixel", what, which)` with `play` `mode` `star` `lobby` `friends` `party` `invite` `accept` `deny` `join` `ignore` `lead` `remove` `warp` `leave` or `end`, `online_do(what, which)` with `on` `seen` `place` `show` `open` `cape` `hat` `wings` `shoulder` `companion` `emote` `befriend` `accept` `refuse` `part` `block` `unblock` `invite` `come` `stay` `remove` `leave` `delete` `follow` or `not_now`.

A menu of Hypixel that Sparrow knows has `view.page` beside its slots: `page` is `home` (`slots`, the slot of each game, `playing` and `more`) or `shop` (`title` `tabs` `have` `goods` `more`). A box with the `piece` `press 312` clicks the slot 312 and nothing else. A theme that doesn't use `view.page` shows the chest. `figure 0` as a `piece` is the player, looking at the pointer, and `figure 1180` the player turned by 180 degrees.

Looks: `look_undo`, `look_save`, `look_new`, `look_rename(name)`, `look_delete`. Worlds: `world_play(id)`, `world_erase(id)` and `trash_erase(id)` without a way back, `place_star(id)` with `world:` or `server:` before the id, `world_create(name, mode, level, type, code, seed, built, chest, cheats, rules)`, `world_rename(id, name)`, `world_delete(id)`, `world_restore(id)`, `world_copy(id)`, `world_backup(id)`, `world_folder(id)`, `trash_folder`. Servers: `server_join(address)`, `server_add(address)`, `server_edit(id, name, address)`, `server_packs(id, choice)`, `server_move(id, by)`, `server_remove(id)`, `server_restore` (the last one removed, when `undo` is `server`), `servers_check`. Keys, packs and language: `key_listen(id)`, `key_reset(id)`, `keys_reset`, `pad_bind(id, what)` for a button of the controller or a part of its radial menu, `pad_own(on)`, `pad_measure`, `pad_use(id)`, `pack_use(id, on)`, `pack_move(id, by)`, `packs_folder`, `language_use(id)`, `sound_use(id)`. The open world: `here_level(name)`, `here_rule(id, on)`, `here_open`, `here_delete(at_once)`, `here_packs(choice)` (for the open server), `progress_check`. World types: `maker_open(kind, code)`, `maker_add(id)`, `maker_layer(index, by)`, `maker_move(index, by)`, `maker_slide(id, at)`, `maker_flip(id)`, `maker_reset(id)`, `maker_random`. They keep the code in the theme's state called `c_code`. Profiles: `profile_use(id)`, `profile_new(name)`, `profile_duplicate(id, name)`, `profile_rename(id, name)`, `profile_remove(id)` (keeps a last backup), `profile_backup`, `profile_restore(backup)`, `profile_unsave(backup)`, `profile_theme(id)`, `rules_use(on)`, `rule_here(profile, all)` (`all` for every own world), `rule_remove(id)`. Notes: `note_write(place, text)`, `note_mark(name)`, `note_unmark(place, index)`. Screenshots: `shot_show(id)`, `shot_copy(id)`, `shot_delete(id)`, `shot_folder(id)` (shows the file), `shots_more`, `shots_folder`. Widgets: `widget_add(id)`, `widget_remove(id)`, `widget_restore` (the last one removed, when `undo` is `widget`), `widget_size(id)` (the next one), `widget_move(id, place)`, `widget_press(id, button)`, `timer_add(seconds)` (0 stops it) and `media_do(what, value)` with `play`, `next`, `previous`, `shuffle`, `repeat`, `app` and its id, or `seek` and `volume` from 0 to 1. Chat: `chat_older`, `chat_picture` (copies the newest 20 of what was found as a picture), `chat_find(text, kind)` with `All`, `Players`, `Server`, `Private` or `Mentions`, `chat_hide(kind, text)` and `chat_unhide(kind, text)` with `word` or `player`. Stats: `stats_clear`. Speed: `speed_lower`, `speed_use`, `speed_record` (starts or stops), `speed_save`.

Replays: `replay_watch(id)`, `replay_delete(id)`, `replays_folder`, and for the one that plays `replay_pause`, `replay_go(at)` with a place from 0 to 1, `replay_skip(seconds)`, `replay_speed(times)` and `replay_follow(name)` (empty for a free camera), `replay_view(add)` to add the camera's place now to its path or forget the path with `false`, `replay_along` and `replay_film`, which starts or ends a video.

Main menu: `home_go(id)` flies to a place, `home_step(by)` to the next or previous one, and `home_play(id)` opens it. Skins: `skin_page` when the page opens, `skin_find(name)`, `skin_file`, `skin_try(index)`, `skin_undo` and `skin_wear`. Accounts: `account_page` when the page opens, `account_use(id)`, `account_add` and `account_cancel`.

A theme chooses where the camera of the main menu stands with `let home_view`: `home` (in front of the player), `you` (close to them) or `beside N` (moved so the player stands in the middle of the free part right of a page). `N` is how wide that part is, in thousandths of the window's width. When it is less than about a quarter of the height, the player leaves the picture. Draw nothing over the whole window there, or it covers the place. Without `stage.on`, draw a background of your own. The sounds of the menu come from the controls themselves, so every theme has them.

## The quick menu

A theme that sets `let hud_hidden` to true has no HUD behind its menu, neither Sparrow's nor the game's. The Sparrow theme does that for the pause menu, the death screen, signs, books and the credits. The HUD comes back when the menu closes.

With `let split_at`, a page compares the world with how it was before a setting changed. Everything left of it, from 0 to 1 of the window, is the older picture. Below 0 it shows nothing and waits for the first change, and it is `""` on every page without a comparison. `compare_again()` starts from how it is now.

Right Shift opens a menu beside the running game, and players can choose another key in Controls. `status` is then `quick`. A theme takes part by having the shortcut `key "quick" { }`, which gets that key while the menu is open and should call `resume()`. Without it, the pause menu opens instead.

`favorite(id)` adds something to the favorites or takes it out. The id is a control's own, or `plugin.` and the id of a plugin to switch it on and off. `recent` stays the same while the menu is open, so nothing moves under the pointer.

# Screens of the game

With `screen over` in `game.kui`, the theme also shows inventories, chat, signs, books and the other screens Minecraft opens. `status` is then `view`, and `view.kind` says which. `over` itself is drawn above the items, for tooltips: `tip` has the lines, each a list of `text` `color` `bold`, and `pointer` has `x` and `y`. Without `screen over`, Minecraft shows these screens itself.

| `view.kind` | Contents |
| --- | --- |
| `inventory` | `wear` `craft` `result` `effects` `guard` (armor points, 20 is the most) |
| `creative` | `title` `searching` `tabs` (`id` `name` `icon` `on` `search`) `goods` (the items to choose from, each with the `id` of its `icon`) `wear` `guard` `bin`, all at once |
| `crafting` | `craft` `result` `recipes` (what the player's items make, each with `id` `name` `icon` `needs`). `view_press("lay " + r.id)` lays one out |
| `furnace` | `slots` `burn` `at` `left` `note` `warn` |
| `brewing` | `slots` `at` `left` `note` `warn` `with` (the bottle's name) `recipes` (ingredients that work now) `later` (ingredients for the step after). `view_press("steep " + r.id)` puts one in |
| `dispenser` `chest` `hopper` | `slots` `sorts` (in the player's own worlds, where `view_press("sort")` and `view_press("all")` sort and take everything) |
| `enchanting` | `item` `lapis` `offers` `levels` `note` |
| `anvil` | `slots` `result` `cost` `costly` `open` `note` `warn`. The name is the state called `named` |
| `beacon` | `levels` `powers` `more` `open` `note` |
| `trading` | `slots` `result` `offers` (each with `enough` and `note`) `note` |
| `horse` | `slots` `saddle` `armor` `facts`, and `sorts` for an animal with a chest |
| `chat` | `ideas` `more` `sleeping` |
| `sign` `command` | States `line0` to `line3`, or `order` with `result` `keeps` |
| `book` | `write` `signing` `page` `pages` `lines` `title` `by`. A line that leads to another page has that `page` |
| `link` `ask` `note` | A question or message: `title` `note` and its answers |
| `wait` | The way in or out: `way` (`open`, `make`, `join`, `pack`, `travel` or `leave`) `title` `note` `at` (0 to 1, or -1 when unknown) `part` (0 to 2 while joining) `late` `cancel` `done` |
| `lost` | Why it ended: `why` (`address`, `offline`, `silent`, `dropped`, `sent`, `sign`, `later`, `version` or `damaged`) `title` `text` `lines` (the server's message; words with a `link` of 0 or more open one) `server` `live` `back` `mean` (a server with nearly the same address: `name` `address`) `facts` (`name` `value`) `copy` `backup` `world`. `view_press` takes `again`, `mean`, `link N`, `files`, `restore`, `last`, `servers`, `worlds` and `menu`. `view_send(address)` tries a corrected one |
| `pack` | A server's resource pack. `view_press` takes `yes` and `no`, and `yes 1` or `no 1` to remember it |
| `credits` | `lines` `at`. A line with `head` is a heading |

Every screen with items also has `bag` and `hot`, the player's own slots. `own` is true in the player's own worlds. Sparrow lays out recipes, puts in ingredients and pays for trades only there, so on a server a theme should only show the lists. `said` is a short message about the last press, empty after three seconds. A slot has `id` and `full`. The game draws these wherever a box has them as `piece`:

| `piece` | What appears |
| --- | --- |
| `slot 5` | The slot, which also takes clicks and drags |
| `window` | Marks the panel. A click outside every such box drops the held item |
| `icon 2` | An item that isn't in a slot, such as a tab's or an offer's |
| `item 1 0 1` | An item by number, variant and how much use it has left |
| `stack 1 0 64` | An item by number and variant, with how many there are |
| `figure 0` | The player, or the horse with `figure 1` |
| `head 0` | A player's face, by place in the player list |
| `effect 1` | A status effect |
| `mob 54` | A creature by number |
| `line 7` | A message, by its `id`, whose links can be clicked |
| `media` | What plays in another app while Now playing is on, or nothing: `title` `artist` `picture` `playing` `at` `now` `whole` |
| `messages` | The chat, drawn by Minecraft. A theme that uses the [`messages`](#hud) data draws it itself instead |

Actions: `view_press(name)`, `view_text(field, text)`, `view_send(text)`, `view_scroll(at)` and `view_close`. See how [Sparrow's own theme](../themes/kestrel/game.kui) uses them.

# Plugins in menus

The launcher and the game's menu both have `plugins`, a list with these fields:

| Field | Contents |
| --- | --- |
| `id` `name` `note` | What it is |
| `on` `changed` | Whether it is on, and whether a setting differs from how it came |
| `group` `first` | Its heading, and whether it is the first one below it |
| `added` | The player added it, so it can be removed |
| `author` `version` | Empty for Sparrow's own |
| `opens` `screen` | Only in the game: whether its screen can be opened now, and the screen's `icon` `width` `height` `key` |
| `sees` | A sentence that says what it can see |
| `find` `part` | Only in the launcher: its name, note and settings in one text for searching, and the number of its heading |
| `settings` | `id` `label` `note` `kind` `text` `changed`, and by kind: `on`, `choices`, `at` and `step` from 0 to 1, `color`, or `picture` and `pictures` (icon paths of a drawing and of its choices, 15 wide), and `pen` and `pens` (the `stroke` of those icons, which is 0 for an older drawing of points) |

A setting's `id` works with `option_press` (toggle), `option_choose` (choice, or a color such as `"#ff4d4d"`), `option_slide` and `option_type` (slider, color), `option_draw(id, at, down, mirror)` in the game (a stroke on a drawing, from `on slide`; `mirror` draws in all quarters), `option_circle` with the same values, `option_choose(id, "turn")`, `"clear"`, `"undo"` and `"smooth"` (drawing; the last one makes lines of points), `key_listen` (key) and `option_reset`.

# HUD

`hud.kui` with a screen called `hud` is what shows while playing. It has no actions. Without the file, the game uses [Sparrow's](../themes/kestrel/hud.kui). `on` says whether a plugin or situation provides that value.

| Data | Contents |
| --- | --- |
| `fps` | `on`, `value` |
| `keys` | `on`, `forward`, `left`, `back`, `right`, `jump` |
| `place` | `x`, `y`, `z`, `facing` |
| `server` | `on`, `address`, `ping` |
| `calm` `style` | Reduced motion, and the same `style` as in the menus |
| `look` | [How the HUD should look](#the-theme-of-the-hud), for everything that isn't from a plugin |
| `media` | What plays in another app while Now playing is on, or nothing: `title` `artist` `picture` `playing` `at` `now` `whole` |
| `pad` | For a controller, or nothing while none is used: `guide` with `left` and `right` (each `glyph` and `text`, as in menus), and `wheel` while the radial menu is open, eight parts from the top on around with `name` and `on` |
| `messages` | The chat: `lines` (`id` `time` `runs` `mention` `left`, which fades from 1 to 0), and what the player chose: `size` `width` `closed` `open` `opacity` `times` `clear`, or `scale` `wide` `rows` in the game's own pixels |
| `game` | [What Minecraft's own HUD would show](#minecrafts-own-parts) |
| `message` | What Sparrow says for a moment, such as which profile is in use now |
| `speed` | Empty unless the player shows speed while playing: `fps` `ms` `bars` `rows` (`name` `time`) `lowered` (what adaptive quality does, or empty) `recording` |
| `players` | Empty unless the player holds the key for the list: `count`, `all` with `name` (pieces of text) `ping` `score` `own` `away`, and the server's lines `above` and `below`. A theme that doesn't use it leaves the list to Minecraft |
| `shown` | Names of the plugins that show something now |
| `plugins` | By name, such as `plugins.armor` or `pick(plugins, name)` |

A plugin has `on`, `rows`, `keys` (held or not, by name), `notes` (a line below a key, by name), `has` (which keys it shows) and `set` (the values of its text rows by label, such as `plugins.hotbar.set.size`), and `opt` (every setting by its id, such as `plugins.armor.opt.look_size`) and `look` (its look, with its own scale already in it). A text row or an effect has a `tint` when the plugin colors it. A row's `kind` is `text` (`label` `value`, and the same value apart as `number` and `unit`, with `close` when no space goes between them, as in 40%), `key` (`name` `on`), `item` (`picture` `left`, and `value` `number` `unit` `close` like a text), `effect` (`picture` `name` `value`), `slot` (`picture`, empty for no item, and `count`), `mark` (`at` from 0 to 1, `mark` for its kind, `name`) or `bars` (`bars`, each with `high` from 0 to 1 and `marked`). The game draws an item or effect wherever a box has its picture as `piece`:

```
each r in plugins.armor.rows { box { piece: r.picture  width: 20  height: 20 } }
```

## The theme of the HUD

Players choose how the whole HUD looks, or make a theme of their own with any color and any font on their computer. One plugin can have a look for itself. Sparrow's `hud.kui` draws whatever they choose, and so can yours. Lengths are in the HUD's own units, which grow with the window.

| `look` | Contents |
| --- | --- |
| `u` `letter` `high` | One unit, one pixel of Minecraft's letters, and a box with the space to the next one. The scale is already in them |
| `font` `size` `weight` | Letters of names and numbers |
| `word_font` `word_size` `word_weight` `before` | Letters of names and units, and whether they come first |
| `text` `words` `back` `solid` `pressed` `pressed_text` | Colors. `solid` is `back` without its transparency |
| `step` `corner` `line` `line_color` | `pixel`, `radius` and `border` of a box, times `u` |
| `shadow` `shade` | 1 with a shadow under the text, and its color |
| `side` `tall` `wide` | Space at the sides, height, and the least width of a box, times `u` |
| `good` `warn` `bad` | What plugins call good, a warning and bad, readable on `back` |
| `classic` `game` `whole` | Hotbar and hearts like Minecraft's, letters like Minecraft's, letters made of pixels |

A menu shows and changes it with `hud`: `theme` `mine` (made by the player) `others` (how many plugins differ) `scale` (a control), `themes` with `id` `name` `note` `on` `mine` `look`, `maker` for a theme that can be changed, and `plugins`, by plugin, with `theme` `own` `maker`. A `maker` has `controls` (by name, such as `controls.text`, for the usual `option_` actions) `colors` (ready-made ones, with `name` `back` `text` `on`) `fonts` (true with a font of the computer) `font` `look`.

Actions: `hud_theme(id)` `hud_make()` (a copy of the one in use) `hud_rename(name)` `hud_delete()` `hud_plugin(plugin, theme)` (`""` for the HUD's, `"own"` for its own) `hud_same()` (one theme for all) `hud_share(plugin)` (its look for the whole HUD). `colors_theme()` (every plugin's colors follow the theme) `colors_restore()` (as they were before). `hud_colors(place, name)` `hud_font(place, font)` `hud_mix(place)` (something new) take a plugin as the place, or `""` for the theme in use.

## Minecraft's own parts

A theme whose `hud.kui` uses `game` draws the whole HUD, and Minecraft leaves its own out. Each part has a plugin in the group Game HUD, which says whether it shows and with which settings. `item_name.turn` changes with each new name and `experience.up` is true for a moment after a new level, for a theme that moves them. Sparrow's theme draws all of them in two looks. With `style.classic` they match Minecraft's, pixel by pixel.

| `game` | Contents |
| --- | --- |
| `hotbar` | `slot`. A box with the `piece` `hot 0` to `hot 8` gets the item |
| `watch` | The menu of spectators, in place of the hotbar: `slot` (-1 for none) `on` (nine times) `words` `left`. The `piece` `hot 0` to `hot 8` gets its pictures |
| `health` | `value` `extra` `state` (`poison`, `wither` or empty) `blink` `icons` |
| `armor` `food` `mount` `air` | `value` and `icons`. Food also has `hungry`. An icon of armor also has `made`: `leather` `gold` `chain` `iron` or `diamond` for each half that is full, from the helmet down to the boots |
| `experience` `jump` `boss` | `part` from 0 to 1, `fill` in the game's pixels, `level` or `runs` |
| `item_name` `action` | `runs` `wide` `left` (from 1 to 0 as it fades) |
| `title` | `title` and `below`, each with `runs` and `wide`, and `left` |
| `board` | `runs` and `rows`, each with `runs` and `points`. `full` and `thin` are its width with and without points |
| `debug` | `left` and `right`, the lines of the F3 screen. Each has `runs` and, in groups, `name` with its color `tint` and `value`, which are the texts before and after the colon. An empty line is the space between two groups. With Alt also `frames` (milliseconds), and with Shift `time`: `name` `whole` and `all`, each with `name` `part` `whole` `color` |
| `weak` | While a server says nothing for more than 3 seconds, and shortly after: `server` `seconds` `again` |
| `sky` | Only in SkyBlock, for a theme that hides the scoreboard and `action` there: `lines` of the scoreboard (each with `runs`) and the `rest` of the action that Sparrow's SkyBlock HUD doesn't show itself. The plugin `sky_hud` has the other values |
| `hypixel` | Only on Hypixel outside of SkyBlock, for a theme that hides the scoreboard then: `kind` (`lobby` `wait` `bedwars` `skywars` or `duel`), `lines` of the scoreboard that Sparrow doesn't know, `feed` (who beat whom, each with `runs`), `party`, `next` (`coin` `text`), and by kind `title` `facts` `note` `map` `keys`, `teams` (`name` `color` `bed` `left` `own`) `have` `bought` `tally`, `left` `kills` `kit`, `time` `mode` `goals` (`count` `of` `color`) `foe` |
| `online` | While connected to Online Play with a party or a question: `party`, `went` and `invite` (a name) |
| `drawn` | Maps of SkyBlock plugins that are on: each has its number `n` and how `wide` the player wants it. A box with the `piece` `sky 0` (dungeon), `sky 1` (Crystal Hollows) or `sky 2` (island) gets it |
| `overlays` | What lies over the whole window, in a theme that uses it: `pumpkin` (worn on the head), `portal` (from 0 to 1) with the `frame` of its picture and how many `frames` lie below each other in it, and `sleep` (from 0 to 1). Without it Minecraft draws them |

An icon has `x` and `y` in the game's pixels, `has` (0 empty, 1 half, 2 full), `kind` (`extra` for absorption) and `parts`, where its pictures are in Minecraft's `icons.png`. A part that has nothing to show is missing.

`gui.unit` is the size of one of the game's pixels, `gui.w` and `gui.h` the size of the window in them, and `gui.right` and `gui.down` how far the last ones reach over its edge. The pictures `minecraft icons` and `minecraft widgets` work as the `source` of an `image`, and the font `Minecraft` has the game's letters. All three come from the player's game and resource pack while it runs.

In a theme that doesn't use `game`, Minecraft draws its parts. A box whose `piece` is `hotbar`, `vitals`, `chat`, `scoreboard` or `boss` then says where and how large. Add `hidden: true` to leave it out. Without such a box the part stays as it is. `gui.unit` is the size of one of the game's pixels, `gui.chat` has `w` and `h`, and `gui.board` has `w`, `h` and `top` while there is a scoreboard.

Give every element at the top level of the screen a `label`, since **Arrange** shows it as the part's name.

Go through `shown` for plugins your theme doesn't know, so that added ones show up too.

# Game builds

**Minecraft 1.8.9** is always in the list. The launcher gets it from Mojang the first time and adds Sparrow to it as it starts. See [the real game](real-game.md).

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
