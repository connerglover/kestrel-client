# Display SDK v1

The [headless probe](../crates/cli/src/probe.rs) runs the embedded Rust guests enabled for the selected profile. The FPS guest binds a measured offscreen completion rate to text. The keys guest binds a synthetic forward and right press to seven indicators. A successful probe writes a local BMP and prints a summary. These results establish neither displayed game FPS nor live keyboard input.

**Only the two built-ins are supported.** The [build script](../crates/cli/build.rs) compiles fixed local sources for `wasm32-unknown-unknown`. The [worker](../crates/cli/src/child.rs) selects the embedded bytes by kind. There is no external module or package installation path through this interface. The SDK is available to inspect and build, but a matching export does not authorize a guest.

## Choosing displays

Use `kestrel displays ROOT [both|fps|keys|off]`. Replace `ROOT` with an existing profile directory. Omit the mode to read the current selection. Supplying one mode saves it for the selected profile. Neither operation launches a guest. Run `kestrel probe ROOT result.bmp` with an unused output name to exercise the selection.

| Mode | Worker processes | Normal probe behavior |
|---|---|---|
| `both` | FPS and keys | Show the measured rate and W+D fixture with the timing graph. |
| `fps` | FPS only | Show the rate and graph. Skip the keys panel and all W+D requests. |
| `keys` | Keys only | Show the W+D fixture and graph. Skip the FPS request, placeholder and panel. |
| `off` | None | Refuse the probe before GPU initialization or worker startup. No output file is created. |

The host measures [draw intervals](../crates/core/src/timing.rs) and builds the [graph](../crates/render/src/graph.rs) independently of either guest. In `keys` mode the terminal still reports GPU draws per second, but no rate is sent to a guest or drawn in the image. Choosing `off` disables the diagnostic until the profile enables at least one role.

**Check the exit status even if the image exists.** In `both` mode, if only one guest succeeds, the probe writes that guest's panel and the timing graph. It prints `Partial diagnostic saved` with the failed display's name on standard error and exits with code 1. A failed FPS guest leaves no rate label or placeholder, even though the terminal still reports the host measurement. A failed keys guest leaves no key indicators or W+D claim.

If every requested guest fails, including the sole guest in a single-display mode, the probe exits with an error and writes no BMP. A failed role stays out for the rest of the run. The saved display choice is unchanged.

New profiles, including children and style imports, start with `both`. A duplicate copies its source profile's current choice. Changes stay local to each profile. The `fps` and `keys` selectors on style commands choose which style data to transfer. They never grant permission to run a worker.

**Store compatibility.** The [profile store](../crates/core/src/profile.rs) treats schema 1 as `both`. Saving the first nondefault choice upgrades the whole store to schema 2, which requires explicit `fps` and `keys` booleans on each profile. Restoring `both` keeps schema 2. Use a separate root for older builds that cannot read this format.

### Server contexts

`kestrel probe ROOT OUTPUT.bmp --server CONTEXT` always refuses to run the diagnostic. The [probe](../crates/cli/src/probe.rs) rejects a server context independently of profile preferences or policy allowances. The [current policy](../crates/core/src/policy.rs) disables both optional displays for all eight labels. Use `unknown`, `proxy`, `changed`, `hypixel`, `minemen`, `bedwars-practice`, `unsupported` or `expired`. The command never contacts a server.

The [CLI](../crates/cli/src/main.rs) reports the reason on standard error and exits with code 1 before accessing the profile or output path. It leaves the safety file untouched, skips GPU initialization, starts no workers and writes no BMP. Invalid labels, including server addresses, also fail without echoing the input or falling back to the local probe. [Policy fixtures](../crates/cli/tests/probe_policy.rs) check these refusals with enabled displays, disabled displays and an interrupted probe.

To compare a profile's saved choices with the policy, use `kestrel server-policy ROOT CONTEXT`. This command reads the profile and reports which displays are eligible. A context label cannot verify a destination or authorize gameplay.

## Fields and bindings

The [host signal code](../crates/core/src/signals.rs) owns sampling. The [Rust SDK](../crates/sdk/src/lib.rs) checks the single input and constructs the binding. The host owns text, KSS, layout, colors and drawing.

| Capability | Input and rate | Binding | Privacy cost |
|---|---|---|---|
| `display.fps` | One integer in 0–65,535 completions per second, at most four updates per second | [FPS guest](../plugins/fps/src/lib.rs) uses `FrameRate::text`, tag 1, styled by `#fps` | Repeated samples can reveal changes in device load. No clock, hardware ID or per-frame history crosses the ABI. |
| `display.actions` | One held-state mask in 0–127, sampled on change at most once per increasing frame number | [Keys guest](../plugins/keys/src/lib.rs) uses `HeldActions::indicators`, tag 2, styled by `#keys` | Changes can reveal movement and interaction patterns. The guest receives no raw keys, text, pointer positions, event timestamps or click counts. |

