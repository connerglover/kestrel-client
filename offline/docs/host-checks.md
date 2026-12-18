# HOST-04 · Host capability checks

**Gameplay and credentials remain unavailable.** Run `kestrel check-host hud` or `kestrel check-host world` to compare a JSON declaration on standard input with the required display hooks. The [CLI](../crates/cli/src/main.rs) checks claims offline. It never contacts a host or starts a session. A match grants no access.

## Try a synthetic declaration

This example includes every required HUD hook and the additional world hook. It describes no real provider. Use only synthetic values. Keep account data, credentials, paths and other private information out of the input.

```json
{
  "schema": 1,
  "edition": "Java",
  "game_version": "1.8.9",
  "runtime": "NativeRust",
  "abi": {"major": 1, "minor": 0},
  "capabilities": [
    {"name": "OfflineRights",    "version": {"major": 1, "minor": 0}},
    {"name": "NativeSession",    "version": {"major": 1, "minor": 0}},
    {"name": "WorldPersistence", "version": {"major": 1, "minor": 0}},
    {"name": "ResourcePacks",    "version": {"major": 1, "minor": 0}},
    {"name": "TrustedActions",   "version": {"major": 1, "minor": 0}},
    {"name": "FrameSnapshots",   "version": {"major": 1, "minor": 0}},
    {"name": "SharedHud",        "version": {"major": 1, "minor": 0}},
    {"name": "Disconnect",       "version": {"major": 1, "minor": 0}},
    {"name": "WorldGraph",       "version": {"major": 1, "minor": 0}}
  ]
}
```

Save the example locally as `host-fixture.json`. From the directory containing that file and a trusted Windows CLI with `check-host` in its help, run the following PowerShell commands. The pipeline supplies the JSON and closes standard input. The command accepts no filename.

```powershell
$fixture = Get-Content -LiteralPath .\host-fixture.json -Raw -Encoding utf8
$fixture | .\kestrel.exe check-host hud
$fixture | .\kestrel.exe check-host world
```

Each command should exit **0** and print `Declarations match. Host unverified. Gameplay and sign-in unavailable.` To see the difference between the modes, remove the last array entry and the comma after the `Disconnect` entry. Reload the file and repeat. The HUD check should still match. The world check should exit **1** and print `Kestrel: Incompatible host declarations: Missing(WorldGraph)` on standard error.

## Required declarations

The [decoder](../crates/core/src/host_offer.rs) expects one UTF-8 JSON object. Every field shown is required at its own level. Unknown or duplicate object keys, positional arrays in place of objects, trailing documents and incorrect types fail decoding. The schema integer must be `1`. Both revision fields are JSON integers from 0 through 65,535. Use the exact spelling and case shown for all names.

To match, the edition must be `Java`, the game version exactly `1.8.9` and the runtime `NativeRust`. The adapter ABI and every declared capability must use revision **1.0**. There is no implicit minor-version upgrade, downgrade or normalization of the game version.

Both display modes require these eight capabilities, each exactly once and in any order.

- `OfflineRights`, `NativeSession`, `WorldPersistence`, `ResourcePacks`
- `TrustedActions`, `FrameSnapshots`, `SharedHud`, `Disconnect`

| Declarations with valid versions | `hud` (`HudOnly`) | `world` (`WorldAndHud`) |
|---|---|---|
| All eight | Compatible but unverified | Missing `WorldGraph` |
| All eight plus `WorldGraph` | Compatible but unverified | Compatible but unverified |
| Any required capability absent, with or without `WorldGraph` | Rejected | Rejected |

A world graph cannot substitute for a shared HUD pass. Declaring an unsupported world graph revision fails even for HUD-only requests.

## Rejection order

Failures exit **1**. The first applicable stage determines the diagnostic.

1. The CLI checks for exactly one lowercase mode before reading. Missing, extra or unsupported arguments yield `Kestrel: choose hud or world`.
2. The input limit is **65,536 bytes**, including whitespace. The CLI reads through end of input or byte 65,537 to detect overflow. A read failure yields `Kestrel: cannot read host declarations`.
3. Oversized input, malformed JSON, schema errors or more than ten capability entries yield `Kestrel: invalid host offer`. Ten well-formed entries reach the next stage so it can report the capability limit. Only nine can match.
4. [`validate_offer`](../crates/core/src/host.rs) checks the decoded claims in the order below. A failure prints `Kestrel: Incompatible host declarations:` followed by the first reason. The decoder preserves repeated entries and maps unknown capability names to `Unknown`. A repeated capability name in the array is distinct from a duplicate JSON object key, which fails earlier.

