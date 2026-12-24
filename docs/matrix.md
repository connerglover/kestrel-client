# Development acceptance ledger


Stable IDs map to inclusive line ranges of the [brief](../Kestrel-Goal.md) revised 2026-12-17 (SHA-256 be3bd3827b3099cd57e8169a9039af82fa4bf74ad266e7fc7a9bd3a5b4b589bd). Every clause in each cited range applies. For independent subchecks use ID plus brief line and item name. Pending means no implementation proof yet. Evidence must identify the build, command or manual action, environment and outcome. Research is not runtime evidence.

|ID|Lines|Stage • prerequisites|Required proof|State or evidence|
|---|---|---|---|---|
|BASE|3–17|0 • none|Independent, usable local builds with status and source|The launcher, add-on and plugins [build and run on Windows](real-game.md#build-it)|
|HOST|18–21|0/2a • BASE|Pinned stock 1.8.9 server, supported local endpoint and service access|The [official server files](research.md#stock-189-pins) are prepared in ignored `out/local-189`. The owner starts it. No authorized session with Kestrel yet|
|FREE|22–23|all • BASE|License scan, notices, source, free functionality, philosophy and distribution review|Pending|
|OPS|27–32|all • BASE|TODO, decisions, parallel ownership, checkpoints, guarded tests|Active, [workflow](../AGENTS.md)|
|FO|36–39|0 • none|Pinned manifests, history reconciliation, per-entry tests and gaps|Review [inventory](fabulously-optimized.md)|
|TECH|40–43|0 • none|Candidate comparison, user workflows, hardware probe and dependency decisions|Review [render](rendering.md), [UX](clients.md), [plan](design.md)|
|ARCH|47–59|1–5 • TECH|Boundary tests for all seven owners and subsystem isolation|Partial. Launcher, interface, renderer, overlay, plugins and add-on are separate crates. Isolation tests pending|
|GAME|61–65,173–174|2a/2b • HOST, AUTH|Stock join, spawn, rendered server data, observed motion and reconnect. Paired vanilla checks before public servers. Verify LAN, singleplayer and saves separately.|Partial. Worlds, servers and saves work in the [Java client](real-game.md) with test data. No paired result with stock Minecraft|
|UX|69–73|1–5 • each surface approval|Interactive HTML, options, accessibility, empty/error states and approval before native work|The HUD, launcher, menus, main menu, world and server page and pause widgets had approved previews and are built. The owner's look at several is open, see [TODO](../TODO.md)|
|HOME|74–76|2 • UX, HUD|Offline home, onboarding modes, launch transitions, no arbitrary plugin startup or traffic|Partial. The [launcher's home](themes.md), [first setup](real-game.md#first-setup-import-and-files) and the [main menu](real-game.md#the-main-menu) are built|
|AUTH|77|2a/2b • BASE|Microsoft account and identity switch, revoked grants, session-only and sign-out|Partial. [Microsoft sign-in](real-game.md#signing-in) works with the owner's account. Several accounts are open|
|DATA|78–79|1–3 • BASE|Profile selection, nested sharing, repeat launch, portable mode, safe profile exchange and denied privilege transfer|Profiles that carry every choice work in the [Java client](real-game.md#profiles), and can be [shared as files](real-game.md#first-setup-import-and-files).|
|FILES|80–81|2 • DATA|Opt-in migration, management, backups and manual removal, no writes to source|Backups and restoring work in the [Java client](real-game.md#profiles). Import from other launchers, file management and retention [work there too](real-game.md#first-setup-import-and-files), tried with made-up launcher folders. Real Lunar, Badlion, Feather, Modrinth and MultiMC installs are untested.|
|REC|85|2–4 • DATA|Recovery without any plugin, absent in-game account control, restore and emergency UI|Crash detection and starting without plugins work in the [Java client](real-game.md#profiles). Emergency UI pending|
|STYLE|87–90|1–3 • TECH|KSS round-trips, declaration bindings, responsive layout, all requested effects and examples|Partial. The [theme language](themes.md) replaced KSS and draws the launcher, menus and HUD|
|EDIT|91|3 • STYLE, UX|Right Shift and full settings parity, panel workspaces, direct manipulation and history|Partial. The [editor](themes.md#edit-it-on-screen) works in the launcher and [in the game](real-game.md#themes-and-the-editor). The owner's look is open|
|MAP|92|3 • GAME, STYLE|Transformed hit targets, fixed-on-open grid, no extra actions|Pending|
|PACK|93–94|3 • STYLE|Theme folder/ZIP differential, asset limits, per-element pack fallback, stack and extension matrix|Partial. A theme or resource pack for each element [works in the game](real-game.md#themes-and-the-editor). OptiFine skies and wider coverage pending|
|HUD|95,108|1 • STYLE, SDK|FPS, focused action states, worker isolation, real GPU readback, draw/cache counters|Partial. Every part of the HUD is a [plugin](plugins.md). No draw or cache counters|
|CAT|97–108|4 • SDK, MAP|Per-item tests in all six [official groups](clients.md), restricted modes, removability|Partial. 54 plugins, chat search and hiding, notes, a screenshot browser, PvP stats and switching profiles by server work in the [Java client](real-game.md#pvp-plugins-notes-and-chat), tried with a stand-in player. Real servers, the other official groups and restricted modes pending|
|SDK|112–117|1–4 • TECH|Rust build, drag/drop, all CLI commands, example bindings, ABI migration, invalid dependency and quota tests|Partial. [Plugins in Rust](plugins.md), examples, quotas, dropping a file, earlier versions and [loading while playing](real-game.md#plugin-tools) work. ABI migration and the other commands pending|
|SRC|118–120|4 • SDK, POLICY|Remove and restore offline, alternate source, pinned build in verified disposable confinement, update diff|Partial. [Plugin sources](plugins.md#sources) tested from a local source. Building from source pending|
|POLICY|124–126|1–4 • TECH|Default-deny, scoped broker decisions, Expert briefing and cancellation, malicious input containment|Partial. Plugins can't open files or use the network. Expert Mode is left out for now|
|NET|127–128|4 • POLICY|Permission before DNS, async decisions and expiry, redirect recheck and session invalidation|Pending|
|LOCK|129–130|4 • REC, NET|Lockdown under load, emergency access and recovery, differentiated warnings|Pending. Starting without plugins works|
|PRIV|131|all • BASE|Observe offline/idle/blocked/crash traffic and verify log deletion and redaction|Pending|
|PERF|135–137|5 • GAME|Optimization ledger, streaming correctness and latency trace, justified regressions|Partial. The [speed page](real-game.md#speed) measures the game. Physical latency and a comparison with Lunar pending|
|SHADER|141–144|5 • ARCH, UX|Validated original shader pipelines, ultra/basic layouts, device fallback, tooling, fault recovery|Partial. [Shader packs](shaders.md) with a settings interface and a designer for it work in the game, checked on an RTX 5070 Ti only|
|HW|145,158|5 • SHADER|Explain preset, refresh, overrides and profiler with measured hardware matrix|Partial. Recommended settings and the [speed page](real-game.md#speed). Other hardware pending|
|COMP|149–158|5 • GAME, PERF|Required FPS and lows, latency and pacing using [predeclared protocol](benchmarks.md), raw data|Blocked on live baseline and verified session|
|OS|162|6 • ARCH|Clean real Windows, Linux, macOS install/use/remove and CI|Pending|
|UPDATE|163|4–6 • SRC|Signed metadata, rollback, pinning and explicit selection. No silent installs|Pending|
|QA|164–165|all • BASE|Lint, tests, licenses, audits, artifact checks and fault evidence|Partial. Lint and tests run for every change. License scan and artifact checks pending|
|SHIP|169–185|6 • all|Independent reviews, fresh integration and complete evidence bundle|Open|

1.0 publication, website, 1.1 shader compatibility, visual graph and replay are deferred. No unapproved change to mandatory development gates.

## Review threshold

Three independent reviewers use the same revision of one interface. Each scores it from 0 to 10. It needs a sum of at least 27, a spread of at most 1 and no open design complaint. Technical failures are tracked separately. Scores of different revisions are never combined.

The evidence up to 2026-12-23, for the first client, Studio, the HTML walkthrough and the first Rust port, is in git: `git show 50265fe:docs/matrix.md`.