**Rate calculation.** After a baseline, the host divides completed-count change by monotonic elapsed seconds, including stalls. It waits at least 250 ms and rounds to the nearest integer with halves rounded up. Zero is valid. Time or counter reversal resets the window. Overflow suppresses the sample. Callers must reset after resume or device replacement.

The warmup uses `-- FPS` only when FPS is active. With keys active, the probe runs the four W+D requests after warmup and before measuring. Each measured [offscreen GPU draw](../crates/render/src/lib.rs) uses the same workload and must complete before the next draw begins. There is no pixel readback during sampling. If a role fails after measurement, the graph still describes the original workload.

Counting stops at the first measurement window of at least 250 ms. The probe rejects rates above 65,535 after rounding. When the FPS worker is running, the probe submits the measured rate and polls without drawing until the guest replies, fails or reaches a deadline. Waiting for that reply and reading pixels for the final BMP fall outside the rate calculation. The timing graph and percentiles use up to 240 recent intervals and stay outside the guest ABI.

**Held actions.** Bits 0–6 represent forward, left, back, right, jump, attack and use, respectively. The keys panel displays them as W, A, S, D, J, L and R. The host coalesces changes, hides released indicators immediately and accepts only the current request's matching mask once. A changed mask invalidates pending work even when it later returns to the original value. Callers must supply focused logical transitions and clear state on focus loss, text or menu entry, remapping, timeout, revocation, profile change or disconnect. A fresh press is then required.

### Keys fixture

The [probe](../crates/cli/src/probe.rs) sends four requests through the same asynchronous keys worker. All four carry mask 9 (forward and right). The host simulates the lifecycle events locally. The guest sees only the mask. Frame numbers and synthetic identity, profile, destination and policy revisions stay on the host. The fixture never reads the keyboard, changes desktop focus or opens a game session.

| Request frame | Host action after sending, before processing the reply | Required delivery |
|---|---|---|
| 1 | Simulate focus loss, then regain focus with the same revisions. | `Cancelled` |
| 2 | Simulate a transfer and advance the destination revision. | `Cancelled` |
| 3 | Simulate revocation and advance the policy revision. | `Cancelled` |
| 4 | Keep the current state through delivery. | `Applied` |

