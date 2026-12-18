# Kestrel · 0.1.0-dev.1

Kestrel aims to give players control of their desktop client, appearance and local files. This early Windows build runs offline profile and graphics tools. Gameplay, sign-in, third-party packages and native windows remain unavailable. No game or credentials are needed. Independent software with no Mojang or Microsoft affiliation.

No authorized native 1.8.9 host has been verified. The CLI ZIP excludes the earlier private replay executable and game resources.

## Try the local tools

Use a trusted ZIP built from the current checkout. Extract it into a private local directory and open PowerShell there. Choose an unused profile directory and BMP filename. Older packages may have fewer commands. Check `--help` on the actual executable. To run directly from the checkout, substitute `.\target\debug\kestrel.exe` for `.\kestrel.exe`.

```powershell
.\kestrel.exe status
.\kestrel.exe init my-profiles
.\kestrel.exe create my-profiles Practice 1
.\kestrel.exe rename my-profiles 2 Training
.\kestrel.exe list my-profiles
.\kestrel.exe select my-profiles 2
.\kestrel.exe set my-profiles fps color '#FF995D'
.\kestrel.exe show my-profiles
.\kestrel.exe probe my-profiles practice.bmp
```

The selected profile persists. A child follows its parent's sheet until an edit changes the stylesheet bytes. An identical save preserves inheritance. A change saves a complete local copy. Use `.\kestrel.exe duplicate my-profiles 2 Backup` to copy a profile independently.

