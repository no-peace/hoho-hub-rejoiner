use anyhow::{bail, Context, Result};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, IsTerminal, Read, Write},
    path::Path,
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[cfg(target_os = "android")]
use crate::fsutil;
use crate::{paths::AppPaths, ui};

const MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner/main/updates/stable.json";
const CHECK_INTERVAL: u64 = 24 * 60 * 60;
const MAX_BINARY_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Deserialize)]
struct UpdateManifest {
    schema_version: u32,
    enabled: bool,
    channel: String,
    version: String,
    tag: String,
    #[serde(default)]
    #[cfg_attr(not(test), allow(dead_code))]
    apk_version: Option<String>,
}
#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<ReleaseAsset>,
}
#[derive(Debug, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

pub fn run() -> Result<()> {
    let paths = AppPaths::discover()?;
    match check_and_prompt(&paths, true)? {
        CheckResult::Current => println!("You are running the latest enabled stable release."),
        CheckResult::Disabled => println!("Stable updates are currently disabled by the maintainer."),
        CheckResult::Unavailable => println!("Update check unavailable. Check your connection and try again later."),
        CheckResult::Available(version) => {
            #[cfg(windows)]
            println!("Update v{version} was downloaded and scheduled. Close Rejoiner so the replacement can complete.");
            #[cfg(not(windows))]
            println!("Update v{version} was installed. Relaunch Rejoiner to use the new version.");
        }
        CheckResult::Declined(version) => println!("Update v{version} was not installed."),
        CheckResult::NotInteractive => println!("An update is available. Run 'rejoiner update' in an interactive terminal session to install it."),
        CheckResult::Throttled => println!("Update check was performed recently. Try again later."),
    }
    Ok(())
}

pub enum CheckResult {
    Current,
    Disabled,
    Unavailable,
    Available(Version),
    Declined(Version),
    NotInteractive,
    Throttled,
}

pub fn check_and_prompt(paths: &AppPaths, force: bool) -> Result<CheckResult> {
    if !cfg!(any(windows, target_os = "android")) {
        return Ok(CheckResult::Unavailable);
    }
    if !force && !due_for_check(paths) {
        return Ok(CheckResult::Throttled);
    }
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(12))
        .redirects(5)
        .build();
    let download_agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .redirects(5)
        .build();
    let manifest_url = if force {
        let ts = now_seconds();
        format!("{MANIFEST_URL}?t={ts}")
    } else {
        MANIFEST_URL.to_owned()
    };
    let manifest_body = match agent
        .get(&manifest_url)
        .set(
            "User-Agent",
            concat!("Hoho-Rejoiner/", env!("CARGO_PKG_VERSION")),
        )
        .set("Cache-Control", "no-cache, no-store, max-age=0")
        .call()
    {
        Ok(response) if response.get_url().starts_with("https://") => response.into_string().ok(),
        _ => None,
    };
    let Some(manifest) = manifest_body
        .as_deref()
        .and_then(|body| serde_json::from_str::<UpdateManifest>(body).ok())
    else {
        return Ok(CheckResult::Unavailable);
    };
    if manifest.schema_version != 1 || manifest.channel != "stable" {
        return Ok(CheckResult::Unavailable);
    }
    if !manifest.enabled {
        return Ok(CheckResult::Disabled);
    }
    let remote = match Version::parse(&manifest.version) {
        Ok(value) if manifest.tag == format!("v{value}") => value,
        _ => return Ok(CheckResult::Unavailable),
    };
    let local = Version::parse(env!("CARGO_PKG_VERSION"))?;
    if remote <= local {
        record_check(paths);
        return Ok(CheckResult::Current);
    }

    println!();
    ui::header("Hoho Rejoiner · Update available", &remote.to_string());
    println!("  Installed: v{local}");
    println!("  Available: v{remote}");
    println!("  The maintainer has enabled this stable release.");
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Ok(CheckResult::NotInteractive);
    }
    print!("\nDownload and install this update now? [y/N]: ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        record_check(paths);
        return Ok(CheckResult::Declined(remote));
    }
    install_release(paths, &agent, &download_agent, &manifest)?;
    record_check(paths);
    Ok(CheckResult::Available(remote))
}

fn due_for_check(paths: &AppPaths) -> bool {
    let file = paths.runtime_dir.join("last-update-check");
    let last = fs::read_to_string(file)
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(0);
    now_seconds().saturating_sub(last) >= CHECK_INTERVAL
}

