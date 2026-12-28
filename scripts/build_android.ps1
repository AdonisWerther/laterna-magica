param(
    [string]$Version = "1.0.1",
    [switch]$DebugBuild
)

$ErrorActionPreference = 'Continue'
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

$SdkRoot = "$env:LOCALAPPDATA\Android\Sdk"
$NdkDir = Get-ChildItem "$SdkRoot\ndk" -Directory -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -First 1
if (-not $NdkDir) {
    Write-Error "Android NDK not found under $SdkRoot\ndk"
    exit 1
}

$ToolchainBin = Join-Path $NdkDir.FullName "toolchains\llvm\prebuilt\windows-x86_64\bin"
$Linker = Join-Path $ToolchainBin "aarch64-linux-android29-clang.cmd"
$Ar = Join-Path $ToolchainBin "llvm-ar.exe"
$Cc = Join-Path $ToolchainBin "aarch64-linux-android29-clang.cmd"

if (-not (Test-Path $Linker)) {
    Write-Error "NDK Linker not found: $Linker"
    exit 1
}

$env:PATH = "$env:USERPROFILE\.cargo\bin;$ToolchainBin;$env:PATH"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = $Linker
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_AR = $Ar
$env:CC_aarch64_linux_android = $Cc
$env:AR_aarch64_linux_android = $Ar

Write-Host "[1/4] Compiling Rust core (libspektrafilm_ffi.so) for arm64-v8a (v$Version)..."
cargo build --release -p spektrafilm-ffi --target aarch64-linux-android
if ($LASTEXITCODE -ne 0) {
    Write-Error "Rust Android cross-compile failed!"
    exit $LASTEXITCODE
}

$SoSrc = Join-Path $RepoRoot "target\aarch64-linux-android\release\libspektrafilm_ffi.so"
$JniDir = Join-Path $RepoRoot "android\app\src\main\jniLibs\arm64-v8a"
New-Item -ItemType Directory -Force -Path $JniDir | Out-Null
Copy-Item -Force $SoSrc (Join-Path $JniDir "libspektrafilm_ffi.so")

# Copy libc++_shared.so from NDK if required by any C/C++ dependency
$CppShared = Join-Path $NdkDir.FullName "toolchains\llvm\prebuilt\windows-x86_64\sysroot\usr\lib\aarch64-linux-android\libc++_shared.so"
if (Test-Path $CppShared) {
    Copy-Item -Force $CppShared (Join-Path $JniDir "libc++_shared.so")
}

Write-Host "[2/4] Syncing Spektrafilm data/ (profiles, LUTs, ICC, licenses, i18n) into Android Assets..."
$AssetDst = Join-Path $RepoRoot "android\app\src\main\assets\spektrafilm_data"
if (Test-Path $AssetDst) { Remove-Item -Recurse -Force $AssetDst }
New-Item -ItemType Directory -Force -Path $AssetDst | Out-Null
foreach ($sub in @("profiles", "presets", "luts", "filters", "icc", "license", "i18n")) {
    $src = Join-Path $RepoRoot "data\$sub"
    if (Test-Path $src) {
        Copy-Item -Recurse -Force $src (Join-Path $AssetDst $sub)
    }
}

$ToolsDir = "$env:LOCALAPPDATA\Android\tools"
$Jdk17 = Get-ChildItem "$ToolsDir\jdk-17*" -Directory -ErrorAction SilentlyContinue | Select-Object -First 1
if ($Jdk17) {
    $env:JAVA_HOME = $Jdk17.FullName
    $env:PATH = "$($Jdk17.FullName)\bin;$env:PATH"
}
$GradleBat = Join-Path $ToolsDir "gradle-8.11.1\bin\gradle.bat"
$env:ANDROID_HOME = $SdkRoot
$env:ANDROID_SDK_ROOT = $SdkRoot

$hasKeystore = (-not [string]::IsNullOrWhiteSpace($env:LATERNA_KEYSTORE_PATH)) -or
    (Test-Path (Join-Path $RepoRoot "android\keystore.properties")) -or
    (Test-Path (Join-Path $env:USERPROFILE ".android\laterna-magica-release.properties"))

$gradleTask = if ($DebugBuild -or -not $hasKeystore) { "assembleDebug" } else { "assembleRelease" }
Write-Host "[3/4] Running Gradle $gradleTask for arm64-v8a APK..."

Set-Location (Join-Path $RepoRoot "android")
if (Test-Path $GradleBat) {
    & $GradleBat $gradleTask --no-daemon
} elseif (Test-Path ".\gradlew.bat") {
    & .\gradlew.bat $gradleTask --no-daemon
} else {
    Write-Error "Gradle not found ($GradleBat)"
    exit 1
}
if ($LASTEXITCODE -ne 0) {
    Write-Error "Gradle APK build failed!"
    exit $LASTEXITCODE
}

$ApkSrc = if ($gradleTask -eq "assembleRelease") {
    Join-Path $RepoRoot "android\app\build\outputs\apk\release\app-release.apk"
} else {
    Join-Path $RepoRoot "android\app\build\outputs\apk\debug\app-debug.apk"
}

$DistDir = Join-Path $RepoRoot "dist"
New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
$ApkVersioned = Join-Path $DistDir "LaternaMagica-v$Version-android-arm64.apk"
$ApkLatest = Join-Path $DistDir "LaternaMagica-android-arm64.apk"
Copy-Item -Force $ApkSrc $ApkVersioned
Copy-Item -Force $ApkSrc $ApkLatest

$apksigner = Get-ChildItem "$SdkRoot\build-tools" -Recurse -Filter "apksigner.bat" -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
if ($apksigner) {
    Write-Host "[4/4] Verifying APK signature via $($apksigner.FullName)..."
    & $apksigner.FullName verify --print-certs $ApkVersioned
    if ($LASTEXITCODE -ne 0) {
        Write-Error "APK signature verification failed!"
        exit $LASTEXITCODE
    }
}

Write-Host "DONE: $ApkVersioned"
Write-Host "DONE: $ApkLatest"
