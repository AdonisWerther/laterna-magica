param(
    [string]$Version = "1.2.0",
    [string]$OutDir = "dist\LaternaMagica-win64",
    [string]$FfmpegDir = "",
    [ValidateSet("tauri", "egui")]
    [string]$Ui = "tauri",
    [switch]$SkipFfmpegBundle
)

$ErrorActionPreference = 'Continue'
$ProgressPreference = 'SilentlyContinue'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# Ensure Cargo & WinLibs MinGW are available on PATH
$mingwBin = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Recurse -Filter "dlltool.exe" -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty DirectoryName
if ($mingwBin) {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$mingwBin;$env:PATH"
} else {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
}

Write-Host "=== Building release binaries (v$Version, ui=$Ui) ==="
if ($Ui -eq "tauri") {
    Write-Host "=== Building ui-tauri frontend ==="
    npm --prefix ui-tauri run build
    if ($LASTEXITCODE -ne 0) { throw "ui-tauri frontend build failed ($LASTEXITCODE)" }

    cargo build --release -p laterna-tauri --bin laterna-tauri
    if ($LASTEXITCODE -ne 0) { throw "Release build of laterna-tauri failed ($LASTEXITCODE)" }
} else {
    cargo build --release -p spektrafilm-gui --bin LaternaMagica
    if ($LASTEXITCODE -ne 0) { throw "Release build of LaternaMagica (egui) failed ($LASTEXITCODE)" }
}

cargo build --release -p spektrafilm-cli --bin spektrafilm
if ($LASTEXITCODE -ne 0) { throw "Release build of spektrafilm CLI failed ($LASTEXITCODE)" }

cargo build --release --features precision-f64 -p spektrafilm-cli --bin spektrafilm-f64
if ($LASTEXITCODE -ne 0) { throw "Release build of spektrafilm-f64 failed ($LASTEXITCODE)" }

# Stage BtbN FFmpeg shared build under packaging\ffmpeg\ if bundling and not explicitly overridden
$stagedFfmpeg = Join-Path $root "packaging\ffmpeg"
$ffmpegSource = ""
if (-not $SkipFfmpegBundle) {
    if (-not [string]::IsNullOrWhiteSpace($FfmpegDir)) {
        if (-not (Test-Path (Join-Path $FfmpegDir "ffmpeg.exe")) -or -not (Test-Path (Join-Path $FfmpegDir "ffprobe.exe"))) {
            throw "Provided -FfmpegDir '$FfmpegDir' does not contain ffmpeg.exe and ffprobe.exe"
        }
        $ffmpegSource = $FfmpegDir
    } elseif ((Test-Path (Join-Path $stagedFfmpeg "ffmpeg.exe")) -and (Test-Path (Join-Path $stagedFfmpeg "ffprobe.exe"))) {
        $ffmpegSource = $stagedFfmpeg
    } else {
        Write-Host "=== Staging BtbN FFmpeg n9.1 shared build ==="
        $downloadsDir = Join-Path $root "packaging\downloads"
        New-Item -ItemType Directory -Force -Path $downloadsDir, $stagedFfmpeg | Out-Null
        $ffmpegUrl = "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/latest/ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip"
        $ffmpegArchive = Join-Path $downloadsDir "ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip"
        $expectedSha256 = "fe1c563f46a7b70ea428a94a35164771c4610ea6a58bec8777120e27ab8e3e50"

        if (-not (Test-Path $ffmpegArchive)) {
            Write-Host "Downloading $ffmpegUrl"
            curl.exe -fL --retry 3 --retry-delay 2 -sS -o $ffmpegArchive $ffmpegUrl
            if ($LASTEXITCODE -ne 0) {
                Write-Warning "curl.exe failed ($LASTEXITCODE), falling back to Invoke-WebRequest..."
                Invoke-WebRequest -Uri $ffmpegUrl -OutFile $ffmpegArchive -UseBasicParsing
            }
        }
        $hash = (Get-FileHash -Algorithm SHA256 $ffmpegArchive).Hash.ToLowerInvariant()
        if ($hash -ne $expectedSha256) {
            Write-Warning "FFmpeg archive SHA-256 differs from pinned n9.1 build (got $hash, expected $expectedSha256). BtbN may have rotated 'latest'; verifying binary execution."
        }

        $extract = Join-Path $downloadsDir "_extract"
        if (Test-Path $extract) { Remove-Item -Recurse -Force $extract }
        New-Item -ItemType Directory -Force -Path $extract | Out-Null
        tar.exe -xf $ffmpegArchive -C $extract
        if ($LASTEXITCODE -ne 0) {
            Expand-Archive -Path $ffmpegArchive -DestinationPath $extract -Force
        }
        $binDir = Get-ChildItem -Path $extract -Recurse -Filter "ffmpeg.exe" | Select-Object -First 1 -ExpandProperty DirectoryName
        if (-not $binDir) { throw "ffmpeg.exe not found in extracted archive" }

        $filesToCopy = @("ffmpeg.exe", "ffprobe.exe") + (Get-ChildItem -Path $binDir -Filter "*.dll" | ForEach-Object { $_.Name })
        foreach ($file in $filesToCopy) {
            Copy-Item (Join-Path $binDir $file) (Join-Path $stagedFfmpeg $file) -Force
        }
        $lic = Get-ChildItem -Path $extract -Recurse -Filter "LICENSE*" | Select-Object -First 1 -ExpandProperty FullName
        if ($lic) { Copy-Item $lic (Join-Path $stagedFfmpeg "LICENSE.txt") -Force }
        Remove-Item -Recurse -Force $extract
        Remove-Item -Force $ffmpegArchive -ErrorAction SilentlyContinue

        & (Join-Path $stagedFfmpeg "ffmpeg.exe") -version | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "Staged ffmpeg.exe failed -version check ($LASTEXITCODE)" }
        $ffmpegSource = $stagedFfmpeg
    }
}

