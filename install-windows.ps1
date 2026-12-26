$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$Repository = "no-peace/hoho-hub-rejoiner-releases"
$InstallDirectory = Join-Path $env:LOCALAPPDATA "Programs\HohoRejoiner"
$Executable = Join-Path $InstallDirectory "rejoiner.exe"
$ManifestUrl = "https://raw.githubusercontent.com/$Repository/main/updates/stable.json"
$ApiBase = "https://api.github.com/repos/$Repository"
$Stage = Join-Path $env:TEMP ("hoho-rejoiner-" + [guid]::NewGuid().ToString("N"))
$Backup = Join-Path $InstallDirectory "rejoiner.rollback.exe"

function Stop-Install([string]$Message) {
    throw $Message
}

function Get-ExecutableVersion([string]$Path) {
    $output = (& $Path --version 2>&1 | Out-String).Trim()
    if ($LASTEXITCODE -ne 0) {
        Stop-Install "Executable failed its version check: $Path"
    }

    $pattern = '(?:^|\s)(?<version>\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?)$'
    $match = [regex]::Match($output, $pattern)
    if (-not $match.Success) {
        Stop-Install "Executable returned an invalid version string: $output"
    }

    return $match.Groups['version'].Value
}

try {
    New-Item -ItemType Directory -Force -Path $Stage | Out-Null
    Write-Host "Checking Hoho Rejoiner stable release..." -ForegroundColor Cyan
    $cacheBust = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $manifest = Invoke-RestMethod -UseBasicParsing -TimeoutSec 30 -Uri "${ManifestUrl}?t=$cacheBust" -Headers @{ "User-Agent" = "Hoho-Rejoiner-Installer"; "Cache-Control" = "no-cache" }
    if ($manifest.schema_version -ne 1 -or $manifest.channel -ne "stable") {
        Stop-Install "The stable release manifest is invalid."
    }
    if ($manifest.enabled -isnot [bool]) {
        Stop-Install "The stable release manifest is missing a valid Boolean 'enabled' field."
    }
    if (-not $manifest.enabled) {
        Stop-Install "The stable release channel is disabled by the maintainer. No files were installed or changed."
    }
    if ($manifest.version -notmatch '^\d+\.\d+\.\d+([+-][A-Za-z0-9.-]+)?$' -or $manifest.tag -ne "v$($manifest.version)") {
        Stop-Install "The stable release version or tag is invalid."
    }

    try {
        $release = Invoke-RestMethod -UseBasicParsing -TimeoutSec 30 -Uri "$ApiBase/releases/tags/$($manifest.tag)" -Headers @{ "User-Agent" = "Hoho-Rejoiner-Installer"; "Accept" = "application/vnd.github+json" }
    }
    catch {
        $statusCode = $null
        if ($_.Exception.Response -and $_.Exception.Response.StatusCode) {
            $statusCode = [int]$_.Exception.Response.StatusCode
        }
        if ($statusCode -eq 404) {
            Stop-Install "No published GitHub Release exists for stable tag '$($manifest.tag)'. Publish that tag with the required Windows executable and SHA256SUMS.txt, then enable the stable manifest."
        }
        Stop-Install "Could not retrieve GitHub Release '$($manifest.tag)': $($_.Exception.Message)"
    }
    if ($release.tag_name -ne $manifest.tag -or $release.draft -or $release.prerelease) {
        Stop-Install "The configured tag is not a published stable release."
    }
    if (-not $release.assets) {
        Stop-Install "The published release has no downloadable assets."
    }
    $AssetName = "rejoiner-windows-x86_64-$($manifest.tag).exe"
    $LegacyAssetName = "rejoiner-windows-x86_64.exe"
    $asset = $release.assets | Where-Object { $_.name -eq $AssetName } | Select-Object -First 1
    if (-not $asset) {
        $asset = $release.assets | Where-Object { $_.name -eq $LegacyAssetName } | Select-Object -First 1
        if ($asset) { $AssetName = $LegacyAssetName }
    }
    $sums = $release.assets | Where-Object name -eq "SHA256SUMS.txt" | Select-Object -First 1
    if (-not $asset -or -not $sums) {
        Stop-Install "The release is missing the Windows executable or SHA256SUMS.txt."
    }
    if ([string]::IsNullOrWhiteSpace($asset.browser_download_url) -or [string]::IsNullOrWhiteSpace($sums.browser_download_url)) {
        Stop-Install "The release contains an asset without a download URL."
    }
    $releaseHost = "https://" + "github.com/" + $Repository + "/releases/download/" + $manifest.tag + "/"
    if (-not $asset.browser_download_url.StartsWith($releaseHost, [System.StringComparison]::OrdinalIgnoreCase) -or -not $sums.browser_download_url.StartsWith($releaseHost, [System.StringComparison]::OrdinalIgnoreCase)) {
        Stop-Install "GitHub returned an unexpected release asset URL."
    }

    $binaryPath = Join-Path $Stage $AssetName
    $sumsPath = Join-Path $Stage "SHA256SUMS.txt"
    Invoke-WebRequest -UseBasicParsing -TimeoutSec 180 -Uri $asset.browser_download_url -OutFile $binaryPath
    Invoke-WebRequest -UseBasicParsing -TimeoutSec 30 -Uri $sums.browser_download_url -OutFile $sumsPath

    $sumLine = Get-Content $sumsPath | Where-Object { $_ -match ('\s+\*?' + [regex]::Escape($AssetName) + '$') } | Select-Object -First 1
    if (-not $sumLine -or $sumLine -notmatch '^([a-fA-F0-9]{64})\s+') {
        Stop-Install "The checksum file has no valid entry for the Windows binary."
    }
    $expectedHash = $Matches[1].ToLowerInvariant()
    $sha256 = [System.Security.Cryptography.SHA256]::Create()
    try {
        $stream = [System.IO.File]::OpenRead($binaryPath)
        try {
            $actualHash = ([System.BitConverter]::ToString($sha256.ComputeHash($stream)) -replace '-', '').ToLowerInvariant()
        }
        finally {
            $stream.Dispose()
        }
    }
    finally {
        $sha256.Dispose()
    }
    if ($actualHash -ne $expectedHash) {
        Stop-Install "The downloaded Windows binary failed SHA-256 verification."
    }

    $reportedVersion = Get-ExecutableVersion $binaryPath
    if ($reportedVersion -cne $manifest.version) {
        Stop-Install "Downloaded executable version mismatch: expected $($manifest.version), got $reportedVersion."
    }

    New-Item -ItemType Directory -Force -Path $InstallDirectory | Out-Null
    if (Test-Path $Backup) { Remove-Item $Backup -Force }
    if (Test-Path $Executable) { Move-Item $Executable $Backup }
    try {
        Move-Item $binaryPath $Executable -Force
        $installedVersion = Get-ExecutableVersion $Executable
        if ($installedVersion -cne $manifest.version) {
            throw "Installed executable version mismatch: expected $($manifest.version), got $installedVersion."
        }
    }
    catch {
        if (Test-Path $Executable) { Remove-Item $Executable -Force }
        if (Test-Path $Backup) { Move-Item $Backup $Executable -Force }
        throw
    }
    if (Test-Path $Backup) { Remove-Item $Backup -Force }

    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $pathEntries = @($userPath -split ";" | Where-Object { $_ })
    if ($pathEntries -notcontains $InstallDirectory) {
        [Environment]::SetEnvironmentVariable("Path", (($pathEntries + $InstallDirectory) -join ";"), "User")
        Write-Host "Added the Rejoiner install directory to your user PATH. Open a new terminal to use it." -ForegroundColor Yellow
    }

    Write-Host "Hoho Rejoiner $($manifest.version) installed successfully." -ForegroundColor Green
    Write-Host "Executable: $Executable"
    Write-Host "Configuration is preserved at: $env:APPDATA\hoho-rejoiner\config.json"

    $ocrDll = Join-Path ($env:WINDIR) "System32\Windows.Media.Ocr.dll"
    $hasTesseract = [bool](Get-Command tesseract.exe -ErrorAction SilentlyContinue) -or
        (Test-Path (Join-Path $env:LOCALAPPDATA "HohoRejoiner\ocr\tesseract.exe")) -or
        (Test-Path (Join-Path $env:LOCALAPPDATA "Programs\Tesseract-OCR\tesseract.exe")) -or
        (Test-Path "C:\Program Files\Tesseract-OCR\tesseract.exe")
    if (-not (Test-Path $ocrDll) -and -not $hasTesseract) {
        Write-Host "Note: Windows.Media.Ocr.dll was not found on this Windows build (common on N/KN, LTSC, or stripped ISOs)." -ForegroundColor Yellow
        Write-Host "      Run 'rejoiner config ocr --install-fallback' to install Tesseract OCR automatically for disconnect detection." -ForegroundColor Yellow
    }

    Write-Host "Run: rejoiner"
}
finally {
    if (Test-Path $Stage) { Remove-Item $Stage -Recurse -Force -ErrorAction SilentlyContinue }
}
