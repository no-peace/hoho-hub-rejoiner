param(
    [string]$NdkPath = $env:ANDROID_NDK_HOME,
    [string]$OutputDirectory = "dist\release",
    [switch]$AndroidOnly,
    [switch]$WindowsOnly
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

function Stop-Build([string]$Message) {
    Write-Error $Message
    exit 1
}

if ($AndroidOnly -and $WindowsOnly) {
    Stop-Build "Choose either -AndroidOnly or -WindowsOnly, not both."
}

$buildAndroid = -not $WindowsOnly
$buildWindows = -not $AndroidOnly
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
$cargo = Join-Path $cargoBin "cargo.exe"
$rustup = Join-Path $cargoBin "rustup.exe"

if (-not (Test-Path $cargo)) {
    $cargoCommand = Get-Command cargo -ErrorAction SilentlyContinue
    if ($cargoCommand) { $cargo = $cargoCommand.Source }
    else { Stop-Build "Rust/Cargo is required on the maintainer PC." }
}
$env:PATH = "$cargoBin;$env:PATH"

if ($buildAndroid) {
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
        Stop-Build "Android NDK not found. Set ANDROID_NDK_HOME or pass -NdkPath. The script never installs or modifies your SDK."
    }
    $env:ANDROID_NDK_HOME = (Resolve-Path $NdkPath).Path

    if (-not (Test-Path $rustup)) {
        $rustupCommand = Get-Command rustup -ErrorAction SilentlyContinue
        if ($rustupCommand) { $rustup = $rustupCommand.Source }
        else { Stop-Build "rustup is required to install Android target standard libraries." }
    }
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
}

$version = (Select-String -Path "Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"').Matches.Groups[1].Value
if (-not $version) { Stop-Build "Could not read package version from Cargo.toml." }

$repoRootFull = [System.IO.Path]::GetFullPath($repoRoot).TrimEnd('\')
$output = [System.IO.Path]::GetFullPath((Join-Path $repoRoot $OutputDirectory))
$repoPrefix = $repoRootFull + '\'
if (-not $output.StartsWith($repoPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
    Stop-Build "OutputDirectory must be a child directory of the repository; refusing to clean an external path."
}
if (Test-Path $output -PathType Leaf) {
    Stop-Build "OutputDirectory points to a file, not a directory."
}

# Do not follow junctions/symlinks while validating a directory that will be deleted.
$relativeOutput = $output.Substring($repoPrefix.Length)
$cursor = $repoRootFull
foreach ($segment in ($relativeOutput -split '[\\/]+')) {
    if (-not $segment) { continue }
    $cursor = Join-Path $cursor $segment
    if (Test-Path $cursor) {
        $item = Get-Item -LiteralPath $cursor -Force
        if (($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
            Stop-Build "OutputDirectory contains a junction or symbolic link; refusing to remove it."
        }
    }
}
if (-not $WindowsOnly -and -not $AndroidOnly -and (Test-Path $output)) {
    Remove-Item -LiteralPath $output -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $output | Out-Null

if ($buildAndroid) {
    $targets = @(
        @{ Abi = "arm64-v8a"; RustTarget = "aarch64-linux-android"; Asset = "rejoiner-android-aarch64-v$version" },
        @{ Abi = "armeabi-v7a"; RustTarget = "armv7-linux-androideabi"; Asset = "rejoiner-android-armv7-v$version" },
        @{ Abi = "x86"; RustTarget = "i686-linux-android"; Asset = "rejoiner-android-i686-v$version" },
        @{ Abi = "x86_64"; RustTarget = "x86_64-linux-android"; Asset = "rejoiner-android-x86_64-v$version" }
    )

    foreach ($target in $targets) {
        Write-Host "Building Android ABI $($target.Abi)..." -ForegroundColor Cyan
        & $cargo ndk -t $target.Abi -p 23 build --release --locked
        if ($LASTEXITCODE -ne 0) { Stop-Build "Android build failed for $($target.Abi)." }

        $binary = Join-Path $repoRoot "target\$($target.RustTarget)\release\rejoiner"
        if (-not (Test-Path $binary)) { Stop-Build "Expected Android binary missing: $binary" }
        Copy-Item $binary (Join-Path $output $target.Asset)
    }
}

if ($buildWindows) {
    Write-Host "Building Windows x64..." -ForegroundColor Cyan
    & $cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { Stop-Build "Windows release build failed." }
    $windowsBinary = Join-Path $repoRoot "target\release\rejoiner.exe"
    if (-not (Test-Path $windowsBinary)) { Stop-Build "Windows executable missing." }
    Copy-Item $windowsBinary (Join-Path $output "rejoiner-windows-x86_64-v$version.exe")
}

$sha256 = [System.Security.Cryptography.SHA256]::Create()
try {
    $sumLines = foreach ($file in Get-ChildItem $output -File | Where-Object { $_.Name -ne "SHA256SUMS.txt" } | Sort-Object Name) {
        $stream = [System.IO.File]::OpenRead($file.FullName)
        try {
            $hash = ([System.BitConverter]::ToString($sha256.ComputeHash($stream)) -replace '-', '').ToLowerInvariant()
        }
        finally {
            $stream.Dispose()
        }
        "$hash  $($file.Name)"
    }
}
finally {
    $sha256.Dispose()
}
if (-not $sumLines) { Stop-Build "No release binaries were produced." }
[System.IO.File]::WriteAllText(
    (Join-Path $output "SHA256SUMS.txt"),
    (($sumLines -join "`n") + "`n"),
    [System.Text.UTF8Encoding]::new($false)
)

Write-Host ""
Write-Host "Release artifacts created in $output" -ForegroundColor Green
Write-Host "Package version: $version"
Get-ChildItem $output -File | Select-Object Name, Length | Format-Table -AutoSize
