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

function Test-PortableInstall([string] $Install, [string] $Report) {
    $exe = Join-Path $Install 'kestrel-studio.exe'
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
    if ($hash -ne (Get-FileHash -LiteralPath $profile).Hash) { throw 'Read-only launches changed profiles' }
    foreach ($shot in 'first', 'compact', 'no-plugins') {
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
    Copy-Item -LiteralPath "$out/guests/fps.wasm","$out/guests/keystrokes.wasm" -Destination "$package/plugins"

    # Keep the local account name out of Rust panic locations. Isolate this cache
    # from ordinary builds and restore the calling environment even on failure.
    $previous = $env:CARGO_ENCODED_RUSTFLAGS
    try {
        $env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$env:USERPROFILE=/user",
            "--remap-path-prefix=$PWD=/kestrel") -join [char]31
        # Pass /Brepro only at final link so timestamps and debug IDs are stable.
        $events = cargo rustc --offline --locked --release --package kestrel-studio --bin kestrel-studio `
            --target-dir target/distribution --message-format=json-render-diagnostics -- -C link-arg=/Brepro |
            ConvertFrom-Json -AsHashtable | Where-Object reason -EQ 'compiler-artifact'
        if ($LASTEXITCODE) { throw 'Studio build failed' }
    } finally { $env:CARGO_ENCODED_RUSTFLAGS = $previous }
    $bin = $events | Where-Object { $_.target.name -eq 'kestrel-studio' }
    Copy-Item -LiteralPath $bin.executable -Destination $package
    $external = $events.package_id | Where-Object { $_ -notin $meta.workspace_members } | Sort-Object -Unique
    $deps = @($meta.packages | Where-Object { $_.id -in $external })
    if (!$deps.Count -or $deps.Count -ne $external.Count) { throw 'Unidentified Cargo dependencies' }
    & "$PSScriptRoot/notices.ps1" -Packages $deps -Output $package
    Copy-Item -LiteralPath "$PSScriptRoot/README.md" -Destination $package

    # Check Cargo's dep-info against the allowlist. A new embedded asset
    # must be explicitly reviewed before it can enter the source archive.
    $paths = $inputs | ForEach-Object { $_.Substring(66) }
    $rule = Get-Content -LiteralPath ([IO.Path]::ChangeExtension($bin.executable, 'd')) -First 1
    foreach ($dep in (($rule -split ': ',2)[1] -split '(?<!\\) ')) {
        $path = [IO.Path]::GetRelativePath($PWD.Path, $dep.Replace('\ ',' ')).Replace('\','/')
        # These two assets are generated from the explicitly packaged fallback font.
        if ($path -cmatch '^target/distribution/release/build/kestrel-studio-[0-9a-f]+/out/studio-(glyphs\.rs|atlas\.bin)$') { continue }
        if ($path -cnotin $paths) { throw "Missing source input $path" }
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
    Test-PortableInstall $install $report
    "$((Get-FileHash -LiteralPath $zip).Hash)  $name.zip" | Set-Content "$zip.sha256" -PassThru
    Write-Host "Passed fresh extraction, guest validation, offline captures and profile checks."
    Write-Host "Run  & '$(Join-Path $package 'kestrel-studio.exe')'"
} finally { Pop-Location }