Write-Host "=== Assembling portable bundle: $OutDir ==="
if (Test-Path $OutDir) { Remove-Item -Recurse -Force $OutDir }
New-Item -ItemType Directory -Force -Path $OutDir, "$OutDir\user\presets", "$OutDir\user\luts" | Out-Null

if ($Ui -eq "tauri") {
    Copy-Item "target\release\laterna-tauri.exe" "$OutDir\LaternaMagica.exe" -Force
    $wv2Dll = Get-ChildItem -Path "target\release\build\webview2-com-sys*" -Recurse -Filter "WebView2Loader.dll" -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match '\\x64\\' } |
        Select-Object -First 1 -ExpandProperty FullName
    if (-not $wv2Dll) {
        $wv2Dll = Get-ChildItem -Path "$env:USERPROFILE\.cargo\registry\src" -Recurse -Filter "WebView2Loader.dll" -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\' } |
            Select-Object -First 1 -ExpandProperty FullName
    }
    if ($wv2Dll) {
        Write-Host "Bundling WebView2Loader.dll from $wv2Dll"
        Copy-Item $wv2Dll "$OutDir\WebView2Loader.dll" -Force
    } elseif ($mingwBin) {
        throw "WebView2Loader.dll (x64) not found under target\release\build\webview2-com-sys* or Cargo registry"
    } else {
        Write-Warning "WebView2Loader.dll (x64) not found; assuming static WebView2Loader link on MSVC toolchain."
    }
} else {
    Copy-Item "target\release\LaternaMagica.exe" "$OutDir\LaternaMagica.exe" -Force
}
Copy-Item "target\release\spektrafilm.exe" "$OutDir\spektrafilm-cli.exe" -Force
Copy-Item "target\release\spektrafilm-f64.exe" "$OutDir\spektrafilm-f64.exe" -Force
Copy-Item "data" "$OutDir\data" -Recurse -Force
Copy-Item "LICENSE" "$OutDir\LICENSE.txt" -Force
Copy-Item "data\license\SPEKTRAFILM_LICENSE.txt" "$OutDir\SPEKTRAFILM_LICENSE.txt" -Force
Copy-Item "data\license\FOTUFILM_LICENSE.txt" "$OutDir\FOTUFILM_LICENSE.txt" -Force
Copy-Item "data\license\NEGS_PROFILES_CHANGELOG.txt" "$OutDir\NEGS_PROFILES_CHANGELOG.txt" -Force
if (Test-Path "THIRD_PARTY_NOTICES.md") {
    Copy-Item "THIRD_PARTY_NOTICES.md" "$OutDir\THIRD_PARTY_NOTICES.md" -Force
}
if (Test-Path "third_party\ntsc-rs") {
    New-Item -ItemType Directory -Force -Path "$OutDir\third_party" | Out-Null
    Copy-Item "third_party\ntsc-rs" "$OutDir\third_party\ntsc-rs" -Recurse -Force
}
Copy-Item "docs\MCP_AGENT_SETUP.md" "$OutDir\README_MCP_AGENT.md" -Force

