# Development acceptance ledger

Stable IDs map to inclusive line ranges of the [brief](../Kestrel-Goal.md) at 890b8d1. Every clause in each cited range applies. For independent subchecks use ID plus brief line and item name. Pending means no implementation proof yet. Evidence must identify the build, command or manual action, environment and outcome. Research is not runtime evidence.

|ID|Lines|Stage • prerequisites|Required proof|State or evidence|
|---|---|---|---|---|
|BASE|3–17|0 • none|Independent, usable local builds with status and source|Fresh root 890b8d1, [Windows proof](#native-studio)|
|HOST|18–20|0/2 • authorized provider|Native 1.8.9 agreement, API approvals and full integration|Blocked, [provider review](research.md)|
|FREE|21–22|all • BASE|License scan, notices, source, free functionality, philosophy and distribution review|Pending|
|OPS|26–31|all • BASE|TODO, decisions, parallel ownership, checkpoints, guarded tests|Active, [workflow](../AGENTS.md)|
|FO|35–38|0 • none|Pinned manifests, history reconciliation, per-entry tests and gaps|Review [inventory](fabulously-optimized.md)|
|TECH|39–42|0 • none|Candidate comparison, user workflows, hardware probe and dependency decisions|Review [render](rendering.md), [UX](clients.md), [plan](design.md)|
|ARCH|46–58|1–5 • TECH|Boundary tests for all seven owners and subsystem isolation|Partial [Studio results](#native-studio)|
|GAME|60|2 • HOST|Singleplayer save/reload, LAN, versions, assets, server-by-server join/use/disconnect evidence|Blocked on HOST|
|UX|64–68|1–5 • each surface approval|Interactive HTML, options, accessibility, empty/error states and approval before native work|HUD direction approved. [Connected drafts](#walkthrough) in progress.|
|HOME|69–71|2 • UX, HUD|Offline home, onboarding modes, launch transitions, no arbitrary plugin startup or traffic|Pending|
|AUTH|72|2 • HOST, HOME|Microsoft account and identity switch, revoked grants, session-only and sign-out|External approval missing|
|DATA|73–74|1–3 • BASE|Profile selection, nested sharing, repeat launch, portable mode, safe profile exchange and denied privilege transfer|Partial [Studio results](#native-studio)|
|FILES|75–76|2 • DATA|Opt-in migration, management, backups and manual removal, no writes to source|Pending|
|REC|80|2–4 • DATA|Recovery without any plugin, absent in-game account control, restore and emergency UI|Pending|
|STYLE|82–85|1–3 • TECH|KSS round-trips, declaration bindings, responsive layout, all requested effects and examples|Partial [Studio results](#native-studio)|
|EDIT|86|3 • STYLE, UX|Right Shift and full settings parity, panel workspaces, direct manipulation and history|HTML 16 and native proof. Full editor parity pending.|
|MAP|87|3 • GAME, STYLE|Transformed hit targets, fixed-on-open grid, no extra actions|Partial [slot mapping](#slot-mapping-and-local-fps-packages). Native game actions remain unverified.|
|PACK|88–89|3 • STYLE|Theme folder/ZIP differential, asset limits, per-element pack fallback, stack and extension matrix|Partial [local stacks](#local-resource-stacks). Themes and full pack coverage pending.|
|HUD|90,103|1 • STYLE, SDK|FPS, focused action states, worker isolation, real GPU readback, draw/cache counters|Partial [Studio results](#native-studio)|
|CAT|92–103|4 • SDK, MAP|Per-item tests in all six [official groups](clients.md), restricted modes, removability|Pending|
|SDK|107–112|1–4 • TECH|Rust build, drag/drop, all CLI commands, example bindings, ABI migration, invalid dependency and quota tests|Partial [Studio results](#native-studio) and [local FPS packages](#slot-mapping-and-local-fps-packages)|
|SRC|113–115|4 • SDK, POLICY|Remove and restore offline, alternate source, pinned build in verified disposable confinement, update diff|External builder verification pending|
|POLICY|119–121|1–4 • TECH|Default-deny, scoped broker decisions, Expert briefing and cancellation, malicious input containment|Pending|
|NET|122–123|4 • POLICY|Permission before DNS, async decisions and expiry, redirect recheck and session invalidation|Pending|
|LOCK|124–125|4 • REC, NET|Lockdown under load, emergency access and recovery, differentiated warnings|Pending|
|PRIV|126|all • BASE|Observe offline/idle/blocked/crash traffic and verify log deletion and redaction|Pending|
|PERF|130–132|5 • GAME|Optimization ledger, streaming correctness and latency trace, justified regressions|Pending|
|SHADER|136–139|5 • ARCH, UX|Validated original shader pipelines, ultra/basic layouts, device fallback, tooling, fault recovery|Pending|
|HW|140,153|5 • SHADER|Explain preset, refresh, overrides and profiler with measured hardware matrix|Pending|
|COMP|144–153|5 • GAME, PERF|Required FPS and lows, latency and pacing using [predeclared protocol](benchmarks.md), raw data|Blocked on live baseline and host|
|OS|157|6 • ARCH|Clean real Windows, Linux, macOS install/use/remove and CI|Pending|
|UPDATE|158|4–6 • SRC|Signed metadata, rollback, pinning and explicit selection. No silent installs|Pending|
|QA|159–160|all • BASE|Lint, tests, licenses, audits, artifact checks and fault evidence|Partial [Studio results](#native-studio)|
|SHIP|164–179|6 • all|Independent reviews, fresh integration and complete evidence bundle|Open|

1.0 publication, website, 1.1 shader compatibility, visual graph and replay are deferred. No unapproved change to mandatory development gates.

## Native Studio

Local Windows x64 proof on 2026-12-16. Build 0.1.0-dev.1 from d9cd353 plus working changes. The source.zip SHA-256 is 242E39CC078B975DEB56DCAA02CC1961B521C58E9692A6DC70DE38D00DCE1319. The Windows ZIP SHA-256 is 18C8CC1DE31899237AA923F8C6CDB05AB9E833387089458BA81915ED3C14AF12. Run `& '.\out\distribution\20261216-195237-406\Kestrel-Studio-0.1.0-dev.1-win64\kestrel-studio.exe'`. Rebuild with `pwsh -NoProfile -File tools/distribution/windows.ps1 -Sysroot out/sysroot`. See [usage and sample styles](../tools/distribution/README.md). This offline editor has no gameplay, network login or game host.

- Formatting, locked offline clippy with warnings denied, 75 workspace tests and workspace build passed. The explicit ignored GPU test ran separately with `cargo test --locked --offline -p kestrel-studio --lib gpu_ -- --ignored --nocapture` on NVIDIA GeForce RTX 5070 Ti Vulkan. Readback tested gradient, alpha, stroke, corner radii, shadow and surface recreation. One three-quad batch uploaded 192 bytes, an unchanged frame zero and a single change 64 bytes. No game timing inference. Release extraction, both guest checks over 65,536 samples each, three offscreen captures including missing plugins and local profiles passed.
- Native subset includes FPS, focused movement keys, profile switching, portable atomic saves, shared visual/text styles, invalid draft recovery, undo/redo, drag, scale and responsive offsets. Store exchange tests cover preview and safe selection. Native compositing includes two-stop gradients, asymmetric radii, a stroke and one bounded shadow. Richer authoring is a [separate acceptance target](clients.md#theme-authoring-acceptance).
- Advisory check used a local snapshot only. No known vulnerabilities in that snapshot. RUSTSEC-2026-0192 for ttf-parser remains in build tooling via fontdue. The glyph atlas is baked during build. The normal Windows runtime tree excludes that dependency. Offline all-target inspection lacked r-efi 7.2.0. Recheck freshness, full platform coverage, artwork provenance and licenses before release.
- The isolated native review example measured interaction only. Rounds 3 and 4 scored 8.8/8.1/8.3 and 8.7/8.6/8.6 respectively. All six traces checked. Round 4 executable SHA-256 E9A06322ABD32640F08888F78C5B557EB0E84865A09E844B3AA9025BC737BA85. Fixed grouped invalid KSS recovery, Ctrl+S in place and relative nudge persistence. Still open are Ctrl+Shift+Z redo, truncated diagnostic text, compact panel occlusion, fitted coordinate explanations, wheel navigation, clipboard, completion, physical desktop tests and input latency. No native usability pass.

## Walkthrough

The owner requested direct access to working drafts and a separate final GUI.html review. The [watcher plan](../tools/review/plan.json) lists the screens and integration checks. Prototype assessments score GUI and UX only. Require three independent hands-on assessments per element, score ≥27, spread ≤1 and no unresolved design complaint. Log missing implementations separately. Compare the same frozen screen in each review. Re-run affected screens when shared controls change. Keep the full demo pending until integrated flows and all panels are verified.

The first walkthrough panel assessed each screen separately. Basic, advanced and expert scores are listed in order. Each requires another design review. All 24 traces had both keyboard and pointer interaction, at least one resize and zero failed calls. Verify each with `python -B tools/review/check_trace.py --element title out/gui1-basic-title.zip out/gui1-advanced-title.zip out/gui1-expert-title.zip` substituting the element ID. HUD 16 remains separate.

|Screen|Points|Changes and open feedback|
|---|---|---|
|title|8.7 / 7.7 / 7.1|Restored focus, added arrow navigation, profile and menu preferences. Test first shortcut and account clarity.|
|worlds|8.5 / 8.6 / 8.7|Added sort, favorites, stable thumbnails, seed and commands summary, inline feedback and search Enter. Check draft cancellation.|
|servers|9 / 8.2 / 8|Added ordering, favorite filter, inline address errors, stable search, return after disconnect. Check editing under filters.|
|quick|8.2 / 8.4 / 8.4|Constrained panel width, scrolling list and distinct switches. Check favorites ordering and low-height preview.|
|welcome|8.5 / 7.6 / 8|Explicit setup return from Import, Custom leads to Appearance. Check preset fidelity.|
|home|8.4 / 8.3 / 8.2|Current player and profile details visible near Play. Check favorite management and compact shortcuts.|
|profiles|7.7 / 7.8 / 8.1|Explicit Share, export Back, rename and deletion. Check profile identity and duplication.|
|accounts|8.6 / 8.2 / 8.5|Affected profiles and replacement named before removal. Assignment cleanup and compact sample-player explanation.|

Local watcher verification used isolated Chromium on loopback. All nine HTML shortcuts opened. 16 routes fit at widths 480, 720 and 1280. Profile duplication, deletion, export revision, active account removal, sample creation and HUD Done → Quick settings ran on synthetic data. The Studio endpoint test substitutes a mock process. No launch of an interactive desktop window by the automated check. Per-element progress and latest test frames are distinct from product implementation or user approval.

## Kestrel review desk

From the repository root run `python -B tools/review/server.py`. Visit http://127.0.0.1:47891/ on this computer. Stop with Ctrl+C. This development tool is separate from the application. The page polls local progress and per-element verdicts. It serves allowlisted demo assets and optional synthetic viewport snapshots shared by reviewers. No automatic desktop capture, model transcripts, LAN access or real accounts. The Windows button is available only for the specific local Studio proof above. A same-origin request with the page token and no arguments can open that one hash-checked build. Run `python -B tools/review/test_watcher.py` for a mock-process smoke test. The panel reports its own reactions. The team assignments, lead updates and verified milestones are maintained manually. File times and review activity update automatically. Local users of this computer can read the dashboard. Never put sensitive details in a report.

Have three independent reviewers operate on exactly the same UI revision in isolated test contexts. Preserve a distinct track per interface. Do not show reviewers one another's scores. Agent actions here are explicit progress reports, never inferred from a process ID or timer. Log at the start, during tests, around the midpoint, when a material finding occurs and at completion. A provisional rating reflects evidence so far and has no effect on the gate. Missing scores stay blank. ### Scoring an interface

The [reviewer guide](../tools/review/README.md) defines the independent user tasks and scoring bands. Use fresh contexts. Do not supply earlier scores, weights or estimates to reviewers. Each first-person reaction identifies an action and its effect. A later comment can add context without changing the verdict. Show each rating's observation, the role's stress test and unresolved design findings.

[Rubric](../tools/review/rubric.py) is the source of truth for weights and estimates. Each of nine percentages measures fitness for this reviewer. Basic tries a first choice, Advanced combines tasks and Expert verifies exact state. A simple preset can fully satisfy a first-time player. Routine complexity need not hinder an expert. A 90 or higher requires evidence beyond routine completion. For v4, round the mean of five separately assessed visual facets to the nearest whole percent. Use the result once alongside eight nonvisual criteria. Multiply each percentage by its integer weight and divide the sum by 1,000. Retain all three decimals for the gate. All three reviewers must use the same rubric, surface, revision and element. Require sum ≥27, spread ≤1 and no unresolved design complaint. Track implementation failures separately. Never pool provisional scores, native and HTML, or different revisions. Historical scores before v2 use their original four-category weights or unweighted totals. Do not manufacture new percentages for old reviews.

Competitor is an estimate across typical client interfaces, with equal contributions from three independent sets of illustrative ratings. [Badlion's FAQ](https://www.badlion.net/wiki/faq) describes settings, editing and profiles. [Lunar's mod menu and profile notes](https://www.lunarclient.com/news/patch-notes-7) and [launcher guide](https://www.lunarclient.com/news/how-to-use-the-new-lunar-client-launcher) give examples of settings, feedback and customization. [Feather's overview](https://feathermc.com/) describes its HUD editor and mod library. These are historical product references. Scores and weights are design judgments, with no controlled competitor or user testing. The reference never affects acceptance. Compute its totals before rounding individual displayed means. Update only after new evidence.

Onboarding remained unchanged for scoring calibration. Round 2 introduced persona percentages and yielded 9.770 / 9.540 / 9.385. Round 3 added task stress evidence and yielded 8.694 / 8.848 / 9.060. Both required revision. Primary interaction traces for both sets had mouse and keyboard actions with zero failed calls. The extra Escape reproduction in round 2 was keyboard-only. An interrupted Basic frame share was retried. The helper now retries sharing on Windows without terminating a trace.

Round 4 on unchanged onboarding introduced five visual facets. The Basic, Advanced and Expert panels rated visual design 77%, 77%, 78% and overall fit 8.391, 8.732, 8.255. Sum 25.378, spread 0.477. All requested revision. Each primary trace and the extra Expert desktop trace passed `check_trace.py --element welcome`. The card previews need meaningful HUD content, an accurate accent, visible keyboard focus distinct from selection, clear import status and predictable return. Escape on an open hint should dismiss it first. Reassess after those changes. Short route and panel transitions were checked with normal motion and reduced motion in isolated Chromium.

### HUD evidence

Run `python -B tools/review/test_hud.py` with Playwright Chromium installed for offline regression tests. This harness is separate from the three blind reviews. It covers saved panels, guides, Alt bypass, keyboard steps, independent click counts, label and position editing, KSS completion and history, scoped theme import/export, invalid files, resize and reload. It does not test gameplay.

For a reviewed build, run `python -B tools/review/check_trace.py out/strict7-basic.zip out/strict7-advanced.zip out/strict7-expert.zip`, substituting the review number. This reads action metadata locally. It counts successful input calls, flags forced actions and some script execution, and reports failed calls separately. Counts do not establish usability or correctness. Verify findings against the trace and script. For local playback with Playwright installed, run `python -m playwright show-trace out/strict7-basic.zip`. Avoid uploading archives.

|HTML round|Basic|Advanced|Expert|Total|Spread|Review context|
|---|---:|---:|---:|---:|---:|---|
|3|9.3|9.2|9.1|27.6|0.2|First weighted review|
|4|9.3|9.4|9.5|28.2|0.2|Floating panels, alignment, snapping, themes, label editing, CPS and suggestions. Presets overwrote custom labels.|
|5|9.5|9.7|9.8|29.0|0.3|Preserved labels and separate compact workspace. Thumbnail cut off sample value.|
|6|9.5|9.9|9.8|29.2|0.4|Complete sample number, overflow cue and pending suggestions. Superseded by strict review.|
|7|7.3|7.3|7.6|22.2|0.3|Same build as 6. Blind hands-on review exposed right-edge clipping, overlapping elements after shrinking, reset scope and incorrect focused undo.|
|8|8.8|8.1|8.7|25.6|0.7|Fixed clipping, stacked fit, reset scope and valid completion undo. A compact nudge did not survive re-expansion. Incomplete completion undo still failed. A reviewer encountered scoring guidance, so treat this as diagnostic evidence.|
|9|8.0|8.58|9.13|25.71|1.13|Both KSS undo paths worked, and the 20 px gap survived the save and resize sequence. Compact Preview obscured the top-right counter. The shortcut hint overlapped a theme confirmation.|
|10|8.9|9.0|9.4|27.3|0.5|Pass. Numeric scale, workspace sizing, compact Preview, unobstructed confirmation placement and theme undo were rechecked. Remaining issues below.|
|11|9.6|9.3|9.2|28.1|0.4|The original six regressions passed. Review still found compact toolbar overlap, clipped opacity, an initial fit shift, silent scale correction and an extra step to save from Preview.|
|12|8.7|8.7|8.8|26.2|0.1|Preview save, scale validation, stack geometry and syntax recovery verified. Review exposed nudge jumps, clipped controls and an obstructive suggestion list.|
|13|8.5|8.6|8.7|25.8|0.2|Both fitted nudge cases passed. The expanded inspector stayed visible in Preview. Left on the KSS button nudged the HUD and editing a pinned position lost the alignment.|
|14|8.4|8.8|9.1|26.3|0.7|Preview, inset, tab handling, profile and scoped themes passed. A delayed hover callback hid the Layers handle. Fit coordinates were missing in KSS.|
|15|8.8|8.3|8.5|25.6|0.5|Fixed Layers after pointer leave. Repeated near-edge arrow nudges mixed fitted and layout coordinates. Arrows on panel controls also moved a layer.|
|16|9.1|9.1|9.2|27.4|0.1|Passed. Stopped at the owner's request to keep the prototype in scope. No further UI changes after the review.|

**Round 16** recorded 22/17, 19/44 and 21/39 successful pointer or control / keyboard calls. All three traces captured resizing and reloading, with zero failed calls. The reviewers verified the saved 1 px inset, four successive 10 px nudges on each axis with undo, panel keyboard focus, scoped themes and profile persistence. Verified local archives follow `out/strict16-ROLE.zip`.

Remaining polish for later consideration includes auto-positioning during label changes, compact shortcut and handle legibility, the distance between KSS property and value suggestions, and the redundant Save action after Done. Fitted screen coordinates are informational. The two-profile prototype edits layout coordinates directly. This review covers offline Chromium only.

**Round 15** recorded 24/22, 33/57 and 21/30 pointer or control / keyboard calls. Advanced recorded a failed assertion and reproduced the edge jump. The final Expert trace contains a read of textbox text. All three resized and reloaded. A separate replay of the round 14 Basic sequence confirmed Layers was available after invalid scale recovery.

**Round 16 changes** project the original two-layer layout before applying keyboard offsets. Compact panel switches stay in the toolbar and Compact Snap includes nudge help. Arrow input on panel controls leaves the HUD alone. Returning to a profile restores its selected layer. The inspector now distinguishes screen geometry from layout values without implying the latest changes are saved. A compact KSS suggestion identifies a property separately from its value. The test suite exercises five consecutive nudges and undo, four nudges then a save, reload and expansion, and inert Left on the Appearance control followed by a real one-pixel layer edit.

**Round 14** recorded 25/27, 16/22 and 23/35 pointer or control / keyboard calls. The Basic trace caught a timed-out click on the obscured Layers button. The Expert trace includes a failed assertion with FPS selected before checking Keystrokes, then a successful recheck, plus one read of button text. All three resized and reloaded.

**Round 15 changes** disable delayed hover closing in compact layouts. Reset fits within Layers at 720×480 and the toolbar retains the H shortcut when there is no unobstructed space for the lower hint. Automatic fitting reserves a 14 px margin for offscreen, unpinned elements. Both editing modes show effective coordinates. The theme dialog distinguishes saving a reusable theme from saving the current profiles. Tests cover the delayed hover callback, reset visibility, KSS fitted position, handle clearance, and an exported alignment with malformed offsets and a successful round trip.

**Round 13** recorded 26/27, 27/39 and 20/34 pointer or control / keyboard calls. Basic's last assertion read Keystrokes instead of FPS after returning from another profile. The saved script has a corrected assertion, the trace retains the failure. Advanced's three flagged reads retrieved button and textbox text only. All three resized and reloaded.

**Round 14 changes** limit the inspector's flex display to Edit mode and keep folded panel titles separate on compact screens. The Visual and KSS tabs expose the active mode and handle navigation arrows. Arrow nudges preserve canvas alignment as an inset, including in local themes. Drag or type an absolute coordinate to release an axis. Added regression checks for Visual and KSS preview, focused tab arrows, compact panel switching and saved inset across window sizes.

**Round 12** used fresh reviewers with 31/18, 22/29 and 27/34 successful pointer or control / keyboard calls respectively. All three resized and reloaded, with zero failed calls. At 720×480 an FPS nudge moved an unrelated layer. At 900×600 Shift+Right moved fitted FPS from X762 to X147. At 640×420 explicit completion showed eight unrelated properties and obscured the tabs.

**Round 13 changes** separate the saved and fitted coordinates during nudges, retain the saved selection, and keep short-window controls visible. Visual fields scroll independently of the tabs. Prefix completion narrows the list and places it away from the editor controls. The offline regression suite checks the two nudge cases, undo, controls, error placement, tabs after scrolling and completion after resizing. These tests supplement the interactive reviews.

**Round 11** tested the same frozen HTML offline in three Playwright sessions. Basic recorded 18 pointer or control calls and 15 keyboard calls, Advanced 22 and 15, Expert 19 and 37. The trace check flagged the Expert's Playwright `all_inner_texts` calls. Inspection confirmed these only read the displayed status text. The Basic reviewer reported noticing the previous Expert result in the agent status listing. Subsequent reviewers were instructed to avoid listings.

**Round 10** used three isolated offline Chromium contexts. The successful pointer or control and keyboard call counts from the local traces were 23 and 18 for Basic, 24 and 8 for Advanced, and 20 and 44 for Expert. Each recorded resizing and reloading. The first Advanced assignment was replaced before scoring due to reading the ledger. The final three trace names follow `out/strict10-ROLE.zip`. Reviewer scores are subjective. The owner still reviews the HTML before native adoption.

- Basic found a 150% label behind Appearance and H unavailable while the scale slider had focus. Canvas alignment sets coordinates at the current size and does not anchor the widget on larger windows.
- Advanced observed a 37 px horizontal shift for a centered pair at 900×600. The gap survived nudging, saving and enlarging. Compact Appearance required scrolling.
- Expert found that validation feedback could cover the active typo in a 640×420 KSS editor. The theme, profile and edit recovery checks passed.

The advanced trace for round 8 passed inspection with 20 pointer or control actions, 10 keyboard actions, two resizes and two reloads. A subsequent replay wrote to that same path. The replay is labeled `out/replay9-advanced.zip`. The original recording is unavailable. Use unique output paths for replays.

Starting with round 9, scoring history and the aggregate target are kept here, separate from the [reviewer guide](../tools/review/README.md). The initial reviewers who saw earlier scores were replaced before submitting any ratings. The dashboard retains their start events.

## Scene pipeline

Windows local checkpoint 2a010ae, 2026-12-16. The workspace passed formatting, locked offline all-target Clippy with warnings denied, 116 ordinary tests including a doctest, and the locked offline debug build. Three tests are opt-in. Two GPU tests also passed via `cargo test --locked --offline -p kestrel-studio --lib gpu_ -- --ignored --nocapture`. The remaining opt-in CPU timing probe is outside these totals.

- Scene tests cover a unit-face comparison, revision and unload races, cancellation and queue pressure, neighbor occupancy changes and camera visibility. A grazing distant region exposed a false rejection. A scale-aware tolerance corrected the regression. Seven camera tests pass.
- The integrated synthetic test sent snapshots through the bounded mesh worker, uploaded geometry and shared the color attachment with Studio. On RTX 5070 Ti Vulkan, two visible regions drew 24 triangles, one was culled and the three allocations totaled 2,484 bytes. The 39 HUD instances used one draw. The identical frame reproduced the pixels with zero camera and HUD uploads. Removing the nearer batch exposed the farther one. Resize and clear passed. The renderer has one draw per visible nonempty region. Mesh memory is capped at 256 MiB, with 16,384 region slots and eight active cache submissions.
- This is an offscreen integration test with a dev dependency. The packaged Studio still uses its own background. No live host, game frame, network, physical latency, gameplay compatibility or FPS comparison has been demonstrated.
- Supporting checkpoint 309858e covers revocable policy dispatch and redirects (18 policy tests), nested creation and atomic profile changes (21 store tests), bounded custom property resolution, fallbacks and rollback (29 style checks including the doctest). Transport shutdown, persistent decisions and complete native editing remain open.
- Delegated first-launch HTML candidate passed local headless Chromium checks for preset preview, import summary, return from Appearance, narrow screens and isolated HUD storage. No panel result or approval claimed.

### Shared presenter and recovery

Windows checkpoint d7b3f5a. The Studio library now depends on the scene crate in regular builds. The host supplies its own device, queue, encoder, matching single-level color view and resolved movement bits. The host still owns presentation. Studio's standalone executable retains its development backdrop.

Locked offline workspace format, Clippy (all targets, warnings denied), build and 124 standard tests passed. All three explicit Studio GPU tests passed on NVIDIA RTX 5070 Ti Vulkan. The opt-in mesh timing test remains separate. Regression cases from independent review covered cancellation in a distant side plane and obsolete geometry stuck behind a deferred mesh. The session test rejected old epochs, out-of-order frames and duplicate present callbacks, enforced a 1,024-byte upload limit while an unrelated large mesh waited, cleared changed geometry before replacement and recovered CPU snapshots on a second device with a different output format. The center color matched within one channel step. The test exercised device replacement, not an actual hardware failure. A waiting region can be temporarily blank and requires a sufficiently large eventual budget.

The frame tracker records the last 2,000 application presentation intervals, with explicit reset on device or scene change. Its six tests use synthetic timestamps. No claims about physical latency, gameplay fidelity, authenticated sessions, FPS superiority or cross-platform operation.

### First launch review follow-up

- Round 5 • 3645e55. Basic 9.060, Advanced 8.801, Expert 8.985. Total 26.846. Each called for revision. Independent offline traces verified 12/3, 22/13 and 15/39 pointer or control / keyboard actions respectively. The menu inset, accent and background were easy to confuse.
- Round 6 • 4c5777e. Basic 9.016, Advanced 8.297, Expert 8.522. Total 25.835. All called for revision. Traces verified 24/25, 23/37 and 9/51 actions. No failed browser calls in either round. Keep the paired previews. Make Custom HUD and menu position independent, avoid arrow navigation changing the starting HUD, label shared preferences and resolve counter/key overlap. Recheck reload behavior. Both drafts remain unqualified.

- Round 7 • f0cfc47. Basic 8.635, Advanced 8.678, Expert 8.858. Total 26.171. Three revise verdicts. Verified 14/14, 14/45 and 27/78 pointer or control / keyboard actions. Improved independence of HUD and menu choices. Skip, draft recovery, Custom completion and compact labels needed work.
- Round 8 • f7520bc. Basic 8.909, Advanced 8.818, Expert 8.789. Total 26.516. All three traces passed validation with 19/12, 14/27 and 11/56 actions. No failed calls. Still revise. Distinguish the actual Edit button from the Custom caption, identify the saved look in the discard dialog, explain bundled keys and clicks, and clarify the preset style change.

- Round 9 • c115b00. Basic 9.183, Advanced 9.031, Expert 9.223. Total 27.437, spread 0.192. Revise by all three. The three traces recorded 16/18, 20/119 and 25/88 actions, no failed calls. Manual review confirmed the flagged Expert operation read text only. Both tested edit orders and draft recovery worked. Dark accents obscured icons and selection. Home confuses a HUD preset with a launch appearance. Address compact labels, inactive Custom summary and inconsistent keyboard traversal. Hold promotion until the design gate clears.

- Round 10 • 0e95abb. Basic 9.090, Advanced 9.048, Expert 9.139. Total 27.277, spread 0.091. All requested revision. Verified 14/17, 18/52 and 15/95 pointer or control / keyboard actions with zero failed calls. Address manual color recovery, global scope visibility and mouse terminology.
- Round 11 • interrupted draft. Blank screen traced to calling toggleAttribute on the style declaration. Moved the call to the document element. Verified Custom → Edit → Back → Home in offline Chromium. No score.
- Round 12 • 1651557. Basic 8.062, Advanced 8.642, Expert 8.881. Total 25.585, spread 0.819. Three revise verdicts. Verified 3/3, 21/26 and 13/33 actions with resizing and zero failed calls on the final traces. Basic used Terra. A fresh Sol reviewer completed Advanced after incomplete attempts, preserved separately in out/. Expert used Sol. The Edit button unexpectedly switched Familiar to the prior Custom setup. Compact paused mouse values clipped. Explain the profile destination, which settings carry across looks, HUD and CPS. Keep this screen in the draft.

- Round 13 • f08900b. Basic 8.357, Advanced 8.748, Expert 8.875. Total 25.980, spread 0.518. All requested revisions. Verified 3/2, 9/13 and 18/56 pointer or control / keyboard calls with zero failed calls on the three final traces. Basic used attempt 2 after closed stdin and did not verify keyboard completion. Advanced and Expert confirmed profile changes, recovery and Home. At 720×480 the action is below the fold and Original Custom clips. Explain paused controls, simplify hex entry and make the preset preview agree with the edited draft. Keep first launch in the draft.

- Round 14 • 005f9e2. Basic 8.567, Advanced 8.783, Expert 9.029. Total 26.379, spread 0.462. Three revise verdicts. Verified 4/1, 19/22 and 15/50 pointer or control / keyboard actions on final traces with at least one resize and no failed calls. Basic attempt 3 and Expert attempt 2 followed tooling and locator errors. Compact Home completion, keyboard color recovery and per-look draft restoration succeeded. Simplify profile terminology, improve compact preview readability and heading wrapping, identify the game menu and draft source on Home, and clarify shared appearance scope. A separate request calls for mouse buttons without movement keys. This screen still awaits qualification and owner approval.

- Round 15 • b910c0c. Basic 8.502, Advanced 9.111, Expert 8.625. Total 26.238, spread 0.609. All requested revision. The final traces recorded 3/1, 7/12 and 7/71 pointer or control / keyboard actions. Basic used attempt 3 after two console input failures. Expert had one 800 ms timeout reading focus. Independent drafts, shared color and background, reversal and Home handoff worked. Explain frame rate, make the compact preview clearer, keep Continue in view when click settings wrap, and explain per-look drafts. Exact color and background are one step away in Appearance. Separate request for mouse buttons without movement keys remains open. No promotion.

### Native resource checks

- 7e93b28 and 2bc5bfe • Windows HUD Studio accepts an explicitly selected local bitmap font with per-glyph fallback. The selected atlas and default interface captures differed only within HUD bounds. The extracted 211737-793 package reproduced the bitmap capture byte for byte. Fresh extraction passed profile checks and 65,536 guest samples per plugin. The package predates the scene material API. No external textures or game code included.
- 22f384b • Format, locked offline all-target Clippy with warnings denied, 137 standard tests, workspace build and five opt-in Studio GPU tests passed. RTX 5070 Ti Vulkan verified high material IDs and the repeated pattern of an owner-selected opaque tile on both axes with five output colors. One 16³ solid region used 636 geometry bytes, 12 triangles and one draw. Swapping material sets uploaded zero geometry. Device replacement retained the selected material and session reset dropped it. Materials are same-size opaque square PNGs only. No game adapter or gameplay comparison.
- The supplied Recaf folder had 1,609 Java paths. The second archive covered the three additional expected paths. Across both exports 1,601 of 1,612 named paths had at least one Java 8 parse without syntax errors. This checks file coverage only. Neither export was built or run. No game logic, attribution waiver, service access or compatibility inferred.

### Local progress watcher

- The client estimate uses 1,000 planning points. Minecraft integration accounts for 500, native implementation and validation for 490 and all 24 HTML steps together for 10. See [weighted milestones](../tools/review/client.json). Mark work done only after recording evidence here. Keep the milestone states, checkpoint, test counts and [current assignments](../tools/review/plan.json) in sync. Recalculate the estimate after any scope change. Never convert source volume or a panel score into gameplay credit.
- Eight watcher tests passed. Headless Chromium checked widths from 320 to 1280 px, area selection, weighted segment widths, zoom, all nine preview links present and panel navigation. A simulated in-browser plan change and restoration preserved keyboard focus, selected area and expanded evidence. No score or project file changed during that simulated check.

### Differential test plans

[Catalog and observation contract](../tools/parity/README.md) • 347 planned cases across 38 groups, including 92 PvP, 88 client, 87 world and 80 rendering cases. No live adapters or verified gameplay comparisons. All remain outside the completion numerator.

Windows • `python -B tools/parity/test_compare.py` passed four tests, including synthetic matches and deliberate divergences for each case. Eight watcher tests passed. Headless Chromium checked the four suite totals, exact ID search, no results, the dashboard jump link, the direct catalog link and responsive layout at 320–1209 pixels. The Markdown export had 38 group headers and 347 rows.

### Local resource stacks

2026-12-16 • 1e3a3ea. [Native controls](../tools/distribution/README.md#local-resource-packs) and [observation procedure](../tools/parity/README.md#run-the-kestrel-resource-observer). The native resource reader accepts explicit local folders and bounded format-1 ZIPs. Studio resolves its optional font through the same ordered stack as the shared renderer. A failed decode leaves the prior selection untouched. An obsolete session cannot apply the next selection. Mixed power-of-two opaque square tiles use exact integer nearest expansion with a 64 MiB total array limit. No asset extraction. Use stable, trusted local directories during reads. Concurrent mutation of a directory tree by an adversary is outside the folder adapter's guarantees.

- Locked offline Windows workspace format, Clippy with warnings denied, build and 145 standard tests passed. Five explicit GPU tests passed on RTX 5070 Ti Vulkan. The host test included a malformed replacement, device replacement, stale selection rejection and clearing resources on session reset. The locally cached advisory check reported the existing build-time ttf-parser maintenance warning. No current online audit or cross-platform evidence.
- The first two runs had equivalent samples but different executable hashes after a rebuild. Repeated from fresh inputs under out/pack-observations-02 and -03 on the same binary. All ten render-pack case IDs, spec and input hashes, raw RGB samples and reported identities agreed, with fresh run IDs. Fourteen activations and 28 checked swatches per run. The observer uses an original synthetic baseline, fixed illumination and two-code maximum color distance per channel. No vanilla observation, game launch or gameplay comparison. The other 337 specifications remain plans.
- Portable Windows package 215011-184, SHA-256 6760DF22AB78EF387E00EC815BAA3339EDD9F053C3E5229952E0A8CCF53A16F0. Fresh extraction passed profile persistence, 65,536 samples per guest and offscreen checks. The package with a synthetic ZIP over an owner-selected local resource root produced the same frame as direct font selection (SHA-256 0871CFDB7AC9DD69E665C1B5C67F7ABC337439F414A6A447FAC7DF9135BB1F1E). No user assets included. The local watcher now pins the new executable and preserves the existing data location.
- Eight watcher and four comparison tests passed. Headless browser checks covered the ten one-sided markers, all 347 searchable plans, live updates and weighted progress. The watcher records zero paired comparisons. Missing work includes authorized reference observations, per-element artwork, server packs, theme packaging, animation and extensions.

### Local area views

2026-12-16 • 9858fd7. [Minecraft 1.8.9](http://127.0.0.1:47891/#parity) shows 347 planned cases, 40 Kestrel-only checks and zero paired results. Filters survive area changes. [3D renderer](http://127.0.0.1:47891/#area-scene) refreshed on Vulkan. All three HTTP images matched both the manifest and the earlier cutout captures by SHA-256. [Plugins](http://127.0.0.1:47891/#area-plugins) compares four verified offscreen launches. The 2 points for the FPS workflow came from the 14 previously allocated to author tools, leaving 12 in progress. The overall estimate rose by 0.20 percentage points to 7.81%. This is a weighted plan, independent of source volume.

The local watcher regression covers nine area selectors, earned segments, harness retention, viewport width, selected evidence and missing gallery recovery. Verified live in headless Chromium at widths 320, 390, 768, 915 and 1280. Product GUI reviews remain separate from the internal project watcher.

- Internal watcher review 1. Basic 7.486, Advanced 8.813, Expert 8.412. Total 24.711, spread 1.327. Reviewers used real keyboard and pointer navigation, filters, capture variants and compact layouts. Selection initially scrolled focused rows offscreen. Added direct area selection near overall progress, a shortcut from the Minecraft metric, visible focus on the evidence, return to the selected row and list navigation keys. Kept compact header links visible, distinguished suite totals from matches and explained the change between plugin captures. Clarified that draw counts are stable across versions for each camera.

- Internal watcher review 2. Basic 8.030, Advanced 8.534, Expert 8.864. Total 25.428, spread 0.834. Separate reviewers confirmed that the active area receives focus, Return restores the selected row, camera and filter choices persist, and captions explain the plugin changes. All nine area links selected the correct content after reload at 390 px. The status tool remains a working draft. Reviewers want clearer technical terminology, better compact list and screenshot readability, stronger metadata contrast, and a clearer checksum disclosure. The filtered list has a generic empty-state suggestion, with no dedicated reset action.

Earlier checkpoint • [Project watcher](http://127.0.0.1:47891/). Nine selectable areas and seven earned progress segments passed local headless Chromium checks. Tested 320, 390, 768, 915 and 1280 px widths, keyboard image selection, three Studio files, geometry comparisons and retention of harness filters. The 347 planned cases included 40 repeated Kestrel checks and zero paired runs. The weighted estimate was 7.61%.

Run `python -B tools/review/capture_scene.py` after each committed renderer change. It builds the offline gallery, reads three real 1280 × 720 PNGs and publishes the manifest in out/gallery only after verification. The watcher polls it locally. At 901c207 the RTX 5070 Ti Vulkan runs matched out/gallery-draft-06 byte for byte. Refreshing during a live session updated the time and preserved the wide camera. This original test landscape demonstrates the renderer in isolation.

|View|Draws|Triangles|Culled regions|
|---|---:|---:|---:|
|Overview|807|249,010|1,139|
|Close-up|612|156,506|1,334|
|Wide angle|1,063|278,996|883|

All views used 7,759,696 bytes of geometry. The gallery stays local. Setting KESTREL_WATCHER_UI=1 for `python -B tools/review/test_watcher.py` includes a Chromium test of missing and restored captures using a temporary gallery.

### Slot mapping and local FPS packages

2026-12-16 • 9858fd7. Presented slot IDs use the exact rectangles drawn for a host-supplied grid. The opening cursor position stays fixed through pointer movement. Tests check clipping, scaling, overlapping or duplicate slots, seams, viewport changes, stale presentations and lost focus. Packed art and themed fallback passed Vulkan pixel checks. No game actions, inventory state or network access were exercised.

The extracted Windows package 225743-513 contains Studio and the offline `kestrel` CLI. Both bundled display guests passed 65,536 inputs apiece. New checks covered a bounded v1 envelope, a single FPS Wasm module, strict metadata, whole-package consent and session expiry. A substituted keys guest failed admission. A trapped FPS guest fell back to the bundled display. Turning FPS off, undoing that edit and switching profiles did not restore a grant. Four invalid CLI approvals failed before creating a profile or capture. A separate synthetic guest returned 77 on all four test inputs and rendered a different frame from the official FPS package. The module only receives FPS. Published names are self-declared, and a digest identifies bytes without authenticating the publisher.

The ZIP passed extraction, archive integrity and SHA-256 verification. Size 10,284,050 bytes, digest `1B81F592925C2E90B09397FDBFD8FC84E6742155BA189A17D771D60BE52AFBEF`. Build metadata lists 129 external crates. Use explicitly selected files in a trusted, stable local directory. Mapped network drives and concurrent directory replacement remain outside the file checks. No installed package persistence, new launcher, external repositories or general plugin authority is implied.

### Animated cutouts and Windows Studio

2026-12-16 • 056fc35 and 6385554. Windows x64 package 224132-352. Build with `pwsh -NoProfile -File tools/distribution/windows.ps1 -Sysroot out/sysroot`. Run `& '.\out\distribution\20261216-224132-352\Kestrel-Studio-0.1.0-dev.1-win64\kestrel-studio.exe'` for separate portable data. The [watcher](http://127.0.0.1:47891/#area-hud) uses the prior data directory when present. ZIP SHA-256 F13F26E097616950867453FAEC27B3FD04ADEBEEDA60EF7791B7127AEB8FD56F. Source SHA-256 CC1FD04CE5D6F484EF13D29051B9BAF86CC3C0C54F035878B84CAC77E3BC433B.

- The package smoke test validated every checksum on extraction, both plugins across 65,536 samples each, profile persistence and three offscreen captures. All three retained the previous hashes. Keyboard tests exercised both redo shortcuts, overlapping left/right modifiers, repeat suppression, panel focus and grouped typing on focus loss. Prior Ctrl+Shift+Z issue fixed in the shared controller. Native desktop delivery and physical latency remain unverified. This package is still offline HUD Studio.
- Five new profile tests cover Windows alternate stream rejection, escaped JSON export limits, cross-store isolation, invalid disk contents and an actual rename failure induced by a held handle. The failed transaction preserved prior bytes and selection. Retry succeeded after release. No power loss was simulated.
- The trusted host explicitly opts material IDs into alpha testing. Coverage below 50% discards the fragment. The mesh worker keeps faces behind cutouts within and across regions. A changed list drops stale geometry and rebuilds from resident snapshots under the mesh budget. During that rebuild geometry can be temporarily absent. A pack swap preserving the list needs no geometry uploads. Blended translucency remains open.
- RTX 5070 Ti Vulkan readback verified alpha 127 and 128, interpolated animation, the visible background, a return to solid rendering and a full region of alternating cutouts. That case exposed 24,576 faces and 98,304 vertices over two local 16-bit index pages, 1,081,356 bytes. The first test expected white at a red checkerboard cell. Corrected the coordinate expectation and checked a second cell of the opposite color.
- [Lookout gallery](http://127.0.0.1:47891/#area-scene) uses original 8×8 cutout needles in all three views. The repeat capture and each HTTP response matched the original out/gallery-needles-01 files by SHA-256. Overview, detail and wide recorded 350,680, 223,644 and 389,060 triangles and unchanged draw counts. Resident geometry increased by 2,708,596 bytes to 10,468,292. These are synthetic costs, with no gameplay or performance comparison implied.
- Format, locked offline all-target Clippy with warnings denied, 173 workspace tests and debug build passed. Seven explicit GPU checks passed via the previous checkpoint's command. The eighth opt-in test is a CPU microbenchmark. Local Cargo audit checked 284 dependencies against 1,654 cached advisories and retained the build-time ttf-parser maintenance warning. Twelve watcher checks including headless Chromium, five comparator tests and nine live area views at five widths passed.

- Rebuilt the four [Kestrel observers](../tools/parity/README.md) and ran each twice under out/cutout-{packs,animation,view,seams}-{1,2}. All 40 passed the repeat comparator. The 30 pixel JSONs and compressed seam frame stream were byte-identical across both runs and the earlier index-packs-01, index-animation-01, view-observations-02 and seams-gpu-03 baselines. The 9,556,783-byte Windows ZIP passed a separate integrity and checksum check. No paired Minecraft evidence.

### Offscreen renderer checkpoint

2026-12-16 • Windows x64, RTX 5070 Ti Vulkan. The 215011-184 ZIP still matched its recorded SHA-256 after the power interruption. Git object verification passed. The following changes are in source and local debug builds. The launcher shortcut still points at that earlier packaged Studio.

- b2fbead • Block strips use simulation ticks since activation. Only the matching resource layer supplies timing metadata. Changed material entries upload 16 bytes each. Tests include interpolation, restart, stale ticks and device recreation. Fixed a transparent alpha channel during mixed-resolution expansion. This applies to opaque scene tiles, separate from static UI sheets.
- db4e017 and 0deb7a6 • Packed integer vertices take eight bytes instead of twenty. At most eight solid runs per axis line in a 16³ section give 12,288 quads and 49,152 vertices, so indices fit in 16 bits. The all-face checkerboard used 1,277,964 → 688,140 → 540,684 bytes. One solid section used 636 → 348 → 276 bytes. The GPU test also exercised a single triangle with two bytes of mapping padding. The opt-in optimized mesh_cost probe ran before and after the index change. The terraces median increased from 4.968 to 5.123 μs. Checkerboard variance and concurrent workloads preclude a general timing claim. See out/index-before.log and out/index-after.log.
- 4089578 and 0f3ec44 • The host API resolves one optional static PNG sheet per selection, at most 4 MiB and 2048 px per side. Explicit decorative crops have no pointer mapping. Whole panels require identical registration and uniform scale, otherwise the theme supplies the fallback. The host owns the visible clip, focus, slot lookup and actions. The GPU test checks sRGB and unorm pixels, transparent artwork, a fractional crop, invalid reload, stale receipts and missing sheets. Review caught a repeated timestamp retaining the previous hit map and an unnecessary reupload after a hidden frame. Regressions now verify distinct presented frames can share a timestamp and sheet uploads are 16, 0, 0 bytes for the synthetic 2×2 sheet across visible, hidden and visible frames. Device change and resource replacement each upload the sheet once.
- Final checks passed with `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`, `cargo test --workspace --locked --offline` (160 passed, seven opt-in), `cargo build --workspace --locked --offline` and `cargo test -p kestrel-studio --locked --offline --lib gpu_ -- --ignored --nocapture` (six passed). One local owner-selected tile was supplied via KESTREL_TEST_TILE. Cargo audit with the local advisory snapshot and Cargo.lock checked 284 dependencies. Existing RUSTSEC-2026-0192 maintenance warning remains. No online audit, other OS or hardware evidence.

cf896d3 and 7fa63af • [Observer instructions](../tools/parity/README.md). The first camera invocation exposed a Python math.rect typo. The first all-target Clippy check flagged manual_contains in the seam example. Both were corrected. Five comparator tests and eight watcher tests passed. Offline browser verification at 320–1280 px checked all 347 plans, 40 Kestrel observations in four searchable groups, zero pairs and the unchanged 7.61% weighted project estimate.

|Observer group|Two local runs under out/|Evidence in each run|
|---|---|---|
|render-pack|index-packs-01 and -02|14 synthetic selections, 28 swatches|
|render-animation|index-animation-01 and -02|264 exact RGB samples over ten 24-tick cases|
|render-view|view-observations-02 and -03|42 visible and eight clipped synthetic markers. Maximum absolute projection error 0.885 px per axis.|
|render-seams|seams-gpu-03 and -04|120 settled masks including the floor underside. Each intact projection covered 1,024 pixels and each edited projection 937.|

Each ten-case group passed `compare.py GROUP --repeat FIRST SECOND`. Raw sample or frame files also matched byte for byte within each pair. All 292 texture samples matched the pre-compaction baselines across different builds. These checks use synthetic fixtures on Kestrel alone. They establish no vanilla behavior, gameplay, account access or competitive performance. Live integration and comparable hardware trials remain outstanding.
