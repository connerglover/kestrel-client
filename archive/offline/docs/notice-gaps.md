# Windows CLI notice evidence · GOV-05 · 2026-12-17

**Four upstream texts collected for seven packages.** The [89-package Windows CLI graph](dependencies.md#windows-cli-and-replay-scope--gov-05) produced 37 review flags, including seven `no notice files` entries, in the pre-supplement report with SHA-256 `636f05e496cddd75e1fc40fc1ac31e38a3353fccac55acff9b6567a0d435aa80`. The [Cargo.lock](../Cargo.lock) hash was `7acb2cbb7ee0257574e6752cc6db81a10a6b984c325cec1bad72ce22f550ed72`. Keep the original flags for review. They describe the published crate contents.

Each cached archive matched the full SHA-256 in both the report and lock. Each archived file matched its unpacked counterpart. None of the seven packages declares a `license-file` or contains a standalone license, copying, notice, copyright, authors or attribution file. For each package, the final column links to the upstream file at the exact revision from `.cargo_vcs_info.json`.

|Package and version|Archive SHA-256 prefix|Upstream crate directory|Pinned license path|
|---|---|---|---|
|profiling 1.0.18|`3d595e54a326bc53`|`profiling`|[aclysma/profiling · LICENSE-MIT](https://github.com/aclysma/profiling/blob/8271551172eb6fa4cba47369aedd93790c623df9/LICENSE-MIT)|
|spirv 0.4.0+sdk-1.4.341.0|`d9571ea910ebd84c`|`spirv`|[gfx-rs/rspirv · LICENSE](https://github.com/gfx-rs/rspirv/blob/8afc3d0ac8e158128cd1410bb2e4b4c26ab11bb4/LICENSE)|
|wasmi 2.0.6|`f3f534336d3e3b8d`|`crates/wasmi`|[wasmi-labs/wasmi · LICENSE-MIT][wasmi]|
|wasmi_collections 2.0.6|`8b07dc3cdaeec8e0`|`crates/collections`|[wasmi-labs/wasmi · LICENSE-MIT][wasmi]|
|wasmi_core 2.0.6|`330754f744446173`|`crates/core`|[wasmi-labs/wasmi · LICENSE-MIT][wasmi]|
|wasmi_ir 2.0.6|`1087dd09108e51ea`|`crates/ir`|[wasmi-labs/wasmi · LICENSE-MIT][wasmi]|
|wasmparser 0.228.0|`4abf1132c1fdf747`|`crates/wasmparser`|[bytecodealliance/wasm-tools · LICENSE-APACHE](https://github.com/bytecodealliance/wasm-tools/blob/e66235859a6ec0502bf6f9dcc358953eda4cafcc/LICENSE-APACHE)|

[wasmi]: https://github.com/wasmi-labs/wasmi/blob/73043945031ca07ab283bcad9d0d45c0c01cb4c7/LICENSE-MIT

## Verified supplemental texts

Fetched only the four public license files above via their commit-pinned raw URLs. Each file's Git blob ID matched the corresponding repository tree entry. Recompute it as SHA-1 of the ASCII prefix `blob <decimal byte count>`, one NUL byte and the original bytes. The [offline mapping](../tools/notice_sources.py) binds the full crate SHA-256, name and version to the URL and text SHA-256. Preserve UTF-8 bytes exactly, including profiling's absent terminal newline. A changed archive needs a new review.

|Local text|Bytes|Upstream Git blob ID|Text SHA-256|
|---|---:|---|---|
|[profiling MIT](../LICENSES/third-party/profiling-1.0.18-MIT.txt)|1093|`6a84e059ad8b43e03c2b06bc2af4dc1d8442808d`|`c8167fdeeed46d3f244d3f85c5bf998ce889343691c32be2c61a8bc4b5c08333`|
|[spirv Apache-2.0](../LICENSES/third-party/spirv-0.4.0+sdk-1.4.341.0-Apache-2.0.txt)|11358|`d645695673349e3947e8e5ae42332d0ac3164cd7`|`cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30`|
|[Wasmi MIT](../LICENSES/third-party/wasmi-2.0.6-MIT.txt)|1062|`1399b075915d94e530b1aa7de1938139d713ab31`|`172bc1497507c1c363496bc23b0f16de8fa8e94befa85db6c8d9fa790e0a8657`|
|[wasmparser Apache-2.0](../LICENSES/third-party/wasmparser-0.228.0-Apache-2.0.txt)|10847|`16fe87b06e802f094b3fbb0894b137bca2b16ef1`|`a60eea817514531668d7e00765731449fe14d059d3249e0bc93b36de45f759f2`|

## Review still required

- Recheck each exact `<name>-<version>` under Cargo home, `registry/cache/index.crates.io-1949cf8c6b5b557f/<name>-<version>.crate` and `registry/src/index.crates.io-1949cf8c6b5b557f/<name>-<version>/`. Compare `Cargo.toml`, `Cargo.toml.orig`, `README.md` and `.cargo_vcs_info.json` with the pinned project and review any additional upstream notices.
- Profiling's README lines 227–234 and each Wasmi README lines 189–196 offer either MIT or Apache-2.0. The upstream MIT files name Philip Degarmo and other contributors for profiling, and Robin Freyler for Wasmi. Wasmi's generated manifests use legacy slash syntax. Associate its common text with each of the four packages.
- spirv declares Apache-2.0 in `Cargo.toml.orig` line 11. Check attribution for `autogen_spirv.rs`. wasmparser's manifest offers Apache-2.0 with LLVM exception, plain Apache-2.0 or MIT. Review plain Apache-2.0 first because 23 cached source files contain Apache headers and Mozilla Foundation notices dated 2017, 2018, 2019, 2020 or 2024. The [collector](../tools/notices.py) now preserves five distinct source headers from `src/lib.rs`, `src/validator.rs`, `src/validator/operators.rs`, `src/readers/core/tags.rs` and `src/arity.rs`.
- The private 11cda91d116cb227 ZIP contains the regenerated notice report with SHA-256 f09e8459d051a2dca946d8bec07d5bf43e0d6569d33f0382fbf86097d027b383. All seven checksum, upstream label and text combinations matched the pinned files. All 37 flags remain for review of terms, further attribution and generated or vendored inputs. Existing archived ZIPs retain their original notices. This inventory grants no distribution clearance.
