# SPDX-License-Identifier: GPL-3.0-only
# Only called for a trusted local build. The Cargo output identifies the packages
# actually built, including build scripts and proc macros, without dev/test crates.
param($Packages, [string] $Output)
$ErrorActionPreference = 'Stop'
$licenses = New-Item -ItemType Directory -Path "$Output/LICENSES"
Copy-Item LICENSES/*.txt -Destination $licenses
Copy-Item -LiteralPath archive/prototypes/OFL.txt -Destination "$licenses/Manrope-OFL.txt"
$rust = Join-Path (rustc --print sysroot) 'share/doc/rust'
Copy-Item -LiteralPath "$rust/COPYRIGHT-library.html" -Destination $licenses
Copy-Item -LiteralPath "$rust/licenses/MIT.txt" -Destination "$licenses/Rust-MIT.txt"

# These particular published archives omit a top-level license file and
# permit Apache-2.0. Require fresh review when changing those versions.
$apache = @(
    'profiling@1.0.18', 'spirv@0.4.0+sdk-1.4.341.0', 'wasmparser@0.228.0',
    'wasmi@2.0.6', 'wasmi_collections@2.0.6', 'wasmi_core@2.0.6', 'wasmi_ir@2.0.6'
)
$notices = foreach ($pkg in ($Packages | Sort-Object id)) {
    $name = "$($pkg.name)@$($pkg.version)"
    if (!$pkg.license) { throw "Missing license for $name" }
    "===== $name  ($($pkg.license)) ====="
    "https://crates.io/crates/$($pkg.name)/$($pkg.version)"
    $pkg.authors -join ', '
    $files = Get-ChildItem -LiteralPath (Split-Path $pkg.manifest_path) -File |
        Where-Object Name -Match '^(UNLICENSE|LICEN[CS]E|COPYING|NOTICE|COPYRIGHT)' |
        Sort-Object Name
    if (!$files) {
        if ($name -notin $apache) { throw "Review missing notices for $name" }
        'Apache License, Version 2.0. See LICENSES/Apache-2.0.txt.'
        if ($pkg.name -eq 'wasmparser') {
            'Copyright 2017, 2018, 2019, 2020, 2024 Mozilla Foundation'
        }
    }
    foreach ($file in $files) {
        "--- $($file.Name) ---"
        Get-Content -LiteralPath $file.FullName -Raw -Encoding utf8
    }
    ''
}
$notices | Set-Content -LiteralPath "$Output/THIRD-PARTY.txt" -Encoding utf8
