pub fn is_termux() -> bool {
    std::env::var("TERMUX_VERSION").is_ok()
        || std::env::var("PREFIX").map(|value| value.contains("com.termux")).unwrap_or(false)
        || std::path::Path::new("/data/data/com.termux").exists()
}

use anyhow::{bail, Context, Result};
use std::process::Command;
use crate::config::TargetConfig;

pub fn is_package_installed(package: &str) -> bool {
    if !valid_package(package) { return false; }
    Command::new("pm").args(["path", package]).output()
        .map(|output| output.status.success() && String::from_utf8_lossy(&output.stdout).contains("package:"))
        .unwrap_or(false)
}

pub fn is_process_running(package: &str) -> bool {
    if !valid_package(package) { return false; }
    if let Ok(output) = Command::new("pidof").arg(package).output() {
        if output.status.success() && !String::from_utf8_lossy(&output.stdout).trim().is_empty() { return true; }
    }
    let Ok(output) = Command::new("ps").arg("-A").output() else { return false; };
    if !output.status.success() { return false; }
    String::from_utf8_lossy(&output.stdout).lines().skip(1).any(|line| {
        line.split_whitespace().any(|column| column == package || column.ends_with(&format!("/{package}")))
    })
}

pub fn launch_target(target: &TargetConfig) -> Result<()> {
    if !valid_package(&target.package) { bail!("Invalid Android package identifier"); }
    let link = target_link(target)?;
    let output = Command::new("am")
        .args(["start", "-a", "android.intent.action.VIEW", "-d"])
        .arg(&link)
        .arg("-p")
        .arg(&target.package)
        .output()
        .context("Could not execute Android Activity Manager (am)")?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() || format!("{stdout}{stderr}").to_ascii_lowercase().contains("error:") {
        // Android may echo the full intent URI, including private-server access codes.
        // Never copy command output into logs or the status file.
        bail!("Android rejected the launch request (exit status {}).", output.status.code().unwrap_or(-1));
    }
    Ok(())
}

fn target_link(target: &TargetConfig) -> Result<String> {
    if !target.private_link.is_empty() { return Ok(target.private_link.clone()); }
    if target.place_id.is_empty() { bail!("Target has no Place ID or Roblox link"); }
    let mut values = vec![format!("placeId={}", target.place_id)];
    if !target.access_code.is_empty() { values.push(format!("accessCode={}", encode_component(&target.access_code))); }
    if !target.job_id.is_empty() { values.push(format!("gameInstanceId={}", encode_component(&target.job_id))); }
    Ok(format!("roblox://experiences/start?{}", values.join("&")))
}
fn encode_component(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) { encoded.push(byte as char); }
        else { encoded.push_str(&format!("%{byte:02X}")); }
    }
    encoded
}
fn valid_package(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();
    parts.len() >= 2 && parts.iter().all(|part| !part.is_empty()
        && part.as_bytes()[0].is_ascii_alphanumeric()
        && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encodes_private_server_values() {
        let target = TargetConfig { place_id: "123".into(), access_code: "a b&c".into(), ..TargetConfig::default() };
        assert_eq!(target_link(&target).unwrap(), "roblox://experiences/start?placeId=123&accessCode=a%20b%26c");
    }
    #[test]
    fn preserves_explicit_share_link() {
        let target = TargetConfig { private_link: "https://www.roblox.com/share?code=abc".into(), ..TargetConfig::default() };
        assert_eq!(target_link(&target).unwrap(), target.private_link);
    }
}