On each of the first three frames, the host invalidates its local [`Session`](../crates/core/src/session.rs), begins a fresh [epoch](host-checks.md#trusted-presentation-sessions) and presses W+D again. The [action stream](../crates/core/src/signals.rs) must drain the previous frame's exact reply before another request can be sent. Matching the new press by value alone would let a stale reply restore the highlights.

Only frame 4 supplies the highlights. The probe saves that mask, simulates a disconnect and checks that the visible mask changed from 9 to 0. The image uses the saved pre-disconnect sample. A mismatched reply, unexpected delivery state or failed clear invalidates the keys result.

The built-ins retain no sample history. The host keeps transient sampling and request state. The chosen BMP and any saved terminal output can preserve the displayed data. The field contract supplies no persistent guest storage.

## Calling convention

Export exactly one callable function, `kestrel_v1(i32) -> i32`. The host chooses one kind per activation. No pointers, strings or action commands cross this boundary. In the return word, bits 0–15 repeat the input, bits 16–23 hold the tag and bits 24–31 must be zero. The [interpreter](../crates/runtime/src/lib.rs) checks the complete word against `(expected_tag << 16) | input`.

| Sample | Required reply |
|---|---|
| 240 completions per second | `0x000100F0` |
| Forward + right, mask 9 | `0x00020009` |
| All actions released | `0x00020000` |

The examples return `REJECTED` (zero) for out-of-range inputs. Zero is never a valid encoded reply, even when the input is zero. The host rejects unknown action bits before dispatch. Missing or invalid replies supply no reading.

## Worker and failure behavior

Each enabled built-in has a separate child process and Wasmi store. Admission rejects imports including WASI, start functions, shared memory and extra callable exports. Optional exports are `memory` and immutable i32 linker globals `__heap_base` and `__data_end`. Limits include 2 MiB module bytes, one memory up to 4 MiB, one table up to 256 elements and recursion depth 64.

**Windows process limits.** Each [worker](../crates/cli/src/main.rs) creates an unnamed Windows job object, sets its limits and assigns itself to the job. It [checks membership and reads back the limits](../crates/worker-limits/src/lib.rs) before reading the first `Hello` message or loading a guest. If setup, assignment or verification fails, the worker exits without sending `Ready`. The host treats this as a failed startup and never retries without limits.

| Windows limit | Scope |
|---|---|
| 64 MiB of committed memory | The whole worker process, including the interpreter and guest. The guest's 4 MiB linear memory limit still applies. |
| One second of user-mode CPU time | Cumulative across the worker's lifetime. It does not reset between calls. Handshake and sample deadlines use elapsed time separately. |
| One active process | The worker occupies its job's only process slot. The other role has its own job. |

These limits take effect after executable startup. The supervisor and renderer stay outside each worker's job. [Windows fixtures](../crates/cli/tests/worker_limits.rs) use a private diagnostic mode to request the process ID and limits before sending any input. Ordinary workers emit only protocol messages on standard output. See [built-in display workers](security.md#built-in-display-workers) for timing precision, job nesting and remaining access.

**Windows handle inheritance.** The [launcher](../crates/worker-limits/src/launch.rs) supplies an empty environment and explicitly allows three handles through `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`. The worker inherits a pipe reader for standard input, a pipe writer for standard output and a handle to `NUL` for standard error. The supervisor retains the other pipe ends and the original process handle for CPU and exit checks.

The [inheritance test](../crates/cli/tests/worker_inheritance.rs) leaves an unrelated pipe writer inheritable at launch. Closing the parent's copy must produce end of stream while the worker can still answer a call. This restriction applies at launch. It does not prevent native code from opening new handles later.

The [supervisor](../crates/cli/src/supervisor.rs) owns one [channel](../crates/cli/src/async_pipe.rs) per worker. A disabled role has no activation generation, process, channel or Wasmi store. A dedicated I/O thread handles each pipe. [32-byte messages](../crates/cli/src/wire.rs) bind kind, activation generation, sequence and value. Only the value reaches the guest. The worker validates the tagged reply and reports the value and fuel consumed.

The probe starts a separate [coordinator](../crates/cli/src/pump.rs) (`Pump`) for each enabled role. Each pump has its own supervisor, thread, budget and two queues. Each queue holds two messages. A worker fault ends only that role. Both roles still depend on the host's profile, clock, renderer and output file.

1. The probe submits through `Pump::fps` or `Pump::actions`. A disabled kind is rejected before it acquires queue space or pending state. Each enabled kind allows one outstanding sample, including a buffered reply. A second submission for that kind fails without overwriting the first or extending its deadline.
2. The coordinator drops requests that have already expired when it dequeues them. It dispatches fresh requests with `request_fps` or `request_actions` and checks for replies through `poll_fps` and `poll_actions`. Polling a disabled role produces no reply. The coordinator never waits on the GPU. While work is pending it checks again after an incoming request or a nominal 1 ms wait, subject to OS scheduling.
3. `Pump::poll` drains available replies without waiting. An action reply must match the saved frame and pass the host's action check. `Ok(None)` means there is no FPS reading, even if an action was delivered. `Ok(Some(0))` is a valid zero rate.
4. The probe calls `Pump::finish` on each started pump, even when sampling fails. It closes that request queue and joins that coordinator. On orderly shutdown the coordinator drains outstanding calls and finishes its worker. Each panel requires both a valid result and a verified shutdown.

**Sample delivery.** Each request has a 50 ms monotonic deadline starting immediately before the probe tries to enqueue it. Both queues, worker execution and channel validation count toward that time. The supervisor also enforces a 50 ms limit from worker submission through channel validation. Passing that check does not extend the original delivery deadline.

`Pump::poll` checks expiry even when the reply queue is empty. At or beyond the deadline, it rejects a pending request, including a reply already buffered or a request discarded before dispatch. The keys pump checks freshness before invoking the action callback. The FPS pump checks again before returning a rate. A blocked caller can detect expiry only when it polls again. The probe discards an expired sample without replaying it or restarting the worker.

**Other deadlines.** Startup allows one second per worker handshake. Warmup has a five-second deadline. A two-second deadline starts after warmup and any W+D requests. It covers timed draws and delivery of the FPS reply. Each GPU wait during sampling uses the remaining time. Crossing the two-second cutoff invalidates the entire measurement. If only the 50 ms FPS delivery deadline expires, an independently verified keys panel can survive. These limits do not bound total probe duration.

**Windows execution CPU.** After validating `Ready`, the supervisor takes a baseline [process CPU reading](../crates/worker-limits/src/cpu.rs). Each worker has an independent allowance of **20 ms of CPU time per rolling second**. The supervisor checks the budget before dispatch, before accepting a reply and at shutdown.

Windows reports cumulative kernel and user time across all threads in the process. The supervisor charges the difference between readings, including native worker overhead. Work before the baseline and work in the supervisor or renderer fall outside this allowance. The job's lifetime user-time limit and the sample delivery deadline apply separately.

The [CPU budget](../crates/cli/src/supervisor/cpu.rs) compares each increase against the previous reading's remaining allowance before expiring old charges. A charge stays in the window for at least one second from the reading that recorded it. The ledger holds up to 1,024 entries and merges additional charges at the newest timestamp. Sparse readings and merged entries can overestimate a burst. Exactly 20 ms passes. A larger total or a decrease in elapsed time or cumulative CPU retires the budget permanently. The supervisor can detect an overrun only after Windows reports the CPU time consumed.

**Events and fuel.** Each pump's [rolling budget](../crates/cli/src/budget.rs) reserves one event and 50,000 fuel units before dispatch. Valid settlement refunds unused fuel once. An abandoned request keeps its full charge until it ages out. Exhaustion rejects dispatch. Fuel measures interpreter work. CPU time and elapsed time require separate accounting.

Each pump uses one slot capped at 512 events and 2 million fuel units per rolling second. With one FPS pump and one keys pump, a single probe can therefore consume at most 1,024 events and 4 million fuel units in any such interval. These independent budgets fit the [combined limits](design.md#limits-and-containment) of 1,024 events and 8 million fuel units because each role starts at most once. Additional roles, duplicate instances or restarts would require shared accounting that retains charges across replacements.

Traps, fuel exhaustion and forged bindings suspend the interpreter instance. A failed exchange, channel timeout or invalid settlement closes that worker's channel and triggers a termination attempt. The other pump can still finish its own work. [Worker tests](../crates/cli/tests/worker.rs) cover both kinds, malformed messages, replay, truncation, package refusal and invalid input after 1,024 consecutive calls.

[Clock-controlled tests](../crates/cli/src/pump.rs) cover expiry before dispatch and empty and buffered queues at the deadline. The synthetic coordinator permits a clean finish after expiry. [Process fixtures](../crates/cli/src/pump/drive_tests.rs) exercise malformed and stalled replies with each role acting as the healthy worker in turn. Live delivery latency remains unverified.

## Recovering an interrupted probe

The probe takes an [exclusive profile lease](../crates/core/src/profile.rs) that freezes the style and display choice together. It records `display=unclean` in the root's [safety file](../crates/core/src/storage.rs). With `off` selected or if GPU initialization fails, it closes the lease before returning the error. No workers have started at that point.

Failed worker startup, worker failure or unverified shutdown leaves the marker in place even when another worker supplies a usable panel. If delivery alone expires and all workers finish cleanly, the probe clears the marker and reports the sampling error. No recovery command is needed in that case. Follow the probe's recovery message. A partial BMP can accompany either outcome.

**Built-in shutdown checks.** Each worker has one 250 ms deadline for the entire graceful sequence. On an idle channel, [`Channel::finish`](../crates/cli/src/async_pipe.rs) closes the child's standard input, waits for end of stream on standard output and joins the completed I/O thread. Even one trailing byte fails the check. The [supervisor](../crates/cli/src/supervisor.rs) must also observe a successful child exit within the same deadline. Pending work, transport errors or timeout prevent a clean finish.

On failure the supervisor attempts termination and allows a separate 250 ms per cleanup attempt. Cleanup may retry on drop. A timeout can leave a blocked I/O thread until the underlying handles close. [Supervisor tests](../crates/cli/src/supervisor/tests.rs) and [coordinator fixtures](../crates/cli/src/pump/drive_tests.rs) exercise stalled children, late replies and shutdown with both workers. These checks cover the built-in transport only.

If an interruption leaves profile access blocked, wait for the probe to exit. Leave the safety file intact. Choose one recovery command for the same profile directory.

| Command | Effect |
|---|---|
| [`kestrel recover-display ROOT`](../crates/cli/tests/recovery.rs) | Clear the interruption and preserve the profile manifest, including every saved display choice. |
| [`kestrel recover-display ROOT off`](../crates/core/src/profile.rs) | Disable both displays on **every saved profile** before clearing the interruption. This can upgrade the store to schema 2. |

Both commands require the writer lock, refuse clean or unrecognized state and start no workers. After recovery, use `kestrel displays ROOT` to check the selected profile. To test just the healthy role, choose `fps` or `keys` explicitly and run `kestrel probe ROOT retry.bmp` with an unused filename.

## What remains closed

External code remains disabled. The Windows launch restrictions and CPU checks apply to the built-in probe. The child retains ordinary OS privileges, including potential access to files and sockets. The [admission requirements](design.md#limits-and-containment) for untrusted packages still call for accounting that covers validation and combined work across guests, verified OS restrictions and measurements of enforcement on each target. Delivery during live play, broker grants and external package verification also remain open.

The [v1 policy](design.md#guest-contract-v1) identifies FPS as the first candidate for third-party access and reserves actions for a reviewed, explicitly approved first-party package. Neither capability is available to external plugins today. CPS and own health need separate review. Chat, positions, hitboxes, raw game state and credentials have no v1 field. Before adding a field, document its source, units, rate, retention and privacy cost, then test denial and protected-view isolation under [SDK-02](matrix.md).
