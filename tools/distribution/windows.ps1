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
    $files = Get-Item Cargo.toml, Cargo.lock, LICENSES/*.txt, archive/prototypes/OFL.txt, archive/prototypes/valley.png,
        archive/apps/studio/Manrope-Semibold.ttf, plugins/fps.rs, plugins/keystrokes.rs, crates/scene/src/shader/daylight.json,
        tools/build-plugins.ps1, tools/distribution/*.ps1, tools/distribution/README.md
    $files += Get-ChildItem apps, crates, archive/apps, archive/crates -File -Recurse -Include Cargo.toml, *.rs, *.kss, *.wgsl
    foreach ($file in ($files | Sort-Object FullName)) {
        $path = [IO.Path]::GetRelativePath($PWD.Path, $file.FullName).Replace('\','/')
        "$((Get-FileHash -LiteralPath $file.FullName).Hash)  $path"
    }
}

function Test-ShaderWatch([string] $Install, [string] $Report) {
    $source = Join-Path $Report 'watched pack.json'
    $output = Join-Path $Report 'Live preview'
    $preview = Join-Path $output 'preview.png'
    $expected = (Get-FileHash -LiteralPath "$Report/daylight-balanced.png").Hash
    $original = Join-Path $Install 'daylight.json'
    Copy-Item -LiteralPath $original -Destination $source
    Copy-Item -LiteralPath $original -Destination "$Report/unchanged.json"
    Copy-Item -LiteralPath $original -Destination "$Report/restored.json"
    $pack = Get-Content -LiteralPath $source -Raw | ConvertFrom-Json
    $balanced = $pack.settings.presets | Where-Object id -CEQ 'balanced'
    $balanced.values | Add-Member -NotePropertyMembers @{grading=$false; sunlight=$true; fog=$true; fog_span=240}
    $pack | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath "$Report/world.json" -Encoding utf8NoBOM
    $balanced.values.fog_span = 0
    $pack | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath "$Report/bad-range.json" -Encoding utf8NoBOM
    $pack = Get-Content -LiteralPath $source -Raw | ConvertFrom-Json
    $balanced = $pack.settings.presets | Where-Object id -CEQ 'balanced'
    $balanced.values.saturation = 0
    $pack | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath "$Report/grayscale.json" -Encoding utf8NoBOM
    Set-Content -LiteralPath "$Report/incomplete.json" -Value '{"schema":1,'

    $start = [Diagnostics.ProcessStartInfo]::new((Join-Path $Install 'kestrel-shaders.exe'))
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    foreach ($arg in $output,'--shader-pack',$source,'balanced','--watch') {
        $start.ArgumentList.Add($arg)
    }
    $process = [Diagnostics.Process]::Start($start)
    try {
        $diagnostics = $process.StandardError.ReadToEndAsync()
        function Wait-ShaderEvent([string] $ExpectedEvent) {
            $line = $process.StandardOutput.ReadLineAsync()
            if (!$line.Wait(30000)) { throw "Shader watch timed out awaiting $ExpectedEvent" }
            if ($line.Result -cne $ExpectedEvent) {
                throw "Expected shader event '$ExpectedEvent', received '$($line.Result)'"
            }
            (Get-FileHash -LiteralPath $preview).Hash
        }

        if ((Wait-ShaderEvent 'Applied 1') -ne $expected) { throw 'Initial watch frame differs from Balanced' }
        # An atomic save of identical bytes must not consume a revision or emit another event.
        [IO.File]::Move("$Report/unchanged.json", $source, $true)
        Start-Sleep -Milliseconds 750
        [IO.File]::Move("$Report/incomplete.json", $source, $true)
        if ((Wait-ShaderEvent 'Rejected') -ne $expected) { throw 'Incomplete JSON changed the preview' }
        [IO.File]::Move($source, "$Report/rejected.json")
        if ((Wait-ShaderEvent 'Rejected') -ne $expected) { throw 'Missing file changed the preview' }
        [IO.File]::Move("$Report/grayscale.json", $source)
        if ((Wait-ShaderEvent 'Applied 2') -eq $expected) { throw 'Edited shader did not change the frame' }
        Copy-Item -LiteralPath $preview -Destination "$Report/grayscale.png"
        [IO.File]::Move("$Report/world.json", $source, $true)
        $world = Wait-ShaderEvent 'Applied 3'
        if ($world -in $expected,(Get-FileHash -LiteralPath "$Report/daylight-potato.png").Hash) {
            throw 'Direct sun and fog were dropped on reload'
        }
        Copy-Item -LiteralPath $preview -Destination "$Report/world-only.png"
        [IO.File]::Move("$Report/bad-range.json", $source, $true)
        if ((Wait-ShaderEvent 'Rejected') -ne $world) { throw 'Invalid fog span replaced the last working preview' }
        [IO.File]::Move("$Report/restored.json", $source, $true)
        if ((Wait-ShaderEvent 'Applied 4') -ne $expected) { throw 'Restoring the shader did not restore the frame' }
        $process.StandardInput.WriteLine()
        if (!$process.WaitForExit(10000) -or $process.ExitCode) { throw 'Shader watch did not stop cleanly' }
    } finally {
        try {
            if (!$process.HasExited) {
                $process.Kill($true)
                if (!$process.WaitForExit(5000)) { throw 'Shader watch cleanup timed out' }
            }
            if ($diagnostics -and $diagnostics.Wait(5000)) {
                Set-Content -LiteralPath "$Report/shader-watch.log" -Value $diagnostics.Result
            }
        } finally { $process.Dispose() }
    }
}

function Test-ShaderProfiles([string] $Install, [string] $Report) {
    $tool = Join-Path $Install 'kestrel-shaders.exe'
    $data = (New-Item -ItemType Directory -Path "$Report/Shader profiles").FullName
    $store = Join-Path $data 'profiles.json'
    Copy-Item -LiteralPath "$Install/data/profiles.json" -Destination $store
    $file = Join-Path $Report 'private shader copy.json'
    Copy-Item -LiteralPath "$Install/daylight.json" -Destination $file
    $digest = (Get-FileHash -LiteralPath $file).Hash.ToLowerInvariant()
    # Same settings, different byte identity from the built-in pack.
    Add-Content -LiteralPath $file -Value '' -Encoding utf8NoBOM
    $localDigest = (Get-FileHash -LiteralPath $file).Hash.ToLowerInvariant()
    $PSNativeCommandUseErrorActionPreference = $true
    & $tool --save-profile $data 1 daylight balanced saturation=0
    $saved = (& $tool --show-profile $data 1) -join "`n"
    if ($saved -cnotmatch 'daylight' -or $saved -cnotmatch $digest -or
        $saved -cnotmatch 'balanced' -or $saved -cnotmatch 'saturation=0\b') {
        throw 'Stored Daylight override was not reported after reopening'
    }
    $before = (Get-FileHash -LiteralPath $store).Hash
    $PSNativeCommandUseErrorActionPreference = $false
    & $tool --save-profile $data 1 daylight balanced saturation=3 2> "$Report/bad-override.log"
    if (!$LASTEXITCODE -or (Get-FileHash -LiteralPath $store).Hash -ne $before) {
        throw 'Invalid override accepted or modified the store'
    }
    $PSNativeCommandUseErrorActionPreference = $true
    & $tool --save-profile $data 2 $file cinematic
    $local = (& $tool --show-profile $data 2) -join "`n"
    $stored = Get-Content -LiteralPath $store -Raw
    if ($local -cnotmatch 'local' -or $local -cnotmatch $localDigest -or $local -cnotmatch 'cinematic' -or
        $stored -match 'private shader copy|sun_azimuth' -or ($stored | ConvertFrom-Json).selected -ne 1) {
        throw 'Local pack provenance, path privacy or profile selection failed'
    }
    & $tool "$Report/Profile local" --profile $data 2 $file
    if ((Get-FileHash -LiteralPath "$Report/Profile local/preview.png").Hash -ne
        (Get-FileHash -LiteralPath "$Report/daylight-cinematic.png").Hash) {
        throw 'Explicit local pack differed from matching built-in Cinematic'
    }
    $before = (Get-FileHash -LiteralPath $store).Hash
    # Whitespace leaves the document valid but changes the content digest.
    Add-Content -LiteralPath $file -Value ' ' -Encoding utf8NoBOM
    $PSNativeCommandUseErrorActionPreference = $false
    foreach ($case in 'missing','changed') {
        $output = Join-Path $Report "Rejected $case"
        $files = @()
        if ($case -eq 'changed') { $files = @($file) }
        & $tool $output --profile $data 2 @files 2> "$Report/$case-pack.log"
        if (!$LASTEXITCODE -or (Test-Path -LiteralPath $output) -or (Get-FileHash -LiteralPath $store).Hash -ne $before) {
            throw "Unsafe fallback for $case shader pack"
        }
    }
    $PSNativeCommandUseErrorActionPreference = $true
    & $tool --clear-profile $data 2
    $empty = (& $tool --show-profile $data 2) -join "`n"
    $cleared = (Get-Content -LiteralPath $store -Raw | ConvertFrom-Json).profiles | Where-Object id -EQ 2
    if (!$cleared -or $cleared.references.shader -or $cleared.references.shader_settings -or
        $empty -cnotmatch 'No shader selected' -or ((& $tool --show-profile $data 1) -join "`n") -cne $saved) {
        throw 'Clearing an unavailable pack failed or affected another profile'
    }
    & $tool "$Report/Profile cleared" --profile $data 2
    & $tool "$Report/Profile built-in" --profile $data 1
    if ((Get-FileHash -LiteralPath "$Report/Profile cleared/preview.png").Hash -ne
        (Get-FileHash -LiteralPath "$Report/daylight-potato.png").Hash -or
        (Get-FileHash -LiteralPath "$Report/Profile built-in/preview.png").Hash -ne
        (Get-FileHash -LiteralPath "$Report/grayscale.png").Hash) {
        throw 'Recovered direct rendering or independent saturation override failed'
    }
}

function Test-ShaderTimings([string] $Tool, [string] $Report, [object[]] $Frames) {
    $output = Join-Path $Report 'GPU timings'
    $file = Join-Path $output 'timings.json'
    & $Tool $output --gpu-timings
    if ($LASTEXITCODE) { throw 'GPU timing capture failed' }
    $log = Get-Content -LiteralPath $file -Raw | ConvertFrom-Json
    if ($log.schema -ne 1 -or $log.width -ne 1280 -or $log.height -ne 720 -or
        $log.warmup -ne 12 -or $log.frames -ne 60 -or $log.presets.Count -ne $Frames.Count -or
        'period_ns' -cnotin $log.PSObject.Properties.Name) {
        throw 'Unexpected GPU timing workload or schema'
    }
    $timed = $null -ne $log.period_ns
    if ($timed -and ($log.period_ns -le 0 -or ![double]::IsFinite($log.period_ns))) {
        throw 'Invalid GPU timestamp period'
    }
    $chains = 'scene','scene,grade,sharpen','scene,grade','scene,grade,sharpen,vignette'
    for ($i = 0; $i -lt $Frames.Count; $i++) {
        $frame = $Frames[$i]
        $preset = $log.presets[$i]
        $id = $frame.id
        if ($preset.id -cne $id -or ($preset.passes -join ',') -cne $chains[$i] -or
            $preset.draws -ne $frame.draws -or $preset.triangles -ne $frame.triangles -or
            $preset.scratch_bytes -ne $frame.scratch_bytes -or
            (Get-FileHash -LiteralPath "$output/$id.png").Hash -ne (Get-FileHash -LiteralPath "$Report/daylight-$id.png").Hash) {
            throw "Profiling changed the workload or image for $id"
        }
        if ($preset.samples_ns -isnot [array] -or $preset.summary -isnot [array]) {
            throw "Missing GPU timing arrays for $id"
        }
        if (!$timed) {
            if ($preset.samples_ns.Count -or $preset.summary.Count) { throw "Unexpected timings without GPU support for $id" }
            continue
        }
        $passes = $preset.passes.Count
        if ($preset.samples_ns.Count -ne $log.frames -or $preset.summary.Count -ne $passes) {
            throw "Incomplete GPU timing capture for $id"
        }
        foreach ($row in $preset.samples_ns) {
            if ($row -isnot [array] -or $row.Count -ne $passes) { throw "Incomplete GPU timing row for $id" }
            foreach ($ns in $row) {
                if (($ns -isnot [long] -and $ns -isnot [int]) -or $ns -lt 0) { throw "Invalid GPU duration for $id" }
            }
        }
        for ($pass = 0; $pass -lt $passes; $pass++) {
            $sorted = $preset.samples_ns | ForEach-Object { $_[$pass] } | Sort-Object
            foreach ($percent in 50,95,99) {
                $rank = [math]::Ceiling($percent * $sorted.Count / 100)
                if ($preset.summary[$pass]."p${percent}_ns" -ne $sorted[$rank - 1]) {
                    throw "Incorrect p$percent for $id pass $pass"
                }
            }
        }
    }
    $digest = (Get-FileHash -LiteralPath $file).Hash
    $PSNativeCommandUseErrorActionPreference = $false
    & $Tool $output --gpu-timings 2> "$Report/reused-timings.log"
    if (!$LASTEXITCODE -or (Get-FileHash -LiteralPath $file).Hash -ne $digest) {
        throw 'GPU timings accepted a reused directory or replaced an earlier capture'
    }
}

function Test-ShaderPreviews([string] $Install, [string] $Report) {
    $tool = Join-Path $Install 'kestrel-shaders.exe'
    $plan = & $tool --check "$Install/daylight.json" 2> "$Report/shader-check.log"
    if ($LASTEXITCODE -or !($plan -match '^cinematic .*6451200 planned texture reads') -or
        !($plan -match 'sharpness = .*\(inactive\)') -or
        !($plan -match 'Range 0 to 2, step 0\.01') -or
        (Select-String -LiteralPath "$Report/shader-check.log" -Pattern 'GPU:')) {
        throw 'Could not inspect shader settings and costs offline before GPU setup'
    }
    $comparison = Join-Path $Report 'Daylight presets'
    & $tool $comparison --shader-presets
    if ($LASTEXITCODE) { throw 'Shader comparison failed' }
    $frames = (Get-Content -LiteralPath "$comparison/summary.json" -Raw | ConvertFrom-Json).frames
    if (($frames.id -join ',') -cne 'potato,competitive,balanced,cinematic' -or
        ($frames.passes -join ',') -ne '0,2,1,3' -or
        ($frames.scratch_bytes -join ',') -ne '0,7372800,3686400,7372800' -or
        ($frames.samples -join ',') -ne '0,5529600,921600,6451200') {
        throw 'Unexpected Daylight pass budget'
    }
    foreach ($id in 'potato','competitive','balanced','cinematic') {
        Copy-Item -LiteralPath "$comparison/$id.png" -Destination "$Report/daylight-$id.png"
    }
    Test-ShaderTimings $tool $Report $frames
    $copy = Join-Path $Report 'Local pack'
    & $tool $copy --shader-pack "$Install/daylight.json" cinematic
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath "$copy/preview.png").Hash -ne
        (Get-FileHash -LiteralPath "$comparison/cinematic.png").Hash) {
        throw 'Local shader and built-in preset captures differ'
    }
    $bad = Join-Path $Report 'invalid-pack.json'
    Set-Content -LiteralPath $bad -Value '{"schema":1,"wgsl":"unsupported"}'
    $denied = Join-Path $Report 'invalid-preview'
    $PSNativeCommandUseErrorActionPreference = $false
    & $tool $denied --shader-pack $bad cinematic 2> "$Report/invalid-pack.log"
    if (!$LASTEXITCODE -or (Test-Path -LiteralPath $denied)) {
        throw 'Malformed shader produced output'
    }
    Test-ShaderWatch $Install $Report
    Test-ShaderProfiles $Install $Report
}

function Get-ProfileConfirmation([string[]] $Preview) {
    $digest = @($Preview | Select-String -CaseSensitive '^Confirmation SHA-256 ([0-9a-f]{64})$')
    if ($digest.Count -ne 1) { throw 'Expected one profile confirmation digest' }
    $digest[0].Matches[0].Groups[1].Value
}

function Test-PortableProfileExchange([string] $Install, [string] $Report) {
    $cli = Join-Path $Install 'kestrel.exe'
    $exe = Join-Path $Install 'kestrel-studio.exe'
    $data = (New-Item -ItemType Directory -Path "$Report/profile exchange").FullName
    $store = Join-Path $data 'profiles.json'
    Copy-Item -LiteralPath "$Install/data/profiles.json" -Destination $store
    $before = Get-Content -LiteralPath $store -Raw | ConvertFrom-Json
    $originalHash = (Get-FileHash -LiteralPath $store).Hash

    $shared = Join-Path $Report 'selected style.kprofile'
    & $cli profile export 1 $shared --name 'Public style' --parts style --data $data
    if ($LASTEXITCODE) { throw 'Profile style export failed' }
    $wire = Get-Content -LiteralPath $shared -Raw | ConvertFrom-Json
    $expectedStyle = $before.profiles[0].kss -creplace '(?s)/\*.*?\*/', ' '
    if ($wire.name -cne 'Public style' -or $wire.kss -cne $expectedStyle -or
        $wire.kss.Contains('/*') -or $wire.references.plugins.Count) {
        throw 'Style export did not contain only the intended shareable style'
    }
    $sharedHash = (Get-FileHash -LiteralPath $shared).Hash
    $importArgs = @('profile', 'import', '2', $shared, '--name', 'Imported style', '--parts', 'style', '--data', $data)
    $preview = & $cli @importArgs
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $store).Hash -ne $originalHash) {
        throw 'Style export or import preview failed to preserve the profile store'
    }
    $digest = Get-ProfileConfirmation $preview
    & $cli @importArgs --confirm $digest
    if ($LASTEXITCODE) { throw 'Confirmed profile style import failed' }
    $importedHash = (Get-FileHash -LiteralPath $store).Hash

    $legacy = Join-Path $Report 'options.txt'
    Set-Content -LiteralPath $legacy -Encoding utf8NoBOM -Value @(
        'fov:0.5', 'mouseSensitivity:0.625', 'invertYMouse:true', 'guiScale:2',
        'key_key.forward:17', 'key_key.attack:-100', 'lastServer:ignored.example.invalid',
        'key_key.arbitrary:ignored-synthetic-binding'
    )
    $legacyHash = (Get-FileHash -LiteralPath $legacy).Hash
    $migrationArgs = @('profile', 'migrate', '2', $legacy, '--name', 'Legacy settings',
        '--parts', 'preferences,bindings', '--data', $data)
    $preview = & $cli @migrationArgs
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $store).Hash -ne $importedHash) {
        throw 'Legacy migration preview failed to preserve the profile store'
    }
    $digest = Get-ProfileConfirmation $preview
    $committed = & $cli @migrationArgs --confirm $digest
    if ($LASTEXITCODE) { throw 'Confirmed legacy migration failed' }

    $raw = Get-Content -LiteralPath $store -Raw
    $after = $raw | ConvertFrom-Json
    $imported = $after.profiles | Where-Object name -CEQ 'Imported style'
    $migrated = $after.profiles | Where-Object name -CEQ 'Legacy settings'
    if ($after.selected -ne $before.selected -or $after.profiles.Count -ne ($before.profiles.Count + 2) -or
        ($after.profiles.id | Sort-Object -Unique).Count -ne $after.profiles.Count -or
        !$imported -or !$migrated) {
        throw 'Confirmed operations did not create two distinct profiles and preserve selection'
    }
    foreach ($original in $before.profiles) {
        $unchanged = $after.profiles | Where-Object id -EQ $original.id
        if (($unchanged | ConvertTo-Json -Depth 10 -Compress) -cne
            ($original | ConvertTo-Json -Depth 10 -Compress)) {
            throw "Profile exchange changed original profile $($original.id)"
        }
    }
    $base = $before.profiles[1]
    if ($imported.kss -cne $wire.kss -or $migrated.kss -cne $base.kss -or
        ($imported.options | ConvertTo-Json -Depth 10 -Compress) -cne
        ($base.options | ConvertTo-Json -Depth 10 -Compress) -or
        ($imported.references | ConvertTo-Json -Depth 10 -Compress) -cne
        ($base.references | ConvertTo-Json -Depth 10 -Compress) -or
        @($imported.sources.PSObject.Properties.Value | Where-Object { $null -ne $_ }).Count -or
        @($migrated.sources.PSObject.Properties.Value | Where-Object { $null -ne $_ }).Count) {
        throw 'Imported profiles did not preserve the intended categories or had source links'
    }
    $options = $migrated.options
    if ($options.fov_degrees -ne 90 -or $options.sensitivity -ne 0.625 -or !$options.invert_y -or
        $options.gui_scale -ne 2 -or $options.keys.forward -ne 17 -or $options.keys.attack -ne -100 -or
        $raw.Contains('ignored.example.invalid') -or $raw.Contains('ignored-synthetic-binding') -or
        (Get-FileHash -LiteralPath $legacy).Hash -ne $legacyHash -or
        (Get-FileHash -LiteralPath $shared).Hash -ne $sharedHash) {
        throw 'Legacy migration did not apply only the supported fields or changed a source file'
    }

    $undo = @($committed | Select-String -CaseSensitive '^Undo receipt ([0-9a-f]{64})$')
    if ($undo.Count -ne 1) { throw 'Missing migration undo receipt' }
    $receipt = $undo[0].Matches[0].Groups[1].Value
    & $cli profile undo-copy $migrated.id --receipt $receipt --data $data
    $afterUndo = Get-Content -LiteralPath $store -Raw | ConvertFrom-Json
    if ($LASTEXITCODE -or $afterUndo.selected -ne $before.selected -or
        $migrated.id -in $afterUndo.profiles.id -or $imported.id -notin $afterUndo.profiles.id -or
        $afterUndo.profiles.Count -ne ($before.profiles.Count + 1)) {
        throw 'Undo failed to remove exactly the migrated profile'
    }
    & $cli profile select 2 --data $data
    if ($LASTEXITCODE) { throw 'Could not select original Minimal profile' }
    & $exe --data $data --capture "$Report/original-minimal.png"
    if ($LASTEXITCODE) { throw 'Original Minimal capture failed' }
    & $cli profile select $imported.id --data $data
    if ($LASTEXITCODE -or (Get-Content -LiteralPath $store -Raw | ConvertFrom-Json).selected -ne $imported.id) {
        throw 'Profile selection failed'
    }
    & $exe --data $data --capture "$Report/imported-style.png"
    if ($LASTEXITCODE -or !(Test-Path -LiteralPath "$Report/imported-style.png" -PathType Leaf)) {
        throw 'Studio did not render the imported style'
    }
    if ((Get-FileHash -LiteralPath "$Report/imported-style.png").Hash -eq
        (Get-FileHash -LiteralPath "$Report/original-minimal.png").Hash) {
        throw 'Changing the FPS position produced no change in Studio'
    }
}

