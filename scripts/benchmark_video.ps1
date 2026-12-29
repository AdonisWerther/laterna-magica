param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\target\release\spektrafilm.exe'),
    [string]$DataDir = (Join-Path $PSScriptRoot '..\data'),
    [string]$Recipe = '',
    [string[]]$Resolutions = @('640x360', '1280x720', '1920x1080'),
    [int[]]$Fps = @(24, 30, 60),
    [string[]]$Backends = @('gpu', 'cpu-f64'),
    [int]$Frames = 6,
    [string]$EncoderPreset = 'veryfast',
    [int]$Crf = 18,
    [string]$FfmpegDir = $env:SPEKTRAFILM_FFMPEG_DIR,
    [string]$OutDir = '',
    [string]$Label = '',
    [int]$Repeats = 1
)

# Windows PowerShell 5.1 treats native stderr (e.g. wgpu adapter warnings) as
# terminating errors when ErrorActionPreference is Stop. Keep Continue and
# check $LASTEXITCODE explicitly after every native command.
$ErrorActionPreference = 'Continue'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
function Resolve-FullPath([string]$PathValue) {
    if ([IO.Path]::IsPathRooted($PathValue)) {
        return [IO.Path]::GetFullPath($PathValue)
    }
    return [IO.Path]::GetFullPath((Join-Path (Get-Location) $PathValue))
}
$Exe = Resolve-FullPath $Exe
$DataDir = Resolve-FullPath $DataDir
if (-not $OutDir) { $OutDir = Join-Path $repoRoot 'video-benchmark-results' }
$OutDir = Resolve-FullPath $OutDir
$inputsDir = Join-Path $OutDir 'inputs'
$outputsDir = Join-Path $OutDir 'outputs'
$logsDir = Join-Path $OutDir 'logs'
New-Item -ItemType Directory -Force -Path $inputsDir, $outputsDir, $logsDir | Out-Null

if (-not (Test-Path -LiteralPath $Exe)) { throw "spektrafilm CLI not found: $Exe" }
if (-not $FfmpegDir) {
    $cmd = Get-Command ffmpeg -ErrorAction SilentlyContinue
    if (-not $cmd) { throw 'FFmpeg not found: pass -FfmpegDir or set SPEKTRAFILM_FFMPEG_DIR' }
    $FfmpegDir = Split-Path -Parent $cmd.Source
}
$ffmpeg = Join-Path $FfmpegDir 'ffmpeg.exe'
if (-not (Test-Path -LiteralPath $ffmpeg)) {
    $ffmpeg = Join-Path $FfmpegDir 'ffmpeg'
}
if (-not (Test-Path -LiteralPath $ffmpeg)) { throw "ffmpeg not found in $FfmpegDir" }

$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
if (-not $Recipe) {
    $Recipe = Join-Path $OutDir 'film-recipe.json'
    $recipeJson = @'
{
  "schema_version": 1,
  "name": "Video Pipeline Benchmark",
  "mode": "spektrafilm",
  "film_active": true,
  "film_profile": "kodak_portra_400",
  "export": {
    "format": "jpeg",
    "jpeg_quality": 95,
    "output_color_space": "srgb",
    "backend": "gpu_f32"
  }
}
'@
    [IO.File]::WriteAllText($Recipe, $recipeJson, $utf8NoBom)
}
$Recipe = Resolve-FullPath $Recipe

$commit = ''
try { $commit = (& git -C $repoRoot rev-parse --short HEAD 2>$null | Select-Object -First 1).Trim() } catch {}
$resolvedLabel = if ($Label) { $Label } else { 'run' }
if ($Repeats -lt 1) { $Repeats = 1 }
$rows = @()

function Get-Median([double[]]$Values) {
    $sorted = $Values | Sort-Object
    $count = $sorted.Count
    if ($count -eq 0) { return 0.0 }
    $mid = [int][math]::Floor($count / 2)
    if ($count % 2 -eq 1) { return [double]$sorted[$mid] }
    return ([double]$sorted[$mid - 1] + [double]$sorted[$mid]) / 2.0
}

