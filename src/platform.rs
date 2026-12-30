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
#[cfg(not(windows))]
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

#[cfg(not(windows))]
static LOCAL_SCREENSHOT_SEQUENCE: AtomicU64 = AtomicU64::new(1);

pub fn installed_roblox_packages() -> Vec<String> {
    #[cfg(not(windows))]
    let output_res = if can_use_root_shell() {
        run_privileged("/system/bin/pm list packages", Duration::from_secs(12))
    } else {
        command::run("pm", &["list", "packages"], Duration::from_secs(12))
    };
    #[cfg(windows)]
    let output_res = command::run("pm", &["list", "packages"], Duration::from_secs(12));
    let Ok(output) = output_res else {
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
    #[cfg(not(windows))]
    let output = if can_use_root_shell() {
        run_privileged(
            &format!("/system/bin/pm path {package}"),
            Duration::from_secs(5),
        )
        .context("Could not execute Android package manager (pm)")?
    } else {
        command::run("pm", &["path", package], Duration::from_secs(5))
            .context("Could not execute Android package manager (pm)")?
    };
    #[cfg(windows)]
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
    let restricted = cross_process_visibility_restricted();
    #[cfg(not(windows))]
    let use_root = restricted && can_use_root_shell();
    #[cfg(windows)]
    let use_root = false;

    for package in packages {
        if !valid_package(package) {
            continue;
        }
        #[cfg(not(windows))]
        let result = if use_root {
            run_privileged(&format!("pidof {package}"), Duration::from_secs(3))
        } else {
            command::run("pidof", &[package.as_str()], Duration::from_secs(3))
        };
        #[cfg(windows)]
        let result = command::run("pidof", &[package.as_str()], Duration::from_secs(3));

        match result {
            Ok(output) if output.success() && has_numeric_pid(&output.stdout) => {
                running.insert(package.clone());
            }
            _ => fallback.push(package.clone()),
        }
    }
    if !fallback.is_empty() {
        #[cfg(not(windows))]
        let output = if use_root {
            run_privileged("ps -A", Duration::from_secs(4))
                .context("Could not execute privileged Android process-list fallback (ps)")?
        } else {
            command::run("ps", &["-A"], Duration::from_secs(4))
                .context("Could not execute Android process-list fallback (ps)")?
        };
        #[cfg(windows)]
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
        for package in fallback {
            if crate::process::process_list_contains(&output.stdout, &package) {
                running.insert(package);
            }
        }
    }
    let has_unobserved_package = packages
        .iter()
        .any(|package| valid_package(package) && !running.contains(package));
    if has_unobserved_package && restricted && !use_root {
        bail!(
            "Android cross-process visibility appears restricted (/proc/1/status is unreadable). Roblox absence cannot be verified safely; run rejoiner doctor for details."
        );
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

fn am_start_succeeded(output: &command::CommandOutput) -> bool {
    output.success()
        && !format!("{}{}", output.stdout, output.stderr)
            .to_ascii_lowercase()
            .contains("error:")
}

fn run_am_start_link(
    link: &str,
    package: &str,
    component: Option<&str>,
) -> Result<command::CommandOutput> {
    #[cfg(not(windows))]
    if can_use_root_shell() {
        let quoted = shell_quote(link);
        let cmd = if let Some(component) = component {
            format!("/system/bin/am start -n {component} -a android.intent.action.VIEW -d {quoted}")
        } else {
            format!("/system/bin/am start -a android.intent.action.VIEW -d {quoted} -p {package}")
        };
        return run_privileged(&cmd, Duration::from_secs(15))
            .context("Could not execute Android Activity Manager (am)");
    }
    let mut args = vec!["start"];
    if let Some(component) = component {
        args.push("-n");
        args.push(component);
        args.push("-a");
        args.push("android.intent.action.VIEW");
        args.push("-d");
        args.push(link);
    } else {
        args.push("-a");
        args.push("android.intent.action.VIEW");
        args.push("-d");
        args.push(link);
        args.push("-p");
        args.push(package);
    }
    command::run("am", &args, Duration::from_secs(15))
        .context("Could not execute Android Activity Manager (am)")
}

pub fn launch_target(target: &TargetConfig) -> Result<()> {
    if !valid_package(&target.package) {
        bail!("Invalid Android package identifier");
    }
    let link = target_link(target)?;
    let output = run_am_start_link(&link, &target.package, None)?;
    if am_start_succeeded(&output) {
        return Ok(());
    }
    // Cloned Roblox APKs (e.g., MT Manager / App Cloner) may strip implicit VIEW filters.
    // Retry with explicit ActivityProtocolLaunch component names before failing.
    let primary_component = format!(
        "{}/com.roblox.client.ActivityProtocolLaunch",
        target.package
    );
    let fallback = run_am_start_link(&link, &target.package, Some(&primary_component))?;
    if am_start_succeeded(&fallback) {
        return Ok(());
    }
    let last_output = if target.package != "com.roblox.client" {
        let renamed_component = format!(
            "{}/{}.ActivityProtocolLaunch",
            target.package, target.package
        );
        let second = run_am_start_link(&link, &target.package, Some(&renamed_component))?;
        if am_start_succeeded(&second) {
            return Ok(());
        }
        second
    } else {
        fallback
    };
    // Android may echo the full intent URI, including private-server access codes.
    // Never copy command output into logs or the status file.
    bail!(
        "Android rejected the launch request (exit status {}).",
        last_output.status.code().unwrap_or(-1)
    );
}

fn has_numeric_pid(output: &str) -> bool {
    output
        .split_whitespace()
        .any(|candidate| candidate.parse::<u32>().is_ok_and(|pid| pid > 0))
}

#[cfg(not(windows))]
fn shell_quote(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('\'');
    for ch in value.chars() {
        if ch == '\'' {
            quoted.push_str("'\\''");
        } else {
            quoted.push(ch);
        }
    }
    quoted.push('\'');
    quoted
}

pub(crate) fn target_link(target: &TargetConfig) -> Result<String> {
    if !target.private_link.is_empty() {
        if let Some(public_place_id) = extract_public_game_place_id(&target.private_link) {
            return Ok(format!(
                "roblox://experiences/start?placeId={public_place_id}"
            ));
        }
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

fn extract_public_game_place_id(raw_url: &str) -> Option<&str> {
    let rest = raw_url.trim().strip_prefix("https://")?;
    let (authority, path_and_query) = rest.split_once('/')?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let host = authority
        .rsplit_once(':')
        .map_or(authority, |(h, _)| h)
        .to_ascii_lowercase();
    if host != "roblox.com" && !host.ends_with(".roblox.com") {
        return None;
    }
    let mut parts = path_and_query.splitn(2, '?');
    let path = parts.next().unwrap_or("").split('#').next().unwrap_or("");
    if let Some(query) = parts.next().map(|q| q.split('#').next().unwrap_or("")) {
        let has_private_param = query.split('&').any(|pair| {
            pair.split_once('=').is_some_and(|(key, _)| {
                key.eq_ignore_ascii_case("privateServerLinkCode")
                    || key.eq_ignore_ascii_case("linkCode")
                    || key.eq_ignore_ascii_case("code")
            })
        });
        if has_private_param {
            return None;
        }
    }
    let mut segments = path.split('/');
    if segments.next() != Some("games") {
        return None;
    }
    let place_id = segments.next()?;
    if place_id.is_empty()
        || place_id.len() > 20
        || !place_id.bytes().all(|byte| byte.is_ascii_digit())
        || place_id.bytes().all(|byte| byte == b'0')
    {
        return None;
    }
    Some(place_id)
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
#[cfg_attr(windows, allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NonRootRequirementReport {
    pub account_name: String,
    pub adb_installed: bool,
    pub assigned_serial: Option<String>,
    pub ready_adb_serials: Vec<String>,
    pub proc_restricted: bool,
}

/// Return actionable step-by-step instructions when a non-root Android phone
/// does not meet the requirements needed to monitor Roblox automatically.
/// Returns `None` when all non-root requirements are already satisfied.
#[cfg_attr(windows, allow(dead_code))]
pub fn non_root_remediation_steps(report: &NonRootRequirementReport) -> Option<Vec<String>> {
    match &report.assigned_serial {
        None => {
            if !report.proc_restricted {
                return None;
            }
            let mut steps = vec![
                "Why: Non-root Android restricts Termux from seeing other apps' processes (/proc is hidden), so local monitoring cannot detect Roblox crashes safely.".into(),
                String::new(),
                "How to meet the requirements on a non-root phone (No PC, No Root):".into(),
                "Option 1 · Termux + Wireless Debugging (Android 11-15)".into(),
            ];
            if report.adb_installed {
                steps.push("  1. [Done] ADB (android-tools) is installed in Termux.".into());
            } else {
                steps.push(
                    "  1. Install ADB in Termux:  pkg update && pkg install -y android-tools"
                        .into(),
                );
            }
            if let Some(ready) = report.ready_adb_serials.first() {
                steps.push(format!("  2. [Done] Ready ADB device detected: {ready}"));
                steps.push(format!(
                    "  3. Assign it to this account:  rejoiner target device \"{}\" {ready}",
                    report.account_name
                ));
                steps.push("  4. Start monitoring again:     rejoiner start".into());
            } else {
                steps.push("  2. Enable Developer options: Settings -> About phone -> tap Build number 7 times.".into());
                steps.push("  3. Connect to Wi-Fi and turn ON: Settings -> Developer options -> Wireless debugging.".into());
                steps.push("  4. Pair once (open Settings & Termux in Split Screen so the code stays active):".into());
                steps.push("       Tap 'Pair device with pairing code', then run:  rejoiner adb pair PAIRING_IP:PORT".into());
                steps.push("  5. Connect using the main 'IP address & Port' on the Wireless debugging screen:".into());
                steps.push("       rejoiner adb connect IP:PORT".into());
                steps.push(format!(
                    "  6. Assign it to this account:  rejoiner target device \"{}\" IP:PORT",
                    report.account_name
                ));
                steps.push("  7. Start monitoring again:     rejoiner start".into());
            }
            steps.push(
                "  Tip: Or run 'rejoiner' -> 4. Wireless Debugging Setup (No-Root Phone).".into(),
            );
            steps.push(String::new());
            steps.push(
                "Option 2 · Hoho Rejoiner Android APK (No Termux, No Wireless Debugging)".into(),
            );
            steps.push("  Install the standalone Android APK, enable Accessibility (on Android 13-15, allow restricted settings in App Info -> 3-dot menu), and tap Start monitoring.".into());
            steps.push("  Run 'rejoiner guide' anytime for the full walkthrough.".into());
            Some(steps)
        }
        Some(serial) => {
            if !report.adb_installed {
                return Some(vec![
                    format!(
                        "Why: Account '{}' is configured for Wireless Debugging / ADB ({serial}), but 'adb' is not installed in Termux.",
                        report.account_name
                    ),
                    String::new(),
                    "How to fix:".into(),
                    "  1. Install ADB in Termux:  pkg update && pkg install -y android-tools".into(),
                    format!("  2. Reconnect your phone:   rejoiner adb connect {serial}"),
                    "     (If your phone rebooted, check the new IP:PORT in Developer options -> Wireless debugging.)".into(),
                    "  3. Start monitoring again: rejoiner start".into(),
                ]);
            }
            if report.ready_adb_serials.iter().any(|ready| ready == serial) {
                return None;
            }
            let mut steps = vec![
                format!(
                    "Why: Wireless Debugging / ADB device '{serial}' for account '{}' is not connected and ready.",
                    report.account_name
                ),
                String::new(),
                "How to fix:".into(),
            ];
            if let Some(ready) = report.ready_adb_serials.first() {
                steps.push(format!(
                    "  1. A ready ADB device is already connected: {}",
                    report.ready_adb_serials.join(", ")
                ));
                steps.push(format!(
                    "  2. Switch this account to it:  rejoiner target device \"{}\" {ready}",
                    report.account_name
                ));
                steps.push("  3. Start monitoring again:     rejoiner start".into());
            } else {
                steps.push("  1. Connect to Wi-Fi and turn ON Settings -> Developer options -> Wireless debugging.".into());
                steps.push("  2. Read the current 'IP address & Port' (Android assigns a new port after each reboot; no need to pair again unless it shows unauthorized).".into());
                steps.push("  3. Connect:  rejoiner adb connect NEW_IP:PORT".into());
                steps.push(format!(
                    "  4. Assign:   rejoiner target device \"{}\" NEW_IP:PORT",
                    report.account_name
                ));
                steps.push("  5. If not paired yet (or unauthorized), tap 'Pair device with pairing code' in Split Screen and run:  rejoiner adb pair PAIRING_IP:PORT".into());
                steps.push(
                    "  Tip: Or run 'rejoiner' -> 4. Wireless Debugging Setup (No-Root Phone)."
                        .into(),
                );
            }
            Some(steps)
        }
    }
}

#[cfg(not(windows))]
fn running_as_root() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|line| line.starts_with("Uid:"))
                .and_then(|line| line.split_whitespace().nth(2))
                .map(|euid| euid == "0")
        })
        .unwrap_or(false)
}

#[cfg(not(windows))]
pub fn can_use_root_shell() -> bool {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    };
    use std::time::Instant;

    static ROOT_GRANTED: AtomicBool = AtomicBool::new(false);
    static LAST_NEGATIVE_PROBE: Mutex<Option<Instant>> = Mutex::new(None);
    const NEGATIVE_CACHE_TTL: Duration = Duration::from_secs(15);

    if ROOT_GRANTED.load(Ordering::Relaxed) || running_as_root() {
        ROOT_GRANTED.store(true, Ordering::Relaxed);
        return true;
    }
    if let Ok(guard) = LAST_NEGATIVE_PROBE.lock() {
        if guard.is_some_and(|ts| ts.elapsed() < NEGATIVE_CACHE_TTL) {
            return false;
        }
    }
    let granted = run_privileged("id -u", Duration::from_secs(12))
        .map(|output| output.success() && output.stdout.trim() == "0")
        .unwrap_or(false);
    if granted {
        ROOT_GRANTED.store(true, Ordering::Relaxed);
    } else if let Ok(mut guard) = LAST_NEGATIVE_PROBE.lock() {
        *guard = Some(Instant::now());
    }
    granted
}

