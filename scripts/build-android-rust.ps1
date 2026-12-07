# Cross-compiles Rust `crates/ffi-bridge` (`libdualwave_ffi.so`) for Android arm64-v8a & armeabi-v7a
# using Android NDK 27 and stages the .so files into apps/android/app/src/main/jniLibs.
param(
    [string]$NdkRoot = "",
    [switch]$DebugBuild
)

$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($NdkRoot)) {
    if ($env:ANDROID_NDK_HOME -and (Test-Path $env:ANDROID_NDK_HOME)) {
        $NdkRoot = $env:ANDROID_NDK_HOME
    } elseif ($env:ANDROID_HOME -and (Test-Path (Join-Path $env:ANDROID_HOME "ndk\27.2.12479018"))) {
        $NdkRoot = Join-Path $env:ANDROID_HOME "ndk\27.2.12479018"
    } elseif ($env:ANDROID_HOME -and (Test-Path (Join-Path $env:ANDROID_HOME "ndk"))) {
        $latestNdk = Get-ChildItem -Directory (Join-Path $env:ANDROID_HOME "ndk") | Sort-Object Name -Descending | Select-Object -First 1
        if ($latestNdk) { $NdkRoot = $latestNdk.FullName }
    }
}

$llvmBin = Join-Path $NdkRoot "toolchains\llvm\prebuilt\windows-x86_64\bin"
if ([string]::IsNullOrWhiteSpace($NdkRoot) -or -not (Test-Path $llvmBin)) {
    throw "Android NDK LLVM bin directory not found. Pass -NdkRoot <path> or set ANDROID_HOME / ANDROID_NDK_HOME."
}

$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = Join-Path $llvmBin "aarch64-linux-android29-clang.cmd"
$env:CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER = Join-Path $llvmBin "armv7a-linux-androideabi29-clang.cmd"
$env:AR_aarch64_linux_android = Join-Path $llvmBin "llvm-ar.exe"
$env:AR_armv7_linux_androideabi = Join-Path $llvmBin "llvm-ar.exe"

$repoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $repoRoot
try {
    $profileDir = if ($DebugBuild) { "debug" } else { "release" }

    $targets = @(
        @{ Rust = "aarch64-linux-android"; Abi = "arm64-v8a" },
        @{ Rust = "armv7-linux-androideabi"; Abi = "armeabi-v7a" }
    )

    foreach ($t in $targets) {
        Write-Host "Building libdualwave_ffi.so for $($t.Abi) ($($t.Rust))..."
        if ($DebugBuild) {
            & cargo build -p ffi-bridge --target $t.Rust
        } else {
            & cargo build -p ffi-bridge --target $t.Rust --release
        }
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

        $src = Join-Path $repoRoot "target\$($t.Rust)\$profileDir\libdualwave_ffi.so"
        $dstDir = Join-Path $repoRoot "apps\android\app\src\main\jniLibs\$($t.Abi)"
        New-Item -ItemType Directory -Force -Path $dstDir | Out-Null
        Copy-Item -Path $src -Destination (Join-Path $dstDir "libdualwave_ffi.so") -Force
        Write-Host "  Staged -> $dstDir\libdualwave_ffi.so"
    }
} finally {
    Pop-Location
}