function Test-ThemeExchange([string] $Install, [string] $Report) {
    $cli = Join-Path $Install 'kestrel.exe'
    $studio = Join-Path $Install 'kestrel-studio.exe'
    $data = (New-Item -ItemType Directory -Path "$Report/theme exchange").FullName
    $store = Join-Path $data 'profiles.json'
    Copy-Item -LiteralPath "$Install/data/profiles.json" -Destination $store

    & $cli profile select 2 --data $data
    if ($LASTEXITCODE) { throw 'Could not select Minimal for the theme thumbnail' }
    $thumbnail = Join-Path $Report 'theme-minimal.png'
    & $studio --data $data --capture $thumbnail --hud-only
    if ($LASTEXITCODE) { throw 'Could not capture the source HUD theme' }
    $styleTheme = Join-Path $Report 'minimal-style.ktheme'
    & $cli theme export 2 $styleTheme --elements 'fps,keystrokes' --data $data --preview $thumbnail
    if ($LASTEXITCODE) { throw 'Theme style reference export failed' }
    $fpsImage = Join-Path $Report 'theme-source-fps.png'
    $keysImage = Join-Path $Report 'theme-source-keystrokes.png'
    foreach ($asset in @(
        @{ Path = $fpsImage; Base = [Drawing.Color]::Magenta; Accent = [Drawing.Color]::Cyan },
        @{ Path = $keysImage; Base = [Drawing.Color]::Yellow; Accent = [Drawing.Color]::Blue }
    )) {
        $bitmap = [Drawing.Bitmap]::new(8, 8)
        try {
            for ($y = 0; $y -lt $bitmap.Height; $y++) {
                for ($x = 0; $x -lt $bitmap.Width; $x++) {
                    $color = if (($x + $y) % 2 -eq 0) { $asset.Base } else { $asset.Accent }
                    $bitmap.SetPixel($x, $y, $color)
                }
            }
            $bitmap.Save($asset.Path, [Drawing.Imaging.ImageFormat]::Png)
        } finally { $bitmap.Dispose() }
    }
    $theme = Join-Path $Report 'minimal.ktheme'
    & $cli theme export 2 $theme --elements 'fps,keystrokes' --data $data --preview $thumbnail `
        --fps-image $fpsImage --keystrokes-image $keysImage
    if ($LASTEXITCODE) { throw 'Theme image export failed' }
    $themeHash = (Get-FileHash -LiteralPath $theme).Hash
    $extracted = Join-Path $Report 'theme-bundled-preview.png'
    & $cli theme inspect $theme --preview $extracted
    if ($LASTEXITCODE) { throw 'Could not inspect the exported theme and extract its preview' }
    $image = [Drawing.Bitmap]::FromFile($extracted)
    try {
        if ($image.RawFormat.Guid -ne [Drawing.Imaging.ImageFormat]::Png.Guid -or
            $image.Width -lt 1 -or $image.Height -lt 1) {
            throw 'Theme inspection did not extract a valid PNG'
        }
    } finally { $image.Dispose() }
    $themeFolder = Join-Path $Report 'theme unpacked'
    [IO.Compression.ZipFile]::ExtractToDirectory($theme, $themeFolder)
    $fpsHash = (Get-FileHash -LiteralPath "$themeFolder/fps.png").Hash
    if ($fpsHash -eq (Get-FileHash -LiteralPath "$themeFolder/keystrokes.png").Hash) {
        throw 'Image theme export did not retain distinct HUD backgrounds'
    }
    $folderPreview = Join-Path $Report 'theme-folder-preview.png'
    & $cli theme inspect $themeFolder --preview $folderPreview
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $folderPreview).Hash -ne
        (Get-FileHash -LiteralPath $extracted).Hash) {
        throw 'Folder and ZIP theme inspection extracted different previews'
    }

    & $cli profile select 1 --data $data
    if ($LASTEXITCODE) { throw 'Could not select Competitive for the theme baseline' }
    $before = Get-Content -LiteralPath $store -Raw | ConvertFrom-Json
    $beforeHash = (Get-FileHash -LiteralPath $store).Hash
    if ($before.selected -ne 1) { throw 'Incorrect active profile for the theme baseline' }
    $baseline = Join-Path $Report 'theme-original-competitive.png'
    $preview = Join-Path $Report 'theme-preview-fps.png'
    & $studio --data $data --capture $baseline --hud-only
    if ($LASTEXITCODE) { throw 'Competitive HUD capture failed' }
    & $studio --data $data --capture $preview --preview-theme $theme --elements fps
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $store).Hash -ne $beforeHash) {
        throw 'Theme preview failed or changed stored profiles or selection'
    }
    $previewHash = (Get-FileHash -LiteralPath $preview).Hash
    if ($previewHash -eq (Get-FileHash -LiteralPath $baseline).Hash) {
        throw 'Theme preview did not change the Competitive HUD'
    }
    $stylePreview = Join-Path $Report 'theme-preview-fps-style-only.png'
    & $studio --data $data --capture $stylePreview --preview-theme $styleTheme --elements fps
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $store).Hash -ne $beforeHash) {
        throw 'Style-only theme preview failed or changed stored profiles or selection'
    }
    if ($previewHash -eq (Get-FileHash -LiteralPath $stylePreview).Hash) {
        throw 'An FPS background did not change the HUD compared with the same styles alone'
    }

    $importArgs = @('theme', 'import', '1', $theme, '--name', 'Imported FPS theme', '--elements', 'fps', '--data', $data)
    $confirmation = & $cli @importArgs
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $store).Hash -ne $beforeHash) {
        throw 'Unconfirmed theme import failed or changed stored profiles or selection'
    }
    $digest = Get-ProfileConfirmation $confirmation
    $committed = & $cli @importArgs --confirm $digest
    if ($LASTEXITCODE) { throw 'Confirmed theme import failed' }
    $after = Get-Content -LiteralPath $store -Raw | ConvertFrom-Json
    $imported = @($after.profiles | Where-Object name -CEQ 'Imported FPS theme')
    if ($after.selected -ne 1 -or $after.profiles.Count -ne ($before.profiles.Count + 1) -or
        $imported.Count -ne 1 -or $imported[0].id -in $before.profiles.id) {
        throw 'Confirmed theme import did not create a distinct copy while preserving selection'
    }
    foreach ($original in $before.profiles) {
        $unchanged = $after.profiles | Where-Object id -EQ $original.id
        if (($unchanged | ConvertTo-Json -Depth 10 -Compress) -cne
            ($original | ConvertTo-Json -Depth 10 -Compress)) {
            throw "Theme import changed original profile $($original.id)"
        }
    }

    # Selection saves the store and would expire the undo receipt.
    $captureData = (New-Item -ItemType Directory -Path "$Report/theme capture data").FullName
    $captureStore = Join-Path $captureData 'profiles.json'
    Copy-Item -LiteralPath $store -Destination $captureStore
    & $cli profile select $imported[0].id --data $captureData
    if ($LASTEXITCODE -or
        (Get-Content -LiteralPath $captureStore -Raw | ConvertFrom-Json).selected -ne $imported[0].id) {
        throw 'Could not select the imported HUD theme copy in the capture store'
    }
    $capture = Join-Path $Report 'theme-imported-fps.png'
    & $studio --data $captureData --capture $capture --hud-only
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $capture).Hash -ne $previewHash) {
        throw 'Imported HUD theme capture differed from the uncommitted preview'
    }

    $reexport = Join-Path $Report 'theme-reexport.ktheme'
    & $cli theme export $imported[0].id $reexport --elements 'fps,keystrokes' --data $captureData
    if ($LASTEXITCODE) { throw 'Could not export the selectively imported HUD theme' }
    $reexportFolder = Join-Path $Report 'theme reexport unpacked'
    [IO.Compression.ZipFile]::ExtractToDirectory($reexport, $reexportFolder)
    if ((Get-FileHash -LiteralPath "$reexportFolder/fps.png").Hash -ne $fpsHash -or
        (Test-Path -LiteralPath "$reexportFolder/keystrokes.png")) {
        throw 'Selective import did not preserve only the FPS background on re-export'
    }

    $undo = @($committed | Select-String -CaseSensitive '^Undo receipt ([0-9a-f]{64})$')
    if ($undo.Count -ne 1) { throw 'Missing theme import undo receipt' }
    $receipt = $undo[0].Matches[0].Groups[1].Value
    & $cli profile undo-copy $imported[0].id --receipt $receipt --data $data
    $afterUndo = Get-Content -LiteralPath $store -Raw | ConvertFrom-Json
    if ($LASTEXITCODE -or $afterUndo.selected -ne 1 -or
        $afterUndo.profiles.Count -ne $before.profiles.Count -or $imported[0].id -in $afterUndo.profiles.id -or
        (Get-FileHash -LiteralPath $theme).Hash -ne $themeHash) {
        throw 'Theme undo did not remove only the imported copy or changed the theme package'
    }
}

function Test-ProfileRecovery([string] $Install, [string] $Report) {
    # Exercise recovery from a separate installation with no plugin folder.
    $bare = (New-Item -ItemType Directory -Path "$Report/bare recovery").FullName
    $cli = Join-Path $bare 'kestrel.exe'
    $studio = Join-Path $bare 'kestrel-studio.exe'
    Copy-Item -LiteralPath "$Install/kestrel.exe" -Destination $cli
    Copy-Item -LiteralPath "$Install/kestrel-studio.exe" -Destination $studio
    $scratch = (New-Item -ItemType Directory -Path "$bare/old data").FullName
    $destination = (New-Item -ItemType Directory -Path "$bare/new data").FullName
    $source = Join-Path $scratch 'profiles.json'
    $archive = Join-Path $bare 'private.kbackup'
    Copy-Item -LiteralPath "$Install/data/profiles.json" -Destination $source
    $original = (Get-FileHash -LiteralPath $source).Hash
    & $cli profile backup $archive --data $scratch
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $source).Hash -ne $original) {
        throw 'Backing up a portable profile store failed'
    }
    # Only the synthetic copy in this test directory is damaged.
    Set-Content -LiteralPath $source -Value 'incomplete {' -Encoding utf8NoBOM
    $damaged = (Get-FileHash -LiteralPath $source).Hash
    $recovery = @('profile', 'recover', $archive, '--data', $destination)
    $preview = & $cli @recovery
    if ($LASTEXITCODE -or (Get-ChildItem -LiteralPath $destination -Force)) {
        throw 'Recovery preview failed or wrote files'
    }
    $digest = Get-ProfileConfirmation $preview
    & $cli @recovery --confirm $digest
    if ($LASTEXITCODE) { throw 'Could not recover into an empty directory' }
    & $studio --data $destination --safe-mode --capture "$Report/recovered-bare.png"
    if ($LASTEXITCODE) { throw 'Safe launch without a plugin directory failed' }
    & "$Install/kestrel-studio.exe" --safe-mode --data $destination --capture "$Report/recovered-safe.png"
    if ($LASTEXITCODE) { throw 'Safe launch with installed plugins failed' }
    foreach ($image in 'recovered-bare', 'recovered-safe') {
        if ((Get-FileHash -LiteralPath "$Report/$image.png").Hash -ne
            (Get-FileHash -LiteralPath "$Report/no-plugins.png").Hash) {
            throw 'Safe launch did not match the guest-free editor'
        }
    }
    & "$Install/kestrel-studio.exe" --data $destination --capture "$Report/recovered-normal.png"
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath "$Report/recovered-normal.png").Hash -ne
        (Get-FileHash -LiteralPath "$Report/first.png").Hash -or
        (Get-FileHash -LiteralPath "$destination/profiles.json").Hash -ne $original -or
        (Get-FileHash -LiteralPath $source).Hash -ne $damaged) {
        throw 'Recovery changed the damaged copy or failed to restore the original state'
    }
}

function Test-PluginDeveloperWorkflow([string] $Install, [string] $Report, [string] $KeysOnly) {
    $cli = Join-Path $Install 'kestrel.exe'
    $exe = Join-Path $Install 'kestrel-studio.exe'
    $project = Join-Path $Report 'sample FPS project'
    $output = Join-Path $Report 'developed fps.kplugin'
    $buildArgs = @('--trusted-local')
    if ($Sysroot) { $buildArgs += '--sysroot', $Sysroot }

    & $cli new $project --id local.sample
    if ($LASTEXITCODE) { throw 'Extracted CLI project creation failed' }
    $source = Join-Path $project 'src/lib.rs'
    $template = Get-Content -LiteralPath $source -Raw
    $identity = 'kestrel_sdk::fps!(|fps| fps);'
    if (!$template.Contains($identity)) { throw 'Expected an editable FPS source template' }
    $template.Replace($identity, 'kestrel_sdk::fps!(|fps| fps / 2 + 7);') |
        Set-Content -LiteralPath $source -Encoding utf8NoBOM -NoNewline
    $manifestPath = Join-Path $project 'kestrel.json'
    $manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
    $manifest.name = 'Edited FPS'
    $manifest.publisher = 'Local smoke test'
    $manifest.version = '1.2.3'
    $manifest | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $manifestPath -Encoding utf8NoBOM

    $development = & $cli dev $project @buildArgs
    if ($LASTEXITCODE) { throw 'Extracted CLI developer build and test failed' }
    & $cli compile $project $output @buildArgs
    if ($LASTEXITCODE) { throw 'Extracted CLI developer package compilation failed' }
    $digest = (Get-FileHash -LiteralPath $output).Hash.ToLowerInvariant()
    $inspection = & $cli inspect $output
    if ($LASTEXITCODE -or 'ID local.sample' -cnotin $inspection -or
        'Name "Edited FPS"' -cnotin $inspection -or 'Publisher (self-declared) "Local smoke test"' -cnotin $inspection -or
        'Version 1.2.3' -cnotin $inspection -or "Package SHA-256 $digest" -cnotin $inspection -or
        @($inspection -cmatch '^Module SHA-256 [0-9a-f]{64}$').Count -ne 1) {
        throw 'Compiled plugin metadata or digests did not match the developer project'
    }
    $compiled = & $cli test $output
    if ($LASTEXITCODE) { throw 'Extracted CLI could not test the compiled developer package' }
    foreach ($sample in '0 -> 7', '60 -> 37', '144 -> 79', '65535 -> 32774') {
        if ("Synthetic FPS $sample" -cnotin $development -or "Synthetic FPS $sample" -cnotin $compiled) {
            throw "Expected edited guest result $sample in both developer and compiled runs"
        }
    }

    $baseline = (Get-FileHash -LiteralPath "$Report/keys-only.png").Hash
    & $exe --plugins $KeysOnly --fps-plugin $output --sha256 $digest --capture "$Report/developed-fps.png"
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath "$Report/developed-fps.png").Hash -eq $baseline) {
        throw 'The explicitly approved developer package did not change the keystrokes-only frame'
    }
    & $exe --plugins $KeysOnly --capture "$Report/developed-inert.png"
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath "$Report/developed-inert.png").Hash -ne $baseline -or
        @(Get-ChildItem -LiteralPath $KeysOnly, "$Install/plugins" -Filter '*.kplugin' -Force).Count -ne 0) {
        throw 'The developer package was automatically installed or active without approval'
    }
    @($development; $inspection; $compiled) |
        Set-Content -LiteralPath "$Report/developer workflow.txt" -Encoding utf8NoBOM
}

function Test-SourceCatalog([string] $Install, [string] $Report, [string] $FpsPackage) {
    $cli = Join-Path $Install 'kestrel.exe'
    $packaged = Join-Path $Install 'sources/catalog.json'
    $catalogHash = (Get-FileHash -LiteralPath $packaged).Hash
    $catalog = (New-Item -ItemType Directory -Path "$Report/catalog state").FullName
    $plugins = (New-Item -ItemType Directory -Path "$Report/catalog restored plugins").FullName
    $library = (New-Item -ItemType Directory -Path "$Report/catalog package library").FullName
    Copy-Item -LiteralPath $packaged -Destination $catalog

    $list = & $cli catalog list --dir $catalog
    if ($LASTEXITCODE -or 'Official source enabled' -cnotin $list) {
        throw 'Extracted catalog did not enable the official source'
    }
    & $cli catalog remove official --dir $catalog
    if ($LASTEXITCODE) { throw 'Could not remove the official catalog source' }
    $list = & $cli catalog list --dir $catalog
    if ($LASTEXITCODE -or 'Official source removed' -cnotin $list) {
        throw 'Reopening the catalog restored the removed official source'
    }

    $restoreArgs = @('catalog', 'restore', 'fps', '--dir', $catalog, '--from', $Install, '--to', $plugins)
    $restored = Join-Path $plugins 'fps.wasm'
    $PSNativeCommandUseErrorActionPreference = $false
    & $cli @restoreArgs 2> "$Report/catalog-removed-restore.log" | Out-Null
    $blocked = $LASTEXITCODE
    $PSNativeCommandUseErrorActionPreference = $true
    if (!$blocked -or (Test-Path -LiteralPath $restored)) {
        throw 'Catalog restore was not blocked while the official source was removed'
    }
    $official = Join-Path $Install 'official.json'
    $officialDigest = (Get-FileHash -LiteralPath $official).Hash.ToLowerInvariant()
    & $cli catalog add $official --dir $catalog --sha256 $officialDigest
    if ($LASTEXITCODE) { throw 'Could not explicitly add the pinned official source' }
    $list = & $cli catalog list --dir $catalog
    if ($LASTEXITCODE -or 'Official source enabled' -cnotin $list) {
        throw 'Reopening the catalog did not retain the added official source'
    }
    & $cli @restoreArgs
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $restored).Hash -ne
        (Get-FileHash -LiteralPath "$Install/plugins/fps.wasm").Hash) {
        throw 'Catalog restore differed from the pinned packaged FPS guest'
    }
    Set-Content -LiteralPath $restored -Encoding utf8NoBOM -Value 'Existing local file'
    $existingHash = (Get-FileHash -LiteralPath $restored).Hash
    $PSNativeCommandUseErrorActionPreference = $false
    & $cli @restoreArgs 2> "$Report/catalog-existing-restore.log" | Out-Null
    $blocked = $LASTEXITCODE
    $PSNativeCommandUseErrorActionPreference = $true
    if (!$blocked -or (Get-FileHash -LiteralPath $restored).Hash -ne $existingHash) {
        throw 'Catalog restore did not preserve an existing local file'
    }

    $community = Join-Path $Report 'local-demo-catalog.json'
    & $cli catalog create $community --id local.demo --revision 1 $FpsPackage
    if ($LASTEXITCODE) { throw 'Could not create the sample local community catalog' }
    $communityDigest = (Get-FileHash -LiteralPath $community).Hash.ToLowerInvariant()
    & $cli catalog add $community --dir $catalog --sha256 $communityDigest
    if ($LASTEXITCODE) { throw 'Could not add the pinned community catalog' }
    $packageDigest = (Get-FileHash -LiteralPath $FpsPackage).Hash.ToLowerInvariant()
    & $cli catalog install local.demo $FpsPackage --dir $catalog --library $library --sha256 $packageDigest
    if ($LASTEXITCODE) { throw 'Could not install the pinned catalog package' }
    $installed = Join-Path $library "kestrel-$packageDigest.kplugin"
    if ((Get-FileHash -LiteralPath $installed).Hash.ToLowerInvariant() -cne $packageDigest -or
        @(Get-ChildItem -LiteralPath $library -File).Count -ne 1) {
        throw 'Catalog install did not produce exactly the inert, pinned library package'
    }
    $packages = foreach ($candidate in '1.9.0', '1.10.0') {
        $candidateFile = Join-Path $Report "catalog-fps-$candidate.kplugin"
        & $cli package "$Install/plugins/fps.wasm" $candidateFile --id local.bundle-fps `
            --name 'Bundled FPS' --publisher 'Kestrel contributors' --version $candidate | Out-Null
        if ($LASTEXITCODE) { throw "Could not create catalog update fixture $candidate" }
        $candidateFile
    }
    $second = Join-Path $Report 'local-demo-catalog-revision-2.json'
    & $cli catalog create $second --id local.demo --revision 2 @packages
    if ($LASTEXITCODE) { throw 'Could not create the second community catalog revision' }
    $state = Join-Path $catalog 'catalog.json'
    $stateHash = (Get-FileHash -LiteralPath $state).Hash
    & $cli catalog diff $second --dir $catalog
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $state).Hash -ne $stateHash) {
        throw 'Catalog revision diff failed or changed the source state'
    }
    $secondDigest = (Get-FileHash -LiteralPath $second).Hash.ToLowerInvariant()
    & $cli catalog refresh $second --dir $catalog --sha256 $secondDigest
    if ($LASTEXITCODE) { throw 'Could not refresh to the pinned second catalog revision' }
    $refreshedHash = (Get-FileHash -LiteralPath $state).Hash
    $updates = & $cli catalog updates local.demo --dir $catalog --library $library
    if ($LASTEXITCODE -or !($updates -cmatch '^Candidate local\.bundle-fps 1\.10\.0(?:\s|$)') -or
        ($updates -cmatch '^Candidate local\.bundle-fps 1\.9\.0(?:\s|$)')) {
        throw 'Catalog updates did not select the highest available version numerically'
    }
    if ((Get-FileHash -LiteralPath $installed).Hash.ToLowerInvariant() -cne $packageDigest -or
        @(Get-ChildItem -LiteralPath $library -File).Count -ne 1 -or
        (Get-FileHash -LiteralPath $state).Hash -ne $refreshedHash) {
        throw 'Checking catalog updates changed the installed library or source state'
    }

    & $cli catalog remove local.demo --dir $catalog
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $installed).Hash.ToLowerInvariant() -cne $packageDigest -or
        (Get-FileHash -LiteralPath $packaged).Hash -ne $catalogHash) {
        throw 'Catalog removal changed the retained package or original extracted catalog'
    }
}