fn record_check(paths: &AppPaths) {
    let _ = paths.ensure_directories();
    let _ = fs::write(
        paths.runtime_dir.join("last-update-check"),
        now_seconds().to_string(),
    );
}

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn install_release(
    paths: &AppPaths,
    agent: &ureq::Agent,
    download_agent: &ureq::Agent,
    manifest: &UpdateManifest,
) -> Result<()> {
    if !cfg!(any(target_os = "android", windows)) {
        bail!("Automatic binary updates are supported on Android/Termux and Windows.");
    }
    let api_url = format!(
        "https://api.github.com/repos/no-peace/hoho-hub-rejoiner/releases/tags/{}",
        manifest.tag
    );
    let release_resp = agent
        .get(&api_url)
        .set(
            "User-Agent",
            concat!("Hoho-Rejoiner/", env!("CARGO_PKG_VERSION")),
        )
        .set("Accept", "application/vnd.github+json")
        .call()
        .context("Could not retrieve the published GitHub release")?;
    if !release_resp.get_url().starts_with("https://") {
        bail!("GitHub release metadata redirected to a non-HTTPS URL.");
    }
    let release_body = release_resp
        .into_string()
        .context("GitHub returned an unreadable release response")?;
    let release: Release = serde_json::from_str(&release_body)
        .context("GitHub returned an invalid release response")?;
    if release.tag_name != manifest.tag || release.draft || release.prerelease {
        bail!("The enabled update is not a published stable GitHub release.");
    }

    let (preferred_asset_name, legacy_asset_name) = if cfg!(windows) {
        if std::env::consts::ARCH != "x86_64" {
            bail!("Automatic Windows updates currently support x86_64 only.");
        }
        (
            format!("rejoiner-windows-x86_64-{}.exe", manifest.tag),
            "rejoiner-windows-x86_64.exe".to_owned(),
        )
    } else {
        let arch = match std::env::consts::ARCH {
            "aarch64" => "aarch64",
            "arm" => "armv7",
            "x86" => "i686",
            "x86_64" => "x86_64",
            other => bail!("Unsupported Android architecture: {other}"),
        };
        (
            format!("rejoiner-android-{arch}-{}", manifest.tag),
            format!("rejoiner-android-{arch}"),
        )
    };
    let asset = release
        .assets
        .iter()
        .find(|asset| asset.name == preferred_asset_name)
        .or_else(|| {
            release
                .assets
                .iter()
                .find(|asset| asset.name == legacy_asset_name)
        })
        .context("This release does not include a binary for this device architecture")?;
    let asset_name = asset.name.clone();
    let sums = release
        .assets
        .iter()
        .find(|asset| asset.name == "SHA256SUMS.txt")
        .context("The release is missing SHA256SUMS.txt")?;
    let expected_asset_prefix = format!(
        "https://github.com/no-peace/hoho-hub-rejoiner/releases/download/{}/",
        manifest.tag
    );
    if !asset
        .browser_download_url
        .starts_with(&expected_asset_prefix)
        || !sums
            .browser_download_url
            .starts_with(&expected_asset_prefix)
    {
        bail!("GitHub returned an unexpected release asset URL.");
    }

    let stage_dir = paths
        .runtime_dir
        .join(format!("update-{}", std::process::id()));
    fs::create_dir_all(&stage_dir)?;
    let staged = stage_dir.join("rejoiner.new");
    let result = (|| -> Result<()> {
        download_to(download_agent, &asset.browser_download_url, &staged)?;
        let sums_text = read_url(agent, &sums.browser_download_url)?;
        let expected = sums_text
            .lines()
            .find_map(|line| {
                let mut parts = line.split_whitespace();
                let hash = parts.next()?;
                let name = parts.next()?.trim_start_matches('*');
                (name == asset_name).then(|| hash.to_ascii_lowercase())
            })
            .context("No checksum entry exists for this architecture")?;
        let actual = sha256(&staged)?;
        if expected != actual {
            bail!("Downloaded binary failed SHA-256 verification.");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))?;
        }
        let output = Command::new(&staged)
            .arg("--version")
            .output()
            .context("Downloaded binary could not be executed for its version check")?;
        if !output.status.success() {
            bail!("Downloaded binary failed its version check.");
        }
        let reported = String::from_utf8_lossy(&output.stdout);
        let reported_version = reported_binary_version(&reported);
        if reported_version.as_ref() != Some(&Version::parse(&manifest.version)?) {
            bail!("Downloaded binary version does not exactly match the update manifest.");
        }
        #[cfg(any(windows, target_os = "android"))]
        let current =
            std::env::current_exe().context("Could not locate the installed executable")?;
        #[cfg(windows)]
        {
            schedule_windows_update(paths, &stage_dir, &staged, &current, &manifest.version)?;
            Ok(())
        }
        #[cfg(target_os = "android")]
        {
            let previous = stage_dir.join("rejoiner.previous");
            fs::copy(&current, &previous).context("Could not stage the temporary rollback copy")?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&previous, fs::Permissions::from_mode(0o755))?;
            }
            fsutil::atomic_replace(&staged, &current)
                .context("Could not replace the installed executable")?;
            let verify = Command::new(&current).arg("--version").output();
            let valid = verify
                .map(|output| {
                    output.status.success()
                        && reported_binary_version(&String::from_utf8_lossy(&output.stdout))
                            == Version::parse(&manifest.version).ok()
                })
                .unwrap_or(false);
            if !valid {
                fsutil::atomic_replace(&previous, &current)
                    .context("New binary failed after replacement and rollback also failed")?;
                bail!("New binary failed its post-install check; previous version restored.");
            }
            Ok(())
        }
        #[cfg(not(any(windows, target_os = "android")))]
        {
            bail!("Automatic binary updates are supported on Android/Termux and Windows.");
        }
    })();
    // Android replaces the running executable synchronously, so its staging
    // directory can be removed here. Windows hands cleanup to the detached
    // PowerShell helper, which still needs the staged binary and script after
    // this process exits. On Windows, clean up only when scheduling failed.
    #[cfg(target_os = "android")]
    let _ = fs::remove_dir_all(&stage_dir);
    #[cfg(windows)]
    if result.is_err() {
        let _ = fs::remove_dir_all(&stage_dir);
    }
    result
}