| Check in order | Rejection reason |
|---|---|
| Wrong edition or game version | `Game` |
| Wrong runtime | `Runtime` |
| Wrong adapter revision | `Abi` |
| More than nine entries | `TooManyCapabilities` |
| Each entry in supplied order | `UnknownCapability`, then `UnsupportedVersion(hook)`, then `Duplicate(hook)` |
| Required hooks in the order listed above, then the requested world graph | `Missing(hook)` |

## Trusted presentation sessions

[`Session`](../crates/core/src/session.rs) coordinates local input state for trusted presentation code. It starts closed. The CLI declaration check never calls `begin`. A session can check whether an event is still current. It cannot authenticate the caller, execute a game action or enable gameplay or sign-in.

The supervisor supplies a [`Scope`](../crates/core/src/activation.rs) containing local revision numbers for identity, profile, destination and policy. Keep account identifiers and secrets out of these fields. After a clean handoff, `begin(scope)` returns a fresh epoch. A second call while active returns `None` and leaves the current epoch intact.

Before switching profiles or identities, losing focus, transferring to another destination, disconnecting, or applying a revocation or policy expiry, call `invalidate(change)`. This clears visible and held actions, removes the presented targets and cancels pending tickets and pointer presses. The supervisor must signal these changes. The module does not watch profile files or poll for authority. Use `check_scope` with the current supervisor revisions to catch a missed change. Any mismatch closes the session. A delayed callback must use `invalidate_if_current(epoch, change)` so a notification from an old epoch cannot close a newer one.

Call `present` with the [pixel targets](../crates/core/src/hit.rs) actually displayed and one binding per enabled control. Each binding must match a distinct target ID. A disabled target blocks clicks on any control behind it. Presentations from another epoch are ignored. A rejected presentation in the current epoch or a detected clock rollback closes the session.

| Pending input | What can survive a redraw | What happens after invalidation |
|---|---|---|
| One-frame ticket | `issue` and `accept` must refer to the same presented frame. A new presentation clears the ticket. | A stale ticket cannot activate a control, even if the new layout looks identical. |
| Pointer press | A press can span redraws only while the exact surface, control, operation and optional slot remain bound. `release` checks the current hit, pointer and button before the original deadline. A failed release consumes the press. A fresh event [paired with the wrong press](../crates/core/tests/release_mismatch.rs) also ends the released contact, including across a redraw. | A later release cannot complete the old gesture. A new press is required. |
| Logical action display | [`ActionStream`](../crates/core/src/signals.rs) allows one outstanding sample. Releasing a key clears its highlight immediately. | The old reply can be drained once without restoring a highlight. Reopening starts with no held actions. |

For example, suppose a Forward sample is outstanding at frame 20 when the profile changes. Invalidate before switching, begin a fresh epoch and accept a new Forward press. The mask is the same. Sampling at 21 returns `None` immediately. A wrong reply returns `Rejected` and leaves the old request pending. Delivering its exact frame and mask returns `Cancelled`. A fresh sample at 22 and its own matching reply can make the highlight visible.

Use `cancel` or `cancel_press` to abandon an individual ticket or press. Stale handles cannot cancel replacement gestures. Keep sample numbers increasing over the lifetime of the session object. Validate the worker, channel, request and deadline before calling `deliver`. On timeout, retire the failed channel, discard its replies and use a new session for its replacement.

## Evidence and limits

On 2026-12-17, three [unit tests](../crates/core/src/host.rs) and six [public API tests](../crates/core/tests/host_requirements.rs) passed in isolation against the host module. The subset test checks 512 distinct hook sets in both modes. Of 1,024 decisions, only three return compatible but unverified. Other cases cover near-match version strings, wrong runtime and edition, ABI changes, unsupported hook revisions, unknown entries, duplicates and oversized lists.

The [CLI tests](../crates/cli/tests/check_host.rs) check both modes, diagnostic redaction, unchanged availability, empty working directories and the one-byte overflow case. The [session tests](../crates/core/tests/session.rs) exercise all seven invalidation reasons, stale events, delayed replies, scope changes, clock rollback and rejected redraws using local inputs. To run the focused checks, start in the repository root.

```sh
cargo test --locked -p kestrel-core --lib host::tests
cargo test --locked -p kestrel-core --test host_requirements
cargo test --locked -p kestrel-core --test offer_decode
cargo test --locked -p kestrel-core --test session
cargo test --locked -p kestrel-cli --test check_host
```

The recorded module tests cover decoded declarations. The [native host contract](design.md#native-host-contract) also requires authenticated peer identity, authorization and entitlement checks. [HOST-04](matrix.md) still needs actual session, device and resource checks, read-only presentation, trusted input, loss of authority and disconnect tests. The declaration review exercises none of these hooks. [Native development checks](native.md) and [account approvals](research.md#account-and-network-approvals) are separate evidence.
