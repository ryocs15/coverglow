# Everything for a release: tests, dist\Coverglow.exe with the real data folder, dist\CoverglowSetup.exe.
# Stops at the first failure. Publishes nothing.
#     powershell -ExecutionPolicy Bypass -File rust\tools\release.ps1
param([switch]$SkipTests) # only right after they passed
$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot)
$iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
function Invoke-Step([string]$what, [scriptblock]$step) {
    "== $what"
    & $step
    if ($LASTEXITCODE) { throw "$what failed" }
}

Push-Location "$root\rust" # cargo reads .cargo\config.toml from here
try {
    if (-not $SkipTests) {
        Invoke-Step 'clippy' { cargo clippy --quiet --all-targets --locked '--' -D warnings }
        Invoke-Step 'tests' { cargo test --quiet --locked }
    }
    Invoke-Step 'build' { cargo build --quiet --release --locked --features real-data }
} finally { Pop-Location }

# the next dev build replaces target\release\Coverglow.exe, so the setup is made from a copy
$exe = "$root\dist\Coverglow.exe"
New-Item -ItemType Directory -Force "$root\dist" | Out-Null
Copy-Item "$root\rust\target\release\Coverglow.exe" $exe -Force

'== checks'
$text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($exe))
if (-not $text.Contains('Local\Coverglow') -or $text.Contains('Coverglow-dev')) { throw 'this is a dev build' }
if ($text -match '(?i)vcruntime\d+\.dll') { throw 'it needs the Visual C++ runtime, which many PCs lack' }
$version = (Select-String "$root\rust\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
if ((Get-Item $exe).VersionInfo.ProductVersion -ne $version) { throw "the exe isn't version $version" }
Add-Type -AssemblyName System.Drawing
if (-not [Drawing.Icon]::ExtractAssociatedIcon($exe)) { throw 'no icon' }

Invoke-Step 'installer' { & $iscc /Q "$root\Coverglow.iss" }
$setup = Get-Item "$root\dist\CoverglowSetup.exe"
"version $version"
"exe     $((Get-Item $exe).Length) bytes"
"setup   $($setup.Length) bytes, sha256 $((Get-FileHash $setup).Hash.ToLower())"
'RELEASE FILES READY'
