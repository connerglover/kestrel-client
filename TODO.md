# Kestrel development build

Active in this fresh workspace. Read the [brief](Kestrel-Goal.md), [acceptance ledger](docs/matrix.md) and [integrated plan](docs/design.md). The goal covers the full development build. No release or publication.

- [x] Independent empty Git root 890b8d1. Prior research notes revalidated where documented. No application code, assets or history imported.
- [x] 0. Reconcile [FO](docs/fabulously-optimized.md), [clients](docs/clients.md), [graphics](docs/rendering.md), [comparisons](docs/benchmarks.md) and [external gates](docs/research.md). Review dependency ordering and contradictions.
- [x] 1a. Approved HUD direction, typed profiles, initial KSS, logical actions, isolated FPS and keystrokes, GPU proof and packaged Windows harness.
- [ ] 1b. Native usability fixes, input latency evidence and cross-platform proof remain. Independent development continues without claiming a live host.
- [x] Independent renderer proof. Verify worker → geometry → GPU → HUD and CPU visibility in [the ledger](docs/matrix.md#scene-pipeline). No game parity implied.
- [x] Integrate [shared presentation and recovery](docs/matrix.md#shared-presenter-and-recovery) with explicit stale-work and frame-budget checks. A real provider and physical latency evidence are still required.
- [x] Exercise ten Kestrel-side [static resource selection cases](docs/matrix.md#local-resource-stacks) across folders and ZIPs. No paired gameplay runs yet.
- [x] Verify [registered panels, explicit HUD crops, animated tiles and mesh storage](docs/matrix.md#offscreen-renderer-checkpoint). Check 40 Kestrel observations twice over four groups. No paired comparisons yet.
- [x] [Host-approved animated cutouts](docs/matrix.md#animated-cutouts-and-windows-studio), paged dense meshes, Studio redo and Windows profile recovery.
- [x] [Blended cell surfaces and offline display recovery](docs/matrix.md#blended-surfaces-and-offline-recovery). Repeat 50 local Kestrel cases across five groups. Show successful repeats in the watcher automatically.
- [x] [Bounded local lighting and portable profile duplication](docs/matrix.md#light-transport-and-portable-profiles). Repeat 60 Kestrel cases across six groups.
- [ ] Extend resource coverage to live lighting, complex packs, server packs and actual UI slot actions. Keep unsupported cases visible.
- [ ] **Current** — Establish an authorized, version-pinned 1.8.9 reference for integration checks. Record actual comparisons by case per the [source review](docs/research.md#reference-evidence). Keep unknowns open.
- [ ] **Parallel GUI** — [Watch the demo](http://127.0.0.1:47891/). Interactive drafts live in prototypes/stage.html. Use the [checklist](tools/review/plan.json) to finish separate three-person UX reviews, then integrate qualified views in GUI.html and request owner review. Keep technical requests separate.
- [ ] 2. Launcher, profiles, migration, independent recovery and authorized native game integration. Keep game adapter blocked until positive authorization and compatibility evidence.
- [ ] 3. Visual and text editor, game presentations, resource stacks and theme packs.
- [ ] 4. Package ecosystem, official inventory, SDK, permission broker, source builder and recovery tests.
- [ ] 5. Kestrel Shaders, profiler, optimizations, comparison suite and broad hardware checks.
- [ ] 6. Clean platform installs, full development audit, fix and repeat.

## Checkpoints

2026-12-16 • 27f2d54 through f8ced80. [Windows Studio 234442-041 and renderer evidence](docs/matrix.md#light-transport-and-portable-profiles). Format, locked offline all-target Clippy with warnings denied, locked debug build, examples, 207 workspace tests, 11 explicit Vulkan tests, four lighting tests, six comparator tests and fresh extraction passed. The remaining ignored test measures CPU timing. Fixed two Clippy findings and used the local audit binary after a PATH miss. Cached audit covered 291 dependencies and 1,654 advisories with the existing ttf-parser maintenance warning. No paired game results.

2026-12-16 • [Timeline, fixed tasks and reviewer continuity](docs/matrix.md#timeline-and-review-continuity). All 14 watcher tests passed with headless Chromium after an earlier transient invalid-body socket failure. Nine live areas passed at five widths. The previous full review remains 24.994. Extra reviewer sessions hit the thread limit. No replacement scores were recorded. The next changed screen needs a saved change list and three hands-on retests.

2026-12-16 • f6640be. [Windows Studio 232232-166 and real offscreen captures](docs/matrix.md#blended-surfaces-and-offline-recovery). Format, locked offline all-target Clippy with warnings denied, 201 workspace tests, debug build, examples, 10 explicit Vulkan tests, six comparator tests, 13 watcher tests with Chromium and fresh ZIP extraction passed. CPU timing probe remains opt-in. Cached audit checked 291 dependencies against 1,654 advisories with one ttf-parser maintenance warning. Corrected an invalid cutout neighbor expectation, an integer width mismatch and a lint. A transient doctest dependency failure cleared on rerun. Replaced a browser test's blocked string evaluation with a locator, preserving the content security policy. [Round 16](docs/matrix.md#first-launch-review-follow-up) remains a draft at 26.590. No paired gameplay results.

2026-12-16 • 9858fd7. [Slot mapping, Windows package 225743-513 and FPS grant checks](docs/matrix.md#slot-mapping-and-local-fps-packages). Passed format, locked offline all-target Clippy with warnings denied, 191 workspace tests, debug build, eight explicit Vulkan tests, five comparator tests and 12 watcher tests with Chromium. The remaining ignored test is a CPU timing probe. Cached Cargo audit checked 291 dependencies and 1,654 advisories with one ttf-parser maintenance warning. Fixed a Windows path validation failure by rejecting ambiguous names before normalization. An isolated watcher test initially allowed failed image requests. It now checks image decoding against temporary fixtures. Nine live areas passed across five widths. [First launch](docs/matrix.md#first-launch-review-follow-up) scored 26.238 and still needs revision. No playable host or service access verified.

2026-12-16 • 6385554. [Windows package 224132-352 and evidence](docs/matrix.md#animated-cutouts-and-windows-studio). Passed format, locked offline all-target Clippy with warnings denied, 173 workspace tests, debug build, seven Vulkan readbacks, fresh extraction, 12 watcher and five comparator tests. Fixed an incorrect checkerboard sample expectation and two profile regressions. Cached audit still flags ttf-parser. First launch 14 remains a draft at 26.379.

2026-12-16 • 901c207 and [area views](docs/matrix.md#local-area-views). Windows format, locked offline Clippy across all targets with warnings denied, 160 workspace tests (7 opt-in), debug build, six explicit GPU tests, five comparator tests and 12 watcher tests including Chromium passed. Cached Cargo audit still flags ttf-parser. Fixed Windows timestamp comparisons during capture, a mistyped Studio checksum and a Playwright callback registration error. [First launch](docs/matrix.md#first-launch-review-follow-up) round 13 scored 25.980 and needs revisions.

2026-12-16 • 0f3ec44 and 7fa63af. Windows format, locked offline all-target Clippy with warnings denied, 160 workspace tests, debug build, six explicit Studio GPU tests, five comparator and eight watcher tests passed. The cached Cargo audit flagged the existing ttf-parser maintenance warning. Corrected a Clippy failure in the seam probe, a camera runner typo and a blank first-launch draft. The last scored setup still needs revision. [Evidence and limitations](docs/matrix.md#offscreen-renderer-checkpoint).

2026-12-16 • stage 1. [Native proof and outstanding work](docs/matrix.md#native-studio). Native host and game-service approval unresolved. Owner invited to prepare isolated Prism baseline, no game or account accessed. The HUD direction has visual approval. Other screens await the walkthrough.

Research gate review • 143 current manifest slots, 105 + 383 historical path snapshots (one shared boundary), 403 client inventory entries, 75 archived readback trials. See corresponding ledgers for scope and omissions. Selected direct wgpu provisionally, separate GPUI, bounded interpreter and scoped model. UI, platform and game claims require separate proof. Unknown historical files, Metal, server rules, scopes and unverified host stay open. No code reuse or access to personal instances.
