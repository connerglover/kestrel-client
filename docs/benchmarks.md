# Comparison protocol 1.1 · 2026-12-16

**No game comparisons have been run.** This document freezes the design ahead of enrollment. The [renderer review](rendering.md) covers an older offscreen experiment that cannot count toward these thresholds.

Protocol 1.1 adapts the owner's earlier Kestrel protocol 1 (`minecraft-client/docs/benchmarks.md`, SHA-256 `9ad867d1812d9f74644b9f154f73e72d12fb2a80183d9c42de6c72a3a6498095`, CC BY-SA 4.0). Before seeing outcomes, distinguish application throughput from displayed frame cadence, make scenario weights explicit and clarify optional reference instances. A physical 120 Hz display cannot demonstrate 360 distinct full refreshes per second. Keep the prior thresholds, paired design and requirement to verify physical latency.

## Reference installations

The comparison enrolls actual Lunar 1.8.9 and the integrated Kestrel build. The [stage 2a vanilla comparison](design.md#paired-local-observations) separately checks client behavior on equivalent copies of a stock server world. Keep both sets of results distinct.

| Reference | Purpose | Enrollment |
|---|---|---|
| Prism, clean vanilla Java 1.8.9 | Familiar default appearance, controls and optional user-directed settings import | One stock, isolated instance with no custom packs, shader, mods or loader is sufficient for the initial reference. Preserve defaults and record a separate matched configuration for any later timings. |
| Prism, 1.8.9 with OptiFine HD U M5 | Diagnose differences in sampler, pack, visual and rendering options | Optional later. Keep it separate, use the [stable listing](https://optifine.net/downloads?lang=en), pin loader, JVM and arguments, match every other setting. If using Forge, add a matching Forge-only control to isolate OptiFine. |
| Existing personal PvP setup | Preview migration and conflict handling with known settings | Only upon explicit selection, copy approved personal data into a disposable profile. Exclude tokens, logs and executable files. |
| Modern optimization packs | Context for individual mechanisms | Research from pinned inventories. Different game versions remain outside the 1.8.9 comparison. No installation required. |

Do not auto-discover instances, request account files, change home directories or edit existing saves. Use separate temporary working data for approved comparisons. Record version, loader, Java runtime, JVM options, resolution, GUI scale, resource settings, selected display, OS and driver before comparing Java references. Stage 0 requires no game launch.

## Enrollment

Use actual Lunar and Kestrel, same entitled 1.8.9 content and trusted local test server snapshot. Pin executable digests, renderer/driver, mods, OS, native resolution and refresh, sync, CPU/GPU clocks and temperatures, RAM, firmware, monitor, input rate, power plan, server tick and network conditions, FOV 80, mip 4, identical visual options and effective visible chunks. Capture reference frames, chunks, player counts and a human-reviewed parity decision before timing. No quiet scaling or hidden objects. No injected inputs on public servers. Test isolated permitted scenarios. Record local anonymized raw events under `out/bench/<protocol>/<rig>/<case>/<pair>`. Store metadata, captures, frame timestamps, input and display samples, exclusions and reasons. No uploads.

Required target rigs (native physical displays, 16+ GiB host RAM where supported, AC, fixed high-performance mode, vendor stable driver, Windows first). Record exact CPU, RAM and OS with enrollment. Run same suite on native Linux and macOS where both clients run and report separately in local summaries.

|GPU|Pixels|FPS target|Prior experiment availability|
|---|---|---|---|
|HD 4000|1280×720|30–60|backend and legacy driver uncertain|
|UHD 620|1920×1080|60+|absent|
|GTX 1050 Ti|1920×1080|144+|absent|
|RTX 3060|1920×1080|240+|absent|
|RTX 5070 Ti|2560×1440|360+|GPU present, physical display path unverified|

The previous experiment reports Core Ultra 7 270K Plus, driver 32.0.16.2147, NVIDIA 1080p120 and a virtual 1440p239 path. A virtual display cannot prove physical latency. Detect unsupported APIs and report as missing. No extrapolation.

## Cases and execution

1. Cold boot per client after reboot, identical installed caches restored, time button to interactive menu and first controllable frame. Separately time warm reopen. Startup is its own gate.
2. CPU scene, 8 chunks with 64 permitted local participants/entities on a repeatable server state. GPU scene, 16 chunks, dense foliage/water, fixed view.
3. Crowded local lobby with 32 peers. Traversal along a timed 600 m route at 12 chunks, restored world and cold streaming cache. Separate return with warm cache.
4. Standard pack and identical authorized high-res pack. Default HUD, matched HUD, equivalent editor open. Shader workload with matched features and visual cost. Mark unmatched workflows missing.
5. Input motion at 1 and 8 kHz with matched devices. Separate cap-off sync-off throughput, refresh-3 FPS VRR where available, and capped 60 Hz sync-on responsiveness. Match exposed queue controls per pair. Compare startup, CPU/GPU bounds, memory pressure and stalls separately.

Run each variant once per pair as a distinct case. Separate CPU, GPU, lobby, outbound traversal, warm return, stock pack, high-resolution pack, default HUD, matched HUD, editor, shader, 1 kHz and 8 kHz for 13 equal-weight steady cases. Use the same locked 12-chunk static scene for the pack, HUD, editor, shader and input variants. Match all settings outside the selected variable. Keep startup and separate stress cases outside the steady geometric mean. Every listed steady case is critical. Primary ratios use uncapped runs. Repeat capped/VRR as diagnostics. Before enrollment freeze exact fixture hashes, release/build hashes, driver and collector versions, common frame boundaries, cap and queue policy, test device settings, monitor mode and parity captures. If an application controls its queue privately, record the limitation and measure effective behavior. Do not claim fixed depth where it could not be matched. Six independent pairs per case per rig, order KL LK LK KL KL LK, alternate starting side by case. Fresh processes, reset fixture each run. For steady workloads allow 60 s warmup followed by 120 s at matching route markers. For outbound traversal warm up outside the measured route. For warm return perform the full outbound leg as a separate preload before timing the return. Do not reuse the same process for two scored runs. Allow thermal stabilization to within 3 °C of preregistered baseline. Retain misses, crashes and slow frames. Repeat a whole pair only for documented external interruption, trace loss, wrong scene, power change or thermal throttling. Flag >5% coefficient of variation of paired ratios and gather six additional pairs for both sides without dropping originals. Keep inconclusive results open.

## Scoring

Use the same validated capture stack with identical overhead on both sides. On Windows, test [PresentMon console metrics](https://github.com/GameTechDev/PresentMon/blob/main/README-ConsoleApplication.md) on the exact API and driver pair. Resolve only the target process and primary gameplay swap chain. Validate that both sides expose comparable events. Disable generated frames and overlays. Do not inject hooks into a protected process.

- **Application throughput and lows** use monotonic intervals between consecutive application presents, including frames later discarded by the compositor. This measures delivered submissions independently of panel refresh. Check for duplicate and synthetic submissions, report them separately and reject an incomparable trace.
- **Display cadence** uses intervals between consecutive display changes. Measure p95 and p99 here as well as on application presents. Report repeated and dropped frames, tearing, stalls over 50 ms, long gaps and missing display events separately. A missing display trace leaves this gate open.
- **Physical latency** uses external input and optical measurements described below. Restrict observation to authorized isolated fixtures. Record the test action, sensor position, threshold and timing resolution before enrollment. Repeated physical input is manual or instrumented on a private approved rig only.

For each series use complete intervals with both boundaries inside the measured window. Reject nonpositive durations and flag missing records as trace loss. Average FPS = 1000 / mean interval in ms. 1% and 0.1% lows = 1000 / arithmetic mean of slowest ceil(N×fraction) intervals. p50/p95/p99 use nearest rank. Include CPU/GPU pass timers, utilization, residency and peak working set/VRAM, draw calls, geometry, pipeline compilation and I/O. Validate timers with profiling disabled. Distinguish software event → submit → present timings from optical results. Use an additional matched 100-click optical trial per input variant and pair with a sensor or calibrated high-speed camera and documented uncertainty. Keep these trials separate from the 120 s throughput runs. No proxy satisfies the photon gate.

For throughput compute log(K/L) per pair then average within case, equally across cases and rigs, exponentiate. Report each pair, per-case and aggregate, plus 95% paired bootstrap intervals (10,000 resamples within each case, seed 189). For lower-is-better times use L/K. Require full suite and lower confidence bounds ≥1.25 average and ≥1.30 1% low. Seek 1.50 and 2.00 for both. Require improved p95 and p99 frame intervals and p50 and p95 physical latency with lower ratio bounds >1. For timing metrics evaluate the 5% regression rule on the original time scale. For rate metrics evaluate it on the original FPS scale. Any critical metric more than 5% worse in ≥4/6 pairs (≥8/12 if extended) with median loss >5% blocks. Investigate all regressions. Do not change rules after results. Independently A/B each optimization off/on then all combined against a correctness baseline, identical camera, caches and fixture, frame and action checks before accepting wins.

For stratified uncertainty, resample whole pair IDs within each rig and case, retaining all metric correlations. Use the percentile interval at 2.5% and 97.5% of the recomputed aggregate. Record the implementation, random generator and seed in the analysis artifact. Trial frames are autocorrelated, so individual frames must never stand in for independent runs.

## Offscreen GPU diagnostics v1

Run the Windows release tool on the same synthetic gallery overview at 1280×720 sRGB for Potato, Competitive, Balanced and Cinematic in that order. Use one device and queue. Check a reference capture for each preset. Retain identical camera, geometry, materials and uploaded meshes. For each preset discard the first 12 instrumented frames for warmup, then collect 60 consecutive samples with one submission in flight. Keep every measured row in local JSON and compute nearest ranks 30, 57 and 60 for median, p95 and p99 on each pass independently. No outlier trimming or replacement. A backwards tick pair or invalid period invalidates a measurement. Record zero deltas at device resolution. If timestamp queries are unavailable, produce captures and counters with timing marked unavailable.

Write timestamps at the start and end of each render pass. Convert differences to nanoseconds with the queue period before rounding. Geometry includes surface lighting, cutouts and glass. Report enabled post effects separately in execution order. Exclude HUD, setup, transfers outside passes, CPU work and presentation. Do not add percentiles or convert these serialized diagnostics to FPS. These runs can locate costly passes on one device. They cannot determine comparative speed, frame pacing or input latency. Use the paired protocol above for performance claims.

## Current gaps

No Kestrel integration, paired Lunar capture, approved game fixture, collector parity evidence, hardware enrollment or optical measurements were available for this review. Missing baselines, unpaired hardware, inaccessible scenes, drivers or instruments keep the corresponding requirements open. Record exactly which cells are missing. Never remove them from the denominator and present the partial result as a full-suite win. Do not claim comparative performance until resolved.
