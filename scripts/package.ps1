# Build the release downloads into dist/: the setup program, the portable zip
# and a SHA-256 file for each. Needs Inno Setup 6 or later.
#
#   powershell -ExecutionPolicy Bypass -File scripts/package.ps1

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Select-String -Path app/Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value

$iscc = @("$env:LOCALAPPDATA\Programs", ${env:ProgramFiles(x86)}, $env:ProgramFiles) |
    ForEach-Object { Get-Item "$_\Inno Setup *\ISCC.exe" -ErrorAction SilentlyContinue } |
    Select-Object -First 1
if (-not $iscc) { throw "Inno Setup isn't installed: winget install JRSoftware.InnoSetup" }

cargo build --release --locked -p quickshare
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

if (Test-Path dist) { Remove-Item dist -Recurse -Force }
New-Item -ItemType Directory dist | Out-Null
& "$PSScriptRoot/third-party-licenses.ps1" dist/THIRD-PARTY-LICENSES.txt

& $iscc.FullName /Qp "/DVersion=$version" installer\quickshare.iss
if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed" }

$name = "QuickShare-v$version-windows-x64"
New-Item -ItemType Directory "dist/$name" | Out-Null
Copy-Item target/release/quickshare.exe, LICENSE, NOTICE.md, README.md, dist/THIRD-PARTY-LICENSES.txt "dist/$name"
Compress-Archive -Path "dist/$name" -DestinationPath "dist/$name.zip"

foreach ($file in "$name-setup.exe", "$name.zip") {
    $hash = (Get-FileHash "dist/$file" -Algorithm SHA256).Hash.ToLower()
    "$hash  $file" | Out-File -Encoding ascii "dist/$file.sha256"
    Write-Host "dist/$file"
}