foreach ($size in $Resolutions) {
    foreach ($fpsValue in $Fps) {
        $input = Join-Path $inputsDir ("src-{0}-{1}.mp4" -f $size, $fpsValue)
        if (-not (Test-Path -LiteralPath $input)) {
            & $ffmpeg -hide_banner -loglevel error -y `
                -f lavfi -i ("testsrc2=size={0}:rate={1}" -f $size, $fpsValue) `
                -frames:v $Frames `
                -vf 'scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv' `
                -c:v libx264 -preset veryfast -crf 18 -pix_fmt yuv420p $input
            if ($LASTEXITCODE -ne 0) { throw "failed generating fixture $size ${fpsValue}fps" }
        }
        foreach ($backend in $Backends) {
            $safeLabel = ($resolvedLabel -replace '[^A-Za-z0-9_.-]', '_')
            $out = Join-Path $outputsDir ("{0}-{1}-{2}-{3}.mp4" -f $safeLabel, $size, $fpsValue, $backend)
            $runs = @()
            $lastJson = $null
            for ($repeat = 1; $repeat -le $Repeats; $repeat++) {
                $sw = [Diagnostics.Stopwatch]::StartNew()
                $jsonText = & $Exe render-video `
                    --input $input `
                    --output $out `
                    --recipe $Recipe `
                    --frame-count $Frames `
                    --backend $backend `
                    --no-audio `
                    --overwrite `
                    --encoder-preset $EncoderPreset `
                    --crf $Crf `
                    --ffmpeg-dir $FfmpegDir `
                    --data-dir $DataDir `
                    --json 2>$null
                $code = $LASTEXITCODE
                $sw.Stop()
                if ($code -ne 0) {
                    Write-Warning "benchmark case failed: $size ${fpsValue}fps $backend (exit $code, repeat $repeat)"
                    $runs = @()
                    break
                }
                $j = ($jsonText -join "`n") | ConvertFrom-Json
                $lastJson = $j
                $runs += [pscustomobject]@{
                    elapsed_ms = [double]$j.elapsed_ms
                    wall_ms    = [double]$sw.Elapsed.TotalMilliseconds
                }
            }
            if ($runs.Count -eq 0) {
                continue
            }
            $j = $lastJson
            $elapsedValues = [double[]]($runs | ForEach-Object { $_.elapsed_ms })
            $wallValues = [double[]]($runs | ForEach-Object { $_.wall_ms })
            $elapsed = Get-Median $elapsedValues
            $wall = Get-Median $wallValues
            $elapsedMin = ($elapsedValues | Measure-Object -Minimum).Minimum
            $elapsedMax = ($elapsedValues | Measure-Object -Maximum).Maximum
            $framesRendered = [double]$j.frames_rendered
            $msPerFrame = if ($framesRendered -gt 0) { $elapsed / $framesRendered } else { 0.0 }
            $effectiveFps = if ($msPerFrame -gt 0) { 1000.0 / $msPerFrame } else { 0.0 }
            $row = [pscustomobject][ordered]@{
                label           = $resolvedLabel
                commit          = $commit
                size            = $size
                fps             = $fpsValue
                backend         = $backend
                backend_used    = $j.backend_used
                frames          = $j.frames_rendered
                repeats         = $runs.Count
                elapsed_ms      = $elapsed
                elapsed_min_ms  = $elapsedMin
                elapsed_max_ms  = $elapsedMax
                wall_median_ms  = [math]::Round($wall, 2)
                ms_per_frame    = [math]::Round($msPerFrame, 2)
                effective_fps   = [math]::Round($effectiveFps, 2)
                realtime_factor = [math]::Round($effectiveFps / $fpsValue, 3)
                ae_ev           = $j.locked_auto_exposure_ev
            }
            $rows += $row
            Write-Host ("{0} {1}fps {2}: {3} ms median ({4}-{5}), {6} ms/frame, {7}x realtime [{8}]" -f `
                $size, $fpsValue, $backend, $elapsed, $elapsedMin, $elapsedMax, $row.ms_per_frame, $row.realtime_factor, $j.backend_used)
        }
    }
}

if ($rows.Count -eq 0) { throw 'no benchmark rows were produced' }
$csvPath = Join-Path $logsDir ("benchmark-{0}.csv" -f ($resolvedLabel -replace '[^A-Za-z0-9_.-]', '_'))
$jsonlPath = Join-Path $logsDir ("benchmark-{0}.jsonl" -f ($resolvedLabel -replace '[^A-Za-z0-9_.-]', '_'))
$columns = @('label','commit','size','fps','backend','backend_used','frames','repeats','elapsed_ms','elapsed_min_ms','elapsed_max_ms','wall_median_ms','ms_per_frame','effective_fps','realtime_factor','ae_ev')
$inv = [System.Globalization.CultureInfo]::InvariantCulture
$csvLines = @(($columns -join ','))
foreach ($row in $rows) {
    $values = foreach ($col in $columns) {
        $value = $row.$col
        if ($null -eq $value) {
            ''
        } elseif ($value -is [double] -or $value -is [int] -or $value -is [long] -or $value -is [decimal]) {
            ([double]$value).ToString($inv)
        } else {
            $text = [string]$value
            if ($text -match '[",\r\n]') { '"' + $text.Replace('"', '""') + '"' } else { $text }
        }
    }
    $csvLines += ($values -join ',')
}
$csvLines | Set-Content -LiteralPath $csvPath -Encoding UTF8
$rows | ForEach-Object { $_ | ConvertTo-Json -Compress } | Set-Content -LiteralPath $jsonlPath -Encoding UTF8
Write-Host ("wrote {0} rows -> {1}, {2}" -f $rows.Count, $csvPath, $jsonlPath)
