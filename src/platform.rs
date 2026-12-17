#[cfg(not(windows))]
pub fn is_termux() -> bool {
    std::env::var("TERMUX_VERSION").is_ok()
        || std::env::var("PREFIX")
            .map(|value| value.contains("com.termux"))
            .unwrap_or(false)
        || std::path::Path::new("/data/data/com.termux").exists()
}

use crate::{command, config::TargetConfig};
use anyhow::{bail, Context, Result};
use std::time::Duration;

pub fn installed_roblox_packages() -> Vec<String> {
    let Ok(output) = command::run("pm", &["list", "packages"], Duration::from_secs(12)) else {
        return Vec::new();
    };
    if !output.success() {
        return Vec::new();
    }
    let mut packages: Vec<String> = output
        .stdout
        .lines()
        .filter_map(|line| line.strip_prefix("package:"))
        .map(str::trim)
        .filter(|name| name.to_ascii_lowercase().contains("roblox"))
        .map(str::to_owned)
        .collect();
    packages.sort();
    packages.dedup();
    packages
}

pub fn is_package_installed(package: &str) -> Result<bool> {
    if !valid_package(package) {
        bail!("Invalid Android package identifier");
    }
    let output = command::run("pm", &["path", package], Duration::from_secs(5))
        .context("Could not execute Android package manager (pm)")?;
    if output.timed_out {
        bail!("Android package lookup timed out.");
    }
    if !output.success() {
        let response = format!("{} {}", output.stdout, output.stderr).to_ascii_lowercase();
        if package_not_found_response(&response, output.status.code()) {
            return Ok(false);
        }
        bail!(
            "Android package lookup failed (exit status {}).",
            output.status.code().unwrap_or(-1)
        );
    }
    if output
        .stdout
        .lines()
        .any(|line| line.trim().starts_with("package:"))
    {
        Ok(true)
    } else {
        bail!("Android package lookup returned no package path.");
    }
}

pub fn is_process_running(package: &str) -> Result<bool> {
    if !valid_package(package) {
        bail!("Invalid Android package identifier");
    }
    Ok(running_packages(&[package.to_owned()])?.contains(package))
}

pub fn running_packages(packages: &[String]) -> Result<std::collections::HashSet<String>> {
    let mut running = std::collections::HashSet::new();
    let mut fallback = Vec::new();
    for package in packages {
        if !valid_package(package) {
            continue;
        }
        match command::run("pidof", &[package.as_str()], Duration::from_secs(3)) {
            Ok(output) if output.success() && !output.stdout.trim().is_empty() => {
                running.insert(package.clone());
            }
            _ => fallback.push(package.clone()),
        }
    }
    if !fallback.is_empty() {
        let output = command::run("ps", &["-A"], Duration::from_secs(4))
            .context("Could not execute Android process-list fallback (ps)")?;
        if output.timed_out {
            bail!("Android process-list fallback timed out.");
        }
        if !output.success() {
            bail!(
                "Android process-list fallback failed (exit status {}).",
                output.status.code().unwrap_or(-1)
            );
        }
        let mut saw_unobserved = false;
        for package in fallback {
            if crate::process::process_list_contains(&output.stdout, &package) {
                running.insert(package);
            } else {
                saw_unobserved = true;
            }
        }
        // Unreadable /proc/1/status is common on non-rooted Android even when
        // ps -A still lists other users. Fail closed only when ps -A also
        // exposes no other UIDs.
        if saw_unobserved
            && cross_process_visibility_restricted()
            && !ps_exposes_multiple_users(&output.stdout)
        {
            bail!(
                "Android cross-process visibility appears restricted (/proc/1/status is unreadable and ps -A exposes no other users). Roblox absence cannot be verified safely; run rejoiner doctor for details."
            );
        }
    }
    Ok(running)
}

/// A conservative signal that this app can inspect its own proc entry but not
/// PID 1. This is a hint of cross-process visibility restrictions, not proof
/// that every Android process is hidden or visible.
pub fn cross_process_visibility_restricted() -> bool {
    process_visibility_is_limited(
        std::fs::read("/proc/self/status").is_ok(),
        std::fs::read("/proc/1/status").is_ok(),
    )
}

fn process_visibility_is_limited(self_status_readable: bool, init_status_readable: bool) -> bool {
    self_status_readable && !init_status_readable
}

