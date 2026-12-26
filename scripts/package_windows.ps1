param(
    [string]$Version = "1.0.0",
    [string]$OutDir = "dist\LaternaMagica-win64"
)

$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# Ensure Cargo & WinLibs MinGW are available on PATH
$mingwBin = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Recurse -Filter "dlltool.exe" -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty DirectoryName
if ($mingwBin) {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$mingwBin;$env:PATH"
} else {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
}

Write-Host "=== Building release binaries (v$Version) ==="
cargo build --release -p spektrafilm-gui --bin LaternaMagica
if ($LASTEXITCODE -ne 0) { throw "Release build of LaternaMagica failed ($LASTEXITCODE)" }

cargo build --release -p spektrafilm-cli --bin spektrafilm
if ($LASTEXITCODE -ne 0) { throw "Release build of spektrafilm CLI failed ($LASTEXITCODE)" }

cargo build --release --features precision-f64 -p spektrafilm-cli --bin spektrafilm-f64
if ($LASTEXITCODE -ne 0) { throw "Release build of spektrafilm-f64 failed ($LASTEXITCODE)" }

Write-Host "=== Assembling portable bundle: $OutDir ==="
if (Test-Path $OutDir) { Remove-Item -Recurse -Force $OutDir }
New-Item -ItemType Directory -Force -Path $OutDir, "$OutDir\user\presets", "$OutDir\user\luts" | Out-Null

Copy-Item "target\release\LaternaMagica.exe" "$OutDir\LaternaMagica.exe" -Force
Copy-Item "target\release\spektrafilm.exe" "$OutDir\spektrafilm-cli.exe" -Force
Copy-Item "target\release\spektrafilm-f64.exe" "$OutDir\spektrafilm-f64.exe" -Force
Copy-Item "data" "$OutDir\data" -Recurse -Force
Copy-Item "LICENSE" "$OutDir\LICENSE.txt" -Force
Copy-Item "data\license\SPEKTRAFILM_LICENSE.txt" "$OutDir\SPEKTRAFILM_LICENSE.txt" -Force
Copy-Item "data\license\FOTUFILM_LICENSE.txt" "$OutDir\FOTUFILM_LICENSE.txt" -Force
Copy-Item "data\license\NEGS_PROFILES_CHANGELOG.txt" "$OutDir\NEGS_PROFILES_CHANGELOG.txt" -Force
Copy-Item "docs\MCP_AGENT_SETUP.md" "$OutDir\README_MCP_AGENT.md" -Force

# Copy MinGW runtime DLLs if dynamically linked (keeps bundle 100% portable on any Windows PC)
if ($mingwBin) {
    foreach ($dll in @("libwinpthread-1.dll", "libgcc_s_seh-1.dll", "libstdc++-6.dll")) {
        $srcDll = Join-Path $mingwBin $dll
        if (Test-Path $srcDll) {
            Copy-Item $srcDll (Join-Path $OutDir $dll) -Force
        }
    }
}

Write-Host "=== Creating release ZIP: dist\LaternaMagica-v$Version-win64-portable.zip ==="
$stageParent = Join-Path "dist" "_stage_win64"
$stageFolder = Join-Path $stageParent "LaternaMagica-v$Version-win64"
if (Test-Path $stageParent) { Remove-Item -Recurse -Force $stageParent }
New-Item -ItemType Directory -Force -Path $stageParent | Out-Null
Copy-Item $OutDir $stageFolder -Recurse -Force

$zipPath = Join-Path "dist" "LaternaMagica-v$Version-win64-portable.zip"
if (Test-Path $zipPath) { Remove-Item -Force $zipPath }
Compress-Archive -Path $stageFolder -DestinationPath $zipPath -CompressionLevel Optimal -Force
Remove-Item -Recurse -Force $stageParent

Write-Host "=== Bundle contents ==="
Get-ChildItem $OutDir | Select-Object Name, Length | Format-Table -AutoSize
Write-Host "DONE: Portable Windows package created at $((Resolve-Path $OutDir).Path)"
Write-Host "DONE: Release ZIP created at $((Resolve-Path $zipPath).Path)"
