# Collect the license files of every Rust crate in the Windows build into one
# text file, to ship next to the .exe.
#
#   powershell -ExecutionPolicy Bypass -File scripts/third-party-licenses.ps1 out.txt
param([string]$Out = "THIRD-PARTY-LICENSES.txt")

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

$json = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc `
    --manifest-path (Join-Path $root "Cargo.toml")
if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed" }
$metadata = ($json -join "`n") | ConvertFrom-Json

$text = New-Object System.Text.StringBuilder
[void]$text.AppendLine("Third-party software in Quick Share for Windows")
[void]$text.AppendLine("")

# Only other people's crates: ours have no source
foreach ($crate in $metadata.packages | Where-Object { $_.source } | Sort-Object name, version) {
    [void]$text.AppendLine(("=" * 78))
    [void]$text.AppendLine("$($crate.name) $($crate.version)")
    [void]$text.AppendLine("License: $($crate.license)")
    if ($crate.repository) { [void]$text.AppendLine("Source:  $($crate.repository)") }
    [void]$text.AppendLine("")

    $folder = Split-Path -Parent $crate.manifest_path
    $files = Get-ChildItem -LiteralPath $folder -File |
        Where-Object { $_.Name -match '^(LICEN[CS]E|COPYING|NOTICE|UNLICENSE)' } |
        Sort-Object Name
    foreach ($file in $files) {
        [void]$text.AppendLine("--- $($file.Name) ---")
        [void]$text.AppendLine((Get-Content -LiteralPath $file.FullName -Raw -Encoding UTF8))
    }
}

$target = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
[System.IO.File]::WriteAllText($target, $text.ToString())
Write-Host "Wrote $target"
