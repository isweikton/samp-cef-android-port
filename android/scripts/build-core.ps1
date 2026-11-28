param(
    [switch]$DebugBuild,
    [string[]]$Abi = @("armeabi-v7a", "arm64-v8a"),
    [int]$Api = 24,
    [string]$Output = ""
)

$ErrorActionPreference = "Stop"

$root = Resolve-Path (Join-Path $PSScriptRoot "..\..")

if (-not $Output) {
    $Output = Join-Path $root "android\runtime\src\main\jniLibs"
}

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "cargo is required. Install Rust from https://rustup.rs/."
}

cargo ndk --version *> $null

if ($LASTEXITCODE -ne 0) {
    throw "cargo-ndk is required: cargo install cargo-ndk"
}

$ndk = if ($env:ANDROID_NDK_HOME) { $env:ANDROID_NDK_HOME } elseif ($env:ANDROID_NDK_ROOT) { $env:ANDROID_NDK_ROOT } else { "" }

if (-not $ndk) {
    throw "set ANDROID_NDK_HOME to an installed NDK (r26 or newer)"
}

$targets = @()

foreach ($name in $Abi) {
    switch ($name) {
        "armeabi-v7a" { rustup target add armv7-linux-androideabi | Out-Null }
        "arm64-v8a" { rustup target add aarch64-linux-android | Out-Null }
        default { throw "unsupported ABI: $name" }
    }

    $targets += @("-t", $name)
}

$build = @("build", "-p", "cef-android")

if (-not $DebugBuild) {
    $build += "--release"
}

Push-Location $root

try {
    cargo ndk @targets -P $Api -o $Output @build

    if ($LASTEXITCODE -ne 0) {
        throw "cargo ndk failed"
    }
} finally {
    Pop-Location
}

$strip = Get-ChildItem -Path (Join-Path $ndk "toolchains\llvm\prebuilt") -Recurse -Filter "llvm-strip*" -File -ErrorAction SilentlyContinue | Select-Object -First 1

foreach ($name in $Abi) {
    $library = Join-Path $Output "$name\libsampcef.so"

    if (-not $DebugBuild -and $strip) {
        & $strip.FullName --strip-unneeded $library
    }

    Get-Item $library | Select-Object FullName, Length
}
