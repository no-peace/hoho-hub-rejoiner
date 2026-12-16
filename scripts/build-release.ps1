param(
    [string]$NdkPath = $env:ANDROID_NDK_HOME,
    [string]$OutputDirectory = "dist\release",
    [switch]$AndroidOnly
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

function Stop-Build([string]$Message) {
    Write-Error $Message
    exit 1
}

if (-not $NdkPath) {
    if ($env:ANDROID_NDK_ROOT) { $NdkPath = $env:ANDROID_NDK_ROOT }
    elseif ($env:ANDROID_HOME) {
        $ndkRoot = Join-Path $env:ANDROID_HOME "ndk"
        if (Test-Path $ndkRoot) {
            $candidate = Get-ChildItem $ndkRoot -Directory | Sort-Object Name -Descending | Select-Object -First 1
            if ($candidate) { $NdkPath = $candidate.FullName }
        }
    }
}
if (-not $NdkPath -or -not (Test-Path (Join-Path $NdkPath "toolchains\llvm\prebuilt"))) {
    Stop-Build "Android NDK not found. Set ANDROID_NDK_HOME to an installed NDK directory. This script does not install or modify your Android SDK."
}
$env:ANDROID_NDK_HOME = (Resolve-Path $NdkPath).Path

$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
$cargo = Join-Path $cargoBin "cargo.exe"
$rustup = Join-Path $cargoBin "rustup.exe"
if (-not (Test-Path $cargo)) {
    $cargoCommand = Get-Command cargo -ErrorAction SilentlyContinue
    if ($cargoCommand) { $cargo = $cargoCommand.Source }
    else { Stop-Build "Rust/Cargo is required on the maintainer PC." }
}
if (-not (Test-Path $rustup)) {
    $rustupCommand = Get-Command rustup -ErrorAction SilentlyContinue
    if ($rustupCommand) { $rustup = $rustupCommand.Source }
    else { Stop-Build "rustup is required to install Android target standard libraries." }
}
$env:PATH = "$cargoBin;$env:PATH"
& $cargo ndk --version
if ($LASTEXITCODE -ne 0) {
    Stop-Build "cargo-ndk is required. Install it with: cargo install cargo-ndk --locked"
}

$androidTargets = @(
    "aarch64-linux-android",
    "armv7-linux-androideabi",
    "i686-linux-android",
    "x86_64-linux-android"
)
& $rustup target add @androidTargets
if ($LASTEXITCODE -ne 0) { Stop-Build "Could not install the Android Rust target standard libraries." }

$version = (Select-String -Path "Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"').Matches.Groups[1].Value
if (-not $version) { Stop-Build "Could not read package version from Cargo.toml." }

$output = Join-Path $repoRoot $OutputDirectory
if (Test-Path $output) { Remove-Item $output -Recurse -Force }
New-Item -ItemType Directory -Force -Path $output | Out-Null

$targets = @(
    @{ Abi = "arm64-v8a"; Asset = "rejoiner-android-aarch64" },
    @{ Abi = "armeabi-v7a"; Asset = "rejoiner-android-armv7" },
    @{ Abi = "x86"; Asset = "rejoiner-android-i686" },
    @{ Abi = "x86_64"; Asset = "rejoiner-android-x86_64" }
)

foreach ($target in $targets) {
    Write-Host "Building Android ABI $($target.Abi)..." -ForegroundColor Cyan
    & $cargo ndk -t $target.Abi -p 23 build --release --locked
    if ($LASTEXITCODE -ne 0) { Stop-Build "Android build failed for $($target.Abi)." }

    $rustTarget = switch ($target.Abi) {
        "arm64-v8a" { "aarch64-linux-android" }
        "armeabi-v7a" { "armv7-linux-androideabi" }
        "x86" { "i686-linux-android" }
        "x86_64" { "x86_64-linux-android" }
    }
    $binary = Join-Path $repoRoot "target\$rustTarget\release\rejoiner"
    if (-not (Test-Path $binary)) { Stop-Build "Expected binary missing: $binary" }
    Copy-Item $binary (Join-Path $output $target.Asset)
}

if (-not $AndroidOnly) {
    Write-Host "Building Windows x64..." -ForegroundColor Cyan
    & $cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { Stop-Build "Windows release build failed." }
    $windowsBinary = Join-Path $repoRoot "target\release\rejoiner.exe"
    if (-not (Test-Path $windowsBinary)) { Stop-Build "Windows executable missing." }
    Copy-Item $windowsBinary (Join-Path $output "rejoiner-windows-x86_64.exe")
}

$sumLines = foreach ($file in Get-ChildItem $output -File | Sort-Object Name) {
    $hash = (Get-FileHash $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $($file.Name)"
}
$sumLines | Set-Content -Path (Join-Path $output "SHA256SUMS.txt") -Encoding ascii

Write-Host ""
Write-Host "Release artifacts created in $output" -ForegroundColor Green
Write-Host "Package version: $version"
Get-ChildItem $output -File | Select-Object Name, Length | Format-Table -AutoSize
