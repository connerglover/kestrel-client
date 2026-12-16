# Build only the two trusted, reviewed examples. Never use this to build a downloaded repository.
[CmdletBinding()]
param([string] $Sysroot, [string] $Output)
$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
if (!$Output) { $Output = Join-Path $project 'out/plugins' }
New-Item -ItemType Directory -Force -Path $Output | Out-Null
$flags = @('--target','wasm32-unknown-unknown','--edition','2024','-C','panic=abort','-C','opt-level=s','-C','strip=symbols')
if ($Sysroot) { $flags += @('--sysroot',(Resolve-Path -LiteralPath $Sysroot).Path) }
$lib = Join-Path $Output 'libkestrel_sdk.rlib'
rustc @flags --crate-type rlib --crate-name kestrel_sdk (Join-Path $project 'crates/sdk/src/lib.rs') -o $lib
if ($LASTEXITCODE) { throw 'SDK build failed. Install the matching wasm32-unknown-unknown Rust std component.' }
foreach ($id in @('fps','keystrokes')) {
    $file = Join-Path $Output "$id.wasm"
    rustc @flags --crate-type cdylib --extern "kestrel_sdk=$lib" -C 'link-arg=--max-memory=8388608' (Join-Path $project "plugins/$id.rs") -o $file
    if ($LASTEXITCODE) { throw "Build failed for $id" }
    Get-FileHash -LiteralPath $file
}
