#requires -Version 7.2
# SPDX-License-Identifier: GPL-3.0-only
# Local, trusted Kestrel checkout only. Never build downloaded plugins here.
[CmdletBinding()]
param([string] $Sysroot)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if (!$IsWindows) { throw 'Run on Windows with a native MSVC Rust toolchain.' }
if ($Sysroot) { $Sysroot = (Resolve-Path -LiteralPath $Sysroot).Path }

function Get-BuildInputs {
    $files = Get-Item Cargo.toml, Cargo.lock, LICENSES/*.txt, prototypes/OFL.txt, prototypes/valley.png,
        apps/studio/Manrope-Semibold.ttf, plugins/fps.rs, plugins/keystrokes.rs,
        tools/build-plugins.ps1, tools/distribution/*.ps1, tools/distribution/README.md
    $files += Get-ChildItem apps, crates -File -Recurse -Include Cargo.toml, *.rs, *.kss, *.wgsl
    foreach ($file in ($files | Sort-Object FullName)) {
        $path = [IO.Path]::GetRelativePath($PWD.Path, $file.FullName).Replace('\','/')
        "$((Get-FileHash -LiteralPath $file.FullName).Hash)  $path"
    }
}

function Test-PortableInstall([string] $Install, [string] $Report, [string] $Version) {
    $exe = Join-Path $Install 'kestrel-studio.exe'
    $cli = Join-Path $Install 'kestrel.exe'
    $profile = Join-Path $Install 'data/profiles.json'
    if (Test-Path -LiteralPath "$Install/data") { throw 'Unexpected packaged data' }
    cargo run --locked --offline -p kestrel-runtime --example check-official -- "$Install/plugins"
    if ($LASTEXITCODE) { throw 'Guest validation failed' }
    & $exe --capture "$Report/first.png"
    if ($LASTEXITCODE) { throw 'Fresh launch failed' }
    $saved = Get-Content -LiteralPath $profile -Raw | ConvertFrom-Json
    $activeProfile = $saved.profiles | Where-Object id -EQ $saved.selected
    if (($saved.profiles.name -join ',') -ne 'Competitive,Minimal' -or
        ($activeProfile.references.plugins -join ',') -ne 'fps,keystrokes') {
        throw 'Expected a fresh two-profile install with both guests enabled'
    }
    $hash = (Get-FileHash -LiteralPath $profile).Hash
    & $exe --compact --capture "$Report/compact.png"
    if ($LASTEXITCODE) { throw 'Reopen failed' }
    $empty = New-Item -ItemType Directory -Path "$Report/empty"
    & $exe --plugins $empty.FullName --capture "$Report/no-plugins.png"
    if ($LASTEXITCODE) { throw 'Missing-plugin launch failed' }
    foreach ($guest in 'fps', 'keystrokes') {
        & $cli restore $guest --from $Install --to $empty.FullName
        if ($LASTEXITCODE) { throw "Offline restore failed for $guest" }
        $restored = Get-FileHash -LiteralPath (Join-Path $empty.FullName "$guest.wasm")
        if ($restored.Hash -ne (Get-FileHash -LiteralPath "$Install/plugins/$guest.wasm").Hash) {
            throw "Restored guest differed from its packaged binary"
        }
    }
    & $exe --plugins $empty.FullName --capture "$Report/restored.png"
    if ($LASTEXITCODE) { throw 'Restored plugin launch failed' }
    if ((Get-FileHash -LiteralPath "$Report/restored.png").Hash -ne (Get-FileHash -LiteralPath "$Report/first.png").Hash) {
        throw 'Restored editor differs from first launch'
    }

    $fpsPackage = Join-Path $Report 'selected fps.kplugin'
    & $cli package "$Install/plugins/fps.wasm" $fpsPackage --id local.bundle-fps `
        --name 'Bundled FPS' --publisher 'Kestrel contributors' --version $Version
    if ($LASTEXITCODE) { throw 'Extracted CLI package failed' }
    $packageHash = (Get-FileHash -LiteralPath $fpsPackage).Hash.ToLowerInvariant()
    $moduleHash = (Get-FileHash -LiteralPath "$Install/plugins/fps.wasm").Hash.ToLowerInvariant()
    $inspection = & $cli inspect $fpsPackage
    if ($LASTEXITCODE -or "Package SHA-256 $packageHash" -cnotin $inspection -or
        "Module SHA-256 $moduleHash" -cnotin $inspection -or
        "  kestrel-studio --fps-plugin FILE.kplugin --sha256 $packageHash" -cnotin $inspection) {
        throw 'Extracted CLI inspect did not confirm the independently computed digests'
    }
    $samples = & $cli test $fpsPackage
    if ($LASTEXITCODE) { throw 'Extracted CLI FPS test failed' }
    foreach ($fps in 0, 60, 144, 65535) {
        if ("Synthetic FPS $fps -> $fps" -cnotin $samples) { throw "Unexpected smoke sample $fps" }
    }
    $keysOnly = New-Item -ItemType Directory -Path "$Report/keys only"
    Copy-Item -LiteralPath "$Install/plugins/keystrokes.wasm" -Destination $keysOnly.FullName
    & $exe --plugins $keysOnly.FullName --capture "$Report/keys-only.png"
    if ($LASTEXITCODE) { throw 'Keystrokes-only capture failed' }
    & $exe --plugins $keysOnly.FullName --fps-plugin $fpsPackage --sha256 $packageHash `
        --capture "$Report/selected-fps.png"
    if ($LASTEXITCODE) { throw 'Selected FPS package capture failed' }
    if ($hash -ne (Get-FileHash -LiteralPath $profile).Hash) { throw 'Read-only launches changed profiles' }
    $before = & $cli profile list --data "$Install/data"
    if ($LASTEXITCODE -or '1 "Competitive" (selected)' -cnotin $before -or '2 "Minimal"' -cnotin $before) {
        throw 'CLI could not read the fresh Studio profiles'
    }
    & $cli profile duplicate 1 --name Practice --data "$Install/data"
    if ($LASTEXITCODE) { throw 'Profile duplication failed' }
    & $exe --capture "$Report/after-copy.png"
    if ($LASTEXITCODE) { throw 'Studio could not reopen after profile duplication' }
    $after = & $cli profile list --data "$Install/data"
    if ($LASTEXITCODE -or '3 "Practice"' -cnotin $after -or '1 "Competitive" (selected)' -cnotin $after -or
        '2 "Minimal"' -cnotin $after -or $after.Count -ne 3) {
        throw 'Unexpected stored profiles after reopening'
    }
    foreach ($shot in 'first', 'compact', 'no-plugins', 'keys-only', 'selected-fps') {
        $image = [Drawing.Bitmap]::FromFile("$Report/$shot.png")
        try {
            $expected = if ($shot -eq 'compact') { '900x640' } else { '1320x790' }
            if ("$($image.Width)x$($image.Height)" -ne $expected) { throw "Unexpected $shot size" }
            if ($image.GetPixel(0,0) -eq $image.GetPixel(440,220)) { throw "Check $shot pixels" }
        } finally { $image.Dispose() }
    }
    if ((Get-FileHash "$Report/first.png").Hash -eq (Get-FileHash "$Report/no-plugins.png").Hash) {
        throw 'Removing both guests left the offscreen frame unchanged'
    }
    if ((Get-FileHash -LiteralPath "$Report/selected-fps.png").Hash -eq
        (Get-FileHash -LiteralPath "$Report/keys-only.png").Hash) {
        throw 'The selected FPS package left the keystrokes-only offscreen frame unchanged'
    }
}

Push-Location "$PSScriptRoot/../.."
try {
    $target = (rustc -vV | Select-String '^host: ').Line.Substring(6)
    if ($target -ne 'x86_64-pc-windows-msvc') { throw "Untested toolchain $target" }
    $run = Get-Date -Format 'yyyyMMdd-HHmmss-fff'
    $out = (New-Item -ItemType Directory -Path "out/distribution/$run").FullName
    Write-Host "Local build in $out"
    $inputs = Get-BuildInputs
    $revision = 'unversioned'
    if (Test-Path -LiteralPath .git) {
        $revision = git rev-parse HEAD
        if (git status --porcelain) { $revision += '-dirty' }
    }
    $meta = cargo metadata --locked --offline --format-version 1 --filter-platform $target |
        ConvertFrom-Json -AsHashtable
    if ($LASTEXITCODE) { throw 'Cargo metadata failed' }
    $version = ($meta.packages | Where-Object name -EQ 'kestrel-studio').version
    $name = "Kestrel-Studio-$version-win64"
    $package = "$out/$name"
    New-Item -ItemType Directory -Path "$package/plugins" | Out-Null
    & "$PSScriptRoot/../build-plugins.ps1" -Output "$out/guests" -Sysroot $Sysroot | Out-Null
    $guestHashes = [ordered]@{
        'fps.wasm' = '7f045fce07b6d1f87050f75f3ee40a7910fa6d1b0e859ada095543222f20f7ea'
        'keystrokes.wasm' = 'efac56f8de7cd35d63f5f7fd8324bae9ccf7689fc8eba3380dd76a39f33fba69'
    }
    foreach ($guest in $guestHashes.Keys) {
        $sourceGuest = "$out/guests/$guest"
        if ((Get-FileHash -LiteralPath $sourceGuest).Hash -ne $guestHashes[$guest]) {
            throw "Unexpected SHA-256 for bundled guest $guest. Check the pinned Rust and Wasm toolchain."
        }
        Copy-Item -LiteralPath $sourceGuest -Destination "$package/plugins"
    }

    # Keep the local account name out of Rust panic locations. Isolate this cache
    # from ordinary builds and restore the calling environment even on failure.
    $previous = $env:CARGO_ENCODED_RUSTFLAGS
    try {
        $env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$env:USERPROFILE=/user",
            "--remap-path-prefix=$PWD=/kestrel") -join [char]31
        # Pass /Brepro only at final link so timestamps and debug IDs are stable.
        $binaries = [ordered]@{ 'kestrel-studio' = 'kestrel-studio'; 'kestrel' = 'kestrel-runtime' }
        $events = foreach ($executable in $binaries.Keys) {
            cargo rustc --offline --locked --release --package ($binaries[$executable]) --bin $executable `
                --target-dir target/distribution --message-format=json-render-diagnostics -- -C link-arg=/Brepro |
                ConvertFrom-Json -AsHashtable | Where-Object reason -EQ 'compiler-artifact'
            if ($LASTEXITCODE) { throw "$executable build failed" }
        }
    } finally { $env:CARGO_ENCODED_RUSTFLAGS = $previous }
    $bins = foreach ($executable in $binaries.Keys) {
        $artifact = @($events | Where-Object { $_.target.name -eq $executable -and $_.executable })
        if ($artifact.Count -ne 1) { throw "Missing or ambiguous Cargo executable $executable" }
        Copy-Item -LiteralPath ($artifact[0].executable) -Destination $package
        $artifact[0]
    }
    $external = $events.package_id | Where-Object { $_ -notin $meta.workspace_members } | Sort-Object -Unique
    $inventory = & "$package/kestrel.exe" restore --list
    if ($LASTEXITCODE) { throw 'Cannot read bundled plugin manifest' }
    $manifest = $inventory | ConvertFrom-Json
    if ($manifest.format -ne 1 -or $manifest.guests.Count -ne $guestHashes.Count) {
        throw 'Unexpected bundled guest inventory'
    }
    foreach ($file in $guestHashes.Keys) {
        $entry = @($manifest.guests | Where-Object file -CEQ $file)
        if ($entry.Count -ne 1 -or $entry[0].sha256 -cne $guestHashes[$file] -or $entry[0].version -cne $version) {
            throw "Incorrect restoration metadata for $file"
        }
    }
    Set-Content -LiteralPath "$package/official.json" -Value $inventory -Encoding utf8NoBOM
    $deps = @($meta.packages | Where-Object { $_.id -in $external })
    if (!$deps.Count -or $deps.Count -ne $external.Count) { throw 'Unidentified Cargo dependencies' }
    & "$PSScriptRoot/notices.ps1" -Packages $deps -Output $package
    Copy-Item -LiteralPath "$PSScriptRoot/README.md" -Destination $package

    # Check Cargo's dep-info against the allowlist. A new embedded asset
    # must be explicitly reviewed before it can enter the source archive.
    $paths = $inputs | ForEach-Object { $_.Substring(66) }
    foreach ($bin in $bins) {
        $rule = Get-Content -LiteralPath ([IO.Path]::ChangeExtension($bin.executable, 'd')) -First 1
        foreach ($dep in (($rule -split ': ',2)[1] -split '(?<!\\) ')) {
            $path = [IO.Path]::GetRelativePath($PWD.Path, $dep.Replace('\ ',' ')).Replace('\','/')
            # These two assets are generated from the explicitly packaged fallback font.
            if ($path -cmatch '^target/distribution/release/build/kestrel-studio-[0-9a-f]+/out/studio-(glyphs\.rs|atlas\.bin)$') { continue }
            if ($path -cnotin $paths) { throw "Missing source input $path" }
        }
    }
    $source = [IO.Compression.ZipFile]::Open("$package/source.zip", 'Create')
    try {
        foreach ($path in $paths) {
            $entry = $source.CreateEntry($path)
            $entry.LastWriteTime = [DateTimeOffset]'2000-01-01T00:00:00Z'
            $stream = $entry.Open()
            try { $stream.Write([IO.File]::ReadAllBytes("$PWD/$path")) }
            finally { $stream.Dispose() }
        }
    } finally { $source.Dispose() }
    if (Compare-Object $inputs (Get-BuildInputs)) { throw 'Build inputs changed during packaging. Run again.' }
    $digest = (Get-FileHash "$package/source.zip").Hash
    [ordered]@{
        version = $version
        target = $target
        revision = $revision
        source_sha256 = $digest
        rustc = rustc -V
        cargo = cargo -V
        executables = @('kestrel-studio.exe', 'kestrel.exe')
        bundled_guest_sha256 = $guestHashes
        third_party_crates = $deps.Count
    } | ConvertTo-Json | Set-Content "$package/build.json"
    $checksums = foreach ($file in (Get-ChildItem $package -Recurse -File | Sort-Object FullName)) {
        $path = [IO.Path]::GetRelativePath($package, $file.FullName).Replace('\','/')
        "$((Get-FileHash -LiteralPath $file.FullName).Hash)  $path"
    }
    $checksums | Set-Content "$package/SHA256SUMS"
    $zip = "$out/$name.zip"
    [IO.Compression.ZipFile]::CreateFromDirectory($package, $zip, 'Optimal', $true)
    $report = "$out/smoke test"
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $report)
    $install = "$report/$name"
    foreach ($line in $checksums) {
        $file = "$install/$($line.Substring(66))"
        if ((Get-FileHash -LiteralPath $file).Hash -cne $line.Substring(0,64)) { throw "Mismatch in $file" }
    }
    Test-PortableInstall $install $report $version
    "$((Get-FileHash -LiteralPath $zip).Hash)  $name.zip" | Set-Content "$zip.sha256" -PassThru
    Write-Host "Passed fresh extraction, guest validation, FPS package workflow, offline captures and profile checks."
    Write-Host "Run  & '$(Join-Path $package 'kestrel-studio.exe')'"
} finally { Pop-Location }