#[cfg(not(windows))]
fn run_privileged(shell_cmd: &str, timeout: Duration) -> Result<command::CommandOutput> {
    let clean_cmd = format!("unset LD_LIBRARY_PATH LD_PRELOAD; {shell_cmd}");
    if running_as_root() {
        command::run("sh", &["-c", &clean_cmd], timeout)
    } else {
        command::run("su", &["-c", &clean_cmd], timeout)
    }
}

#[cfg(not(windows))]
pub fn local_force_stop(package: &str) -> Result<bool> {
    if !valid_package(package) {
        bail!("Invalid Android package identifier");
    }
    let output = run_privileged(
        &format!("/system/bin/am force-stop {package}"),
        Duration::from_secs(6),
    );
    Ok(output.map(|o| o.success()).unwrap_or(false))
}

#[cfg(not(windows))]
fn local_foreground_package() -> Option<String> {
    if let Ok(activity) = run_privileged(
        "dumpsys activity activities | grep -E 'topDisplayFocusedRootTask|topResumedActivity|mResumedActivity|resumedActivity'",
        Duration::from_secs(5),
    ) {
        if activity.success() {
            if let Some(pkg) = crate::adb::parse_foreground_package(&activity.stdout) {
                return Some(pkg);
            }
        }
    }
    if let Ok(window) = run_privileged(
        "dumpsys window | grep -E 'mCurrentFocus|mFocusedApp'",
        Duration::from_secs(5),
    ) {
        if window.success() && !window.stdout.trim().is_empty() {
            if let Some(pkg) = crate::adb::parse_foreground_package(&window.stdout) {
                return Some(pkg);
            }
        }
    }
    if let Ok(window) = run_privileged("dumpsys window", Duration::from_secs(5)) {
        if window.success() {
            return crate::adb::parse_foreground_package(&window.stdout);
        }
    }
    None
}

