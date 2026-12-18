# Native 1.8.9 checks

**Historical experiment only.** The [active checkout rules](../AGENTS.md) supersede this work. Preserve the private evidence and keep runtime assets out of Git. Only [documented host integration](host-checks.md) can qualify for gameplay. The separate `kestrel-game` package has publication disabled. It is outside the existing profile CLI's dependency tree. Do not ship the local probe or captures.

## What Horizon actually changed

- On [Oct 3](https://github.com/horizon-rust/horizon/commit/32a4383459471bc121c0fdbeacd8f55eaef6042c) the 26.3 lab pinned Vineflower and implemented local client and server decompilation plus checks for missing sources and failed methods.
- On [Oct 6](https://github.com/horizon-rust/horizon/commit/cb19660fbe5f527331d0558ae0f2c116c100018f) the Rust geometry, world and generation changes included differential checks. [Oct 7](https://github.com/horizon-rust/horizon/commit/b4837fac8d9acf8ce67d102c8944d042fbd93eb8) connected step movement to world collision queries and a reference comparison.
- On [Oct 11](https://github.com/horizon-rust/horizon/commit/24a58c40d8f7162aff96baf13811de93ac828a03) a tool added method and caller inspection with REA and JADX. The [Oct 27 portal change](https://github.com/horizon-rust/horizon/commit/21fd3a6b064c121c058e1d80fb26b1473cd3aa69) identifies the decompiled transition rules and implements rotation in Rust.
- The [Oct 28 ledger](https://github.com/horizon-rust/horizon/commit/e36fd240089ceafb93e6f355372b1229a680c0d1) relates decompiled methods to Rust functions. The [Oct 31 minecart correction](https://github.com/horizon-rust/horizon/commit/a4a0b5539bc869e24174bd1984fecda0a29b3928) fixes direction changes and per-tick behavior following a source comparison.

This history supports source-guided Rust porting with independent testing. It does not establish a one-to-one translation of every class. Kestrel uses its own version-specific Rust implementation. No Horizon code or tools imported.

## Local reference and verification

The attached tree contains 1,609 Java files. MinecraftClient.java lines 504 and 2586 identify 1.8.9. ServerInfo.java lines 13–14 specify protocol 47. All 3,087 non-META-INF resource hashes agree with the supplied manifest. Its main class spelling differs from the actual source path. There are no compiled classes for direct differential execution. The [checker](../tools/check_native.py) verifies six source fingerprints and compares two runs. Matching the manifest tests internal consistency only.

Run from the checkout with a trusted, stable source root. Keep captures under ignored `out/`. No Java, login, game service or active window is involved.

```powershell
cargo build --workspace --locked
python -B tools/check_native.py "$HOME/Documents/minecraft-1.8.9-client-decompiled"
```

For custom inputs, pipe [step rows](../crates/game/examples/steps.txt) into `kestrel-replay.exe SOURCE_ROOT fresh.png` from a new private output directory. It emits CSV to stdout. Each row holds a tick count, keys, horizontal and upward mouse counts, and one initial click. Use WASD, J for jump, R for sprint and C for sneak, or a dash for idle. Clicks accept stone, grass, dirt, oak, break or a dash. The view change and click occur once, followed by the specified movement ticks. Input caps are 64 KiB and 12,000 ticks. Output uses exclusive creation. A failed write may leave a partial file.

## Source to Rust map

All source paths below start in the supplied net/minecraft tree. Each linked module records more precise references and tests.

| Supplied reference | Rust path | What is checked |
| --- | --- | --- |
| client/render/ClientTickTracker, client/input/KeyboardInput, client/MouseInput, entity/Entity | [Clock](../crates/game/src/clock.rs), [axes](../crates/game/src/input.rs), [turn](../crates/game/src/look.rs) | Fixed 20 Hz, capped catch-up, opposing keys, sneak and relative view |
| entity/player/ClientPlayerEntity.tickMovement, entity/LivingEntity, entity/player/PlayerEntity | [Tick and sprint](../crates/game/src/simulation.rs), [motion](../crates/game/src/motion.rs), [trig](../crates/game/src/trig.rs) | Tap window, jump cooldown, acceleration and gravity. Air steering samples prior sprint state |
| entity/Entity.move and util/math/Box | [Collision](../crates/game/src/collision.rs) | Grounded sneak edge trim and full cube clipping in Y, X, Z order |
| world/gen/FlatWorldHelper and block/Block | [Terrain](../crates/game/src/flat.rs) | Default unpopulated layers with sparse in-memory edits |
| world/World, client/render/GameRenderer, client/network/ClientPlayerInteractionManager and item/BlockItem | [Ray](../crates/game/src/ray.rs), [click](../crates/game/src/simulation.rs) | Five-block fresh creative click reach, block face placement, player overlap rejection and removal |
| client/render/model/CubeFace, BakedQuadFactory, client/color/world/GrassColors | [Faces](../crates/game/src/faces.rs), [decoder](../crates/game/src/texture.rs), [camera](../crates/game/src/camera.rs) | Seven supplied textures read locally. Plains tint, face orientation and shading in a simplified CPU projection |

Independent arithmetic for a settled player at yaw zero predicts 4.0575807523492 blocks walking and 5.274854731267547 sprinting after 20 ticks. The jump reaches 1.2491870787446813 blocks of height on ticks 5 and 6, then lands on tick 12. Tests compare within 1e-10. This is a numerical check against formulas. Matching a real client trace remains unverified.

## Remaining gaps

Partial collision shapes, step-up, chunk storage, save and reload and independent traces were outside this experiment. The current projection uses fixed daylight and no model variants. The ray traversal has different corner tie behavior. There are no structures, fluids, entities, item stacks, player health, combat, connected sessions or playable window. Native screen design remains pending owner review. Identity, entitlement, authorized service access and real session tests remain separate requirements.
