# Comparison protocol 1 · frozen 2026-12-16

This prespecification precedes any Lunar comparison. All game results are unverified. See [backend experiment](rendering.md) for separate offscreen measurements. Never pool them.

## Enrollment

Use actual Lunar and Kestrel, same entitled 1.8.9 content and trusted local test server snapshot. Pin executable digests, renderer/driver, mods, OS, native resolution and refresh, sync, CPU/GPU clocks and temperatures, RAM, firmware, monitor, input rate, power plan, server tick and network conditions, FOV 80, mip 4, identical visual options and effective visible chunks. Capture reference frames, chunks, player counts and a human-reviewed parity decision before timing. No quiet scaling or hidden objects. No injected inputs on public servers. Test isolated permitted scenarios. Record local anonymized raw events under out/bench/<protocol>/<rig>/<case>/<pair>. Store metadata, captures, frame timestamps, input and display samples, exclusions and reasons. No uploads.

Required target rigs (native physical displays, 16+ GiB host RAM where supported, AC, fixed high-performance mode, vendor stable driver, Windows first). Record exact CPU, RAM and OS with enrollment. Run same suite on native Linux and macOS where both clients run and publish separately.

|GPU|Pixels|FPS target|Availability|
|---|---|---|---|
|HD 4000|1280×720|30–60|backend and legacy driver uncertain|
|UHD 620|1920×1080|60+|absent|
|GTX 1050 Ti|1920×1080|144+|absent|
|RTX 3060|1920×1080|240+|absent|
|RTX 5070 Ti|2560×1440|360+|GPU present, physical display path unverified|

Local inventory reports Core Ultra 7 270K Plus, driver 32.0.16.2147, NVIDIA 1080p120 and a virtual 1440p239 path. A virtual display cannot prove physical latency. Detect unsupported APIs and report as missing. No extrapolation.

## Cases and execution

1. Cold boot per client after reboot, identical installed caches restored, time button to interactive menu and first controllable frame. Separately time warm reopen. Startup is its own gate.
2. CPU scene, 8 chunks with 64 permitted local participants/entities on a repeatable server state. GPU scene, 16 chunks, dense foliage/water, fixed view.
3. Crowded local lobby with 32 peers. Traversal along a timed 600 m route at 12 chunks, restored world and cold streaming cache. Separate return with warm cache.
4. Standard pack and identical authorized high-res pack. Default HUD, matched HUD, equivalent editor open. Shader workload with matched features and visual cost. Mark unmatched workflows missing.
5. Input motion at 1 and 8 kHz with matched devices. Separate cap-off sync-off throughput, refresh-3 FPS VRR where available, and capped 60 Hz sync-on responsiveness. Fix queue depth per pair. Compare startup, CPU/GPU bounds, memory pressure and stalls separately.

Every listed steady case is critical. Primary ratios use uncapped runs. Repeat capped/VRR as diagnostics. Freeze the exact fixture hashes before enrollment. Six independent pairs per case per rig, order KL LK LK KL KL LK, alternate starting side by case. Fresh processes, reset fixture each run, 60 s warmup followed by 120 s at matching route markers. Do not warm streaming chunks on the measured route. Allow thermal stabilization to within 3 °C of preregistered baseline. Retain misses, crashes and slow frames. Repeat a whole pair only for documented external interruption, trace loss, wrong scene, power change or thermal throttling. Flag >5% coefficient of variation of paired ratios and gather six additional pairs for both sides without dropping originals. Keep inconclusive results open.

## Scoring

Use monotonic displayed-frame intervals from the same capture stack with identical overhead. Record repeats, dropped presents and stalls over 50 ms. Average FPS = 1000 / mean interval in ms. 1% and 0.1% lows = 1000 / arithmetic mean of slowest ceil(N×fraction) intervals. p50/p95/p99 use nearest rank. Include CPU/GPU pass timers, utilization, residency and peak working set/VRAM, draw calls, geometry, pipeline compilation and I/O. Validate timers with profiling disabled. Measure software event → submit → present separately from input-to-photon using 100 physical clicks per trial with optical sensor or calibrated high-speed camera and documented uncertainty. No proxy satisfies the photon gate.

For throughput compute log(K/L) per pair then average within case, equally across cases and rigs, exponentiate. Report each pair, per-case and aggregate, plus 95% paired bootstrap intervals (10,000 resamples within each case, seed 189). For lower-is-better times use L/K. Require full suite and lower confidence bounds ≥1.25 average and ≥1.30 1% low. Seek 1.50 and 2.00 for both. Require improved p95 and p99 intervals and p50 and p95 physical latency, lower ratio bounds >1. Any critical metric more than 5% worse in ≥4/6 pairs (≥8/12 if extended) with median loss >5% blocks. Investigate all regressions. Do not change rules after results. Independently A/B each optimization off/on then all combined against a correctness baseline, identical camera, caches and fixture, frame and action checks before accepting wins.

Missing baseline, unpaired hardware, inaccessible scenes, drivers and instruments leave holes. No performance claim until resolved.
