# Kestrel Studio for Windows

This unsigned development package includes four offline Windows tools. Kestrel is independent of Mojang and Microsoft. The package includes no Minecraft software or assets and has no online account, multiplayer or update service.

Extract the entire ZIP to a new writable local folder. Keep the two bundled WebAssembly files in `plugins`. Open PowerShell in the extracted folder. Use an x64 Windows machine with a supported Vulkan or DX12 driver.

| Executable | Purpose |
|---|---|
| `kestrel-client.exe` | Review the sample or your own local recording in the native viewer. |
| `kestrel-studio.exe` | Edit and preview the HUD. |
| `kestrel-shaders.exe` | Preview shaders and measure GPU time. |
| `kestrel.exe` | Manage profiles, themes and plugins from the command line. |

## Choose an offline player

The viewer starts as Guest without creating an account file. To keep your own vertical field of view between launches, add a local name. Adding a player selects it immediately for the next launch. No email, password or sign-in is involved.

```powershell
.\kestrel-client.exe accounts add Birch
.\kestrel-client.exe accounts fov 70
.\kestrel-client.exe accounts list
.\kestrel-client.exe --sample
.\kestrel-client.exe accounts use Guest
```

Use `accounts use Birch` to switch back, `accounts fov default` to restore the original view or `accounts remove Birch` to forget that player. Removing the selected player returns to Guest. Guest always uses the default view. Use 30–100 degrees for saved players. Up to 32 names can be saved. Names use 1–16 ASCII letters, digits or underscores. Case alone cannot distinguish two names.

The selected name appears in the window title. Changes take effect when you next open the viewer or capture a frame. The local list, selection and view settings live in `offline-accounts.json` beside the executable. Treat that file as private. Studio profiles and exported themes stay separate. Offline names grant no access to game services or servers.

For one session as Guest, run `.\kestrel-client.exe --sample --guest` or add `--guest` to a replay or capture command. This skips the player file entirely, even if it is damaged. Your saved selection stays in place for the next normal launch.

## Review a recording offline

Use `.\kestrel-client.exe --sample` to open the built-in sample. To review your own local recording, replace `--sample` with `--replay .\own.kstrpl`. The viewer only plays recordings. It cannot start a game, sign in or connect to a server.

```powershell
.\kestrel-client.exe --sample
.\kestrel-client.exe --sample --capture .\first-frame.png
.\kestrel-client.exe --replay .\own.kstrpl --capture .\review.png --at-ms 1500
```

With either source, `--capture <new.png>` saves one frame without opening a window. Choose a new filename in an existing writable local folder. The default capture time is 0 ms. Use `--at-ms` only with `--capture` and specify a whole number from 0 through 600000 milliseconds. The 16-second lighthouse sample moves from noon to night. After the last packet, the viewer holds the final frame, including for later capture times. A recorded disconnect ends playback. Escape closes the window.

Use a stable local directory and a recording you trust. A .kstrpl file begins with the eight ASCII bytes `KSTRPL01`. Each entry contains elapsed milliseconds and body length as two unsigned big-endian 32-bit integers, then one uncompressed clientbound Protocol 47 Play body including the packet ID. Omit network framing, encryption and compression. Begin with Join at 0 ms. Times may repeat and must never decrease. Limits are 32 MiB per file, 65,536 entries and 600,000 ms. To capture a frame, choose a time with a valid position before disconnect. Recordings can contain private data. Keep them local.

## Edit the HUD

Run `.\kestrel-studio.exe`. The FPS reading measures Studio itself.

- Select Competitive for both displays or Minimal for FPS alone. Drag a layer or edit its KSS, then press Ctrl+S to save.
- Leave the text editor and press Right Shift to switch between editing and preview. Try W, A, S, D and Space with the preview focused. Ctrl+S saves in place. Done saves and previews. In the visual editor, H hides or shows the panels. Arrow keys nudge by one pixel and Shift+arrow nudges by ten.
- Add `--compact` for a smaller window. To render a single frame without a window, run `.\kestrel-studio.exe --capture first.png` with a new filename. A capture does not measure live frame rate.
- Profiles live beside the executable in `data\profiles.json`. Back up that folder before removing the install. To test a fresh profile separately, use `--data .\fresh-data` with an unused local path. Close Studio before moving it.

## Preview Daylight shaders

Use `kestrel-shaders.exe` from the extracted folder. Each render command needs a new output directory. The preview runs locally and draws the same original test scene at 1280×720. No account, game host or plugins are required.

```powershell
.\kestrel-shaders.exe .\Comparison --shader-presets
Copy-Item .\daylight.json .\MyLight.json
.\kestrel-shaders.exe .\Custom --shader-pack .\MyLight.json balanced
```

Open the PNGs in Comparison. Potato renders directly. Competitive lifts exposure and sharpens edges. Balanced adds subtle grading. Cinematic combines a lower sun and blue distance haze with warm grading, sharpening and a vignette. These names describe visual choices. The summary records draw calls, estimated intermediate texture bytes and planned texture reads for the color passes actually encoded. The costs exclude geometry, depth, final output and driver overhead.