function Test-InstallLockdown([string] $Install, [string] $Report, [string] $FpsPackage) {
    $copy = (New-Item -ItemType Directory -Path "$Report/lockdown install").FullName
    $cli = Join-Path $copy 'kestrel.exe'
    $studio = Join-Path $copy 'kestrel-studio.exe'
    $marker = Join-Path $copy 'kestrel-lockdown.json'
    $sources = (New-Item -ItemType Directory -Path "$copy/sources").FullName
    $plugins = (New-Item -ItemType Directory -Path "$copy/plugins").FullName
    $data = (New-Item -ItemType Directory -Path "$Report/lockdown profile override").FullName
    $store = Join-Path $data 'profiles.json'
    $installedChecks = @('data/profiles.json', 'official.json', 'sources/catalog.json',
        'plugins/fps.wasm', 'plugins/keystrokes.wasm')
    $installedHashes = @{}
    foreach ($file in $installedChecks) {
        $installedHashes[$file] = (Get-FileHash -LiteralPath "$Install/$file").Hash
    }

    Copy-Item -LiteralPath "$Install/kestrel.exe", "$Install/kestrel-studio.exe", "$Install/official.json" -Destination $copy
    Copy-Item -LiteralPath "$Install/sources/catalog.json" -Destination $sources
    Copy-Item -LiteralPath "$Install/plugins/fps.wasm", "$Install/plugins/keystrokes.wasm" -Destination $plugins
    Copy-Item -LiteralPath "$Install/data/profiles.json" -Destination $store
    $storeHash = (Get-FileHash -LiteralPath $store).Hash
    $status = & $cli lockdown status
    if ($LASTEXITCODE -or 'Lockdown off' -cnotin $status) { throw 'Fresh copied install should start unlocked' }
    $normal = Join-Path $Report 'lockdown-normal.png'
    & $studio --data $data --capture $normal
    if ($LASTEXITCODE) { throw 'Lockdown smoke baseline capture failed' }
    $normalHash = (Get-FileHash -LiteralPath $normal).Hash

    $activation = & $cli lockdown
    $generation = @($activation | Select-String -CaseSensitive '^Lockdown generation ([0-9]+)$')
    if ($LASTEXITCODE -or $generation.Count -ne 1 -or !(Test-Path -LiteralPath $marker -PathType Leaf)) {
        throw 'Lockdown did not create the install-local marker and report its generation'
    }
    $number = $generation[0].Matches[0].Groups[1].Value
    $status = & $cli lockdown status
    if ($LASTEXITCODE -or 'Lockdown active' -cnotin $status) { throw 'Lockdown status was not retained' }

    $locked = Join-Path $Report 'lockdown-recovery.png'
    & $studio --data $data --capture $locked
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $locked).Hash -eq $normalHash) {
        throw 'Locked Studio capture did not open a distinct trusted editor'
    }
    $lockedHash = (Get-FileHash -LiteralPath $locked).Hash

    $digest = (Get-FileHash -LiteralPath $FpsPackage).Hash.ToLowerInvariant()
    $denied = Join-Path $Report 'lockdown-denied-fps.png'
    $wrongGeneration = ([uint64] $number + 1).ToString()
    $PSNativeCommandUseErrorActionPreference = $false
    & $studio --data $data --capture $denied --fps-plugin $FpsPackage --sha256 $digest `
        2> "$Report/lockdown-denied-fps.log" | Out-Null
    $guestRejected = $LASTEXITCODE
    & $cli lockdown release --generation $wrongGeneration --confirm RESUME `
        2> "$Report/lockdown-wrong-generation.log" | Out-Null
    $generationRejected = $LASTEXITCODE
    $PSNativeCommandUseErrorActionPreference = $true
    if (!$guestRejected -or (Test-Path -LiteralPath $denied) -or !$generationRejected) {
        throw 'Lockdown allowed a guest approval or accepted an incorrect release generation'
    }

    & $cli catalog remove official --dir $sources
    if ($LASTEXITCODE) { throw 'Lockdown should allow removing the official source' }
    $official = Join-Path $copy 'official.json'
    $officialDigest = (Get-FileHash -LiteralPath $official).Hash.ToLowerInvariant()
    $removedHash = (Get-FileHash -LiteralPath "$sources/catalog.json").Hash
    $PSNativeCommandUseErrorActionPreference = $false
    & $cli catalog add $official --dir $sources --sha256 $officialDigest `
        2> "$Report/lockdown-denied-source.log" | Out-Null
    $addRejected = $LASTEXITCODE
    $PSNativeCommandUseErrorActionPreference = $true
    $list = & $cli catalog list --dir $sources
    if (!$addRejected -or $LASTEXITCODE -or 'Official source removed' -cnotin $list -or
        (Get-FileHash -LiteralPath "$sources/catalog.json").Hash -ne $removedHash) {
        throw 'Lockdown allowed adding a source or restored the removed official catalog'
    }

    $bare = (New-Item -ItemType Directory -Path "$Report/lockdown bare install").FullName
    Copy-Item -LiteralPath $studio, $marker -Destination $bare
    $missingGuests = Join-Path $Report 'lockdown-missing-guests.png'
    & "$bare/kestrel-studio.exe" --data $data --capture $missingGuests
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $missingGuests).Hash -ne $lockedHash) {
        throw 'Trusted editor capture depended on the presence of bundled guests during lockdown'
    }
    if ((Get-FileHash -LiteralPath $store).Hash -ne $storeHash -or
        (Test-Path -LiteralPath "$copy/data") -or (Test-Path -LiteralPath "$bare/data")) {
        throw 'Locked Studio created default profiles or modified the supplied profile override'
    }

    & $cli lockdown release --generation $number --confirm RESUME
    if ($LASTEXITCODE) { throw 'Could not release lockdown with the current generation' }
    $status = & $cli lockdown status
    if ($LASTEXITCODE -or 'Lockdown off' -cnotin $status) { throw 'Lockdown did not release' }
    $released = Join-Path $Report 'lockdown-released.png'
    & $studio --data $data --capture $released
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $released).Hash -ne $normalHash -or
        (Get-FileHash -LiteralPath $store).Hash -ne $storeHash) {
        throw 'Released capture did not return to the unchanged regular HUD'
    }
    $list = & $cli catalog list --dir $sources
    if ($LASTEXITCODE -or 'Official source removed' -cnotin $list -or
        (Get-FileHash -LiteralPath "$sources/catalog.json").Hash -ne $removedHash) {
        throw 'Lockdown release reseeded or changed the removed source'
    }
    foreach ($file in 'plugins/fps.wasm', 'plugins/keystrokes.wasm', 'official.json') {
        if ((Get-FileHash -LiteralPath "$copy/$file").Hash -ne $installedHashes[$file]) {
            throw "Lockdown changed the copied file $file"
        }
    }
    foreach ($file in $installedChecks) {
        if ((Get-FileHash -LiteralPath "$Install/$file").Hash -ne $installedHashes[$file]) {
            throw "Lockdown smoke changed the original install file $file"
        }
    }
    if (Test-Path -LiteralPath "$Install/kestrel-lockdown.json") {
        throw 'Lockdown smoke created a marker beside the original executables'
    }
}

function Invoke-OfflineClientCheck([string] $Install, [string] $Work, [string[]] $Flags, [int] $Timeout) {
    $start = [Diagnostics.ProcessStartInfo]::new((Join-Path $Install 'kestrel-client.exe'))
    $start.WorkingDirectory = $Work
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    foreach ($flag in $Flags) { $start.ArgumentList.Add($flag) }
    $process = [Diagnostics.Process]::Start($start)
    try {
        $process.StandardInput.Close()
        $output = $process.StandardOutput.ReadToEndAsync()
        $diagnostics = $process.StandardError.ReadToEndAsync()
        if (!$process.WaitForExit($Timeout)) { throw "Native client $($Flags[0]) timed out" }
        if ($process.ExitCode -ne 0 -or ($Flags[0] -eq '--help' -and $diagnostics.Result)) {
            throw "Native client $($Flags[0]) failed"
        }
        if ((Get-ChildItem -LiteralPath $start.WorkingDirectory -Force) -or (Test-Path -LiteralPath "$Install/data")) {
            throw 'Native client created unexpected local files or profile data'
        }
        $output.Result
    } finally {
        try {
            if (!$process.HasExited) { $process.Kill($true) }
        } finally { $process.Dispose() }
    }
}

function Test-OfflineClient([string] $Install, [string] $Report) {
    # Keep both invocations away from the checkout and its private reference.
    $work = (New-Item -ItemType Directory -Path "$Report/client work").FullName
    $usage = Invoke-OfflineClientCheck $Install $work @('--help') 10000
    if (!$usage -or $usage -cnotmatch '\bkestrel-client\b') { throw 'Unexpected native client help response' }
    $shot = Join-Path $Report 'client-sample.png'
    if (Test-Path -LiteralPath $shot) { throw 'Sample capture requires a fresh output path' }
    Invoke-OfflineClientCheck $Install $work @('--sample', '--capture', $shot, '--at-ms', '0') 60000 | Out-Null
    # Check the original IHDR depth and color type before any decoder conversion.
    $header = Get-Content -LiteralPath $shot -AsByteStream -TotalCount 26
    if ($header.Count -ne 26 -or $header[24] -ne 8 -or $header[25] -ne 6) {
        throw 'Expected a native client RGBA8 capture'
    }
    $image = [Drawing.Bitmap]::FromFile($shot)
    try {
        if ($image.RawFormat.Guid -ne [Drawing.Imaging.ImageFormat]::Png.Guid -or
            $image.Width -ne 1280 -or $image.Height -ne 720) {
            throw 'Expected a 1280 by 720 PNG from the native client sample'
        }
    } finally { $image.Dispose() }
    # Exercise local persistence on a private copy. The original extraction
    # must still start as Guest without any account or profile data.
    $private = (New-Item -ItemType Directory -Path "$Report/offline players").FullName
    Copy-Item -LiteralPath "$Install/kestrel-client.exe" -Destination $private
    $guest = Invoke-OfflineClientCheck $private $work @('accounts', 'list') 10000
    if ($guest -cnotmatch '\* Guest\s' -or (Test-Path -LiteralPath "$private/offline-accounts.json")) {
        throw 'Guest selection must be read-only on a fresh installation'
    }
    Invoke-OfflineClientCheck $private $work @('accounts', 'add', 'Birch') 10000 | Out-Null
    Invoke-OfflineClientCheck $private $work @('accounts', 'fov', '80') 10000 | Out-Null
    $players = Invoke-OfflineClientCheck $private $work @('accounts', 'list') 10000
    if ($players -cnotmatch '\* Birch\s+FOV 80') { throw 'Offline player preferences did not persist' }
    $wide = Join-Path $Report 'client-wide.png'
    Invoke-OfflineClientCheck $private $work @('--sample', '--capture', $wide) 60000 | Out-Null
    if ((Get-FileHash $wide).Hash -eq (Get-FileHash $shot).Hash) { throw 'Offline FOV did not change the sample' }
    $temporary = Join-Path $Report 'client-temporary-guest.png'
    Invoke-OfflineClientCheck $private $work @('--sample', '--guest', '--capture', $temporary) 60000 | Out-Null
    if ((Get-FileHash $temporary).Hash -ne (Get-FileHash $shot).Hash -or
        (Invoke-OfflineClientCheck $private $work @('accounts', 'list') 10000) -cne $players) {
        throw 'Temporary Guest must use the original view and retain the saved selection'
    }
    Invoke-OfflineClientCheck $private $work @('accounts', 'remove', 'Birch') 10000 | Out-Null
    if ((Invoke-OfflineClientCheck $private $work @('accounts', 'list') 10000) -cne $guest) {
        throw 'Offline player removal did not restore Guest'
    }
    # This roster is a disposable fixture in the private extraction.
    $roster = Join-Path $private 'offline-accounts.json'
    Set-Content -LiteralPath $roster -Value '{' -NoNewline -Encoding utf8NoBOM
    $recovery = Join-Path $Report 'client-recovery.png'
    Invoke-OfflineClientCheck $private $work @('--sample', '--guest', '--capture', $recovery) 60000 | Out-Null
    if ((Get-FileHash $recovery).Hash -ne (Get-FileHash $shot).Hash -or
        (Get-Content -LiteralPath $roster -Raw) -cne '{') {
        throw 'Guest recovery changed the damaged player file or rendered the wrong view'
    }
}

function Test-PortableInstall([string] $Install, [string] $Report, [string] $Version) {
    $exe = Join-Path $Install 'kestrel-studio.exe'
    $cli = Join-Path $Install 'kestrel.exe'
    $profile = Join-Path $Install 'data/profiles.json'
    if (Test-Path -LiteralPath "$Install/data") { throw 'Unexpected packaged data' }
    Test-OfflineClient $Install $Report
    # Synthetic CPU timings exercise the standalone reader without a desktop session.
    $sample = Join-Path $Report 'timing fixture.json'
    Set-Content -LiteralPath $sample -Encoding utf8NoBOM -Value @'
{"schema":"kestrel.studio.cpu.v1","clean_exit":true,"total_presents":1,
"evicted_frames":0,"discarded_inputs":0,"invalid_frames":0,"frames":[
{"present":1,"acquire_ns":25000,"draw_ns":45000,"submit_ns":10000,"present_ns":5000,
"inputs":2,"handlers_ns":20000,"first_input_to_submit_ns":125000,"last_input_to_submit_ns":95000}]}
'@
    $summary = & $cli timings $sample
    if ($LASTEXITCODE -or
        'First input to submit return | 1 samples | 0.125000 / 0.125000 / 0.125000' -cnotin $summary -or
        'Last input to submit return | 1 samples | 0.095000 / 0.095000 / 0.095000' -cnotin $summary) {
        throw 'Could not reproduce the synthetic callback timings'
    }
    $hostSample = Join-Path $Report 'host timing fixture.json'
    Set-Content -LiteralPath $hostSample -Encoding utf8NoBOM -Value @'
{"schema":"kestrel.host.cpu.v1","source":"offscreen","clean_exit":true,"total_frames":2,
"invalid_frames":0,"evicted_frames":0,"discarded_inputs":0,"pauses":0,"frames":[
{"sequence":1,"interval_ns":null,"acquire_ns":1000,"simulate_ns":1000,"draw_ns":1000,"submit_ns":1000,
"finish_ns":1000,"ticks":0,"immediate":{"count":1,"handlers_ns":1000,"first_to_submit_ns":5000,"last_to_submit_ns":5000},"tick":null},
{"sequence":2,"interval_ns":20000,"acquire_ns":1000,"simulate_ns":1000,"draw_ns":1000,"submit_ns":1000,
"finish_ns":1000,"ticks":1,"immediate":null,"tick":{"count":1,"handlers_ns":1000,"first_to_submit_ns":26000,"last_to_submit_ns":26000}}]}
'@
    $summary = & $cli timings $hostSample
    if ($LASTEXITCODE -or
        'Source offscreen. Exit clean. Retained frames 2 of 2.' -cnotin $summary -or
        'First immediate input to submit return | 1 samples | 0.005000 / 0.005000 / 0.005000' -cnotin $summary -or
        'First tick input to submit return | 1 samples | 0.026000 / 0.026000 / 0.026000' -cnotin $summary) {
        throw 'Host timing reader lost a deferred input'
    }
    if (Test-Path -LiteralPath "$Install/data") { throw 'Reading timings created profile data' }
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
    Test-SourceCatalog $Install $Report $fpsPackage
    Test-InstallLockdown $Install $Report $fpsPackage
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
    $keysPath = Join-Path $keysOnly.FullName 'keystrokes.wasm'
    $keysHash = (Get-FileHash -LiteralPath $keysPath).Hash
    & $exe --plugins $keysOnly.FullName --capture "$Report/keys-only.png"
    if ($LASTEXITCODE) { throw 'Keystrokes-only capture failed' }
    & $exe --plugins $keysOnly.FullName --fps-plugin $fpsPackage --sha256 $packageHash `
        --capture "$Report/selected-fps.png"
    if ($LASTEXITCODE) { throw 'Selected FPS package capture failed' }

    & $cli plugin install $fpsPackage --dir $keysOnly.FullName --sha256 $packageHash
    if ($LASTEXITCODE) { throw 'Extracted CLI plugin install failed' }
    $managedName = "kestrel-$packageHash.kplugin"
    $managed = Join-Path $keysOnly.FullName $managedName
    $libraryFiles = @(Get-ChildItem -LiteralPath $keysOnly.FullName -Force)
    if ($libraryFiles.Count -ne 2 -or $managedName -cnotin $libraryFiles.Name -or
        (Get-FileHash -LiteralPath $managed).Hash.ToLowerInvariant() -cne $packageHash) {
        throw 'Plugin install did not copy the exact package under its managed digest name'
    }
    $listed = & $cli plugin list --dir $keysOnly.FullName
    if ($LASTEXITCODE) { throw 'Extracted CLI plugin list failed' }
    $listing = $listed -join "`n"
    if (!$listing.Contains('local.bundle-fps') -or !$listing.Contains($Version) -or
        !$listing.Contains($packageHash)) {
        throw 'Plugin list did not report the installed package ID, version and digest'
    }
    $keysOnlyHash = (Get-FileHash -LiteralPath "$Report/keys-only.png").Hash
    & $exe --plugins $keysOnly.FullName --capture "$Report/library-inert.png"
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath "$Report/library-inert.png").Hash -ne $keysOnlyHash) {
        throw 'Installing the managed package changed the frame without explicit activation'
    }
    & $exe --plugins $keysOnly.FullName --allow-installed-fps $packageHash `
        --capture "$Report/library-active.png"
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath "$Report/library-active.png").Hash -ne
        (Get-FileHash -LiteralPath "$Report/selected-fps.png").Hash) {
        throw 'Managed and standalone activation produced different frames'
    }
    & $exe --plugins $keysOnly.FullName --capture "$Report/library-reopened.png"
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath "$Report/library-reopened.png").Hash -ne $keysOnlyHash) {
        throw 'The FPS permission persisted across launches'
    }
    & $cli plugin remove $packageHash --dir $keysOnly.FullName
    if ($LASTEXITCODE -or (Test-Path -LiteralPath $managed) -or
        (Get-FileHash -LiteralPath $fpsPackage).Hash.ToLowerInvariant() -cne $packageHash -or
        (Get-FileHash -LiteralPath $keysPath).Hash -ne $keysHash) {
        throw 'Plugin removal did not remove only the managed copy'
    }
    Test-PluginDeveloperWorkflow $Install $Report $keysOnly.FullName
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
    Test-PortableProfileExchange $Install $Report
    Test-ThemeExchange $Install $Report
    Test-ProfileRecovery $Install $Report
    foreach ($shot in 'first', 'compact', 'no-plugins', 'keys-only', 'selected-fps', 'imported-style',
        'library-inert', 'library-active', 'developed-fps', 'developed-inert') {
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
        $binaries = [ordered]@{
            'kestrel-studio' = 'kestrel-studio'
            'kestrel' = 'kestrel-runtime'
            'kestrel-shaders' = 'kestrel-studio'
            'kestrel-client' = 'kestrel-client'
        }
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
    $sources = (New-Item -ItemType Directory -Path "$package/sources").FullName
    & "$package/kestrel.exe" catalog init --dir $sources
    if ($LASTEXITCODE -or !(Test-Path -LiteralPath "$sources/catalog.json" -PathType Leaf)) {
        throw 'Could not initialize the bundled source catalog'
    }
    $catalogLock = Join-Path $sources 'catalog.lock'
    if (Test-Path -LiteralPath $catalogLock -PathType Leaf) {
        throw 'Catalog initialization left a lock file in the distribution'
    }
    $deps = @($meta.packages | Where-Object { $_.id -in $external })
    if (!$deps.Count -or $deps.Count -ne $external.Count) { throw 'Unidentified Cargo dependencies' }
    & "$PSScriptRoot/notices.ps1" -Packages $deps -Output $package
    Copy-Item -LiteralPath "$PSScriptRoot/README.md" -Destination $package
    Copy-Item -LiteralPath 'crates/scene/src/shader/daylight.json' -Destination $package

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
        executables = @($binaries.Keys | ForEach-Object { "$_.exe" })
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
    Test-ShaderPreviews $install $report
    "$((Get-FileHash -LiteralPath $zip).Hash)  $name.zip" | Set-Content "$zip.sha256" -PassThru
    Write-Host "Passed fresh extraction, native client help and sample capture, guest validation, FPS packaging and development, offline captures, profile checks and HUD theme exchange."
    Write-Host "Run  & '$(Join-Path $package 'kestrel-studio.exe')'"
} finally { Pop-Location }