fn ps_exposes_multiple_users(output: &str) -> bool {
    let mut first_user: Option<&str> = None;
    for line in output
        .lines()
        .filter(|line| !line.trim().is_empty())
        .skip(1)
    {
        let Some(user) = line.split_whitespace().next() else {
            continue;
        };
        match first_user {
            None => first_user = Some(user),
            Some(existing) if existing != user => return true,
            Some(_) => {}
        }
    }
    false
}

fn package_not_found_response(response: &str, exit_code: Option<i32>) -> bool {
    (response.trim().is_empty() && exit_code == Some(1))
        || [
            "package not found",
            "unknown package",
            "no packages found",
            "was not found",
        ]
        .iter()
        .any(|phrase| response.contains(phrase))
}

pub fn launch_target(target: &TargetConfig) -> Result<()> {
    if !valid_package(&target.package) {
        bail!("Invalid Android package identifier");
    }
    let link = target_link(target)?;
    let output = command::run(
        "am",
        &[
            "start",
            "-a",
            "android.intent.action.VIEW",
            "-d",
            &link,
            "-p",
            &target.package,
        ],
        Duration::from_secs(15),
    )
    .context("Could not execute Android Activity Manager (am)")?;
    if !output.success()
        || format!("{}{}", output.stdout, output.stderr)
            .to_ascii_lowercase()
            .contains("error:")
    {
        // Android may echo the full intent URI, including private-server access codes.
        // Never copy command output into logs or the status file.
        bail!(
            "Android rejected the launch request (exit status {}).",
            output.status.code().unwrap_or(-1)
        );
    }
    Ok(())
}

pub(crate) fn target_link(target: &TargetConfig) -> Result<String> {
    if !target.private_link.is_empty() {
        return Ok(target.private_link.clone());
    }
    if target.place_id.is_empty() {
        bail!("Target has no Place ID or Roblox link");
    }
    let mut values = vec![format!("placeId={}", target.place_id)];
    if !target.access_code.is_empty() {
        values.push(format!(
            "accessCode={}",
            encode_component(&target.access_code)
        ));
    }
    if !target.job_id.is_empty() {
        values.push(format!(
            "gameInstanceId={}",
            encode_component(&target.job_id)
        ));
    }
    Ok(format!("roblox://experiences/start?{}", values.join("&")))
}

fn encode_component(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

pub(crate) fn valid_package(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();
    parts.len() >= 2
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.as_bytes()[0].is_ascii_alphanumeric()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_private_server_values() {
        let target = TargetConfig {
            place_id: "123".into(),
            access_code: "a b&c".into(),
            ..TargetConfig::default()
        };
        assert_eq!(
            target_link(&target).unwrap(),
            "roblox://experiences/start?placeId=123&accessCode=a%20b%26c"
        );
    }

    #[test]
    fn proc_visibility_probe_requires_self_access_and_detects_hidden_init() {
        assert!(process_visibility_is_limited(true, false));
        assert!(!process_visibility_is_limited(true, true));
        assert!(!process_visibility_is_limited(false, false));
    }

    #[test]
    fn ps_multi_user_check_distinguishes_self_only_from_cross_user_output() {
        let self_only = "USER PID NAME\nu0_a60 100 com.termux\nu0_a60 101 ps\n";
        let multi_user = "USER PID NAME\nroot 1 init\nu0_a60 100 com.termux\n";
        assert!(!ps_exposes_multiple_users(""));
        assert!(!ps_exposes_multiple_users("USER PID NAME\n"));
        assert!(!ps_exposes_multiple_users(self_only));
        assert!(ps_exposes_multiple_users(multi_user));
    }

    #[test]
    fn package_not_found_is_distinguished_from_package_manager_errors() {
        assert!(package_not_found_response(
            "Error: package not found",
            Some(1)
        ));
        assert!(package_not_found_response("unknown package", Some(1)));
        assert!(package_not_found_response("", Some(1)));
        assert!(!package_not_found_response("", Some(2)));
        assert!(!package_not_found_response("Permission denied", Some(1)));
        assert!(!package_not_found_response("daemon unavailable", Some(1)));
    }

    #[test]
    fn preserves_explicit_share_link() {
        let target = TargetConfig {
            private_link: "https://www.roblox.com/share?code=abc".into(),
            ..TargetConfig::default()
        };
        assert_eq!(target_link(&target).unwrap(), target.private_link);
    }
}