#[cfg(not(windows))]
fn probe_local_roblox_logcat(package: &str) -> crate::roblox_logcat::LogcatSessionInfo {
    let Ok(pid_out) = run_privileged(&format!("pidof {package}"), Duration::from_secs(4)) else {
        return crate::roblox_logcat::LogcatSessionInfo::default();
    };
    if pid_out.timed_out || !pid_out.success() {
        return crate::roblox_logcat::LogcatSessionInfo::default();
    }
    let Some(pid) = pid_out
        .stdout
        .split_whitespace()
        .find(|token| !token.is_empty() && token.bytes().all(|b| b.is_ascii_digit()))
    else {
        return crate::roblox_logcat::LogcatSessionInfo::default();
    };
    let Ok(log_out) = run_privileged(
        &format!("logcat -d --pid={pid} -v brief Roblox:V *:S"),
        Duration::from_secs(5),
    ) else {
        return crate::roblox_logcat::LogcatSessionInfo::default();
    };
    if log_out.timed_out || !log_out.status.success() {
        return crate::roblox_logcat::LogcatSessionInfo::default();
    }
    crate::roblox_logcat::parse_roblox_logcat_info(&log_out.stdout)
}

#[cfg(not(windows))]
pub fn probe_local_session(package: &str) -> Result<crate::device::SessionProbe> {
    if !valid_package(package) {
        return Ok(crate::device::SessionProbe::from_state(
            crate::login_state::LoginState::Unknown,
        ));
    }

    // Locate the logical display currently hosting Roblox; never capture an unrelated foreground app.
    let logical_display = run_privileged(
        "dumpsys activity activities | grep -E 'Display #|topResumedActivity|mResumedActivity|resumedActivity'",
        Duration::from_secs(5),
    )
    .ok()
    .filter(|o| o.success() && !o.stdout.trim().is_empty())
    .and_then(|o| crate::adb::parse_resumed_display_id(&o.stdout, package))
    .or_else(|| {
        let windows = run_privileged("dumpsys window displays", Duration::from_secs(5)).ok()?;
        if !windows.success() {
            return None;
        }
        crate::adb::parse_focused_display_id(&windows.stdout, package)
    });

    if logical_display.is_none() {
        let fg = local_foreground_package();
        let fg_label = crate::roblox_logcat::classify_foreground_label(fg.as_deref(), package);
        if let Some(state) = crate::adb::classify_display_presence(package, None, fg.as_deref()) {
            return Ok(crate::device::SessionProbe {
                state,
                detected_place_id: None,
                detected_game_name: None,
                foreground_label: fg_label,
                foreground_package: fg,
            });
        }
    }

    let engine_info = probe_local_roblox_logcat(package);
    let finish = |state: crate::login_state::LoginState| -> crate::device::SessionProbe {
        let detected_game_name = engine_info.place_id.as_deref().and_then(|pid| {
            crate::roblox_api::resolve_place_name_cached(pid, engine_info.universe_id)
        });
        crate::device::SessionProbe {
            state,
            detected_place_id: engine_info.place_id.clone(),
            detected_game_name,
            foreground_label: Some("Roblox".to_owned()),
            foreground_package: Some(package.to_owned()),
        }
    };

    if !crate::ocr::is_available() {
        return Ok(finish(crate::roblox_logcat::merge_engine_and_visual_state(
            engine_info.state,
            None,
        )));
    }

    let physical_display = if let Some(logical) = logical_display {
        let mapped = (|| -> Option<String> {
            let viewport_lines = run_privileged(
                "dumpsys display | grep DisplayViewport",
                Duration::from_secs(5),
            )
            .ok();
            if let Some(vp) =
                viewport_lines.filter(|o| o.success() && o.stdout.contains("DisplayViewport{"))
            {
                if let Some(phys) = crate::adb::parse_physical_display_id(&vp.stdout, logical) {
                    return Some(phys);
                }
            }
            let displays = run_privileged("dumpsys display", Duration::from_secs(5)).ok()?;
            if !displays.success() {
                return None;
            }
            crate::adb::parse_physical_display_id(&displays.stdout, logical)
        })();
        if mapped.is_none() && logical != 0 {
            // Do not blindly screenshot Display 0 when Roblox is on a secondary display.
            return Ok(finish(crate::roblox_logcat::merge_engine_and_visual_state(
                engine_info.state,
                None,
            )));
        }
        mapped
    } else {
        None
    };

    let sequence = LOCAL_SCREENSHOT_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let tmp_path = std::env::temp_dir().join(format!(
        "hoho-rejoiner-screen-{}-{sequence}.raw",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&tmp_path);

    let cap_cmd = match physical_display {
        Some(ref phys) => format!("unset LD_LIBRARY_PATH LD_PRELOAD; screencap -d {phys}"),
        None => "unset LD_LIBRARY_PATH LD_PRELOAD; screencap".to_owned(),
    };
    let (prog, args): (&str, Vec<&str>) = if running_as_root() {
        ("sh", vec!["-c", &cap_cmd])
    } else {
        ("su", vec!["-c", &cap_cmd])
    };

    let captured = command::run_stdout_to_file(
        prog,
        &args,
        Duration::from_secs(8),
        &tmp_path,
        48 * 1024 * 1024,
    )
    .map(|o| o.success() && o.stdout_bytes > 0)
    .unwrap_or(false);

    if !captured {
        let _ = std::fs::remove_file(&tmp_path);
        return Ok(finish(crate::roblox_logcat::merge_engine_and_visual_state(
            engine_info.state,
            None,
        )));
    }

    let recognized = crate::ocr::recognize_raw_screencap(&tmp_path);
    let _ = std::fs::remove_file(&tmp_path);
    let visual = recognized
        .ok()
        .map(|text| crate::login_state::classify_ocr(&text));
    Ok(finish(crate::roblox_logcat::merge_engine_and_visual_state(
        engine_info.state,
        visual,
    )))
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
    fn non_root_remediation_explains_wireless_debugging_when_proc_is_restricted() {
        let missing_adb = non_root_remediation_steps(&NonRootRequirementReport {
            account_name: "Main Phone".into(),
            adb_installed: false,
            assigned_serial: None,
            ready_adb_serials: Vec::new(),
            proc_restricted: true,
        })
        .expect("should return instructions");
        let joined = missing_adb.join("\n");
        assert!(joined.contains("pkg update && pkg install -y android-tools"));
        assert!(joined.contains("rejoiner adb pair"));
        assert!(joined.contains("Option 2 · Hoho Rejoiner Android APK"));

        let already_connected = non_root_remediation_steps(&NonRootRequirementReport {
            account_name: "Main Phone".into(),
            adb_installed: true,
            assigned_serial: None,
            ready_adb_serials: vec!["127.0.0.1:5555".into()],
            proc_restricted: true,
        })
        .expect("should suggest assigning detected ADB device");
        assert!(already_connected
            .join("\n")
            .contains("rejoiner target device \"Main Phone\" 127.0.0.1:5555"));
    }

    #[test]
    fn non_root_remediation_covers_missing_adb_and_disconnected_serial() {
        let missing_adb = non_root_remediation_steps(&NonRootRequirementReport {
            account_name: "Main Phone".into(),
            adb_installed: false,
            assigned_serial: Some("192.168.1.5:41234".into()),
            ready_adb_serials: Vec::new(),
            proc_restricted: true,
        })
        .expect("missing adb should produce fix steps");
        assert!(missing_adb
            .join("\n")
            .contains("pkg update && pkg install -y android-tools"));

        let disconnected = non_root_remediation_steps(&NonRootRequirementReport {
            account_name: "Main Phone".into(),
            adb_installed: true,
            assigned_serial: Some("192.168.1.5:41234".into()),
            ready_adb_serials: Vec::new(),
            proc_restricted: true,
        })
        .expect("disconnected endpoint should produce reconnect steps");
        assert!(disconnected
            .join("\n")
            .contains("rejoiner adb connect NEW_IP:PORT"));

        let satisfied = non_root_remediation_steps(&NonRootRequirementReport {
            account_name: "Main Phone".into(),
            adb_installed: true,
            assigned_serial: Some("127.0.0.1:5555".into()),
            ready_adb_serials: vec!["127.0.0.1:5555".into()],
            proc_restricted: true,
        });
        assert!(satisfied.is_none());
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
    fn preserves_explicit_share_link_and_normalizes_public_game_url() {
        let share = TargetConfig {
            private_link: "https://www.roblox.com/share?code=abc".into(),
            ..TargetConfig::default()
        };
        assert_eq!(target_link(&share).unwrap(), share.private_link);

        let private_server = TargetConfig {
            private_link:
                "https://www.roblox.com/games/2753915549/Blox-Fruits?privateServerLinkCode=12345"
                    .into(),
            ..TargetConfig::default()
        };
        assert_eq!(
            target_link(&private_server).unwrap(),
            private_server.private_link
        );

        let public_game = TargetConfig {
            private_link: "https://www.roblox.com/games/2753915549/Blox-Fruits".into(),
            ..TargetConfig::default()
        };
        assert_eq!(
            target_link(&public_game).unwrap(),
            "roblox://experiences/start?placeId=2753915549"
        );
    }
}
