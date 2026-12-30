# Builds Clipper and its installer: target\installer\Clipper-<version>-setup.exe
# Needs NSIS 3 (winget install NSIS.NSIS).
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

$makensis = @(
    (Get-Command makensis -ErrorAction SilentlyContinue).Source
    "${env:ProgramFiles(x86)}\NSIS\makensis.exe"
    "$env:ProgramFiles\NSIS\makensis.exe"
    "$env:LOCALAPPDATA\tauri\NSIS\makensis.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $makensis) { throw 'NSIS not found. Install it with: winget install NSIS.NSIS' }

# Rust stores source paths in the program for error messages. Shorten them so they don't
# reveal the Windows user name. This replaces the flags in .cargo\config.toml, so repeat those.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-Ctarget-feature=+crt-static'
    "--remap-path-prefix=$env:USERPROFILE=~"
    "--remap-path-prefix=$cargoHome=cargo"
    "--remap-path-prefix=$root=clipper"
) -join [char]0x1f

cargo build --release --locked --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE) { throw 'The build failed.' }

$version = [regex]::Match((Get-Content "$root\Cargo.toml" -Raw), '(?m)^version = "(.+?)"').Groups[1].Value
$output = "$root\target\installer\Clipper-$version-setup.exe"
New-Item -ItemType Directory -Force (Split-Path $output) | Out-Null
& $makensis /V2 "/DVERSION=$version" "/DEXE=$root\target\release\clipper.exe" "/DOUT=$output" "$PSScriptRoot\clipper.nsi"
if ($LASTEXITCODE) { throw 'Building the installer failed.' }
Write-Output $output