Edit the copy in a text editor. For a monochrome look, set `saturation` in the Balanced preset to `0`, save and preview it in another new directory. The built-in pack never changes. Review third-party data before use. A pack can affect visibility, GPU load and compliance with server rules.

### Measure GPU time by pass

Run either command in the extracted directory. Use a fresh output folder for each run. The first command measures the four included presets. The second measures one preset from your own pack.

```powershell
.\kestrel-shaders.exe .\Timings --gpu-timings
.\kestrel-shaders.exe .\MyTimings --gpu-timings .\MyLight.json balanced
```

Check the preview first. The tool compares every instrumented frame against that preset's reference pixels. It discards 12 warmups, then records 60 frames. The console lists the median, p95 and p99 in nanoseconds. Divide by one million for milliseconds. If a color effect takes longer than expected, disable it in a copy and repeat with the same camera. Inspect the image for lost detail before choosing the change.

Each local `timings.json` keeps the raw rows in `samples_ns`. The columns and the `summary` entries follow `passes` in order. The first entry covers geometry including sunlight and fog. A null `period_ns` and empty timing arrays mean hardware timestamps were unavailable. Counts and previews still work. The tool waits for each frame and checks the pixels outside the measured passes. These numbers exclude desktop presentation and input. They cannot establish gameplay FPS or end-to-end latency.

### Save a shader with a profile

After the first Studio launch, close the editor and run these commands from the extracted directory. Use an existing profile ID from the list. Each save replaces that profile's shader, preset and complete list of overrides. The active profile stays selected. To keep a previous look, [duplicate the profile](#copy-a-profile) first.

```powershell
.\kestrel.exe profile list --data .\data
.\kestrel-shaders.exe --save-profile .\data 1 daylight balanced saturation=0
.\kestrel-shaders.exe --show-profile .\data 1
.\kestrel-shaders.exe .\Monochrome --profile .\data 1
```

Open `Monochrome\preview.png`. A save first validates the controls and renders an offscreen test frame at 1280×720. An invalid control, a failed render or a concurrent profile edit prevents the save. The stored choice is available to the preview tool and the trusted renderer. The HUD editor has no world background to shade. A first test frame cannot establish performance at other resolutions.

For a local pack, select its JSON file explicitly both when saving and when previewing. Here profile 2 gets its own fog range. Use a new output folder for every render.

```powershell
.\kestrel-shaders.exe --save-profile .\data 2 .\MyLight.json cinematic fog=true fog_span=320
.\kestrel-shaders.exe .\Mist --profile .\data 2 .\MyLight.json
```

