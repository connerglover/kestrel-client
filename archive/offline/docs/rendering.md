# Rendering investigation and decisions

Research checkpoint 2026-12-16 · CC BY-SA 4.0. The main performance protocol governs game comparisons. This independent probe only checks native backend feasibility and the cost of a blocking round trip.

## R0. Probe plan frozen before timing

Windows 11 Pro 10.0.26300, Core Ultra 7 270K Plus, GeForce RTX 5070 Ti driver 32.0.16.2147, current Ultimate Performance plan, Rust 1.98.1 MSVC release. No display surface, game, input, forced clock, altered power settings or cap. Background activity uncontrolled. Test only on the named physical adapter. Candidate order A direct wgpu 30.0.2 Vulkan, B same DX12, C Bevy 0.20.1 RenderDevice + one ECS scheduled pass on that wgpu Vulkan version, D raw Vulkan via ash 0.38.0, E direct wgpu GL where supported. Rotate left one each round for five rounds, new process per trial. Keep failures. Metal cannot execute on Windows. No inference about full Bevy pipeline, raw D3D12, GPU time in isolation or latency to display.

Original workload per iteration: single RGBA8 unorm 1280 × 720 color attachment, store alternating opaque red and opaque black from a render pass clear, copy first pixel to staging, wait to completion and check bytes. One submission, no pipelining, no shaders. Start wall timer before recording (before schedule dispatch for C), stop after readback. Exclude adapter, pipeline and resource setup. Warm up 64 iterations then time 512 per trial. Preserve every duration in ns locally. Report median of each trial's nearest-rank p50/p95/p99, spread across trial p50s and failures. Pixel mismatch invalidates a trial. A repeatable >5% disadvantage in paired medians across at least four of five trials triggers further investigation before specialization, never automatic backend selection. Any unsupported case stays open. Tiny synchronous transfers can dominate here. Do not use these measurements to predict frame rates.

### R0 results

All 25 trials returned every expected pixel, 12,800 measured samples. Units are microseconds of synchronous CPU wall time per iteration including wait and map.

| Path | Round p50s | Median p50 | Median p95 | Median p99 |
|---|---|---:|---:|---:|
| A · direct Vulkan via wgpu | 57.5, 71.2, 69.7, 66.3, 62.9 | 66.3 | 162.9 | 265.4 |
| B · direct DX12 via wgpu | 74.3, 77.3, 92.6, 76.1, 86.8 | 77.3 | 195.5 | 322.8 |
| C · Bevy device + ECS via wgpu Vulkan | 59.0, 60.2, 63.7, 57.3, 58.4 | 59.0 | 136.1 | 246.0 |
| D · raw Vulkan 1.3 | 48.6, 44.2, 45.0, 43.6, 42.4 | 44.2 | 109.7 | 240.6 |
| E · GL 4.6 via wgpu | 215.3, 266.4, 292.5, 227.7, 276.9 | 266.4 | 459.3 | 861.7 |

All ten pairs crossed the investigation threshold. A took over 5% longer than C in four rounds. The other nine comparisons were consistent across all five rounds. C and A submit equivalent commands through the same API. A scheduled wrapper winning warrants a control for process order, scheduling and driver noise. D records Vulkan dynamic rendering with explicit barriers and coherent host memory. A checks API invariants, uses a buffer mapping callback and polls the device. The experiment cannot assign a cost to any one difference.

Local evidence under ignored out/graphics includes protocol.md (SHA-256 8a97e07fb15927bff6cc4f9a16ca3d93e3fdf24fd2907acf76940d73793e9869), Cargo.lock (37c5f87fc2e8fcfdf8de03f6f6e4fc4a9cb4477e4ba58a3341214bc71d7faf99), src, run.py, summarize.py, A0.txt through E4.txt, matching adapter logs and probe.exe (f0f35593dfc4aa2b315a19ac86ba4a444088326a7dd4ce7bce74052e7ec90a49). From there use cargo build --release --locked and python summarize.py. Repeat run.py in a separate copy to retain samples. No generated evidence belongs in packages.

### R0b protocol, predeclared follow-up