if (-not $SkipFfmpegBundle -and -not [string]::IsNullOrWhiteSpace($ffmpegSource)) {
    Write-Host "Bundling FFmpeg from $ffmpegSource -> $OutDir\ffmpeg"
    $ffDst = Join-Path $OutDir "ffmpeg"
    New-Item -ItemType Directory -Force -Path $ffDst | Out-Null
    Copy-Item (Join-Path $ffmpegSource "ffmpeg.exe") (Join-Path $ffDst "ffmpeg.exe") -Force
    Copy-Item (Join-Path $ffmpegSource "ffprobe.exe") (Join-Path $ffDst "ffprobe.exe") -Force
    Get-ChildItem -Path $ffmpegSource -Filter "*.dll" | ForEach-Object {
        Copy-Item $_.FullName (Join-Path $ffDst $_.Name) -Force
    }
    $srcLic = Get-ChildItem -Path $ffmpegSource -Filter "LICENSE*" | Select-Object -First 1 -ExpandProperty FullName
    if ($srcLic) {
        Copy-Item $srcLic (Join-Path $ffDst "LICENSE.txt") -Force
    } else {
        $parentLic = Join-Path (Split-Path -Parent $ffmpegSource) "LICENSE"
        if (Test-Path $parentLic) {
            Copy-Item $parentLic (Join-Path $ffDst "LICENSE.txt") -Force
        }
    }
}

# Copy MinGW runtime DLLs if dynamically linked (keeps bundle 100% portable on any Windows PC)
if ($mingwBin) {
    foreach ($dll in @("libwinpthread-1.dll", "libgcc_s_seh-1.dll", "libstdc++-6.dll")) {
        $srcDll = Join-Path $mingwBin $dll
        if (Test-Path $srcDll) {
            Copy-Item $srcDll (Join-Path $OutDir $dll) -Force
        }
    }
}

# Stage & bundle ONNX Runtime DirectML DLLs for automatic AI depth bokeh (`Depth Anything V2 Small`)
$ortStage = Join-Path $root "packaging\onnxruntime"
if (-not (Test-Path (Join-Path $ortStage "onnxruntime.dll"))) {
    Write-Host "=== Staging Microsoft.ML.OnnxRuntime.DirectML 1.22.1 ==="
    New-Item -ItemType Directory -Force -Path $ortStage | Out-Null
    $tmpZip = Join-Path $root "packaging\downloads\ort_dml.zip"
    $tmpExt = Join-Path $root "packaging\downloads\_ort_ext"
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $tmpZip) | Out-Null
    curl.exe -fL -sS -o $tmpZip "https://www.nuget.org/api/v2/package/Microsoft.ML.OnnxRuntime.DirectML/1.22.1"
    if ($LASTEXITCODE -eq 0) {
        if (Test-Path $tmpExt) { Remove-Item -Recurse -Force $tmpExt }
        Expand-Archive -Path $tmpZip -DestinationPath $tmpExt -Force
        Get-ChildItem "$tmpExt\runtimes\win-x64\native" -Filter "*.dll" -ErrorAction SilentlyContinue | ForEach-Object {
            Copy-Item $_.FullName (Join-Path $ortStage $_.Name) -Force
        }
        Remove-Item -Recurse -Force $tmpExt -ErrorAction SilentlyContinue
        Remove-Item -Force $tmpZip -ErrorAction SilentlyContinue
    }
}
if (-not (Test-Path (Join-Path $ortStage "DirectML.dll"))) {
    Write-Host "=== Staging Microsoft.AI.DirectML 1.15.4 ==="
    $dmlZip = Join-Path $root "packaging\downloads\dml.zip"
    $dmlExt = Join-Path $root "packaging\downloads\_dml_ext"
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $dmlZip) | Out-Null
    curl.exe -fL -sS -o $dmlZip "https://www.nuget.org/api/v2/package/Microsoft.AI.DirectML/1.15.4"
    if ($LASTEXITCODE -eq 0) {
        if (Test-Path $dmlExt) { Remove-Item -Recurse -Force $dmlExt }
        Expand-Archive -Path $dmlZip -DestinationPath $dmlExt -Force
        $dmlDll = Get-ChildItem $dmlExt -Recurse -Filter "DirectML.dll" | Where-Object { $_.FullName -match 'x64-win' } | Select-Object -First 1
        if ($dmlDll) { Copy-Item $dmlDll.FullName (Join-Path $ortStage "DirectML.dll") -Force }
        Remove-Item -Recurse -Force $dmlExt -ErrorAction SilentlyContinue
        Remove-Item -Force $dmlZip -ErrorAction SilentlyContinue
    }
}
foreach ($ortDll in @("onnxruntime.dll", "onnxruntime_providers_shared.dll", "DirectML.dll")) {
    $srcOrt = Join-Path $ortStage $ortDll
    if (Test-Path $srcOrt) {
        Copy-Item $srcOrt (Join-Path $OutDir $ortDll) -Force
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