- Use `true`, `false`, a number on the declared step or a zero-based choice index. Omit an override to use the preset's value. Unknown names and duplicate entries are rejected. Use `--check` to see the allowed ranges, steps and choice indices before saving.
- Local and built-in choices are bound to the SHA-256 of the exact pack bytes. No path or pack contents are saved. If the file moves, select the same bytes at the new location. Even whitespace edits or an updated built-in pack require review and a new save. A matching digest establishes content identity only.
- Use `--show-profile` to inspect settings without the file or GPU. To restore direct rendering without the old pack, run `.\kestrel-shaders.exe --clear-profile .\data 2`. If references are inherited, edit their owner or duplicate the profile for independent changes.
- Older builds can reject profiles containing these settings. Keep a separate [backup](#back-up-and-recover-profiles) before trying a different version.

### Reload on save

Use the editable copy from the previous example. The first command checks the document and prints active and inactive controls for every preset without using the GPU. The second keeps one scene open while you edit.

```powershell
.\kestrel-shaders.exe --check .\MyLight.json
.\kestrel-shaders.exe .\Live --shader-pack .\MyLight.json balanced --watch
```

Open `Live\preview.png` after `Applied 1`. Save a change to the Balanced preset. Each applied edit replaces the PNG in place. Reopen it if your viewer caches images. Press Enter to stop. The tool reads just the selected file about every 150 ms and waits for two matching reads. Saving identical bytes does nothing. No connection or background service is required.

If the file disappears, exceeds 128 KiB or contains a bad edit, the tool prints `Rejected` and keeps the last working preview. Save a corrected version to resume. During a reload, the current and trial shader targets share a 128 MiB limit. The tool checks the input again before publishing and drops superseded frames. Keep the source and output in stable local folders. If another application replaces the PNG, keep your changes and restart with a new output folder. The empty `preview.lock` coordinates writes. The watch command updates only the PNG and terminal, without accumulating frame history.

### Change the light and atmosphere

While watching Balanced, replace its `values` object with the following JSON. This example switches off the color filter, lights surfaces from the right and fades distant scenery to blue.

```json
{
  "grading": false,
  "sunlight": true, "sun_azimuth": 65, "sun_elevation": 32,
  "ambient": 0.32, "sun_strength": 0.86,
  "fog": true, "fog_start": 96, "fog_span": 260,
  "fog_red": 0.17, "fog_green": 0.31, "fog_blue": 0.51
}
```

The terminal should report zero post passes. Surface lighting and fog run while drawing the geometry. They require no intermediate color textures of their own. The lighting changes how faces respond to the sun. This scene's baked shadows and the painted sun on its distant geometry stay in place.

| Control | Range | Effect |
|---|---|---|
| `sunlight` | true or false | Enable the pack's sun controls. Off restores the default light. |
| `sun_azimuth`, `sun_elevation` | −180° to 180°, 0° to 90° | Azimuth points toward +Z at zero and +X at 90°. Elevation reaches overhead at 90°. |
| `ambient`, `sun_strength` | 0–1, 0–2 | Set the baseline and directional brightness. Local light values still apply. |
| `fog` | true or false | Enable distance fog and use its color for the empty background. |
| `fog_start`, `fog_span` | 0–8192, 1–8192 | Start and transition length in scene units along the camera's forward axis. The transition eases in and out. |
| `fog_red`, `fog_green`, `fog_blue` | 0–1 per channel | Linear RGB values. Each surface fades before transparency blending and display conversion. |

### Authoring schema 1

- A local UTF-8 JSON object contains `schema` equal to 1, `settings` and `passes`. Maximum size is 128 KiB. This version accepts data only. Authors can compose the supplied functions. Custom WGSL, external resources, display changes and a settings interface are future work.
- Under `settings`, list ordered `pages` with an `id`, `label` and ordered `controls`. Every control has an ID, label, kind and default. Use booleans for `toggle`, a string and `choices` for `choice`, or numeric `min`, `max` and `step` for `slider` and `number`. A condition such as `"when":{"id":"grading","equals":true}` disables dependent controls while preserving selections. Cycles are refused.
- List `presets` with an ID, label and `values` map. A preset can override any subset of defaults. Host overrides take precedence. Up to 16 pages, 128 controls in total and 32 presets are allowed.
- In `passes`, each entry has a unique `id`, an `input`, an `effect` and optionally a `when` naming a toggle. Start with input `scene` and name the preceding pass thereafter. Disabled passes forward their input. The host accepts up to eight passes, two intermediate textures, 128 MiB of intermediate color and 200 million texture reads. The preview tool uses a 96 MiB budget.
- The `grade` effect reads `exposure` (−2 to 2 stops), `saturation` (0 to 2) and `warmth` (−1 to 1). The `sharpen` effect uses `sharpness` (0 to 1) and `vignette` uses `vignette` (0 to 0.8). The preview honors these named bindings and pass toggles. Other settings can express dependencies but cannot add new GPU operations.

## Emergency lockdown

If a plugin looks wrong, press **Ctrl+Shift+F12** in the focused Studio window. You can also stop this installation without opening Studio. In PowerShell, from the extracted folder, run

```powershell
.\kestrel.exe lockdown
.\kestrel.exe lockdown status
```

The shortcut stops the current session first. Other Studio windows from this folder check the installation state about every 100 ms. If you see **Session only**, the change could not be saved. Close other windows and check that the folder is writable. If the state is unreadable, plugin access stays off. Keep the state file `kestrel-lockdown.json` with the installation. Deleting it or using another copy of Studio can bypass this local setting.

Launch `.\kestrel-studio.exe` during lockdown for a read-only editor without plugins, external images, fonts or saved profile data. The shortcut freezes an open draft without saving it. Closing that window discards unsaved changes. Use the [catalog controls](#offline-plugin-catalog) and [plugin controls](#local-fps-plugins) to list or remove unwanted local entries. Profile backups and restoration of missing official files remain available. Source additions, refresh, installation, compilation and guest tests are suspended. A compiler process already started can finish. There is no plugin network transport in this build.

When you are ready, close the affected windows. Run `.\kestrel.exe lockdown status` again and replace `N` below with the current generation. A second lockdown invalidates any earlier confirmation.

```powershell
.\kestrel.exe lockdown release --generation N --confirm RESUME
```

Start Studio again. Only a fresh session can run bundled displays enabled in the selected profile. An external FPS plugin still needs a new explicit grant. Removed sources stay removed.

## Copy a profile

After the first launch, close Studio and run `.\kestrel.exe profile list --data .\data` to find the source ID. To create a profile named Practice from profile 1, run `.\kestrel.exe profile duplicate 1 --name Practice --data .\data`. Reopen Studio and select the new name. The copy has its own editable settings and keeps the same dependency references. The selected profile stays unchanged. No account, permission grant or executable travels with the copy.

## Share or migrate selected settings

Close Studio. Run these examples from the extracted folder after the first launch. Choose an existing profile ID with `profile list`. Export writes a new local JSON file. Use a public name and review the file before sharing it. The exporter omits KSS comments, personal profile names, folders and links. Your chosen name, style identifiers and any dependency IDs you include remain visible.

```powershell
.\kestrel.exe profile export 1 .\MyLook.kprofile --name 'My look' --parts style --data .\data
.\kestrel.exe profile import 2 .\MyLook.kprofile --name 'Practice look' --parts style --data .\data
```

The second command previews an independent copy of profile 2 with the exported style. Check the preview, then repeat the import command with `--confirm DIGEST` at the end, replacing DIGEST with the displayed confirmation SHA-256. If the preview is stale, start again. The digest checks the reviewed operation. It cannot verify a sender's identity.

Choose a comma-separated list with no spaces. `style` replaces KSS and layout. `plugins` and `resources` replace their respective dependency IDs, including empty lists. `shader` replaces the entire shader selection, including its digest, preset and overrides. Review those identifiers before sharing. An empty shader selection clears the copy's choice. A local pack must be supplied separately. Only select categories the sender included. Nothing is downloaded or granted permission. `preferences` and `bindings` merge recognized values and retain unspecified ones.

To preview legacy 1.8.9 options, substitute the exact local file you chose. This uses the same confirmation procedure.

```powershell
.\kestrel.exe profile migrate 1 'D:\MyInstance\options.txt' --name 'Legacy controls' --parts preferences,bindings --data .\data
```

Supported data includes field of view, mouse sensitivity, inverted Y, GUI scale and recognized numeric key bindings. These values are stored for future integration. Studio still uses its own controls. The command reads only that file and the specified profile store. Use trusted local directories with stable paths.

Both commands leave the current profile selected. To discard the new copy immediately, use `profile undo-copy` with the ID and receipt printed on creation. Any subsequent profile save expires that receipt. To keep the copy, select its ID for the next launch instead. For example, if the new ID is 3, run **one** of the following commands.

```powershell
.\kestrel.exe profile undo-copy 3 --receipt RECEIPT --data .\data
.\kestrel.exe profile select 3 --data .\data
```

## Back up and recover profiles

Backups are manual. Close Studio before taking one. Choose a new filename on a trusted local disk. Keep your own copies for as long as you want.

```powershell
.\kestrel.exe profile backup .\BeforeEditing.kbackup --data .\data
```

**Keep this unencrypted file private.** It contains all saved profile names, folders, links, local overrides, KSS comments, layout, controls, dependency IDs and the current selection. It excludes plugin files, permissions, accounts, external assets and unsaved edits. For sharing, use `profile export` above. The backup checksum can detect accidental damage. Only recover backups you trust.

If a plugin causes trouble, start the trusted editor with `.\kestrel-studio.exe --safe-mode --data .\data`. This launch skips all guest execution and external visual assets. You can edit profiles and save changes. Omit the flag on a later launch to use your enabled displays again. Safe mode cannot repair malformed profile data or invalid KSS.

If the store is damaged, leave it in place. Create an empty recovery folder, then preview the backup.

```powershell
New-Item -ItemType Directory -Path .\Recovered
.\kestrel.exe profile recover .\BeforeEditing.kbackup --data .\Recovered
```

Check the names and selected profile. Replace DIGEST below with the displayed **Confirmation SHA-256**. Changing the backup or destination requires a fresh preview.

```powershell
.\kestrel.exe profile recover .\BeforeEditing.kbackup --data .\Recovered --confirm DIGEST
.\kestrel-studio.exe --safe-mode --data .\Recovered
```

Recovery creates only `profiles.json` in the empty folder. Continue using `--data .\Recovered` when you reopen Studio. Without that option Studio uses its original data directory.

## Measuring Studio frame times

Run `.\kestrel-studio.exe --frame-log .\frames.json` with a new local filename. On normal window exit Studio writes up to 2,000 recent active intervals between returns from presenting frames. The file includes percentiles, average FPS, low FPS and counts of interruptions and dropped samples. Unavailable measurements are null. The 1% and 0.1% lows require 100 and 1,000 intervals respectively. These are application timings. Physical latency, monitor refreshes and game performance need separate measurement. Leave out the flag to disable logging. Single-frame captures cannot use it.

For more detail, choose a new file and run these two commands in sequence. Close Studio before reading the report.

```powershell
.\kestrel-studio.exe --cpu-log .\session.json
.\kestrel.exe timings .\session.json
```

The reader also accepts a local host export with schema `kestrel.host.cpu.v1`. Immediate input is grouped with the next submitted frame. Input that requires a simulation tick waits for the next frame with a tick. The report separates the two groups even when several callbacks arrive together. Window logs measure through the return from presentation. An offscreen log uses a completion wait and omits application FPS. Neither measures physical input latency or establishes that a specific pixel changed.

This includes the frame intervals and adds the last 2,000 valid CPU samples. Use only one of `--cpu-log`, `--frame-log` and `--capture` per launch. Logging is off by default. The reader works locally. Delete the JSON to remove the data. Timing patterns can reveal activity, so keep these files private. No key names, text, pointer locations, profile names or absolute timestamps are recorded.

Look at the median (p50) for typical work and p95 or p99 for occasional slow frames. Acquisition can include waiting for a surface. Drawing covers building the UI. Submission covers encoding and sending work to the graphics queue. Presentation includes notifying the window and returning from the present call. These spans measure elapsed time on the application thread, including waits.

Input rows cover Studio's non-synthetic key events, cursor movement and left button callbacks with a known position. The reader groups callbacks by the next submitted frame, sums time in their handlers and shows how long the first and last callback waited from handler entry through submission. These are separate distributions. A callback can leave the picture unchanged. Inactive gaps, focus changes and invalid sequences can discard callbacks. A timeout can delay submission. The numbers cannot show when a physical key moved, GPU work finished or the monitor changed.

## Offline plugin catalog

From an extracted Windows build, run `.\kestrel.exe catalog list --dir .\sources`. The bundled source lists FPS and Keystrokes. All catalog operations work on local files. Studio never polls a repository. A source change cannot install, activate, grant access to or remove a plugin.

### Remove or restore a source

```powershell
.\kestrel.exe catalog remove official --dir .\sources
.\kestrel.exe catalog list --dir .\sources
.\kestrel.exe catalog diff .\official.json --dir .\sources
.\kestrel.exe catalog add .\official.json --dir .\sources --sha256 SOURCE_DIGEST
```

Stop after removal if you want to keep the official source off. To bring it back, review the diff and substitute the printed **Source SHA-256** for `SOURCE_DIGEST`. Only the exact inventory pinned by this build qualifies. Removing a source leaves installed files and active sessions alone. Close Studio to end any session grant.

The choices live in `sources\catalog.json`. Keep that file when moving your portable setup and point `--dir` at that folder. A separate fresh extraction has its own factory settings. Kestrel will not reseed a missing or damaged catalog automatically. To start over in an **empty, existing folder**, use `.\kestrel.exe catalog init --dir .\NewSources`. This creates a new catalog with the bundled source on. It refuses to overwrite an existing file.

### Review a community source

The source author supplies a JSON index and separate local packages. Review the index first. Check the source, builder and permissions independently. A digest pins the reviewed bytes. Anyone can write a publisher label or claim that source is available. This build cannot verify who built a community package or whether its binary matches its source.

```powershell
.\kestrel.exe catalog inspect .\community.json
.\kestrel.exe catalog add .\community.json --dir .\sources --sha256 SOURCE_DIGEST
.\kestrel.exe catalog list --dir .\sources
.\kestrel.exe inspect .\counter.kplugin
New-Item -ItemType Directory -Path .\Library
.\kestrel.exe catalog install local.demo .\counter.kplugin --dir .\sources --library .\Library --sha256 PACKAGE_DIGEST
```

Use the actual source ID in place of `local.demo`. Create the library only if needed. For installation use the **Package SHA-256** shared by the listing and package inspection. The selected package must also match the ID, version, name, publisher and FPS interface. Installation copies one disabled version. See [Keep multiple versions locally](#keep-multiple-versions-locally) for session approval and rollback.

For a newer index, compare changes first. Use the new source digest only if you approve the refresh.

```powershell
.\kestrel.exe catalog diff .\newer.json --dir .\sources
.\kestrel.exe catalog refresh .\newer.json --dir .\sources --sha256 NEW_SOURCE_DIGEST
.\kestrel.exe catalog updates local.demo --dir .\sources --library .\Library
```

Updates compares the highest installed version known by exact digest to this source with its latest stable listing. It skips broken files and unrelated packages. Multiple sources may list the same bytes. Each result is a suggestion. Review and install each new version separately. To forget the source and its version history run `.\kestrel.exe catalog remove local.demo --dir .\sources`. Refresh cannot add it back.

### Create a local index

```powershell
.\kestrel.exe catalog create .\community.json --id local.demo --revision 1 .\counter.kplugin
```

Append more package filenames to include other versions. Choose a new output file and increase the positive revision for each update. Format 1 contains `format`, `id`, `revision` and `packages`. Each package declares `id`, `name`, `publisher`, `version`, `sha256`, `permission` (`read_fps`), `builder` and `source`. The last two default to `unknown`. Authors may supply a builder label and a source claim of `open` or `closed`. Inspect the finished file again after any edit. The index contains no installation paths, download instructions or runnable scripts.

Each source has a 64 KiB limit, 64 current listings and 512 remembered versions. The catalog allows up to 16 community sources within 1 MiB total. A source cannot replace a previously seen package ID and version with different bytes, even after withdrawing it. Use a new package version. Build untrusted source outside Kestrel only with appropriate isolation. The development commands below are for trusted projects.

## Offline plugin recovery

Close Studio before restoring files. Extract the ZIP of the same build into a separate folder. Use the full path to the folder containing the clean `official.json` in place of `C:\KestrelClean`. With the official source enabled, restore a missing display through the catalog.

```powershell
.\kestrel.exe catalog restore fps --dir .\sources --from C:\KestrelClean --to .\plugins
```

The standalone recovery commands also work with a missing or disabled catalog. They do not change source settings.

```powershell
.\kestrel.exe restore --list
.\kestrel.exe restore fps --from C:\KestrelClean --to .\plugins
.\kestrel.exe restore keystrokes --from C:\KestrelClean --to .\plugins
```

The source folder must contain the original `official.json` and the requested file under `plugins`. Create the destination directory first if it was removed. The tool checks the manifest and bytes against the installed CLI's built-in hashes, never replaces an existing file and never activates a hidden display or edits your profiles. Keep both directories on a trusted, stable local disk. No automatic repair or network access is involved.

## Local FPS plugins

### Write a counter in Rust

Start with a trusted local Rust 2024 toolchain on PATH and the matching `wasm32-unknown-unknown` standard library. Use `--trusted-local` only for your own reviewed code. **Compiling Rust can read local files.** The runtime sandbox protects plugin execution. It does not isolate the compiler. Do not use these commands on downloaded projects. Kestrel has no isolated source builder yet.

From the extracted directory, create a project and preview it against four sample frame rates.

```powershell
.\kestrel.exe new .\counter --id local.counter
.\kestrel.exe dev .\counter --trusted-local --watch
```

Edit `counter\src\lib.rs` and save. The preview reruns when this file or `counter\kestrel.json` changes. Fix any compiler error and save again. Press Enter to stop. Omit `--watch` for a single test. The preview runs isolated synthetic samples without installing a plugin or opening Studio.

The template already displays the measured FPS. To try rounding down to tens, change the last line to `kestrel_sdk::fps!(|fps| fps / 10 * 10);`. With this edit the sample of 144 displays 140. The host owns layout and styling. Restore `kestrel_sdk::fps!(|fps| fps);` for the exact count.

Set your name, publisher label, dotted ID and semantic version in `kestrel.json`. Keep the SDK version unchanged. Build to a **new** file, inspect its metadata and test the resulting package.

```powershell
.\kestrel.exe compile .\counter .\counter.kplugin --trusted-local
.\kestrel.exe inspect .\counter.kplugin
.\kestrel.exe test .\counter.kplugin
```

For a separately unpacked matching Rust target, add `--sysroot DIR` to both `dev` and `compile`. The directory must contain `lib\rustlib\wasm32-unknown-unknown`. Studio users running precompiled plugins do not need Rust.

The project includes Cargo files and a local SDK copy for editors. The Kestrel compiler uses only the 4 KiB project metadata, a single UTF-8 source file up to 64 KiB, and its embedded SDK. It calls `rustc` directly, without project Cargo settings, build scripts or extra dependencies. The example is GPL-3.0-only and the SDK is MIT OR Apache-2.0. Package metadata is self-declared. A successful test covers just the sample inputs.

### Package an existing module

Use the bundled `kestrel.exe` to package a compiled FPS Wasm module. This example uses the included guest. Choose a new output filename in a trusted, stable local directory.

```powershell
.\kestrel.exe package .\plugins\fps.wasm .\sample-fps.kplugin --id local.sample-fps --name 'Sample FPS' --publisher 'Local author' --version 1.0.0
.\kestrel.exe inspect .\sample-fps.kplugin
.\kestrel.exe test .\sample-fps.kplugin
```

Inspection displays the package's requested `read_fps` permission, compatibility and both SHA-256 digests. The publisher label is self-declared. Testing runs four synthetic FPS samples through the restricted interpreter. The package workflow accepts precompiled modules.

After reviewing the package, use its package SHA-256 from `inspect` in the Studio launch command. Replace `PACKAGE_SHA256` with the 64-digit value.

```powershell
.\kestrel-studio.exe --fps-plugin .\sample-fps.kplugin --sha256 PACKAGE_SHA256
```

Studio checks the pinned bytes and grants only FPS display access for that launch. With a profile that enables FPS, the selection replaces the bundled FPS guest for the session. The choice stays out of profile data. Omit both flags to use the bundled guest again.

### Keep multiple versions locally

To save the reviewed package for later, replace `PACKAGE_SHA256` with the full package digest from `inspect`. Run these commands from the extracted Studio folder.

```powershell
.\kestrel.exe plugin install .\sample-fps.kplugin --dir .\plugins --sha256 PACKAGE_SHA256
.\kestrel.exe plugin list --dir .\plugins
```

Installation checks the selected bytes, manifest, Wasm instructions and FPS interface, then copies the original file as `kestrel-PACKAGE_SHA256.kplugin`. The plugin stays disabled. No guest instance is created. A valid file can still fail during startup or use. Every package is considered third-party here, including packages that claim a familiar publisher. A matching digest identifies the exact bytes. Review the source, publisher and server rules before allowing the plugin to run.

Approve one version for **one session** with the following command. Studio checks its bytes again. To roll back, close Studio and choose the previous version's digest. A normal launch keeps these installed copies inactive.

```powershell
.\kestrel-studio.exe --allow-installed-fps PACKAGE_SHA256
```

To remove a version, close Studio and run the following command. Your original input file and profiles stay in place.

```powershell
.\kestrel.exe plugin remove PACKAGE_SHA256 --dir .\plugins
```

If the stored copy has changed, review `plugin list` again. To remove that exact damaged copy, append `--sha256 CURRENT_SHA256` to the removal command. Removal never loads the plugin. You can also delete the file manually with Studio closed, including when it is unreadable or larger than the 2 MiB recovery limit. Removing a file cannot stop a guest already in memory.

Use an existing, stable local directory with at most 4,096 entries and 256 managed packages. Keep other writers out of the directory during changes. The list includes only managed filenames in this folder. You can choose another directory with `--dir` and point Studio at it with `--plugins`. Studio then also looks there for the two pinned bundled displays. Only the FPS package interface is currently available to third parties.

## Local HUD font

Run `.\kestrel-studio.exe --hud-font "C:\path\to\ascii.png"` with a local font you can use. Studio reads the selected file at launch. The path and pixels stay out of profiles and exports. Removing the option restores the built-in typeface. The input is a static square PNG with an alpha channel, 128 to 1024 pixels per side, in a 16 by 16 grid in character-code order. File size is limited to 4 MiB. The initial implementation uses printable ASCII and falls back to the interface font for unavailable glyphs. The editor controls retain the interface typeface.

Use `#fps { font-family: interface; }` for built-in text and `#keystrokes { font-family: resource; }` to prefer the selected bitmap. Resource is the default. A theme cannot specify a file path.

## Local resource packs

To select a font through a pack, omit `--hud-font`. Repeat `--resource-pack` in priority order, highest first. The optional `--base-assets` points to a folder containing `assets`. It can supply defaults without a pack manifest.

```powershell
.\kestrel-studio.exe --resource-pack "D:\Packs\Custom.zip" --resource-pack "D:\Packs\Fallback" --base-assets "D:\LocalResources"
```

Use trusted, stable local directories. Each override needs a root `pack.mcmeta` with `pack.pack_format` equal to 1. The first match for `assets/minecraft/textures/font/ascii.png` wins. An absent font uses the interface face. A malformed selection stops loading before Studio opens. Omit the flags to recover. No pack paths are saved. Studio only uses the font. The shared renderer also accepts explicit opaque material bindings.

This build supports up to 16 overrides. Stored and DEFLATE ZIPs are read in memory, with a 128 MiB combined input limit, 8,192 entries, 8 MiB directory and 256 MiB declared expansion per archive. PNG inputs are capped at 4 MiB each. ZIP names must be safe ASCII paths. Encrypted entries, traversal, duplicate names, special files and links are rejected. No extraction or downloaded content.

The shared renderer accepts animated strips and a static HUD sheet with explicit crops or registered panels. With `PreparedResources::with_alpha`, the host lists cutout and translucent IDs separately. Cutouts below 50% leave the surface behind visible. Translucent faces blend in order after the opaque pass. Other IDs require opaque pixels. A change to those lists queues a mesh rebuild. Custom models and server packs remain unverified.

## Share a HUD theme

After the first launch, close Studio and work from the extracted folder. Choose the source profile with `profile list`. These examples export the layout and normal and pressed styles of both displays from profile 1. To share only one, specify `fps` or `keystrokes`. Each export needs a new filename.

```powershell
.\kestrel.exe profile list --data .\data
.\kestrel.exe theme export 1 .\Arena.ktheme --elements 'fps,keystrokes' --data .\data
.\kestrel.exe theme inspect .\Arena.ktheme
```

The export resolves variables and removes comments, unrelated rules and profile information. To include an optional example image, append `--preview .\example.png` to export. Studio strips PNG metadata. Check the visible pixels for anything private. On inspect, `--preview .\sample.png` saves the bundled image to a new file. That image comes from the author.

To see the actual effect on your **currently selected** profile, render before and after with Studio. These captures use sample values (60 FPS and idle keys) and keep disabled displays hidden. They leave your profiles alone. The following import previews a copy of **profile 1** with just the FPS style changed. Use the same ID as your selected profile for a matching result.

```powershell
.\kestrel-studio.exe --data .\data --capture before.png --hud-only
.\kestrel-studio.exe --data .\data --capture after.png --preview-theme .\Arena.ktheme --elements fps
.\kestrel.exe theme import 1 .\Arena.ktheme --name 'Arena FPS' --elements fps --data .\data
```

Review the proposed import, then repeat the last command with `--confirm DIGEST` using the printed digest. A changed pack or profile requires another preview. The copy keeps local settings and dependencies. No plugins, permissions or account information travel with a theme. Selection stays unchanged. For immediate undo, use `.\kestrel.exe profile undo-copy ID --receipt RECEIPT --data .\data` with the returned values **before the next profile save**. Selecting a different profile also expires the receipt. You can always return to the original with `.\kestrel.exe profile select 1 --data .\data`.

Both formats accept a stable local folder or a `.ktheme` ZIP with only root files. Include `theme.json` (4 KiB maximum, for example `{"format":1,"elements":["fps"],"preview":false}`) and UTF-8 `style.kss` (256 KiB maximum). Include `preview.png` exactly when `preview` is true. Use a static preview PNG up to 4 MiB, 2048 pixels per axis and 2,097,152 pixels in total. The re-encoded image must also fit.

### Add your own HUD images

Choose one static PNG per display, up to **512 × 512 pixels and 96 KiB each**, including after metadata removal and re-encoding. Small repeating patterns work well. Use a fresh output name and provide either or both image options.

```powershell
.\kestrel.exe theme export 1 .\Forest.ktheme --elements 'fps,keystrokes' --data .\data --fps-image .\moss.png --keystrokes-image .\leaf.png
.\kestrel-studio.exe --data .\data --capture forest.png --preview-theme .\Forest.ktheme --elements 'fps,keystrokes'
.\kestrel.exe theme import 1 .\Forest.ktheme --name Forest --elements 'fps,keystrokes' --data .\data
```

Confirm the import as described above and select the returned profile ID. Each key uses the keystrokes image. Edit **Appearance → KSS** to change how a display uses its image. Try this rule at the end of the sheet to repeat a pattern and show the regular fill when a key is pressed.

```css
#keystrokes {
    background-image: asset(self);
    background-size: tile;
    &:pressed { background-image: none; }
}
```

`cover` fills the box with a centered crop. `contain` preserves the entire image and exposes the fill around it. `stretch` fits both dimensions independently. `tile` repeats at the original pixel size. Transparent areas show the solid fill or gradient underneath. The image respects rounded corners, borders and opacity.

Format 2 adds a `backgrounds` list to the manifest. For instance, `{"format":2,"elements":["fps"],"backgrounds":["fps"],"preview":false}` requires `fps.png` and an FPS rule using `asset(self)`. The only other supported image name is `keystrokes.png`. Each display can reference its own slot only. Missing, unused and undeclared images fail validation.

Images stay inside local profile data and private backups. Sharing a theme or a profile's style includes the images used by normal or pressed states. Check their pixels before sharing. Setting both states to `none` omits the image from exports while retaining it locally for editing. Importing a style-only theme clears that display's image in the new copy. Safe mode skips loading image assets. Profile exchange still has a combined 512 KiB size limit.

## Trying KSS

Choose Appearance → KSS. Ctrl+A selects the entire profile stylesheet. The two declarations below can be typed in a disposable profile. Put the second declaration on its own line. Edits preview as they become valid. Escape drops an invalid draft. Ctrl+Z undoes an edit. Ctrl+Shift+Z and Ctrl+Y both redo it. There is no clipboard integration yet.

```css
#fps {
  x: 365px;
  y: 175px;
  color: #ffffff;
  background: linear-gradient(135deg, #103c6b, #101828);
  border: 2px solid #72d5ff;
  border-radius: 14px 2px 14px 2px;
  box-shadow: 0 4px 8px #0008;
}
#keystrokes {
  x: 365px;
  y: 255px;
  background: #101828ee;
  &:pressed { background: #107196; }
}
```

Corner values run clockwise from the top left. Angles run clockwise from up. The Visual controls edit the first color stop and top-left corner of compound styles. KSS controls the remaining values. Shadow softness uses a bounded distance approximation. This build has no backdrop blur, refraction, imported fonts or arbitrary theme assets.

The numeric position controls show the fitted on-screen position. If the layout is larger than the window, the additional KSS readout shows the original coordinates. Fine edits can add `offset-x` or `offset-y` after fitting. Dragging sets a new absolute position. Switches between profiles save current work. Closing the window without saving can discard edits.

## Local build

Unpack `source.zip` separately. Use PowerShell 7.2+, the x64 MSVC Rust toolchain recorded in `build.json`, its Rust documentation and matching wasm32-unknown-unknown standard library, the MSVC linker, Windows SDK and a local Cargo cache populated for Cargo.lock. From the source root run

```powershell
pwsh -NoProfile -File tools/distribution/windows.ps1
```

If the matching Wasm sysroot is unpacked separately, append `-Sysroot <path>` pointing at the directory containing `lib\rustlib\wasm32-unknown-unknown`. Use only trusted local source and tools. The script builds all four executables offline with path remapping and the reproducible-link flag. It verifies the two raw guest digests against pins, then uses a separate extraction to validate the guests, package and test the bundled FPS guest, and verify that its pinned package changes Studio's offscreen frame. The temporary package and captures stay outside the ZIP. Look under `out\distribution` for a new timestamped folder. A sibling `.zip.sha256` is written after checks pass. Compare with `Get-FileHash` to detect accidental changes. These hashes do not authenticate a publisher.

`build.json` identifies the source ZIP and bundled Wasm guests by SHA-256. A dirty revision includes local edits. `SHA256SUMS` covers the shipped files except itself. The source snapshot covers the Kestrel build inputs for all four executables. Cargo dependencies remain pinned by the lockfile. No bit-for-bit reproducibility or clean-machine verification is claimed.

## Notices

Copyright 2026 Kestrel contributors. The original viewer, Studio, official plugins and tooling use GPL-3.0-only. The plugin SDK uses MIT OR Apache-2.0. Original documentation uses CC BY-SA 4.0. See `LICENSES` for these terms, the bundled Manrope typeface's SIL Open Font License and Rust standard library notices. `THIRD-PARTY.txt` lists third-party Cargo packages from all four executables, including build-time dependencies, with their published notices.

The project-generated backdrop in `archive/prototypes/valley.png` first appeared in 9ad5157. Its metadata identifies ChatGPT image generation. No separate express license was identified for this development artwork. Confirm redistribution terms before publishing.