Repeat same binary and workload in ten fresh rounds. Use ABCDE for even rounds starting from zero and reverse for odd. Rotate the base order left by one after each forward/reverse pair. Retain all samples in out/graphics/repeat. Use same percentile definitions, median across ten trials, count paired p50 differences over 5% both directions against A. Treat fewer than eight concordant rounds as unstable for this workload. No specialization decision without a separate representative workload.

All 50 trials succeeded with 25,600 timed pixels. Here are the results in microseconds, with median percentiles across trials.

| Path | Round p50s | p50 | p95 | p99 | Paired >5% slower than A / faster than A¹ |
|---|---|---:|---:|---:|---:|
| A | 57.0, 56.5, 57.0, 56.3, 71.6, 57.7, 57.8, 67.4, 56.9, 61.6 | 57.35 | 101.3 | 211.8 | — |
| B | 85.8, 128.0, 70.2, 67.2, 80.8, 98.2, 69.3, 68.0, 99.6, 104.5 | 83.3 | 159.35 | 255.85 | 9 / 0 |
| C | 57.7, 57.1, 57.5, 74.3, 62.1, 64.3, 59.3, 65.6, 56.2, 69.8 | 60.7 | 102.2 | 194.95 | 3 / 1 |
| D | 52.1, 42.6, 44.5, 46.5, 47.8, 42.8, 43.0, 43.0, 49.7, 49.6 | 45.5 | 104.15 | 194.9 | 0 / 10 |
| E | 337.0, 327.4, 188.7, 293.6, 211.3, 211.7, 199.2, 240.8, 199.4, 214.0 | 212.85 | 454.9 | 666.95 | 10 / 0 |

¹ Each count divides the slower time by the faster time and checks for a ratio above 1.05. The comparison counts only paired p50s.

### R0 audit · 2026-12-17

Recomputed all rows from 75 local trials, each with 512 positive integer durations. Sort each trial in ns, take one-based ranks 256, 487 and 507, then take the median across trials and divide by 1,000. All displayed percentiles and paired counts matched. Each path logged the same adapter description across rounds. Both probe paths assert the four bytes of the first pixel before writing any samples. The first runner printed exit codes without saving them alongside the samples, so the files verify the checks through sampling only. They cannot prove clean shutdown or full-frame correctness. No fresh timings were taken.

Local SHA-256 values make changes to the ignored evidence detectable. For each set of trial files concatenate raw bytes in path order A to E, round number ascending within each path, `.txt` then `.log` within each round. Run `python summarize.py` in `out/graphics` and `python analysis.py` in its `repeat` subdirectory for the original summaries. The runner scripts overwrite the trial files.

| Evidence under `out/graphics` | SHA-256 |
|---|---|
| R0 trial files | `02f37dbe8ebc395fe58bfd29177e6ba2c679da39a0562d37b091c5eefd6cbace` |
| R0b trial files in `repeat` | `5d98c319bc87d4b0a89f2d8eee1242a4b8ceabd10b747991027623f8ca4a08ef` |
| `repeat/predeclared.md` | `f91f035840fa0d1c6896167f4913ea3ae389b81916d724cd06d82be7389f8c62` |
| `src/main.rs` | `e53ce721ff91d1209b871b6bc1e596ff606aeb70b765be32140b73c453d55ced` |
| `src/raw.rs` | `da76b8e42bfd5f02368b7fe53fe1eaeffcd430ab26ea72d399a662654cf375bb` |

## R1. Renderer choice and remaining checks

