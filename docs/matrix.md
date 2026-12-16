# Development acceptance ledger

Stable IDs map to inclusive line ranges of the [brief](../Kestrel-Goal.md) at 890b8d1. Every clause in each cited range applies. For independent subchecks use ID plus brief line and item name. Pending means no implementation proof yet. Evidence must identify the build, command or manual action, environment and outcome. Research is not runtime evidence.

|ID|Lines|Stage • prerequisites|Required proof|State or evidence|
|---|---|---|---|---|
|BASE|3–17|0 • none|Independent, usable local builds with status and source|Fresh root 890b8d1, builds pending|
|HOST|18–20|0/2 • authorized provider|Native 1.8.9 agreement, API approvals and full integration|Blocked, [provider review](research.md)|
|FREE|21–22|all • BASE|License scan, notices, source, free functionality, philosophy and distribution review|Pending|
|OPS|26–31|all • BASE|TODO, decisions, parallel ownership, checkpoints, guarded tests|Active, [workflow](../AGENTS.md)|
|FO|35–38|0 • none|Pinned manifests, history reconciliation, per-entry tests and gaps|Review [inventory](fabulously-optimized.md)|
|TECH|39–42|0 • none|Candidate comparison, user workflows, hardware probe and dependency decisions|Review [render](rendering.md), [UX](clients.md), [plan](design.md)|
|ARCH|46–58|1–5 • TECH|Boundary tests for all seven owners and subsystem isolation|Pending|
|GAME|60|2 • HOST|Singleplayer save/reload, LAN, versions, assets, server-by-server join/use/disconnect evidence|Blocked on HOST|
|UX|64–68|1–5 • each surface approval|Interactive HTML, options, accessibility, empty/error states and approval before native work|Pending|
|HOME|69–71|2 • UX, HUD|Offline home, onboarding modes, launch transitions, no arbitrary plugin startup or traffic|Pending|
|AUTH|72|2 • HOST, HOME|Microsoft account and identity switch, revoked grants, session-only and sign-out|External approval missing|
|DATA|73–74|1–3 • BASE|Profile selection, nested sharing, repeat launch, portable mode, safe profile exchange and denied privilege transfer|Pending|
|FILES|75–76|2 • DATA|Opt-in migration, management, backups and manual removal, no writes to source|Pending|
|REC|80|2–4 • DATA|Recovery without any plugin, absent in-game account control, restore and emergency UI|Pending|
|STYLE|82–85|1–3 • TECH|KSS round-trips, declaration bindings, responsive layout, all requested effects and examples|Pending|
|EDIT|86|3 • STYLE, UX|Right Shift and full settings parity, panel workspaces, direct manipulation and history|Pending|
|MAP|87|3 • GAME, STYLE|Transformed hit targets, fixed-on-open grid, no extra actions|Pending|
|PACK|88–89|3 • STYLE|Theme folder/ZIP differential, asset limits, per-element pack fallback, stack and extension matrix|Pending|
|HUD|90,103|1 • STYLE, SDK|FPS, focused action states, worker isolation, real GPU readback, draw/cache counters|Pending|
|CAT|92–103|4 • SDK, MAP|Per-item tests in all six [official groups](clients.md), restricted modes, removability|Pending|
|SDK|107–112|1–4 • TECH|Rust build, drag/drop, all CLI commands, example bindings, ABI migration, invalid dependency and quota tests|Pending|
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
|QA|159–160|all • BASE|Lint, tests, licenses, audits, artifact checks and fault evidence|Pending|
|SHIP|164–179|6 • all|Independent reviews, fresh integration and complete evidence bundle|Open|

1.0 publication, website, 1.1 shader compatibility, visual graph and replay are deferred. No unapproved change to mandatory development gates.
