param(
    [string]$Version = "0.1.0",
    [switch]$SkipFfmpegCheck
)

# Builds the single-file portable Windows app "Video Magica".
#
# The release executable embeds a compressed runtime archive (FFmpeg shared
# build + Laterna Magica data/) and extracts it on first launch into
# %LOCALAPPDATA%\VideoMagica\runtime\<payload-id>. No installer, no external
# data folder or FFmpeg installation is needed on the target machine.

$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$payloadDir = Join-Path $root 'packaging\video-magica'
$ffmpegDir = Join-Path $payloadDir 'ffmpeg'
$downloadsDir = Join-Path $payloadDir 'downloads'
$payloadZip = Join-Path $payloadDir 'payload.zip'

$ffmpegUrl = 'https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/latest/ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip'
$ffmpegArchive = Join-Path $downloadsDir 'ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip'
$ffmpegSha256 = 'fe1c563f46a7b70ea428a94a35164771c4610ea6a58bec8777120e27ab8e3e50'

if (-not $SkipFfmpegCheck -and -not (Test-Path (Join-Path $ffmpegDir 'ffmpeg.exe'))) {
    Write-Host "=== Staging FFmpeg shared build ==="
    New-Item -ItemType Directory -Force -Path $downloadsDir, $ffmpegDir | Out-Null
    if (-not (Test-Path $ffmpegArchive)) {
        Write-Host "Downloading $ffmpegUrl"
        Invoke-WebRequest -Uri $ffmpegUrl -OutFile $ffmpegArchive -UseBasicParsing
    }
    $hash = (Get-FileHash -Algorithm SHA256 $ffmpegArchive).Hash.ToLowerInvariant()
    if ($hash -ne $ffmpegSha256) {
        throw "FFmpeg archive checksum mismatch: got $hash, expected $ffmpegSha256"
    }
    $extract = Join-Path $downloadsDir '_extract'
    if (Test-Path $extract) { Remove-Item -Recurse -Force $extract }
    Expand-Archive -Path $ffmpegArchive -DestinationPath $extract -Force
    $binDir = Get-ChildItem -Path $extract -Recurse -Filter 'ffmpeg.exe' | Select-Object -First 1 -ExpandProperty DirectoryName
    if (-not $binDir) { throw "ffmpeg.exe not found in extracted archive" }
    foreach ($file in @('ffmpeg.exe', 'ffprobe.exe') + (Get-ChildItem -Path $binDir -Filter '*.dll' | ForEach-Object { $_.Name })) {
        Copy-Item (Join-Path $binDir $file) (Join-Path $ffmpegDir $file) -Force
    }
    $license = Get-ChildItem -Path $extract -Recurse -Filter 'LICENSE.txt' | Select-Object -First 1 -ExpandProperty FullName
    if ($license) { Copy-Item $license (Join-Path $ffmpegDir 'LICENSE.txt') -Force }
    Remove-Item -Recurse -Force $extract
}

if (-not (Test-Path (Join-Path $ffmpegDir 'ffmpeg.exe')) -or -not (Test-Path (Join-Path $ffmpegDir 'ffprobe.exe'))) {
    throw "FFmpeg staging missing at $ffmpegDir (run without -SkipFfmpegCheck to download)"
}

Write-Host "=== Building runtime payload archive ==="
python (Join-Path $payloadDir 'make_payload.py') $root $payloadZip
if ($LASTEXITCODE -ne 0) { throw "make_payload.py failed ($LASTEXITCODE)" }

Write-Host "=== Building release binary (embedded payload) ==="
$env:VIDEO_MAGICA_PAYLOAD_ZIP = $payloadZip
cargo build --release -p video-magica --bin VideoMagica
if ($LASTEXITCODE -ne 0) { throw "Release build of VideoMagica failed ($LASTEXITCODE)" }

$distDir = Join-Path $root 'dist\video-magica'
New-Item -ItemType Directory -Force -Path $distDir | Out-Null
$distExe = Join-Path $distDir 'VideoMagica.exe'
Copy-Item 'target\release\VideoMagica.exe' $distExe -Force

# Convenience copy at the workspace root (sibling of laterna-magica/).
$workspaceRoot = Split-Path -Parent $root
$rootCopy = Join-Path $workspaceRoot 'VideoMagica.exe'
$rootCopyStatus = $rootCopy
try {
    Copy-Item $distExe $rootCopy -Force -ErrorAction Stop
}
catch {
    $rootCopyStatus = "$rootCopy (LOCKED - close the running VideoMagica.exe; use $distExe in the meantime)"
    Write-Warning "Could not update workspace-root copy: $($_.Exception.Message)"
}

$sha = (Get-FileHash -Algorithm SHA256 $distExe).Hash.ToLowerInvariant()
$info = Get-Item $distExe
"VideoMagica v$Version" | Set-Content -Encoding ASCII (Join-Path $distDir 'VERSION.txt')
"sha256  $sha" | Set-Content -Encoding ASCII (Join-Path $distDir 'SHA256.txt')
Write-Host "=== Done ==="
Write-Host "File:   $distExe"
Write-Host "Copy:   $rootCopyStatus"
Write-Host ("Size:   {0:N0} bytes ({1:N1} MiB)" -f $info.Length, ($info.Length / 1MB))
Write-Host "SHA256: $sha"