Use `reparent ROOT ID PARENT|none` to [move or detach a profile](docs/profiles.md#move-or-detach-a-profile). For example, `.\kestrel.exe reparent my-profiles 2 none` detaches profile 2. Any inherited style becomes a local copy. Running `.\kestrel.exe reparent my-profiles 2 1` attaches it to profile 1. Moves preserve local overrides and display choices. A child without an override follows its new parent.

**Back up the closed profile directory before moving under a higher-numbered parent.** Older builds may reject the resulting store.

To remove one setting, run `.\kestrel.exe unset my-profiles fps color`. This removes the last matching declaration and keeps comments. The previous declaration for that property takes effect, or the default applies. The child keeps its local sheet until you run `inherit-style`. To replace the entire sheet, pipe UTF-8 KSS with at least one declaration into `.\kestrel.exe apply my-profiles`. Invalid or empty input leaves the saved version intact.

KSS accepts exact ID rules with semicolon-terminated declarations and block comments. The probe resolves `#fps` and `#keys`. Set x, y, font-size, padding and border-radius in px, opacity between 0 and 1 and color or background in hex. The diagnostic uses simple bitmap glyphs, per-primitive opacity and clipped geometry. Large or offscreen styles can obscure the output. Other selector types, KSS imports, animation and visual editing remain unavailable.

To restore parent styling for the selected child, use `.\kestrel.exe inherit-style my-profiles`. This discards its local style override. To keep a snapshot first, duplicate the profile or import its exported styles into a new profile.

### Choose displays for the offline probe

Use `displays ROOT [both|fps|keys|off]` to check or change the selected profile. Without a mode, the command prints the saved choice. It starts no workers or game. New profiles, including children and imports, start with `both`. A duplicate copies the source profile’s display choice.

**Before trying these modes**, close Kestrel and copy the entire profile directory if you might need an older build. Saving `fps`, `keys` or `off` for the first time upgrades the whole store to schema 2. Returning to `both` keeps schema 2. Older builds that support only schema 1 need the original copy.

```powershell
.\kestrel.exe displays my-profiles
.\kestrel.exe displays my-profiles fps
.\kestrel.exe probe my-profiles fps-only.bmp
.\kestrel.exe displays my-profiles keys
.\kestrel.exe probe my-profiles keys-only.bmp
.\kestrel.exe displays my-profiles off
.\kestrel.exe displays my-profiles both
```

The first probe runs only the frame counter plugin. The second runs only the keystrokes plugin. Both images include the timing strip. With `off`, the probe stops before GPU or worker startup and creates no BMP. The final command restores the default, `both`.

The probe waits for each offscreen GPU draw to finish over at least 250 ms. Only the final 640 × 180 BMP requires pixel readback, outside the sample. The strip plots up to 240 recent completion intervals, capped at their 99th percentile. Orange identifies longer intervals. The reported rate measures offscreen throughput. Displayed FPS, game speed and latency remain unmeasured.

When keystrokes are enabled, the W and D highlights simulate forward and right. J, L and R indicate jump, attack and use. No desktop input is captured. Each enabled Rust/Wasm module runs in its own process under a restricted interpreter with no Wasm imports.

On Windows, the supervisor allows each worker to inherit only its input and output pipes and a `NUL` handle for standard error. A Windows Job Object limits the worker to one active process, 64 MiB of committed memory and one second of total user-mode CPU time. If setup fails, the worker stops before reading input or running the module.

After the worker signals `Ready`, the supervisor checks sampled kernel and user CPU time against a separate budget of 20 ms per rolling second. Workers retain ordinary OS privileges. Untrusted code remains unsupported and external packages stay disabled.

**Check `$LASTEXITCODE` immediately after `probe`.** If one of the two plugins fails, the command can exit with code 1 and still save a partial diagnostic BMP. Only the surviving plugin’s panel appears. A failed sample that shuts down cleanly needs no recovery. Retry with a fresh filename. If the command reports an interruption, follow [Data and recovery](#data-and-recovery).

### Check host declarations offline

`check-host hud|world` reads up to 64 KiB of local JSON from standard input. For example, run `Get-Content -Raw -Encoding utf8 .\host.json | .\kestrel.exe check-host hud`. Use `world` to require the world rendering interface as well. A match leaves the host unverified and launches nothing. See [host checks](docs/host-checks.md) for the required declarations.

### Review server restrictions offline

Use `server-policy` to compare saved displays with local restrictions. Use `probe ROOT OUTPUT.bmp --server CONTEXT` to check that the probe enforces them. Both commands work offline and leave your preferences unchanged.

```powershell
.\kestrel.exe server-policy my-profiles hypixel
.\kestrel.exe probe my-profiles restricted.bmp --server hypixel
```

**Expect a policy refusal and exit code 1 from the second command.** All eight contexts currently deny the probe before sampling. No display workers start and no BMP is created. The accepted labels are `hypixel`, `minemen`, `bedwars-practice`, `unknown`, `proxy`, `changed`, `expired` and `unsupported`. Neither command contacts a server or establishes permission to play.

### Share one display

Style exchange leaves display choices local. Add `fps` or `keys` as the last argument to share one style. Omit the selector to export both styles or use all styles in a document. A request for a missing display fails. Imports accept canonical UTF-8 style documents up to 8 KiB. Comments, profile names, extra elements and permissions are excluded.

In PowerShell 7.4+, choose an unused filename and preview the FPS style before sharing `fps.json`.

```powershell
.\kestrel.exe export-style my-profiles fps > fps.json
Get-Content -Raw fps.json | .\kestrel.exe preview-style
```

For interactive imports, use `review-style ROOT NAME FILE [fps|keys]` if your build lists it in `--help`. Choose a local JSON file in a private folder. On Unix, the file itself must also be private. This example saves both styles to a fresh file and previews just the `#keys` rule.

```powershell
$file = "hud-$([guid]::NewGuid()).json"
.\kestrel.exe export-style my-profiles > $file
.\kestrel.exe review-style my-profiles KeysOnly $file keys
```

Type exactly `import` and press Enter to create `KeysOnly` with the reviewed keystrokes and the built-in FPS style. Press Enter alone to cancel. If the source file or profile manifest changes during review, Kestrel refuses the import. Review the updated file again. Run `.\kestrel.exe list my-profiles` to verify the asterisk stays beside your active profile.

### Script a style import

Capture the JSON once so the preview and import use the same export.

```powershell
$style = .\kestrel.exe export-style my-profiles
$style | .\kestrel.exe preview-style
```

Inspect the printed KSS. To keep both displays in a new, unselected profile, run the import in the same PowerShell session.

```powershell
$style | .\kestrel.exe import-style my-profiles Snapshot
.\kestrel.exe list my-profiles
```

For keystrokes alone, use the same `$style` with `$style | .\kestrel.exe preview-style keys`, then `$style | .\kestrel.exe import-style my-profiles KeysSnapshot keys`.

## Data and recovery

An interrupted probe can leave the profile directory marked for recovery. If Kestrel requests `recover-display`, close the failed process and run `.\kestrel.exe recover-display my-profiles` to clear that marker without starting a worker or loading styles. This command refuses an active lock, a clean marker or an unknown marker. It cannot repair corrupt profile data.

To keep both displays disabled after an interruption, use `.\kestrel.exe recover-display my-profiles off` instead. This changes **all existing profiles** and upgrades the store to schema 2. It validates and saves your profiles before clearing the marker. If saving succeeds but clearing the marker fails, repeat the same command. To re-enable a display later, select its profile and use `displays`. Newly created profiles still default to both displays.

Choose a trusted, private local parent. Avoid network drives, linked directories and shared writable locations. ACLs, all Windows hard links and concurrent malicious ancestor swaps cannot be verified by this storage layer. Profile data contains no account authority. Copy the entire closed profile directory to retain an independent backup. Never promote temporary files manually. On a write error, reopen the store to inspect committed data. On corruption preserve the folder, use a known-good copy or initialize a new directory. Power-loss durability remains unproven. The ZIP has no installer. Keep your profile and BMP files separate when removing the extracted program.

## Build and verify the Windows CLI offline

Start in the Git checkout with PowerShell 7.4+, Python 3.12+, Rust and Cargo 1.98.1 for `x86_64-pc-windows-msvc`, the MSVC linker, cached locked dependencies and the matching `wasm32-unknown-unknown` standard library. Provision these before going offline. The build script accepts a matching `KESTREL_WASM_SYSROOT`, then checks `out/wasm`, then uses the compiler's installed target. Keep these inputs trusted. It compiles only the two repository guests and their SDK for Wasm.

Run the following in one PowerShell session. Locked offline Cargo may reuse cached artifacts. Each build replaces `out/build-cli.json`. The optional `--receipt` also preserves a separate result at a new JSON path under `out/`. Use that same path for verification. Stop on failure and keep checkout files stable while packaging.

```powershell
$receipt = "out/packages/build-$([guid]::NewGuid()).json"
python -B tools/build_cli.py --receipt $receipt
if ($LASTEXITCODE -ne 0) { throw "CLI build failed" }
$receiptHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $receipt -ErrorAction Stop).Hash

$notice = python -B tools/notices.py --package kestrel-cli
if ($LASTEXITCODE -notin 0,1 -or !$notice) { throw "Notice generation failed" }
$notice
$report = python -B tools/package_dev.py --profile debug --notices out/notices.txt
if ($LASTEXITCODE -ne 0) { throw "Packaging failed" }
$report
if (($report -join "`n") -cnotmatch '(?m)^SHA-256 ([0-9a-f]{64})$') { throw "Missing ZIP digest" }
$zipHash = $Matches[1]
$zip = "out/packages/kestrel-local-windows-debug-$($zipHash.Substring(0,16)).zip"
python -B tools/verify_receipt.py $zip --sha256 $zipHash --receipt $receipt --receipt-sha256 $receiptHash
if ($LASTEXITCODE -ne 0) { throw "Receipt verification failed" }
```

Notice generation returns 1 when the generated report needs manual review. Inspect `out/notices.txt` for unresolved items. Receipt verification checks the archive layout, payloads, executable and lockfile against local records without executing the ZIP. Keep the receipt and both hashes with your build notes. These unsigned records establish local consistency only. They cannot authenticate a publisher or prove which sources produced an executable.

### Exercise the packaged CLI

Only run this on your own trusted local build. It executes the packaged program with your user privileges in a new `out/smoke-cli-*` directory. It checks persistence across processes, inheritance, rename, style exchange, display choices and rejected edits. The optional `--gpu` flag adds the offscreen probes, overwrite refusal and profile restart checks. Omit that flag if a supported Vulkan or DX12 device is unavailable.

```powershell
python -B tools/smoke_cli.py $zip --sha256 $zipHash --gpu
if ($LASTEXITCODE -ne 0) { throw "Packaged CLI smoke test failed" }
```

For a separate interruption test on 64-bit Windows, run `python -B tools/recover_off.py $zip --sha256 $zipHash` from the checkout. It creates three disposable profiles and stops a private Windows job after observing two worker processes. The test checks that the interrupted profiles stay locked until recovery, then verifies that all three preserve their styles with displays off. It stops the entire job, so this exercise cannot establish how a worker behaves if only its parent exits.

## Full workspace checks

Run these separately with rustfmt, Clippy, cargo-audit and a supported GPU available. The advisory check can refresh its database over the network. Run each command only after its predecessor passes.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --locked
cargo audit --file Cargo.lock
```

The unsigned package is for local development only. The dashboard and HTML prototypes are separate developer tools. In the checkout, see [build notes](TODO.md), [acceptance evidence](docs/matrix.md), [display SDK](docs/display-sdk.md) and [security model](docs/security.md). Passing checks grants no gameplay, account, design or publication approval. See LICENSE and LICENSES for terms.
