# Makes out/Miditar.exe, with the plugin inside it. The release on GitHub is made by this same script.
param([int]$Build = [int](git rev-list --count HEAD))
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PSScriptRoot 'target' }
New-Item -ItemType Directory -Force out | Out-Null
$env:MIDITAR_BUILD = "$Build"
$env:MIDITAR_PLUGIN = ''
cargo build --release --locked --lib
if ($LASTEXITCODE) { exit 1 }
Copy-Item -Force "$target/release/miditar.dll" out/Miditar.vst3
$env:MIDITAR_PLUGIN = Join-Path $PSScriptRoot 'out/Miditar.vst3'
cargo build --release --locked --bin miditar-app
if ($LASTEXITCODE) { exit 1 }
Copy-Item -Force "$target/release/miditar-app.exe" out/Miditar.exe
Get-Item out/Miditar.exe, out/Miditar.vst3 | Format-Table Name, Length
"Build $Build"