#[cfg(windows)]
fn schedule_windows_update(
    paths: &AppPaths,
    stage_dir: &Path,
    staged: &Path,
    current: &Path,
    version: &str,
) -> Result<()> {
    let script = stage_dir.join("apply-update.ps1");
    let log_path = paths.log_dir.join("update.log");
    let script_body = r#"
param(
    [Parameter(Mandatory=$true)][string]$Target,
    [Parameter(Mandatory=$true)][string]$Staged,
    [Parameter(Mandatory=$true)][string]$Version,
    [Parameter(Mandatory=$true)][int]$ParentPid,
    [Parameter(Mandatory=$true)][string]$LogPath
)
$ErrorActionPreference = "Stop"
$backup = "$Target.rollback"
function Move-WithRetry([string]$From, [string]$To) {
    for ($i = 0; $i -lt 15; $i++) {
        try {
            Move-Item -LiteralPath $From -Destination $To -Force
            return
        }
        catch {
            if ($i -eq 14) { throw }
            Start-Sleep -Milliseconds 300
        }
    }
}
try {
    Wait-Process -Id $ParentPid -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 200
    if (Test-Path -LiteralPath $backup) { Remove-Item -LiteralPath $backup -Force -ErrorAction SilentlyContinue }
    Move-WithRetry $Target $backup
    try {
        Move-WithRetry $Staged $Target
        $reported = (& $Target --version | Out-String).Trim()
        $reportedVersion = ($reported -split '\s+')[-1]
        if ($LASTEXITCODE -ne 0 -or $reportedVersion -cne $Version) {
            throw "Updated executable failed its exact version check (got '$reportedVersion', expected '$Version')."
        }
    }
    catch {
        if (Test-Path -LiteralPath $Target) { Remove-Item -LiteralPath $Target -Force -ErrorAction SilentlyContinue }
        if (Test-Path -LiteralPath $backup) { Move-WithRetry $backup $Target }
        throw
    }
    if (Test-Path -LiteralPath $backup) { Remove-Item -LiteralPath $backup -Force -ErrorAction SilentlyContinue }
}
catch {
    try {
        $parent = Split-Path -Parent $LogPath
        if ($parent) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
        $stamp = [DateTimeOffset]::UtcNow.ToString("yyyy-MM-dd HH:mm:ss 'UTC'")
        Add-Content -LiteralPath $LogPath -Value "[$stamp] Windows self-update to v$Version failed: $($_.Exception.Message)"
    }
    catch {}
    throw
}
finally {
    Remove-Item -LiteralPath (Split-Path -Parent $Staged) -Recurse -Force -ErrorAction SilentlyContinue
}
"#;
    fs::write(&script, script_body).context("Could not prepare the Windows update helper")?;
    Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script)
        .arg("-Target")
        .arg(current)
        .arg("-Staged")
        .arg(staged)
        .arg("-Version")
        .arg(version)
        .arg("-ParentPid")
        .arg(std::process::id().to_string())
        .arg("-LogPath")
        .arg(&log_path)
        .spawn()
        .context("Could not start the Windows update helper")?;
    Ok(())
}