Start with **direct [wgpu](https://wgpu.rs/)** and WGSL. Select Vulkan first on this tested system, allow DX12 selection and fallback, prefer Vulkan on Linux and Metal on macOS. Require surface support and adapter limits before committing. The second run reversed the Bevy ranking with insufficient consistency. [Bevy's pipeline](https://docs.rs/bevy/latest/bevy/render/pipelined_rendering/struct.PipelinedRenderingPlugin.html) offers valuable parallel extraction/rendering. Its additional lifecycle and synchronization would duplicate the existing authorized host handoff if available. Keep one immutable presentation snapshot, one frame owner and minimal handoff age. Revisit Bevy only if measured scheduling gains warrant the extra integration.

Raw Vulkan consistently won the synchronization probe. Its median trial p50 in R0b was 11.85 µs below A. Retain validation and the shared resource model while testing realistic frame loads. The probe exercises native allocation, barriers and resource lifetimes, with setup and teardown outside the timer. It omits device loss, shader validation and presentation. Expose capabilities, immutable draw lists, upload ranges, pass dependencies, timestamps and recovery to the renderer. Never expose a backend pointer, raw shader binary or queue to packages. Any native optimization must pass equivalent output, resource and latency checks behind this boundary.

- **Dependency evidence.** Probe used [wgpu 30.0.2](https://crates.io/crates/wgpu/30.0.2), [Bevy Render](https://crates.io/crates/bevy_render/0.20.1) and [ECS 0.20.1](https://crates.io/crates/bevy_ecs/0.20.1), [ash 0.38.0+1.3.281](https://crates.io/crates/ash/0.38.0+1.3.281) and [pollster 1.0.3](https://crates.io/crates/pollster/1.0.3), each MIT OR Apache-2.0 per crate metadata. The registry also lists [wgpu 31.0.1](https://crates.io/crates/wgpu/31.0.1). The shared major 30 was deliberate for Bevy parity. Rerun on the actual shipped graph if it differs. Review [upstream security](https://github.com/gfx-rs/wgpu/security), RustSec, licenses, notices and transitive build inputs on that lock. This probe confers no production dependency approval.
- **Lower tier.** [Intel's API table](https://www.intel.com/content/www/us/en/support/articles/000005524/graphics.html) lists HD 4000 at DX11, GL 4.0, no Vulkan. Treat Windows DX12/Vulkan as unavailable there. Explore [GL downlevel](https://github.com/gfx-rs/wgpu#supported-platforms) only with a real driver probe, hardware adapter verification, limited texture/binding counts, CPU culling and no compute requirement. GL on an RTX proves nothing about that driver. Check launcher support separately. UHD 620 has advertised DX12, GL 4.6 and Vulkan 1.3, still needs feature/limit, memory and visual verification. None of the target hardware performance tiers pass on this evidence.
- **Open R1-T.** Repeat identical shading, atlas uploads, alpha layers, 1k and 10k draws, indexed indirect and editor load with validated images, CPU encoding, asynchronous GPU timestamps and presentation traces. Separate Bevy default pipelined and explicit non-pipelined cases. Native D3D12 and Metal alternatives are unmeasured, as are non-Windows surfaces, device loss, VRR and old drivers. Do not generalize this transfer-heavy test. Include physical latency and real game paths in the separately specified paired suite.

## R2. Independent project survey

Observations from project descriptions and technical documentation are separated from engineering decisions below. These projects are reference material only. None supplies the authorized gameplay host. Results for every proposed Kestrel adoption test remain **unverified**. The version index below pins release metadata separately from changing project descriptions and the Fabulously Optimized inventory.

**Horizon identification.** [Horizon](https://playhorizon.dev/) (site showed launcher 0.2.110, [project revision](https://github.com/horizon-rust/horizon/commit/4ad8fda62ca33af9c01cff60f140f548a5648d3b) dated 2026-12-16) describes a native Java Edition **26.3** client and game logic rewrite with differential tests. The supplied brief has no specific URL. This is the matching Rust project found. Distinguish the [unofficial Java bridge](https://github.com/iaxivers/horizon-java-bridge), which adds a JVM integration, and Distant Horizons, a terrain LOD mod. No evidence found for an authorized 1.8.9 host contract. No code, game or assets imported. The adjustable home-page FPS example is illustrative. [Project benchmarks](https://playhorizon.dev/benchmarks) supply more detail but remain author results versus Java. For example the 2026-10-22 v2026.10.22.04 Linux laptop used a 720p GPU compositor, two flights per scene versus separate Java processes, and omitted distance 32 when terrain residency differed. Require resident workload checks and equivalent process warmup. Do not transfer headline multipliers, opt-in telemetry or compatibility conclusions to Kestrel.

**Simply Optimized.** Original [sop / BYfVnHa7](https://api.modrinth.com/v2/project/sop) was marked withheld and announced end of maintenance. Distinguish [Reloaded](https://modrinth.com/modpack/simply-optimized-reloaded) and [Up to Date](https://modrinth.com/modpack/simply-optimized-up-to-date). Verified the [original published index](https://api.modrinth.com/v2/version/UP68ggjK) by checking archive SHA-512, then reading manifest and overrides directly in memory. Fabric Loader 0.18.4, game 1.21.11, 17 references covering BadOptimizations, ImmediatelyFast, NoChatReports, ScalableLux, bbe, C2ME, Cloth Config, EntityCulling, Fabric API, FerriteCore, Lithium, ModernFix, MoreCulling, ServerCore, Sodium, VMP and ZFastNoise. No referenced mod executed. Sodium's configured CPU render-ahead limit was 5, EntityCulling sleep delay 153, MoreCulling used depth leaves and item frame LOD range 16, ImmediatelyFast enabled experimental sign buffering and disabled resource pack conflict handling. These are configured values, not proof of effective runtime settings. Compare bounded queues, timestamped visibility age and cached glyph runs individually. Reject wholesale import of experimental defaults and loss of conflict handling. Test overlapping packs and quick camera changes during traversal.

**OptiFine.** [Downloads](https://optifine.net/downloads) list 1.8.9 HD U M5 dated 2021-01-24. The [M5 log](https://optifine.net/changelog?f=OptiFine_1.8.9_HD_U_M5.jar) covers texture sampler options, shader quality increments and cycling options in reverse. The [product page](https://optifine.net/home) describes HD resources, connected textures and driver flush controls. Do not assume all modern extensions exist on 1.8.9. Offer explicit sampler policies, stepped scales, accessible reversible controls and separate extension flags. Profile texture memory and seam handling with stacked high-resolution packs. Avoid forced driver flushes as a general pacing fix. No artifact downloaded or hash independently established.

| Reference | Observed mechanism | Native decision, risk and acceptance experiment |
|---|---|---|
| [Sodium](https://github.com/CaffeineMC/sodium/blob/dev/common/src/main/java/net/caffeinemc/mods/sodium/client/render/chunk/RenderSectionManager.java) | Section-oriented terrain management. [Region ordering issue](https://github.com/CaffeineMC/sodium/issues/2132) documents a transparency edge case. | Track dirty regions and batch opaque ranges only. Transparent ordering costs extra sort work. Compare seams, camera reversal and rebuild latency under burst updates. |
| [ImmediatelyFast](https://modrinth.com/mod/immediatelyfast) | Buffers immediate submissions across entities, particles and GUI. | Reuse frame arenas and merge adjacent compatible draws. Respect clip, blend and order barriers. Measure submissions, peak arena and alpha image differences on animated HUD. |
| [Nvidium](https://modrinth.com/mod/nvidium) | Sodium backend using NVIDIA OpenGL extensions and mesh shader support. | Optional mesh experiments only. Require feature query, shader variant parity and raster fallback. Check VRAM residency and indirect cost against indexed draws on weak and strong GPUs. |
| [VulkanMod](https://modrinth.com/mod/vulkanmod) | Replacement Fabric renderer requiring Vulkan 1.2+. | One renderer owns submission. Avoid competing replacement backends. Compare capability fallback, upload stalls and device recreation against DX12. |
| [EntityCulling](https://modrinth.com/mod/entityculling) | Worker visibility tests for occluded entities. | Spend bounded worker time only on approved render candidates. Any stale or uncertain result draws normally. Verify zero false hides through transparent surfaces and during rapid turns. |
| [MoreCulling](https://modrinth.com/mod/moreculling) | Multiple configurable culling policies with Cloth Config. | Conservative face rejection requires explicit material opacity. Recompute on pack changes. Check foliage, framed items, double-sided models and overdraw with reference images. |
| [Lithium](https://modrinth.com/mod/lithium) | Optimizes mechanics including physics, AI and ticking. | Gameplay authority stays external. Borrow differential testing goals. Replay approved immutable snapshots through alternative presentation indexes and require unchanged IDs, event order and visible output. |
| [FerriteCore](https://github.com/malte0811/FerriteCore/blob/main/summary.md) | Reduces duplicate representations of states and models. | Intern immutable presentation resources per content generation, verify equality on hash collisions. Compare RSS, lookup CPU, reload time and retained generations after 100 pack changes. |
| [ModernFix](https://github.com/embeddedt/ModernFix/wiki/Dynamic-Resources-FAQ) | On-demand model loading can shift startup cost and introduce compatibility issues. | Prewarm critical fonts and visible materials, defer optional assets. Compare startup and first-use p99, including missing models and mid-decode changes. |
| [Starlight](https://github.com/PaperMC/Starlight/blob/fabric/TECHNICAL_DETAILS.md) | Reworked lighting storage and update costs, including map copies. | Accept authoritative light revisions. Isolate sparse dirty ranges and consume complete snapshots only. Compare bytes copied, boundary correctness and stutter after mass edits. |
| [Phosphor](https://modrinth.com/mod/phosphor) | Historical lighting optimization, now unmaintained after upstream changes. | Avoid assumptions about current or legacy engine internals. Coalesce superseded visual uploads only. Compare final and intermediate visible states with adapter reference. |
| [Dynamic FPS](https://modrinth.com/mod/dynamic-fps) | Separate states for hover, visibility, focus, inactivity and power. | Offer background frame caps with explicit overrides. Preserve network timing and trusted alerts. Test CPU, battery proxy and first responsive frame after refocus. |
| [Iris](https://modrinth.com/mod/iris) | Shader pack loading with Sodium dependency on sampled release. [Program order](https://shaders.properties/current/reference/programs/overview/) describes staged effects. | Adopt explicit pass declarations with bounded intermediates. Golden-test order, alpha, UI isolation and invalid references. Compatibility translation scheduled for 1.1. |
| [Distant Horizons](https://modrinth.com/mod/distanthorizons) | Far terrain presentation with shader-specific compatibility. | Optional eligible LODs only, no speculative or unauthorized geometry. Check clipping, haze, residency and server change purges. |
| [C2ME](https://modrinth.com/mod/c2me-fabric) | Concurrent chunk processing with workload-specific scaling. | Apply concurrency only to authorized presentation work. Sweep worker counts against p99 input age, memory and canceled work. Avoid generation or server-side modifications. |
| [Voxy](https://modrinth.com/mod/voxy) | Converts terrain to detail levels during exploration with GL 4.6 and shader requirements. | Reject a GL 4.6 floor. Keep portable decimation optional. Compare cracks, incremental update bandwidth, transparency and memory on repeated traversal. |

### Release index

Modrinth project and version APIs read 2026-12-16. The collector selected the first entry marked release, falling back to the first returned version when no release was listed. This gave 16 releases and one beta (Voxy). A 2026-12-17 cross-check matched project IDs, version IDs, version strings, dates and primary file SHA-512 values in the 17 local project/version pairs against the summary `out/graphics/mods.json` (SHA-256 `4d9d942054ca2d75b1291a5093db983571ad81ca88c884e4980033159d58c032`). Version links contain full primary file hashes and dependency records. SHA-512 prefixes below are lookup aids only. Only the Simply Optimized archive was verified against its binary hash.

| Project record | Published UTC | Version record | Loader | SHA-512 prefix |
|---|---|---|---|---|
| [Sodium](https://api.modrinth.com/v2/project/AANobbMI) | 2026-12-08 | [mc26.4-0.9.4-fabric](https://api.modrinth.com/v2/version/Q5eO2uNw) | fabric | e4dea8840af53975 |
| [ImmediatelyFast](https://api.modrinth.com/v2/project/5ZwdcRci) | 2026-12-14 | [1.17.2+26.3-neoforge](https://api.modrinth.com/v2/version/IatdXLZk) | neoforge | 37bf0799de88f0fe |
| [Nvidium](https://api.modrinth.com/v2/project/SfMw2IZN) | 2024-09-03 | [0.3.1](https://api.modrinth.com/v2/version/3L83QwKZ) | fabric, quilt | 1da6ab0a179dd180 |
| [VulkanMod](https://api.modrinth.com/v2/project/JYQhtZtO) | 2026-06-14 | [0.6.8+26.1.2](https://api.modrinth.com/v2/version/CEmnv55N) | fabric | 7ceb53215a09516f |
| [Entity Culling](https://api.modrinth.com/v2/project/NNAgCjsB) | 2026-12-08 | [1.12.3](https://api.modrinth.com/v2/version/fmToN1Hw) | neoforge | 9a025d5600678ea8 |
| [More Culling](https://api.modrinth.com/v2/project/51shyZVL) | 2026-11-08 | [1.9.2](https://api.modrinth.com/v2/version/loquqFkT) | fabric, quilt | af1671ac30eee64b |
| [Lithium](https://api.modrinth.com/v2/project/gvQqBUqZ) | 2026-12-08 | [mc26.4-0.27.0-neoforge](https://api.modrinth.com/v2/version/s3l6iF12) | neoforge | be60f43a57f543fe |
| [FerriteCore](https://api.modrinth.com/v2/project/uXXizFIs) | 2026-03-24 | [9.0.0-fabric](https://api.modrinth.com/v2/version/d5ddUdiB) | fabric | d81fa97e11784c19 |
| [ModernFix](https://api.modrinth.com/v2/project/nmDcB62a) | 2026-12-15 | [5.28.10+mc1.20.1](https://api.modrinth.com/v2/version/bCLtNjlN) | forge | 8c09f5d3ffc61800 |
| [Starlight (Fabric)](https://api.modrinth.com/v2/project/H8CaAYZC) | 2023-12-10 | [1.1.3+1.20.4](https://api.modrinth.com/v2/version/HZYU0kdg) | fabric | 6bc9e4582f6e28da |
| [Phosphor](https://api.modrinth.com/v2/project/hEOCdOgW) | 2022-06-14 | [mc1.19.x-0.8.1](https://api.modrinth.com/v2/version/Di0Jgej2) | fabric | 13a0707b7a92726a |
| [Dynamic FPS](https://api.modrinth.com/v2/project/LQ3K71Q1) | 2026-12-13 | [3.11.12](https://api.modrinth.com/v2/version/LuOkin3t) | neoforge | ccd6f35d99c1fb1b |
| [Iris Shaders](https://api.modrinth.com/v2/project/YL57xq9U) | 2026-12-10 | [1.12.4+26.4-fabric](https://api.modrinth.com/v2/version/ZPKMScvh) | fabric | fa6d570ea23344e1 |
| [Distant Horizons](https://api.modrinth.com/v2/project/uCdwusMi) | 2026-12-09 | [3.4.1-26.4](https://api.modrinth.com/v2/version/6z84fgxm) | fabric, neoforge | 8202105f68e9f892 |
| [Simply Optimized](https://api.modrinth.com/v2/project/BYfVnHa7) | 2026-02-03 | [1.21.11-3.1.2](https://api.modrinth.com/v2/version/UP68ggjK) | fabric | a2228cd0019c501b |
| [Concurrent Chunk Management Engine (Fabric)](https://api.modrinth.com/v2/project/VSNURh3q) | 2025-12-31 | [0.3.6.0.0](https://api.modrinth.com/v2/version/olrVZpJd) | fabric | c9b11100572fb71c |
| [voxy](https://api.modrinth.com/v2/project/fxxUqruK) | 2026-12-09 | [0.2.21-beta](https://api.modrinth.com/v2/version/5tsTC1sY) | fabric | b9620d4afcc465e6 |

## R3. Frame scheduling and optimization tests · 2026-12-17

All experiments below are pending. Use original geometry and recorded synthetic events in isolated tests. Real gameplay measurements require the authorized adapter and the [paired protocol](benchmarks.md). Compare each change against a scalar, ordered, uncached reference for correctness, then time each optimization alone and in combination. Keep the same workload, resolution and visible detail.

| Decision and evidence | Experiment and rejection criteria |
|---|---|
| **Submission and latency.** [Microsoft’s DXGI guidance](https://learn.microsoft.com/en-us/windows/uwp/gaming/reduce-latency-with-dxgi-1-3-swap-chains) explains how waiting for capacity before sampling can reduce input age at the cost of CPU/GPU overlap. [wgpu 31.0.1 surface options](https://docs.rs/wgpu/31.0.1/wgpu/type.SurfaceConfiguration.html) describe a clamped latency hint. Confirm behavior on the chosen graph. | Keep the input thread responsive. When the host permits, wait for a frame slot before latching its most recent authorized snapshot. Compare hints 1 and 2 with FIFO, then supported mailbox and immediate modes. Record input → host handoff → acquire → submit → displayed timestamps, actual queue depth where observable, stalls and tearing. Vary VRR separately. Reject lost press/release edges, stale input after focus loss, or latency regressions. Measure photons independently. |
| **Data layout.** [Intel’s memory layout study](https://www.intel.com/content/www/us/en/developer/articles/technical/memory-layout-transformations.html) describes the trade between contiguous field access and locality across several fields. | Compare packed records with separate arrays of bounds and tiled arrays for frustum tests. Keep cold names and materials outside the hot loop. Include conversion costs, sparse updates, scalar tails, allocation counts and cache misses where available. Verify identical candidate IDs at view edges before considering SIMD. |
| **Visibility.** [Greene, Kass and Miller (1993)](https://www.cs.cmu.edu/afs/cs/academic/class/15869-f11/www/readings/greene93_hierarchicalz.pdf) combine spatial bounds and a depth pyramid. [Hasselgren et al. (2016)](https://fileadmin.cs.lth.se/graphics/research/papers/2016/culling/) describe a CPU alternative using coverage masks. | Compare frustum-only, current-frame hierarchical depth and conservative CPU masks on dense and open scenes. Only approved opaque surfaces can occlude. Prior-frame results may prioritize work. Uncertain candidates remain visible. Reject any false hide during camera jumps, near-plane intersections, pack swaps or occluder removal. Include pyramid construction and worker time. |
| **GPU work.** [Khronos’s indirect rendering sample](https://docs.vulkan.org/samples/latest/samples/performance/multi_draw_indirect/README.html) moves visibility and command generation to the GPU when supported. | Start with indexed CPU draws in compatible batches. Compare GPU-generated commands with identical bounds, index ranges, materials and clipping. Measure compute and synchronization overhead alongside saved CPU time. Preserve transparency and HUD order. Require output parity and a tested CPU path when optional device features are absent. |
| **Memory and streaming.** [Apple’s Metal synchronization guide](https://developer.apple.com/documentation/metal/synchronizing-cpu-and-gpu-work) uses multiple buffer instances to overlap updates and reads. | Recycle bounded staging ranges only after completion. Compare two and three upload slots independently of present depth. Prioritize current visible revisions over speculative work, cancel obsolete jobs, and cap CPU and device bytes. Key reuse by profile, session, resource generation and device generation. Evict least recently used unpinned entries, retire in-flight resources after completion and purge session data on disconnect. Test allocation failures, stalled completions and rapid reloads. Reject cross-session reuse or partially updated frames. |

## R4. Retained quad uploads · 2026-12-17

A single color edit required **4 instance bytes**. Reversing the entire list after that edit produced the same pixels and required **184,320 bytes**. Both [compositor](../crates/render/src/lib.rs) revisions found the same write ranges. The second revision compares matching 1 KiB blocks before checking individual four-byte words at the edges. The first checked individual words throughout the changed-frame search.

Run `cargo run --locked -p kestrel-render --example upload_ranges` from the checkout root to repeat the [workload](../crates/render/examples/upload_ranges.rs) on the current code. Both recorded runs used the unoptimized Windows dev profile with debug assertions on an NVIDIA GeForce RTX 5070 Ti. Adding `--release` measures a different build. The earlier scan is recorded in the first log and has no runtime switch.

The 128 × 72 target has 9,216 opaque, nonoverlapping one-pixel quads in row order, each using 20 instance bytes. Each case starts with the same baseline. The edit recolors pixel (64, 36). Reversing the edited list changes every slot while preserving the image. The example checks every pixel, its frame checksum and the instance byte count on the initial frame, each case and each baseline restore. Six warmup rounds precede 30 measured rounds with order rotated left each round. Each run checks 217 readbacks and reports 90 times.

| Case | Instance bytes per draw | RGBA8 FNV-1a 64 | Word scan p50 / p95 (ms) | 1 KiB scan p50 / p95 (ms) |
|---|---:|---|---:|---:|
| Unchanged | 0 | `dfe4cb580b0dfb25` | 1.7770 / 1.9854 | 1.7579 / 1.9952 |
| One color | 4 | `3714fd1340616c5a` | 2.1666 / 2.4575 | 1.8299 / 1.9532 |
| Full reorder | 184,320 | `3714fd1340616c5a` | 1.8135 / 2.1727 | 1.7906 / 1.9470 |

The counter measures payload requested through `Queue::write_buffer`. Every case still packs all quads, draws the full scene and reads back 36,864 bytes. CPU wall time covers the complete synchronous `render` call including comparison, submission, waiting, mapping and copying the result. Setup, checks and restores are excluded. Recalculated nearest-rank p50 and p95 from sorted samples 15 and 29 of 30 in each row. The single edit remained slower at p50 than the full reorder in both runs. One process per revision, uncontrolled background activity and no backend or driver record limit interpretation. These observations establish the payload reduction only. GPU execution time, display latency, game FPS and release-build performance remain unmeasured.

### Local raw logs and SHA-256 digests

- `out/upload-ranges.log` · `5a848e8bc816f943798d9f1595235d6158966eba24c449e0a3b48aa6e36bcd29`
- `out/upload-bulk.log` · `4d5ad0f4f8610b1fd2ca4d10a4adb7fecef0541d48581e5cca03389ae6b30de2`

## R5. Offscreen completion and readback · 2026-12-17

Run `cargo run --locked --release -p kestrel-render --example completion` to repeat the [paired workload](../crates/render/examples/completion.rs). Five Windows release runs used the NVIDIA GeForce RTX 5070 Ti. Each width shared one renderer between A (`render`, through mapped pixel copy) and B (`draw_until`, through submission completion). B captured the finished texture separately without redrawing. Both excluded reset, verification and result disposal from timing. Five warmup pairs preceded 30 measured pairs per width, alternating AB and BA.

**Synchronous CPU wall time, p50 / p95 in µs.** Recomputed nearest ranks 15 and 29 from each set of 30 raw samples. The final row takes the median of each column’s five run percentiles.

| Run | A 640×180 | B 640×180 | A 641×180 | B 641×180 |
|---|---:|---:|---:|---:|
| 1 | 92.2 / 186.0 | 64.6 / 155.5 | 116.9 / 211.3 | 74.6 / 281.4 |
| 2 | 123.3 / 314.4 | 92.8 / 235.9 | 126.5 / 228.1 | 86.9 / 216.3 |
| 3 | 112.3 / 156.8 | 71.3 / 239.4 | 97.6 / 184.3 | 57.2 / 163.3 |
| 4 | 114.0 / 220.6 | 75.2 / 165.3 | 142.5 / 194.1 | 100.8 / 211.9 |
| 5 | 117.5 / 233.0 | 74.9 / 179.5 | 102.8 / 144.2 | 68.0 / 230.5 |
| Median | 114.0 / 220.6 | 74.9 / 179.5 | 116.9 / 194.1 | 74.6 / 216.3 |

B had lower p50 in every run at both widths. Its p95 was lower in four of five runs at 640 and two of five at 641. The 641-wide B p95 ranged from 163.3 to 281.4 µs. These timings combine multiple costs and cannot isolate mapping, allocation or row padding. No GPU timestamps, presentation, physical latency or game FPS were measured.

Each draw used 200 opaque tiles and a rightmost one-pixel stripe after a verified transparent reset. Timed draws uploaded zero instance bytes. Both paths matched every expected RGBA8 pixel, including the aligned 640-wide rows (FNV-1a 64 `16b766dc4161ac3d`) and padded 641-wide rows after removing padding (`0b471a2a348db855`). SHA-256 of the concatenated raw bytes of `out/draw-release.log`, then `out/draw-release-2.log` through `out/draw-release-5.log` in order is `7c79154fc46b67ceffddf4f73b75fc55d7200d79e7831b53a17f93fa8a61797b`.
