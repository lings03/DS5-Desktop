#Requires -Version 7
# Packs a release build into dist-installer: the installer and the portable exe.
param(
    [string]$Exe = "$PSScriptRoot/../target/release/ds5dongle-desktop.exe",
    [string]$MakeNsis
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

if ((Get-Content -Raw "$root/Cargo.toml") -notmatch '(?m)^version = "(\d+\.\d+\.\d+)"') { throw 'No x.y.z version in Cargo.toml' }
$version = $Matches[1]

# A stale exe under a new version number would offer itself the same update forever.
$Exe = (Resolve-Path $Exe).Path
$built = (Get-Item $Exe).VersionInfo.ProductVersion
if ($built -ne $version) { throw "$Exe is version '$built', Cargo.toml says $version" }

if (-not $MakeNsis) {
    $MakeNsis = @(
        (Get-Command makensis -ErrorAction Ignore).Source
        "${env:ProgramFiles(x86)}\NSIS\makensis.exe"
        "$env:LOCALAPPDATA\tauri\NSIS\makensis.exe"
    ) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    if (-not $MakeNsis) { throw 'makensis not found. Install NSIS 3 or pass -MakeNsis' }
}

$out = (New-Item -ItemType Directory -Force "$root/dist-installer").FullName
$name = "$out\DS5-Dongle_${version}_x64"
& $MakeNsis /V2 /WX "/DVERSION=$version" "/DEXE=$Exe" "/DOUT=$name-setup.exe" "$PSScriptRoot\ds5-dongle.nsi"
if ($LASTEXITCODE) { throw "makensis failed with exit code $LASTEXITCODE" }
Copy-Item $Exe "$name-portable.exe"
Get-Item "$name-*.exe" | Format-Table Name, Length