fn reported_binary_version(output: &str) -> Option<Version> {
    output
        .split_whitespace()
        .last()
        .and_then(|value| Version::parse(value).ok())
}

fn download_to(agent: &ureq::Agent, url: &str, path: &Path) -> Result<()> {
    let response = agent
        .get(url)
        .set(
            "User-Agent",
            concat!("Hoho-Rejoiner/", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .context("Could not download the release binary")?;
    if !response.get_url().starts_with("https://") {
        bail!("Release binary download redirected to a non-HTTPS URL.");
    }
    let mut file = fs::File::create(path)?;
    let mut limited = response.into_reader().take(MAX_BINARY_BYTES + 1);
    let written = io::copy(&mut limited, &mut file)?;
    if written > MAX_BINARY_BYTES {
        let _ = fs::remove_file(path);
        bail!("Downloaded release binary exceeded the {MAX_BINARY_BYTES}-byte size limit.");
    }
    file.sync_all()?;
    Ok(())
}

fn read_url(agent: &ureq::Agent, url: &str) -> Result<String> {
    let response = agent
        .get(url)
        .set(
            "User-Agent",
            concat!("Hoho-Rejoiner/", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .context("Could not download release checksums")?;
    if !response.get_url().starts_with("https://") {
        bail!("Release checksum download redirected to a non-HTTPS URL.");
    }
    response
        .into_string()
        .context("Release checksum file is not valid text")
}

fn sha256(path: &Path) -> Result<String> {
    let file = fs::File::open(path)
        .with_context(|| format!("Could not open {} for SHA-256 verification", path.display()))?;
    sha256_reader(file)
}

fn sha256_reader(mut reader: impl Read) -> Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::{reported_binary_version, sha256_reader};
    use semver::Version;

    #[test]
    fn stable_env_and_json_manifests_remain_in_sync() {
        let json: super::UpdateManifest =
            serde_json::from_str(include_str!("../updates/stable.json")).unwrap();
        let mut values = std::collections::BTreeMap::new();
        for line in include_str!("../updates/stable.env").lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, value) = line.split_once('=').unwrap();
            assert!(
                values.insert(key, value).is_none(),
                "duplicate field: {key}"
            );
        }
        let schema_version = json.schema_version.to_string();
        let enabled = json.enabled.to_string();
        assert_eq!(
            values.get("schema_version").copied(),
            Some(schema_version.as_str())
        );
        assert_eq!(values.get("enabled").copied(), Some(enabled.as_str()));
        assert_eq!(values.get("channel").copied(), Some(json.channel.as_str()));
        assert_eq!(values.get("version").copied(), Some(json.version.as_str()));
        assert_eq!(values.get("tag").copied(), Some(json.tag.as_str()));
        assert_eq!(
            values.get("apk_version").copied(),
            json.apk_version.as_deref()
        );
    }

    #[test]
    fn parses_the_cli_version_as_a_semver_token() {
        assert_eq!(
            reported_binary_version("rejoiner 1.2.3\n"),
            Some(Version::new(1, 2, 3))
        );
    }

    #[test]
    fn rejects_version_substrings_and_unrelated_suffixes() {
        assert_eq!(
            reported_binary_version("rejoiner 1.2.30"),
            Some(Version::new(1, 2, 30))
        );
        assert_eq!(
            reported_binary_version("rejoiner 1.2.3-extra"),
            Some(Version::parse("1.2.3-extra").unwrap())
        );
        assert_eq!(reported_binary_version("rejoiner version-1.2.3"), None);
        assert_eq!(reported_binary_version("rejoiner 1.2.3 malicious"), None);
    }

    #[test]
    fn calculates_sha256_without_external_commands() {
        let digest = sha256_reader(&b"abc"[..]).unwrap();
        assert_eq!(
            digest,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn calculates_the_empty_input_digest() {
        let digest = sha256_reader(&b""[..]).unwrap();
        assert_eq!(
            digest,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
