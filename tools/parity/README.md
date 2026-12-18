# Differential tests for Minecraft Java Edition 1.8.9

[Open the local catalog](http://127.0.0.1:47891/#parity) while the watcher is running. Search for a case ID, action, setup or observable. The four JSON files hold the specifications. The Python tool validates them and compares local observations. No game adapter is included.

| Suite | Cases | Groups | Examples |
|---|---:|---:|---|
| [PvP](pvp.json) | 92 | 10 | Input order, movement, collision, sprint, melee, knockback, projectiles, effects, timing and camera |
| [Client](client.json) | 88 | 11 | Inventory, crafting, hotbar, chat, UI state, scoreboard, sound and local sessions |
| [World](world.json) | 87 | 9 | Generation, dimensions, saves, blocks, fluids, redstone, mobs and commands |
| [Rendering](render.json) | 80 | 8 | Projection, occlusion, section seams, resource selection, lighting, silhouettes, animation and layout |

The [watcher inventory](../review/client.json) records which of the 347 cases have verified Kestrel observations. Zero paired gameplay captures have been verified. One case describes a specific experiment. A runnable differential harness also needs a repeatable fixture, a versioned driver and an observer on both sides. Like [Horizon’s approach](https://playhorizon.dev/#parity), a successful comparison establishes only the tested observation for that exact input. The scope here is Java Edition 1.8.9. No 26.3 test results transfer.

Successful CLI `--repeat` checks atomically replace one local receipt per group under `out/harness-status/`. The watcher shows the time of the latest success and the observer build prefix. It accepts a receipt only for the exact group specification. Reruns count each case once. A failed check leaves the last success in place. These local records complement the checked-in inventory and never establish paired gameplay results or award milestone points.

## Check the Rust client viewport

From the repository root on a GPU host run `python -B tools/parity/run_viewport.py`. The locked offline Rust test opens two fresh encrypted in-memory sessions in one process. No server, accounts, desktop events or game files are needed. Inspect the four 128×96 images, `markers.json` and `fixture.json` in the new `out/viewport-*` directory printed by the command.

Each transcript supplies a camera correction, 49 columns in 11 bulk packets, a stationary actor, a changed block, an actor visibility change and disconnect. The test deliberately defers section submission and GPU uploads. It records observations only on settled frames. Rust checks that the changed block swaps from red to blue and that hiding the actor removes its pixels without changing that block. Python decodes the PNGs independently, checks their exact bytes and RGB regions, verifies revision order and requires both runs to agree. This fixture uses an original actor as its stationary marker. For a cross-client trial choose a shared controlled landmark and check the actor separately. Keep these fixture records separate from the four-run contract below.

## Check server time and weather presentation

Run `python -B tools/parity/run_sky.py` from the repository root. Each of two independent encrypted in-memory connections supplies a fixed camera, stone floor, blue marker, signed time and weather levels. Each run retains five 128×96 PNGs with file hashes in a new `out/sky-*` directory. The observer checks the sky at (4, 4) and the marker at (62, 46), both 4×4 patches. Every blue channel must decrease from noon to rain to storm to clear midnight. The marker stays pure blue. Restored noon must match every original pixel. Both runs must agree at all five stages.

These checks cover the Kestrel palette and daylight response. They do not compare vanilla pixels or establish stock packet order, precipitation, server tick accuracy or live compatibility.

## Check forward input and reconnect

Run `python -B tools/parity/run_trial.py` from the repository root. The test uses the encrypted in-memory peer, four fresh Rust viewports and no accounts or sockets. Each pair moves from Z 15.4 across the column boundary to Z 16.6, releases forward and reconnects at the scripted destination. The Rust test checks the peer's decoded bytes and retains a fixture-only `trial.json` and sixteen 128×96 PNGs under the printed `out/trial-*` directory. Python checks both runs against the fixed lane and each other. The synthetic reconnect starts from a supplied coordinate and updated terrain. It cannot establish a real save or server-side acceptance.

|Frame suffix|Required evidence in each pair|
|---|---|
|before|Blue block at the center and visible actor on the right|
|override|Only the blue block turns green. A broken replacement must leave this selection intact|
|fallback|Removing the override reproduces the entire first PNG with a new selection revision|
|after|Red block, newer section revision and unchanged actor pixels|
|hidden|Only the actor disappears after its metadata update|
|walked|The approaching red block now covers pixel (75, 48)|
|empty|A fresh session at the destination reproduces the entire walked frame before actor spawn|
|restored|The newly spawned actor occupies the expected larger region|

The client captures the world directly and checks the rendered pose at each stage. It deliberately withholds the actor upload on reconnect for one extra draw. That incomplete draw can resemble an empty scene and is excluded from evidence. Python verifies PNG digests, decodes the RGB values and checks the ordered metadata within each session. Settlement can take different numbers of frames across runs. Compare corresponding pixels, never global frame numbers.

The observer is opt-in for each connection. The trusted supervisor can supply a fresh capacity-one channel in `host::Launch::trial`. A host driving the viewport directly calls `begin_trial()` before polling, then `take_trial()` after disconnect or boundary EOF, or `close_trial()` on local close. A release needs a subsequent stationary flush. The idle reconnect also needs one full idle sample. A failed session, interrupted hold, second press, other direction, turn or respawn invalidates the trial. Record initial facing using the fixture setup. Avoid mouse motion during the straight lane.

A local ride or sleep invalidates the trial even if the client receives a fresh position before the next sample. The observer checks decoded transitions, including destruction of the current vehicle. Record any such interruption independently in the reference run.

## Compare four offline local sessions

Use identical starting player records from the frozen fixture. With `--saves`, the comparator checks the decompressed bytes across all four runs in memory. It never exports the private fingerprints. Check the world and build provenance separately.

Append `--client-traces TRACE2 TRACE3` to check the two Kestrel pairs in capture order. Each trace is one JSON object with `schema` equal to 1, `sequence` equal to 2 or 3, the manifest's `evidence` category, the exact frozen `manifest_sha256`, and `initial` and `reconnect` reports. Each report contains exactly `dimension`, `mode`, `feet`, `facing` (initial yaw and pitch in degrees), `held_ticks`, `steps`, `released`, `corrections` and `final_feet`. See [the serialization example](../../apps/client/tests/play/trial.rs). Both coordinates and orientation are private local evidence.

The checker requires twelve forward samples and twelve completed translations, a release, a level advance in the declared direction, no corrections after spawn and a fresh stationary reconnect. The reconnect trace's starting feet must agree within 1/32 block per axis with each of three positions independently — the observed reconnect, the initial trace's final feet and the recorded `movement.saved_feet`. Local samples cannot establish server tick counts. Combine with `--saves` for independent position evidence and `--frames` for retained pixels. Never relabel the fixture as an observed session.

Run the synthetic checks from the repository root without a server or account.

```powershell
python -B tools/parity/test_local_session.py
python -B tools/parity/test_server_motion.py
python -B tools/parity/test_frame_evidence.py
```

The [paired session procedure](../../docs/design.md#paired-local-observations) uses a separate schema from `compare.py`. See [fixture() and run_case()](test_local_session.py) for the exact v1 fields. Each UTF-8 JSON file is limited to 1 MiB. Freeze the manifest before capture and put the SHA-256 of its exact bytes in each record's `manifest_sha256`. Use `evidence: fixture` for generated data. Reserve `local-observation` for actual runs with independently retained evidence. The label alone establishes no provenance.

For `local-observation`, set `server_build_sha256` to the [pinned stock 1.8.9 server digest](../../docs/matrix.md#local-189-connection) in the manifest and every capture. For both evidence categories, record the same `update_block` in the manifest and both stages of every capture. Use integer coordinates `[x, y, z]` with Y from 0 through 255 and X and Z from −30,000,000 through 30,000,000.

Use a fresh copy of the same stopped fixture per run. Sequence 1–4 is vanilla, Kestrel, Kestrel, vanilla. For each run retain a private copy of the same player's server record before login and another after clean disconnect and save flush, before reconnecting to that run's world. Use eight distinct plain filenames under `out/local-189/`, each with 1–96 ASCII letters, digits, underscores or hyphens followed by `.dat`. Avoid reserved Windows device names and links. Use stable gzip-compressed files up to 1 MiB each (4 MiB decompressed). Keep raw saves, identities and credentials out of reports and Git. The reader compares UUID halves internally within each pair and exports only coordinates and displacement.

For `--frames`, retain the PNGs before and after the controlled block update in each run. Put the SHA-256 of each exact file in the matching `before.frame_sha256` or `after.frame_sha256` field. Supply eight distinct plain filenames under `out/local-189/` in run order. Use the same naming rules as saves with a `.png` suffix and no leading hyphen. Keep files and directories stable and free of links. The tool opens only the named files.

Use noninterlaced 8-bit RGB or RGBA with only IHDR, one or more IDAT chunks and IEND. Each PNG is limited to 64 MiB, 8,192 chunks, 8,192 pixels per side and 16,777,216 pixels total. Use `--frames` and `--saves` together or separately.

Keep the dimensions fixed and capture a visible change in each before/after pair. Without a marker plan the checker hashes the dimensions together with the decoded pixels, so resizing alone can change the digest. It treats RGB as opaque and ignores color differences under fully transparent pixels. Changing compression or filtering alone fails the comparison. A marker plan enforces the dimensions and checks the change in the update rectangle directly.

Add `--markers PATH` with `--frames` to verify landmark and update pixels in all eight images. Freeze the UTF-8 JSON plan before capture. Add the lowercase SHA-256 of its exact bytes as `marker_plan_sha256` in the manifest, then freeze the manifest and have all four capture records reference its SHA-256. Supplying `--markers` requires this manifest field. A manifest with the field requires both `--markers` and `--frames`. The plan uses the same 1 MiB read limit as the other JSON inputs. It accepts exactly these five fields with schema 1.

```json
{"schema":1,"width":640,"height":360,"marker":[20,30,8,6],"update":[160,70,8,6]}
```

`width` and `height` give the expected PNG dimensions. Each rectangle is `[x,y,width,height]` in integer pixels from the top left. The rectangles must have positive area, fit the image bounds and be disjoint. Keep the same rectangles and dimensions for every capture. Pick them and establish expected digests from the intended fixture before collecting the runs.

The comparator reverses PNG filters 0–4 and checks that every RGBA pixel in the rectangles is opaque. For each rectangle, SHA-256 covers the packed RGB bytes in row-major order, from left to right and top to bottom, with no headers or padding. The landmark digest must match the record's `marker`. The update digest must match its `block`. The manifest already requires one shared landmark and different before and after block digests that repeat across all four runs.

Add `--resources` to a marker-bound run to check two more images per capture. At the original pose before the block edit, select the local override and then restore the base selection. Retain each settled PNG separately. In each capture's `resource` object, add `override_sha256` and `fallback_sha256` for the full PNG files. Include both hashes only when supplying those files. The marker rectangle must still match the landmark. The update rectangle must match `resource.marker` on the override and `resource.fallback` after restoration. Freeze their expected RGB digests in the manifest as `resource` and `fallback`. Use 16 distinct local names across both frame sets. Without these images the comparator checks only reported resource digests.

The following names are examples for supplied files. The commands do not generate captures. Run the first pair's position check as shown and repeat for the remaining pairs. Copy only `movement.saved_feet` into the corresponding record without rounding. Measure spawn independently.

```powershell
python -B tools/parity/server_motion.py v1-before.dat v1-after.dat
$records = @('out/local-189/manifest.json', 'out/local-189/v1.json', 'out/local-189/k2.json', 'out/local-189/k3.json', 'out/local-189/v4.json')
$saves = @('v1-before.dat', 'v1-after.dat', 'k2-before.dat', 'k2-after.dat', 'k3-before.dat', 'k3-after.dat', 'v4-before.dat', 'v4-after.dat')
# With a standard manifest and its corresponding capture records
python -B tools/parity/local_session.py @records
$frames = @('v1-before.png', 'v1-after.png', 'k2-before.png', 'k2-after.png', 'k3-before.png', 'k3-after.png', 'v4-before.png', 'v4-after.png')
python -B tools/parity/local_session.py @records --saves @saves --frames @frames
# With a marker-bound manifest and its corresponding capture records
python -B tools/parity/local_session.py @records --saves @saves --frames @frames --markers out/local-189/markers.json
# With resource file hashes included in the corresponding records
$resources = @('v1-override.png', 'v1-fallback.png', 'k2-override.png', 'k2-fallback.png', 'k3-override.png', 'k3-fallback.png', 'v4-override.png', 'v4-fallback.png')
python -B tools/parity/local_session.py @records --saves @saves --frames @frames --markers out/local-189/markers.json --resources @resources
```

- **Record-only** checks agreement across the four records and against the frozen manifest. The level lane excludes spectator mode. It requires cardinal yaw within 1°, a 12-tick forward hold, settled forward travel greater than the 1/32-block spawn tolerance and vertical change at most 1/32 block. Absolute sideways travel may be at most forward travel × tan(1°) plus 1/32 block. The same lane checks apply to the retained Rust trace. Endpoint checks alone cannot detect a temporary change of camera, flight or mode.
- **Direct save checks** additionally bind each consecutive before/after pair to its record. Both snapshots must be grounded, match the dimension and agree with the observed spawn facing within 1°. The reader requires canonical Java modified UTF-8 for NBT names and strings. If present, `playerGameType` must be an integer tag from 0 through 3. Its value in the final save must match `spawn.mode`. Baseline feet must agree with spawn within 1/32 block per axis. Saved feet must match exactly. Server displacement must be positive along the declared direction with vertical drift at most 1/32 block.
- **Player state in saves** must be compatible with an uninterrupted walk. At both endpoints reject a top-level `Riding` tag. If present, `Sleeping` must be a single zero byte and `SleepTimer` a single zero short. This deliberately excludes a save during wake-up. Also reject death and nonpositive health readings. Two endpoint saves cannot rule out intervening events.
- **Retained frame checks** validate PNG structure and match all eight file hashes to the records. The marker plan also checks the named rectangles. Capture origin, the plan's pre-capture freeze and visual equivalence outside the rectangles need independent evidence.
- **Independent review** still needs to establish snapshot origin, order, build, flush, input duration, corrections, leave and fresh login. Derive landmark and block markers from the authoritative fixture and controlled update, and resource markers from the selected original pack and fallback. Check actual observations against those expectations. Different frame hashes alone cannot show what changed. Inspect the landmark, changed block, entity visibility and submitted revisions.

`local_session.py` returns 0 for matching inputs, 1 for a record divergence and 2 for invalid evidence, including invalid marker plans and inconsistent saves, frames or rectangle digests. Frame and pixel errors identify the first failing capture and its before or after phase. Neither command writes a receipt or changes a parity score.

## Check five-view shape coverage

```powershell
cargo build --locked --offline -p kestrel-studio --example observe_geometry
python -B tools/parity/test_geometry.py
python -B tools/parity/run_geometry.py out/geometry-a
python -B tools/parity/run_geometry.py out/geometry-b
python -B tools/parity/compare.py render-geometry --repeat out/geometry-a out/geometry-b
```

The ten shape cases use original synthetic boxes. Each input manifest specifies all geometry, a dark red support and neighbors, and a white target. Each fixture unit spans a 16³ mesh region. The observer sends replacement regions and removals through a single scene, waits for pending work to settle, then reads five 256×256 RGBA8 frames. Each camera faces the center from four units away with a 60° vertical field of view. The white coverage must match an independent CPU projection at every pixel. It uses eight fractional raster bits, top-left edge ownership and ray depth for occluders.

The compressed frames in `frames.rgba8.zlib` are ordered by catalog case, each stage in the input manifest, then −X, +X, −Z, +Z and +Y. One stage digest covers the five ASCII masks as canonical JSON. The hinged panel has separate closed and open digests. The layer case reports seven digests in increasing height order. The opaque cross deliberately measures shape without glass transparency. These tests measure drawing and replacement of supplied geometry. They cannot verify the shape descriptions, placement, neighbor rules or artwork of a game.

## Run the Kestrel lighting observer

```
cargo build --locked --offline -p kestrel-studio --example observe_light
python -B tools/parity/test_light.py
python -B tools/parity/run_light.py out/light-a
python -B tools/parity/run_light.py out/light-b
python -B tools/parity/compare.py render-light --repeat out/light-a out/light-b
```

Ten synthetic 17³ rooms use a one-cell shell, with glass and the torch counted as occupied. The two removal cases also check the state before removal or closure. An independent geometric calculation checks all 58,956 cell triples across twelve settled maps. Each case reports 49 ordered samples from its last map. The standalone observer measures the renderer's CPU light field. Separate Vulkan tests check the resulting face colors. These fixtures do not establish Minecraft behavior.

## Run the Kestrel visibility observer

```powershell
cargo build --locked --offline -p kestrel-studio --example observe_visibility
python -B tools/parity/run_visibility.py out/visibility-a
python -B tools/parity/run_visibility.py out/visibility-b
python -B tools/parity/compare.py render-visibility --repeat out/visibility-a out/visibility-b
```

The test uses original color markers and geometric proxies for walls, rails, panes and water. One unit spans 16 mesh cells. For each case, the observer waits for pending work to finish and compares the full frame with the same scene without markers. It separately renders each marker, checks that the nine masks are disjoint and that their union matches the full difference. The removal case first verifies an opaque wall in front of the markers and removes it through the same live scene.

The independent CPU model projects box outlines to a 512 × 384 target with eight fractional bits and top-left edge ownership. It requires exact coverage on this raster grid. A second closed-box ray test keeps its differences in each pixels file, including tangencies. Pixel bounds are inclusive with origin at top left. An adapter using a different subpixel grid needs separate investigation if these assumptions fail. The tests measure settled visibility. They do not establish game texture, lighting, refraction, geometry or gameplay equivalence.

## Run the Kestrel resource observer

```powershell
cargo build --locked --offline -p kestrel-studio --example observe_pack
python -B tools/parity/run_packs.py out/new-pack-run
```

Choose an unused output folder. This creates original flat-color PNGs, folders, one ZIP and a synthetic base. Each case starts a fresh offscreen renderer. Selection changes reuse its device and mesh. Both swatches must be uniform over the interior. The observer identifies a swatch by its known color under the fixed front-face light with a maximum two-code deviation per sRGB channel. It rejects ambiguous or unknown colors. The runner retains the exact input manifest, pixels sampled, GPU name, build digest and Kestrel observation per case. Only material identities are compared. This checks the rendering path separately from installed default assets. A real reference run would need identical effective inputs, including the synthetic base, before its observations could be paired.

## Run the animation observer

```powershell
cargo build --locked --offline -p kestrel-studio --example observe_animation
python -B tools/parity/run_animation.py out/new-animation-run
```

The runner creates synthetic strips and same-layer metadata in a new folder. It checks 24 ticks per case against independently specified cycles, including repeated frames, durations, interpolation, a restart and two simultaneous strips. Tick zero is activation. The probe uses the renderer's texture sampling without lighting. Across ten cases it requires exact matches for all 264 RGB samples. Inspect the corresponding input, pixel and observation files locally. This does not test a reference game's animation timing.

## Check camera projection and section boundaries

Use Python 3.11 or newer for the GPU runners. Each command needs a new output directory.

```powershell
cargo build --locked --offline -p kestrel-studio --example observe_view --example observe_seams
python -B tools/parity/run_view.py out/camera-a
python -B tools/parity/run_seams.py out/seams-a
python -B tools/parity/run_view.py out/camera-b
python -B tools/parity/compare.py render-view --repeat out/camera-a out/camera-b
```

The view probe measures five small white squares. It checks each initial frame against the baseline, then compares the combined mask with five isolated draws. The independent camera calculation allows one pixel of projection and rounding error per axis. Observations keep the actual integer coordinates. The probe directly sets the camera without a game world or slider.

The seam probe starts with a loaded 3×3 neighborhood of empty columns, inserts an eight-cell solid, then removes and restores a corner for each of six viewing directions. It verifies 120 settled 128×128 masks against an analytic projection. The synthetic camera can see the underside of the floor case. The output includes the original compressed RGBA frames in catalog order, then direction order, then before and after.

Use `--repeat` with any complete observer group. It checks the stored fixture manifests, specification hashes, run IDs, reported build identity and exact observation values. Inspect raw frames separately. The check cannot authenticate the capture or establish compatibility.

## Run the local tools

From the Kestrel root with Python 3.10 or newer, no installation required.

```powershell
python -B tools/parity/compare.py
python -B tools/parity/compare.py pvp-input/opposed-forward
python -B tools/parity/compare.py --markdown > out/1.8.9-harnesses.md
python -B tools/parity/test_compare.py
python -B tools/parity/compare.py pvp-input/opposed-forward --compare out/vanilla.json out/kestrel.json
```

The last command needs two real observation files that you supply. The tool only reads them. Exit 0 means the recorded values match, 1 identifies the first differing field and zero-based element in field order, and 2 means the comparison is invalid. A CLI match cannot automatically advance the watcher. The tool checks structure and consistency. It cannot certify that someone ran a real client or recorded every event correctly.

## How to establish a result

1. Start with the stock version identified in [the reference plan](../../docs/research.md#reference-evidence). Pin both build hashes, the specification, adapter versions, platform and sampling method. Use isolated disposable worlds, original test resources and an authorized observation interface. Do not use a public server or production account. Keep captures and private material outside Git.
2. Freeze a shared input manifest before either run. Include the case ID, spec hash, exact world or fixture hash, seed and random states, chunk order, initial positions and equipment, settings, resources, key bindings, viewport, input timeline, observation schema and end condition. Persist one byte-identical manifest for both runs and hash its exact bytes. If initialization, timing, random state or required observers cannot be reproduced, record the case as blocked.
3. Restore independent copies of the initial state. Unless a case specifies otherwise, the first tick is 1, actions occur immediately before that tick, hold ranges are inclusive, taps last one tick, and samples are taken at tick end. Use logical ticks, independent of frame rate. A trace is an ordered JSON array, one sample per specified tick. For a render barrier, wait for the specified work to settle without advancing extra simulation ticks. Block ambiguous cases until the fixture specifies the exact sequence.
4. Predeclare units, order and representation. Use integer pixel bounds, block coordinates and tick numbers where stated. Preserve numeric types. Encode exact floating-point bit patterns as fixed-width hexadecimal strings when required. Use sorted IDs for sets and retain event order for sequences. If comparing hashes, hash canonical UTF-8 JSON with sorted keys, compact separators, escaped non-ASCII and no non-finite numbers. Use an explicit absence marker for an empty slot or missing object. Never discard a mismatch through post-run normalization.
5. Collect two complete observations. Repeat each build from reset to check stability. Retain a mismatch and its earliest differing sample. If either build disagrees with itself, mark the pair unstable. Record independently reviewed results against the exact build pair, separating planned, blocked, unstable, matched and divergent cases. Changes to the specification or builds require new evidence. Keep custom visual styling separate from legacy behavior comparisons.

## Local observation contract

One UTF-8 JSON object per file, maximum 8 MiB. The example illustrates the shape only. Placeholders are intentionally invalid evidence.

```json
{
  "role": "vanilla",
  "target": "1.8.9",
  "id": "pvp-input/opposed-forward",
  "run_id": "reference-01",
  "build_sha256": "<hash of this build>",
  "spec_sha256": "<printed by compare.py for this case>",
  "input_sha256": "<hash of shared manifest bytes>",
  "complete": true,
  "values": {
    "position_trace": ["<post-tick positions>"],
    "sprinting_trace": ["<post-tick sprint flags>"]
  }
}
```

The other file has role `kestrel`, its own build hash and a different run ID. Hashes are lowercase hex. Field names must exactly match the selected case. The comparator rejects duplicate JSON keys, missing observables, empty traces, mismatched fixtures and incomplete runs. Drivers must additionally validate domain types, sample counts and fixture-specific rules. Synthetic test data exercises only the comparison tool.
