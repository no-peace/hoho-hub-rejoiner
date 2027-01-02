use crate::{command, config::TargetConfig, device::DeviceBackend, platform};
use anyhow::{bail, Context, Result};
use std::{
    fs,
    net::Ipv6Addr,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use zeroize::Zeroizing;

const ADB_TIMEOUT: Duration = Duration::from_secs(8);
const ADB_LAUNCH_TIMEOUT: Duration = Duration::from_secs(20);
const ADB_PAIR_TIMEOUT: Duration = Duration::from_secs(20);
#[cfg(windows)]
const UI_DUMP_TIMEOUT: Duration = Duration::from_secs(20);
#[cfg(windows)]
const MAX_UI_DUMP_BYTES: usize = 1_048_576;
#[cfg(windows)]
const MAX_SCREENSHOT_BYTES: u64 = 8 * 1024 * 1024;
#[cfg(not(windows))]
const MAX_SCREENSHOT_BYTES: u64 = 48 * 1024 * 1024;
const SCREENSHOT_CAPTURE_TIMEOUT: Duration = Duration::from_secs(15);
static SCREENSHOT_SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbDevice {
    pub serial: String,
    pub state: String,
    pub details: String,
}

#[derive(Debug, Clone)]
pub struct AdbBackend {
    adb_path: PathBuf,
    serial: String,
}

impl AdbBackend {
    #[cfg_attr(not(any(windows, target_os = "android")), allow(dead_code))]
    pub fn new(serial: impl Into<String>) -> Result<Self> {
        let serial = serial.into();
        validate_serial(&serial)?;
        let adb_path = find_adb()?;
        let check_ready = || -> Result<bool> {
            let state = command::run(
                &adb_path.to_string_lossy(),
                &["-s", &serial, "get-state"],
                ADB_TIMEOUT,
            )?;
            Ok(state.success() && state.stdout.trim() == "device")
        };
        if !check_ready()? {
            // If the configured serial is a TCP/Wireless Debugging endpoint
            // (host:port), try refreshing the ADB connection automatically.
            if validate_endpoint(&serial).is_ok() {
                let _ = Self::connect_quiet(&serial);
            }
            if !check_ready()? {
                bail!(
                    "ADB serial '{serial}' is not connected and ready. Run 'rejoiner adb list' or reconnect Wireless Debugging with 'rejoiner adb connect HOST:PORT'."
                );
            }
        }
        Ok(Self { adb_path, serial })
    }

    fn run(&self, args: &[&str], timeout: Duration) -> Result<command::CommandOutput> {
        let mut scoped = Vec::with_capacity(args.len() + 2);
        scoped.push("-s");
        scoped.push(&self.serial);
        scoped.extend_from_slice(args);
        command::run(&self.adb_path.to_string_lossy(), &scoped, timeout)
            .with_context(|| format!("Could not execute ADB for device {}", self.serial))
    }

    /// Run an idempotent ADB command, automatically reconnecting TCP/Wireless Debugging
    /// endpoints once if Android dropped the transport mid-session (e.g., brief Wi-Fi blip).
    fn run_idempotent(&self, args: &[&str], timeout: Duration) -> Result<command::CommandOutput> {
        let first = self.run(args, timeout)?;
        if !first.timed_out && first.status.success() {
            return Ok(first);
        }
        let combined = format!("{} {}", first.stdout, first.stderr).to_ascii_lowercase();
        let transport_dropped = first.timed_out
            || combined.contains("device offline")
            || combined.contains("not found")
            || combined.contains("error: closed")
            || combined.contains("device unauthorized")
            || combined.contains("protocol fault")
            || combined.contains("cannot connect");
        if transport_dropped
            && validate_endpoint(&self.serial).is_ok()
            && Self::connect_quiet(&self.serial).is_ok()
        {
            return self.run(args, timeout);
        }
        Ok(first)
    }

    fn shell(&self, args: &[&str]) -> Result<command::CommandOutput> {
        let mut command_args = Vec::with_capacity(args.len() + 1);
        command_args.push("shell");
        command_args.extend_from_slice(args);
        self.run_idempotent(&command_args, ADB_TIMEOUT)
    }

    fn shell_once_with_timeout(
        &self,
        args: &[&str],
        timeout: Duration,
    ) -> Result<command::CommandOutput> {
        let mut command_args = Vec::with_capacity(args.len() + 1);
        command_args.push("shell");
        command_args.extend_from_slice(args);
        self.run(&command_args, timeout)
    }

    fn run_stdout_to_file(
        &self,
        args: &[&str],
        timeout: Duration,
        output_path: &std::path::Path,
        stdout_limit: u64,
    ) -> Result<command::FileCommandOutput> {
        let mut scoped = Vec::with_capacity(args.len() + 2);
        scoped.push("-s");
        scoped.push(&self.serial);
        scoped.extend_from_slice(args);
        command::run_stdout_to_file(
            &self.adb_path.to_string_lossy(),
            &scoped,
            timeout,
            output_path,
            stdout_limit,
        )
    }

    /// Probe PID-scoped logcat support without exposing or retaining log messages.
    /// This is diagnostic-only and is never consumed by monitor/recovery logic.
    pub fn probe_logcat(serial: &str, package: &str) -> Result<()> {
        validate_serial(serial)?;
        if !platform::valid_package(package) {
            bail!("Invalid Android package identifier");
        }

        let adb_path = find_adb()?;
        let run_bounded =
            |shell_args: &[&str], timeout: Duration, stdout_limit: usize, stderr_limit: usize| {
                let mut args = vec!["-s", serial, "shell"];
                args.extend_from_slice(shell_args);
                command::run_bounded(
                    &adb_path.to_string_lossy(),
                    &args,
                    timeout,
                    stdout_limit,
                    stderr_limit,
                )
            };

        let help = run_bounded(&["logcat", "--help"], ADB_TIMEOUT, 16_384, 4_096)?;
        if help.output.timed_out || help.stdout_truncated || help.stderr_truncated {
            bail!("Logcat capability check was incomplete; no log data was read.");
        }
        let help_text = format!("{} {}", help.output.stdout, help.output.stderr);
        if !help_text.contains("--pid") || !help_text.contains("-t") {
            println!("PID-scoped logcat: unsupported or not advertised by this Android image.");
            println!("No Roblox log data was read.");
            return Ok(());
        }
        println!("PID-scoped logcat: --pid and -t are advertised.");

        let pid_result = run_bounded(&["pidof", package], ADB_TIMEOUT, 256, 1_024)?;
        if pid_result.output.timed_out || !pid_result.output.success() {
            println!("Roblox process PID: unavailable (process lookup failed).");
            println!("No logcat data was read.");
            return Ok(());
        }
        let pid = first_pid(&pid_result.output.stdout);
        let Some(pid) = pid else {
            println!("Roblox process PID: not currently visible.");
            println!("No logcat data was read.");
            return Ok(());
        };
        println!("Roblox process PID: {pid}");

        let pid_filter = format!("--pid={pid}");
        let read = run_bounded(
            &["logcat", "-d", "-t", "80", &pid_filter],
            Duration::from_secs(10),
            65_536,
            4_096,
        )?;
        let pid_after = run_bounded(&["pidof", package], ADB_TIMEOUT, 256, 1_024)?;
        let current_pid = first_pid(&pid_after.output.stdout);
        let diagnostic = format!(
            "{} {}",
            read.output.stdout.to_ascii_lowercase(),
            read.output.stderr.to_ascii_lowercase()
        );
        if read.output.timed_out {
            println!("PID-scoped logcat read: timed out.");
        } else if read.stdout_truncated || read.stderr_truncated {
            println!(
                "PID-scoped logcat read: output exceeded the capture limit; result is incomplete."
            );
        } else if pid_after.output.timed_out
            || !pid_after.output.success()
            || current_pid != Some(pid)
        {
            println!("PID-scoped logcat read: process PID changed or became unavailable; result is Unknown.");
        } else if diagnostic.contains("permission denied")
            || diagnostic.contains("not allowed to read")
            || diagnostic.contains("access denied")
        {
            println!("PID-scoped logcat read: permission denied.");
        } else if !read.output.success() {
            println!("PID-scoped logcat read: failed or unsupported.");
        } else if read.output.stdout.trim().is_empty() {
            println!("PID-scoped logcat read: no entries returned; result is Unknown.");
        } else {
            println!(
                "PID-scoped logcat read: completed; {} bytes captured and discarded.",
                read.output.stdout.len()
            );
        }
        println!("Raw log contents were discarded and were not printed or saved.");
        println!("This probe does not infer Roblox session health or affect recovery.");
        Ok(())
    }

    /// Returns true only after Android reports that its system boot completed.
    #[cfg(windows)]
    pub fn is_boot_completed(&self) -> Result<bool> {
        let output = self.shell(&["getprop", "sys.boot_completed"])?;
        if !output.success() {
            bail!(
                "Could not query Android boot readiness on ADB device {}.",
                self.serial
            );
        }
        Ok(output.stdout.trim() == "1")
    }

    #[cfg(not(windows))]
    pub fn is_available() -> bool {
        find_adb().is_ok()
    }

    pub fn list_devices() -> Result<Vec<AdbDevice>> {
        let adb = find_adb()?;
        let output = command::run(&adb.to_string_lossy(), &["devices", "-l"], ADB_TIMEOUT)?;
        if output.timed_out {
            bail!("ADB device discovery timed out.");
        }
        if !output.status.success() {
            bail!(
                "ADB device discovery failed (exit status {}).",
                output.status.code().unwrap_or(-1)
            );
        }
        Ok(parse_devices(&output.stdout))
    }

    /// List installed Roblox and cloned Roblox packages on a connected ADB device.
    pub fn list_roblox_packages(serial: &str) -> Vec<String> {
        let Ok(adb) = find_adb() else {
            return Vec::new();
        };
        let Ok(output) = command::run(
            &adb.to_string_lossy(),
            &["-s", serial, "shell", "pm", "list", "packages"],
            Duration::from_secs(4),
        ) else {
            return Vec::new();
        };
        if !output.status.success() {
            return Vec::new();
        }
        parse_roblox_packages(&output.stdout)
    }

    /// Scan all currently online ADB devices for installed Roblox and clone packages.
    pub fn detect_connected_roblox_packages() -> Vec<String> {
        let Ok(devices) = Self::list_devices() else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for device in devices.into_iter().filter(|d| d.state == "device") {
            for pkg in Self::list_roblox_packages(&device.serial) {
                if !found
                    .iter()
                    .any(|existing: &String| existing.eq_ignore_ascii_case(&pkg))
                {
                    found.push(pkg);
                }
            }
        }
        sort_roblox_packages(&mut found);
        found
    }

    /// Return the package owning the active display's focused root task or activity.
    /// MuMu Android 15 may report several displays in one activity dump, and long
    /// sessions (e.g. heavy server-hopping) can bloat unfiltered `dumpsys` beyond
    /// the stdout capture limit, so filter with `grep` first.
    pub fn foreground_package(&self) -> Result<Option<String>> {
        if let Ok(activity) = self.shell(&["dumpsys activity activities | grep -E 'topDisplayFocusedRootTask|topResumedActivity|mResumedActivity|resumedActivity'"]) {
            if !activity.timed_out && !activity.stdout.trim().is_empty() {
                if let Some(package) = parse_foreground_package(&activity.stdout) {
                    return Ok(Some(package));
                }
            }
        }

        if let Ok(window) = self.shell(&["dumpsys window | grep -E 'mCurrentFocus|mFocusedApp'"]) {
            if !window.timed_out && !window.stdout.trim().is_empty() {
                if let Some(package) = parse_foreground_package(&window.stdout) {
                    return Ok(Some(package));
                }
            }
        }

        if let Ok(activity) = self.run(
            &["shell", "dumpsys", "activity", "activities"],
            Duration::from_secs(5),
        ) {
            if !activity.timed_out && activity.success() {
                if let Some(package) = parse_foreground_package(&activity.stdout) {
                    return Ok(Some(package));
                }
            }
        }

        if let Ok(window) = self.run(&["shell", "dumpsys", "window"], Duration::from_secs(5)) {
            if !window.timed_out && window.success() {
                return Ok(parse_foreground_package(&window.stdout));
            }
        }
        Ok(None)
    }

    /// Locate the logical Android display currently hosting a resumed or focused
    /// activity/window for `package` (supports multi-display MuMu Android 15).
    fn find_active_display(&self, package: &str) -> Option<u32> {
        self.shell(&["dumpsys activity activities | grep -E 'Display #|topResumedActivity|mResumedActivity|resumedActivity'"])
            .ok()
            .filter(|out| !out.timed_out && !out.stdout.trim().is_empty())
            .and_then(|out| parse_resumed_display_id(&out.stdout, package))
            .or_else(|| {
                let windows = self
                    .shell(&["dumpsys window displays | grep -E 'Display:|mCurrentFocus|mFocusedApp'"])
                    .ok()?;
                if windows.timed_out || windows.stdout.trim().is_empty() {
                    return None;
                }
                parse_focused_display_id(&windows.stdout, package)
            })
            .or_else(|| {
                let act = self
                    .run_idempotent(
                        &["shell", "dumpsys", "activity", "activities"],
                        Duration::from_secs(5),
                    )
                    .ok()?;
                if act.timed_out || !act.success() {
                    return None;
                }
                parse_resumed_display_id(&act.stdout, package)
            })
            .or_else(|| {
                let windows = self.shell(&["dumpsys", "window", "displays"]).ok()?;
                if windows.timed_out || !windows.success() {
                    return None;
                }
                parse_focused_display_id(&windows.stdout, package)
            })
    }

    /// Capture the display hosting Roblox, run local OCR, and discard the image.
    /// The logical Android display is mapped to its physical SurfaceFlinger ID when
    /// available (required for multi-display MuMu 15), falling back to the default
    /// display on standard single-display phones when Roblox is confirmed foreground.
    fn capture_foreground_screenshot_text(
        &self,
        package: &str,
        logical_display: Option<u32>,
    ) -> Result<Zeroizing<String>> {
        if !platform::valid_package(package) {
            bail!("Invalid Android package identifier for screenshot inspection.");
        }
        if !crate::ocr::is_available() {
            bail!("Local OCR is unavailable on this device.");
        }

        let physical_display = if let Some(logical) = logical_display {
            let mapped = (|| -> Option<String> {
                // Use a filtered DisplayViewport query first so multi-display Android 15
                // dumpsys output stays small and never exceeds the stdout capture limit.
                let viewport_lines = self
                    .shell(&["dumpsys display | grep DisplayViewport"])
                    .ok()
                    .filter(|out| !out.timed_out && out.stdout.contains("DisplayViewport{"));
                if let Some(out) = viewport_lines {
                    if let Some(phys) = parse_physical_display_id(&out.stdout, logical) {
                        return Some(phys);
                    }
                }
                let displays = self.shell(&["dumpsys", "display"]).ok()?;
                if displays.timed_out || !displays.success() {
                    return None;
                }
                parse_physical_display_id(&displays.stdout, logical)
            })();
            if mapped.is_none() && logical != 0 {
                bail!(
                    "Roblox is on secondary display #{logical}, but its physical display ID could not be resolved; refusing to capture display 0."
                );
            }
            mapped
        } else {
            None
        };

        if physical_display.is_none() && self.foreground_package()?.as_deref() != Some(package) {
            bail!("Roblox is not currently focused on any accessible Android display.");
        }

        let sequence = SCREENSHOT_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let ext = if cfg!(windows) { "png" } else { "raw" };
        let local_path = std::env::temp_dir().join(format!(
            "hoho-rejoiner-screen-{}-{sequence}.{ext}",
            std::process::id()
        ));

        // ADB exec-out streams the screenshot directly to the host. This avoids a
        // remote temporary file, a separate adb pull, and a remote rm call.
        let capture = (|| -> Result<()> {
            #[cfg(windows)]
            let output = if let Some(ref phys) = physical_display {
                self.run_stdout_to_file(
                    &["exec-out", "screencap", "-d", phys, "-p"],
                    SCREENSHOT_CAPTURE_TIMEOUT,
                    &local_path,
                    MAX_SCREENSHOT_BYTES,
                )?
            } else {
                self.run_stdout_to_file(
                    &["exec-out", "screencap", "-p"],
                    SCREENSHOT_CAPTURE_TIMEOUT,
                    &local_path,
                    MAX_SCREENSHOT_BYTES,
                )?
            };
            #[cfg(not(windows))]
            let output = if let Some(ref phys) = physical_display {
                self.run_stdout_to_file(
                    &["exec-out", "screencap", "-d", phys],
                    SCREENSHOT_CAPTURE_TIMEOUT,
                    &local_path,
                    MAX_SCREENSHOT_BYTES,
                )?
            } else {
                self.run_stdout_to_file(
                    &["exec-out", "screencap"],
                    SCREENSHOT_CAPTURE_TIMEOUT,
                    &local_path,
                    MAX_SCREENSHOT_BYTES,
                )?
            };
            if output.timed_out || !output.success() || output.stdout_truncated {
                bail!("Android could not capture the Roblox display.");
            }

            if output.stdout_bytes == 0 || output.stdout_bytes > MAX_SCREENSHOT_BYTES {
                bail!("Screenshot is empty or exceeds the safe size limit.");
            }
            Ok(())
        })();

        if let Err(error) = capture {
            let _ = fs::remove_file(&local_path);
            return Err(error);
        }

        #[cfg(windows)]
        let recognized = crate::ocr::recognize_png(&local_path);
        #[cfg(not(windows))]
        let recognized = crate::ocr::recognize_raw_screencap(&local_path);
        let _ = fs::remove_file(&local_path);
        recognized
    }

    /// Read Roblox's native `[FLog::...]` engine lifecycle + live Place ID from `adb logcat`
    /// for the active Roblox PID. Works on non-root MuMu and Wireless Debugging ADB without
    /// screenshots, OCR, or game-specific heuristics.
    fn probe_roblox_logcat(&self, package: &str) -> crate::roblox_logcat::LogcatSessionInfo {
        let pid = match self.shell(&["pidof", package]) {
            Ok(out) if out.success() => match first_pid(&out.stdout) {
                Some(pid) => pid.to_owned(),
                None => return crate::roblox_logcat::LogcatSessionInfo::default(),
            },
            _ => return crate::roblox_logcat::LogcatSessionInfo::default(),
        };
        let pid_arg = format!("--pid={pid}");
        let output = match self.run(
            &["logcat", "-d", &pid_arg, "-v", "brief", "Roblox:V", "*:S"],
            Duration::from_secs(5),
        ) {
            Ok(out) if !out.timed_out && out.status.success() => out,
            _ => return crate::roblox_logcat::LogcatSessionInfo::default(),
        };
        crate::roblox_logcat::parse_roblox_logcat_info(&output.stdout)
    }

    /// Full OS + Roblox engine `logcat` + optional OCR session probe, including live-detected
    /// Place ID and resolved experience title (never copied from config).
    pub fn session_probe(&self, package: &str) -> Result<crate::device::SessionProbe> {
        if !platform::valid_package(package) {
            bail!("Invalid Android package identifier for login state inspection.");
        }

        let active_display = self.find_active_display(package);
        if active_display.is_none() {
            let fg = self.foreground_package().ok().flatten();
            let fg_label = crate::roblox_logcat::classify_foreground_label(fg.as_deref(), package);
            if let Some(state) = classify_display_presence(package, None, fg.as_deref()) {
                return Ok(crate::device::SessionProbe {
                    state,
                    detected_place_id: None,
                    detected_game_name: None,
                    foreground_label: fg_label,
                    foreground_package: fg,
                });
            }
        }

        let engine_info = self.probe_roblox_logcat(package);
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

        if let Ok(text) = self.capture_foreground_screenshot_text(package, active_display) {
            let visual_state = crate::login_state::classify_ocr(&text);
            let merged = crate::roblox_logcat::merge_engine_and_visual_state(
                engine_info.state,
                Some(visual_state),
            );
            #[cfg(windows)]
            if merged != crate::login_state::LoginState::Unknown || !text.trim().is_empty() {
                return Ok(finish(merged));
            }
            #[cfg(not(windows))]
            return Ok(finish(merged));
        }

        #[cfg(not(windows))]
        {
            Ok(finish(crate::roblox_logcat::merge_engine_and_visual_state(
                engine_info.state,
                None,
            )))
        }

        #[cfg(windows)]
        {
            if engine_info.state != crate::roblox_logcat::LogcatSessionState::Unknown {
                return Ok(finish(crate::roblox_logcat::merge_engine_and_visual_state(
                    engine_info.state,
                    None,
                )));
            }
            // Never dump UI hierarchy for an unrelated foreground application.
            if self.foreground_package()?.as_deref() != Some(package) {
                return Ok(finish(crate::login_state::LoginState::Unknown));
            }

            let remote_path = format!(
                "/data/local/tmp/hoho-rejoiner-ui-{}.xml",
                std::process::id()
            );
            let _ = self.shell(&["rm", "-f", &remote_path]);

            let capture = (|| -> Result<Zeroizing<String>> {
                let dump = self.run(
                    &["shell", "uiautomator", "dump", "--compressed", &remote_path],
                    UI_DUMP_TIMEOUT,
                )?;
                validate_ui_dump_completion(dump.timed_out)?;

                let size = self.shell(&["wc", "-c", &remote_path])?;
                if !size.success() {
                    bail!("Android did not produce a readable UI hierarchy.");
                }
                let byte_count = size
                    .stdout
                    .split_whitespace()
                    .next()
                    .and_then(|value| value.parse::<usize>().ok())
                    .context("Android returned an invalid UI hierarchy size.")?;
                if byte_count == 0 || byte_count > MAX_UI_DUMP_BYTES {
                    bail!("Android UI hierarchy is empty or exceeds the safe size limit.");
                }

                let output = self.shell(&["cat", &remote_path])?;
                if !output.success() || output.stdout.len() > MAX_UI_DUMP_BYTES {
                    bail!("Android UI hierarchy could not be read within the safe size limit.");
                }
                Ok(Zeroizing::new(output.stdout))
            })();

            let cleanup = self.shell(&["rm", "-f", &remote_path]);
            let xml = match (capture, cleanup) {
                (Ok(xml), Ok(output)) if output.success() => xml,
                (Err(error), _) => return Err(error),
                (Ok(_), _) => bail!("Could not remove the temporary Android UI hierarchy file."),
            };

            Ok(finish(crate::login_state::classify(&xml, package)?))
        }
    }

    pub fn login_state(&self, package: &str) -> Result<crate::login_state::LoginState> {
        self.session_probe(package).map(|probe| probe.state)
    }

    pub fn disconnect(endpoint: &str) -> Result<()> {
        validate_endpoint(endpoint)?;
        let adb = find_adb()?;
        let output = command::run(
            &adb.to_string_lossy(),
            &["disconnect", endpoint],
            ADB_TIMEOUT,
        )?;
        if output.timed_out || !output.status.success() {
            bail!("ADB could not disconnect the requested endpoint.");
        }
        Ok(())
    }

    pub fn connect_quiet(endpoint: &str) -> Result<()> {
        validate_endpoint(endpoint)?;
        let adb = find_adb()?;
        let run_connect = || -> Result<String> {
            let output = command::run(&adb.to_string_lossy(), &["connect", endpoint], ADB_TIMEOUT)?;
            let text = format!("{} {}", output.stdout, output.stderr).to_ascii_lowercase();
            if output.timed_out
                || !output.status.success()
                || text.contains("unable to connect")
                || text.contains("cannot connect")
                || text.contains("failed to connect")
                || text.contains("connection refused")
                || text.contains("no route to host")
                || text.contains("unknown host")
                || text.contains("error:")
            {
                bail!("ADB could not connect to the requested endpoint.");
            }
            Ok(text)
        };

        let text = run_connect()?;
        if text.contains("already connected") {
            let state = command::run(
                &adb.to_string_lossy(),
                &["-s", endpoint, "get-state"],
                ADB_TIMEOUT,
            )?;
            if !state.success() || state.stdout.trim() != "device" {
                let _ = Self::disconnect(endpoint);
                run_connect()?;
            }
        }
        Ok(())
    }

    pub fn connect(endpoint: &str) -> Result<()> {
        Self::connect_quiet(endpoint)?;
        println!(
            "ADB connection request completed for {endpoint}. Check the device state with 'rejoiner adb list'."
        );
        Ok(())
    }

    /// Pair with an Android 11+ Wireless Debugging endpoint using its 6-digit pairing code.
    /// The pairing code is validated and never printed or logged.
    pub fn pair(endpoint: &str, pairing_code: &str) -> Result<()> {
        validate_endpoint(endpoint)?;
        let code = pairing_code.trim();
        validate_pairing_code(code)?;
        let adb = find_adb()?;
        let output = command::run(
            &adb.to_string_lossy(),
            &["pair", endpoint, code],
            ADB_PAIR_TIMEOUT,
        )?;
        let text = format!("{} {}", output.stdout, output.stderr).to_ascii_lowercase();
        if output.timed_out
            || !output.status.success()
            || text.contains("failed")
            || text.contains("unable to")
            || text.contains("cannot ")
            || text.contains("connection refused")
            || text.contains("no route to host")
            || text.contains("unknown host")
            || text.contains("error:")
        {
            bail!("ADB pairing failed for {endpoint}. Confirm the pairing IP:port and 6-digit code in Android Wireless Debugging.");
        }
        println!(
            "ADB pairing completed for {endpoint}. Next, run 'rejoiner adb connect HOST:PORT' using the main Wireless Debugging port."
        );
        Ok(())
    }
}

impl DeviceBackend for AdbBackend {
    fn name(&self) -> &'static str {
        "ADB device"
    }

    fn is_package_installed(&self, package: &str) -> Result<bool> {
        if !platform::valid_package(package) {
            bail!("Invalid Android package identifier");
        }
        let output = self.shell(&["pm", "path", package])?;
        if output.timed_out {
            bail!("ADB package lookup timed out on the selected device.");
        }
        if !output.status.success() {
            let response = format!("{} {}", output.stdout, output.stderr)
                .trim()
                .to_ascii_lowercase();
            if response.is_empty()
                || response.contains("package not found")
                || response.contains("unknown package")
                || response.contains("no packages found")
                || response.contains("was not found")
            {
                return Ok(false);
            }
            bail!("ADB package lookup failed on the selected device.");
        }
        Ok(output
            .stdout
            .lines()
            .any(|line| line.trim().starts_with("package:")))
    }

    fn is_process_running(&self, package: &str) -> Result<bool> {
        if !platform::valid_package(package) {
            bail!("Invalid Android package identifier");
        }

        let pid = self.shell(&["pidof", package])?;
        if pid.timed_out {
            bail!("ADB process lookup timed out on the selected device.");
        }
        if pid.success() && first_pid(&pid.stdout).is_some() {
            return Ok(true);
        }

        let ps = self.shell(&["ps", "-A"])?;
        if ps.timed_out {
            bail!("ADB process-list lookup timed out on the selected device.");
        }
        if !ps.status.success() {
            bail!("ADB could not read the process list on the selected device.");
        }
        Ok(process_list_contains(&ps.stdout, package))
    }

    fn foreground_package(&self) -> Result<Option<String>> {
        AdbBackend::foreground_package(self)
    }

    fn login_state(&self, package: &str) -> Result<crate::login_state::LoginState> {
        AdbBackend::login_state(self, package)
    }

    fn session_probe(&self, package: &str) -> Result<crate::device::SessionProbe> {
        AdbBackend::session_probe(self, package)
    }

    fn launch(&self, target: &TargetConfig) -> Result<()> {
        if !platform::valid_package(&target.package) {
            bail!("Invalid Android package identifier");
        }
        let link = platform::target_link(target)?;
        // adb shell joins arguments and executes them via /system/bin/sh -c, so
        // quote the URI to keep '&' query parameters intact and prevent shell injection.
        // Use shell_once_with_timeout (20s) so slow MuMu boots do not prematurely time out
        // and a timed-out launch intent is never replayed blindly.
        let quoted_link = shell_quote(&link);
        let output = self.shell_once_with_timeout(
            &[
                "am",
                "start",
                "-a",
                "android.intent.action.VIEW",
                "-d",
                &quoted_link,
                "-p",
                &target.package,
            ],
            ADB_LAUNCH_TIMEOUT,
        )?;
        match classify_launch_output(
            output.timed_out,
            output.status.code(),
            &output.stdout,
            &output.stderr,
        ) {
            LaunchOutcome::Accepted => Ok(()),
            LaunchOutcome::TimedOut => {
                bail!("Android launch request timed out after 20s on the selected device.")
            }
            LaunchOutcome::UnresolvedIntent => {
                // Cloned Roblox packages frequently strip implicit VIEW intent filters.
                // Retry once using the explicit Roblox ActivityProtocolLaunch component.
                let primary_component = format!(
                    "{}/com.roblox.client.ActivityProtocolLaunch",
                    target.package
                );
                let fallback = self.shell_once_with_timeout(
                    &[
                        "am",
                        "start",
                        "-n",
                        &primary_component,
                        "-a",
                        "android.intent.action.VIEW",
                        "-d",
                        &quoted_link,
                    ],
                    ADB_LAUNCH_TIMEOUT,
                )?;
                match classify_launch_output(
                    fallback.timed_out,
                    fallback.status.code(),
                    &fallback.stdout,
                    &fallback.stderr,
                ) {
                    LaunchOutcome::Accepted => Ok(()),
                    LaunchOutcome::TimedOut => {
                        bail!("Android launch request timed out after 20s on the selected device.")
                    }
                    LaunchOutcome::ActivityMissing | LaunchOutcome::UnresolvedIntent
                        if target.package != "com.roblox.client" =>
                    {
                        let renamed_component = format!(
                            "{}/{}.ActivityProtocolLaunch",
                            target.package, target.package
                        );
                        let second = self.shell_once_with_timeout(
                            &[
                                "am",
                                "start",
                                "-n",
                                &renamed_component,
                                "-a",
                                "android.intent.action.VIEW",
                                "-d",
                                &quoted_link,
                            ],
                            ADB_LAUNCH_TIMEOUT,
                        )?;
                        match classify_launch_output(
                            second.timed_out,
                            second.status.code(),
                            &second.stdout,
                            &second.stderr,
                        ) {
                            LaunchOutcome::Accepted => Ok(()),
                            LaunchOutcome::TimedOut => {
                                bail!(
                                    "Android launch request timed out after 20s on the selected device."
                                )
                            }
                            other => bail!(
                                "Android rejected the launch request ({}).",
                                other.safe_reason()
                            ),
                        }
                    }
                    other => bail!(
                        "Android rejected the launch request ({}).",
                        other.safe_reason()
                    ),
                }
            }
            other => bail!(
                "Android rejected the launch request ({}).",
                other.safe_reason()
            ),
        }
    }

    fn force_stop(&self, package: &str) -> Result<bool> {
        if !platform::valid_package(package) {
            bail!("Invalid Android package identifier");
        }
        // ADB's shell UID is allowed to issue am force-stop for apps.
        // This is a host-authorized ADB operation and does not require su/root.
        let output = self.shell(&["am", "force-stop", package])?;
        if output.timed_out || !output.status.success() {
            bail!("Android force-stop failed on the selected ADB device.");
        }
        Ok(true)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LaunchOutcome {
    Accepted,
    TimedOut,
    UnresolvedIntent,
    ActivityMissing,
    Rejected(String),
}

impl LaunchOutcome {
    fn safe_reason(&self) -> &str {
        match self {
            Self::Accepted => "accepted",
            Self::TimedOut => "timed out",
            Self::UnresolvedIntent => "unable to resolve Roblox launch intent for package",
            Self::ActivityMissing => "Roblox ActivityProtocolLaunch class not found in package",
            Self::Rejected(reason) => reason.as_str(),
        }
    }
}

/// Classify `am start` output without ever leaking raw ADB text (which may echo
/// private server links or access codes) into logs or error strings.
fn classify_launch_output(
    timed_out: bool,
    exit_code: Option<i32>,
    stdout: &str,
    stderr: &str,
) -> LaunchOutcome {
    if timed_out {
        return LaunchOutcome::TimedOut;
    }
    let response = format!("{stdout} {stderr}").to_ascii_lowercase();
    let failed = exit_code != Some(0)
        || response.contains("error:")
        || response.contains("exception")
        || response.contains("unable to resolve intent");
    if !failed {
        return LaunchOutcome::Accepted;
    }
    if response.contains("unable to resolve intent") {
        return LaunchOutcome::UnresolvedIntent;
    }
    if response.contains("error type 3")
        || (response.contains("activity class") && response.contains("does not exist"))
    {
        return LaunchOutcome::ActivityMissing;
    }
    let reason = if response.contains("device offline") {
        "ADB device offline".to_owned()
    } else if response.contains("device unauthorized") {
        "ADB device unauthorized".to_owned()
    } else if response.contains("not found") && response.contains("device") {
        "ADB device not found".to_owned()
    } else if response.contains("protocol fault") || response.contains("error: closed") {
        "ADB transport closed / protocol fault".to_owned()
    } else if response.contains("cannot connect") || response.contains("unable to connect") {
        "ADB transport cannot connect".to_owned()
    } else if response.contains("permission denial") || response.contains("securityexception") {
        "Android Permission Denial / SecurityException".to_owned()
    } else if response.contains("error type 2") {
        "Android ActivityManager error".to_owned()
    } else if response.contains("exception") {
        "Android launch exception".to_owned()
    } else {
        format!("exit status {}", exit_code.unwrap_or(-1))
    };
    LaunchOutcome::Rejected(reason)
}

/// Returns true only when an error string indicates an ADB transport drop or
/// timeout (as opposed to an in-Android app rejection such as unresolved intent
/// or Permission Denial). Used by `MumuBackend` to avoid discarding healthy ADB
/// sessions on non-transport launch errors.
#[cfg(any(windows, test))]
pub(crate) fn is_transport_error_message(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("device offline")
        || lower.contains("device unauthorized")
        || lower.contains("device not found")
        || (lower.contains("device '") && lower.contains("not found"))
        || lower.contains("error: closed")
        || lower.contains("transport closed")
        || lower.contains("protocol fault")
        || lower.contains("cannot connect")
        || lower.contains("unable to connect")
        || lower.contains("connection refused")
        || lower.contains("connection reset")
        || lower.contains("broken pipe")
        || lower.contains("could not execute adb")
        || lower.contains("is not connected and ready")
}

/// Packages representing transient Android system dialogs/Settings that should
/// never be mistaken for a Roblox crash to launcher.
pub(crate) fn is_transient_system_package(package: &str) -> bool {
    package == "com.android.settings"
        || package.starts_with("com.android.settings.")
        || matches!(
            package,
            "com.android.permissioncontroller"
                | "com.google.android.permissioncontroller"
                | "com.android.packageinstaller"
                | "com.google.android.packageinstaller"
                | "com.android.systemui"
                | "com.hohohub.rejoiner"
        )
}

/// Decide whether `package` is actively displayed or crashed/backgrounded.
/// Returns `None` when `package` is confirmed active on a display (caller may
/// proceed with OCR), `Some(LoginState::Backgrounded)` when Android positively
/// reports a different non-system foreground app with no resumed Roblox display,
/// or `Some(LoginState::Unknown)` fail-closed when foreground state is unreadable
/// or a transient system dialog is open.
pub(crate) fn classify_display_presence(
    package: &str,
    active_display: Option<u32>,
    foreground: Option<&str>,
) -> Option<crate::login_state::LoginState> {
    if active_display.is_some() || foreground == Some(package) {
        return None;
    }
    match foreground {
        Some(other) if !is_transient_system_package(other) => {
            Some(crate::login_state::LoginState::Backgrounded)
        }
        _ => Some(crate::login_state::LoginState::Unknown),
    }
}

#[cfg(windows)]
fn validate_ui_dump_completion(timed_out: bool) -> Result<()> {
    if timed_out {
        bail!("Android UI hierarchy capture timed out.");
    }
    // Some Android 15 builds return a non-zero uiautomator exit status after
    // successfully writing a readable hierarchy. Trust bounded file validation
    // and parsing below rather than the process exit status.
    Ok(())
}

fn sort_roblox_packages(packages: &mut [String]) {
    packages.sort_by(|a, b| {
        let a_main = a.eq_ignore_ascii_case("com.roblox.client");
        let b_main = b.eq_ignore_ascii_case("com.roblox.client");
        b_main.cmp(&a_main).then_with(|| a.cmp(b))
    });
}

fn parse_roblox_packages(output: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in output.lines() {
        let pkg = line.trim().strip_prefix("package:").unwrap_or("").trim();
        if !pkg.is_empty()
            && pkg.to_ascii_lowercase().contains("roblox")
            && platform::valid_package(pkg)
            && !found
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(pkg))
        {
            found.push(pkg.to_owned());
        }
    }
    sort_roblox_packages(&mut found);
    found
}

pub fn parse_devices(output: &str) -> Vec<AdbDevice> {
    let lines: Vec<&str> = output.lines().collect();
    let Some(start) = lines
        .iter()
        .position(|line| line.trim() == "List of devices attached")
        .map(|index| index + 1)
    else {
        return Vec::new();
    };

    lines
        .iter()
        .skip(start)
        .filter_map(|line| {
            let mut columns = line.split_whitespace();
            let serial = columns.next()?;
            let state = columns.next()?;
            if line.starts_with('*') {
                return None;
            }
            Some(AdbDevice {
                serial: serial.to_owned(),
                state: state.to_owned(),
                details: columns.collect::<Vec<_>>().join(" "),
            })
        })
        .collect()
}

/// Parse the most authoritative foreground component available in dumpsys output.
/// Prefer top-resumed activity; use focused-window fields only as fallbacks.
pub fn parse_foreground_package(output: &str) -> Option<String> {
    // MuMu Android 15 exposes multiple displays. A stale launcher task can
    // appear before the active app's topResumedActivity, so prefer the
    // top-display focused root task when dumpsys provides it.
    const MARKERS: &[&str] = &[
        "topdisplayfocusedroottask",
        "topresumedactivity",
        "mresumedactivity",
        "resumedactivity",
        "mcurrentfocus",
        "mfocusedapp",
    ];
    for marker in MARKERS {
        for line in output.lines() {
            if line.to_ascii_lowercase().contains(marker) {
                let tokens: Vec<&str> = line
                    .split_whitespace()
                    .map(|token| {
                        token.trim_matches(|character: char| {
                            !character.is_ascii_alphanumeric()
                                && character != '.'
                                && character != '_'
                                && character != '/'
                                && character != ':'
                                && character != '='
                        })
                    })
                    .collect();
                // Prefer explicit Android component tokens (pkg/activity) so earlier
                // colon-prefixed metadata on the same line never shadows the package.
                if let Some(package) = tokens.iter().find_map(|token| {
                    let (package, activity) = token.split_once('/')?;
                    if !activity.is_empty() && platform::valid_package(package) {
                        Some(package.to_owned())
                    } else {
                        None
                    }
                }) {
                    return Some(package);
                }
                if let Some(package) = tokens.iter().find_map(|token| {
                    let (_, package) = token.rsplit_once(':')?;
                    if platform::valid_package(package) {
                        Some(package.to_owned())
                    } else {
                        None
                    }
                }) {
                    return Some(package);
                }
            }
        }
    }
    None
}

fn process_list_contains(output: &str, package: &str) -> bool {
    crate::process::process_list_contains(output, package)
}

/// Select the primary positive numeric PID from Android's pidof output.
fn first_pid(output: &str) -> Option<&str> {
    output
        .split_whitespace()
        .find(|candidate| candidate.parse::<u32>().is_ok_and(|pid| pid > 0))
}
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

fn validate_serial(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 256
        || value.starts_with('-')
        || value
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
    {
        bail!("ADB serial is empty or invalid.");
    }
    Ok(())
}

fn validate_endpoint(value: &str) -> Result<()> {
    let (host, port) = if let Some(rest) = value.strip_prefix('[') {
        let (host, port) = rest
            .split_once("]:")
            .context("Bracketed IPv6 ADB endpoints must use [address]:port format")?;
        host.parse::<Ipv6Addr>()
            .context("ADB endpoint IPv6 address is invalid")?;
        (host, port)
    } else {
        let (host, port) = value
            .rsplit_once(':')
            .context("ADB endpoint must use host:port format")?;
        if host.contains(':') {
            bail!("IPv6 ADB endpoints must use [address]:port format.");
        }
        if host.is_empty()
            || !host.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '.' | '-')
            })
        {
            bail!("ADB endpoint host is invalid.");
        }
        (host, port)
    };

    if host.is_empty() {
        bail!("ADB endpoint host is invalid.");
    }
    let port = port
        .parse::<u16>()
        .context("ADB endpoint port must be between 1 and 65535")?;
    if port == 0 {
        bail!("ADB endpoint port must be between 1 and 65535.");
    }
    Ok(())
}

fn validate_pairing_code(value: &str) -> Result<()> {
    if value.len() != 6 || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        bail!("Wireless Debugging pairing code must be exactly 6 digits.");
    }
    Ok(())
}

fn find_adb() -> Result<PathBuf> {
    if let Some(explicit) = std::env::var_os("HOHO_ADB") {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Ok(path);
        }
        bail!("HOHO_ADB does not point to an existing ADB executable.");
    }

    let executable = if cfg!(windows) { "adb.exe" } else { "adb" };
    if let Some(path) = std::env::var_os("PATH") {
        for directory in std::env::split_paths(&path) {
            let candidate = directory.join(executable);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }

    #[cfg(windows)]
    {
        for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(root) = std::env::var_os(variable) {
                let install = PathBuf::from(root).join("Netease/MuMuPlayer");
                let mut candidates = Vec::new();
                if let Ok(versions) = std::fs::read_dir(install.join("nx_device")) {
                    for version in versions.flatten() {
                        let candidate = version.path().join("shell/adb.exe");
                        if candidate.is_file() {
                            candidates.push(candidate);
                        }
                    }
                }
                candidates.sort_by_key(|path| std::cmp::Reverse(adb_version_key(path)));
                if let Some(candidate) = candidates.into_iter().next() {
                    return Ok(candidate);
                }
                let main_adb = install.join("nx_main/adb.exe");
                if main_adb.is_file() {
                    return Ok(main_adb);
                }
            }
        }
        for drive in ["C", "D", "E"] {
            for subdir in [
                r"LDPlayer\LDPlayer14",
                r"LDPlayer\LDPlayer9",
                r"LDPlayer\LDPlayer4",
                r"LDPlayer\LDPlayer3.0",
                "LDPlayer",
            ] {
                let candidate = PathBuf::from(format!(r"{drive}:\{subdir}\adb.exe"));
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
    }

    #[cfg(windows)]
    bail!(
        "ADB executable was not found. Install Android platform-tools, add adb to PATH, or set HOHO_ADB to its full path."
    );
    #[cfg(not(windows))]
    bail!(
        "ADB executable was not found. On Termux, install it with 'pkg install android-tools', or add adb to PATH / set HOHO_ADB."
    )
}

#[cfg(windows)]
fn adb_version_key(path: &std::path::Path) -> Vec<u64> {
    path.parent()
        .and_then(std::path::Path::parent)
        .and_then(std::path::Path::file_name)
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or_default()
        .split('.')
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect()
}

/// Find the logical display whose resumed activity belongs to the requested package.
/// Works on multi-display Android 15 (e.g., MuMu) even when Termux is focused on another display.
pub(crate) fn parse_resumed_display_id(output: &str, package: &str) -> Option<u32> {
    if !platform::valid_package(package) {
        return None;
    }

    let mut current_display = None;
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Display #") {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            current_display = digits.parse::<u32>().ok();
            continue;
        }
        if current_display.is_some() {
            let lower = trimmed.to_ascii_lowercase();
            if (lower.contains("topresumedactivity")
                || lower.contains("mresumedactivity")
                || lower.contains("resumedactivity"))
                && line_mentions_package_component(trimmed, package)
            {
                return current_display;
            }
        }
    }
    None
}

/// Find the logical display whose focused window belongs to the requested package.
pub(crate) fn parse_focused_display_id(output: &str, package: &str) -> Option<u32> {
    if !platform::valid_package(package) {
        return None;
    }

    let mut current_display = None;
    for line in output.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("Display: mDisplayId=") {
            current_display = value
                .split_whitespace()
                .next()
                .and_then(|value| value.parse::<u32>().ok());
            continue;
        }
        if let Some(value) = line.strip_prefix("Display ") {
            current_display = value
                .split_whitespace()
                .next()
                .map(|token| token.strip_prefix('#').unwrap_or(token))
                .and_then(|value| value.parse::<u32>().ok());
        }
        if current_display.is_some()
            && (line.contains("mCurrentFocus") || line.contains("mFocusedApp"))
            && line_mentions_package_component(line, package)
        {
            return current_display;
        }
    }
    None
}

fn line_mentions_package_component(line: &str, package: &str) -> bool {
    line.split(|character: char| {
        !(character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '/'))
    })
    .filter(|token| !token.is_empty())
    .any(|token| {
        token
            .split_once('/')
            .map_or(token == package, |(component_package, _)| {
                component_package == package
            })
    })
}

/// Map an Android logical display ID to the physical ID accepted by screencap.
/// Malformed viewport entries are skipped; they must not hide a later valid match.
pub(crate) fn parse_physical_display_id(output: &str, logical_display: u32) -> Option<String> {
    for viewport in output.split("DisplayViewport{").skip(1) {
        let Some(viewport) = viewport.split('}').next() else {
            continue;
        };
        let Some(display_field) = viewport.split("displayId=").nth(1) else {
            continue;
        };
        let Some(display_id) = display_field
            .split(|character: char| !character.is_ascii_digit())
            .next()
            .and_then(|value| value.parse::<u32>().ok())
        else {
            continue;
        };
        if display_id != logical_display {
            continue;
        }

        let Some(unique_id) = viewport.split("uniqueId='local:").nth(1) else {
            continue;
        };
        let physical_id: String = unique_id.chars().take_while(char::is_ascii_digit).collect();
        if !physical_id.is_empty() {
            return Some(physical_id);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn rejects_timed_out_ui_hierarchy_capture() {
        assert!(validate_ui_dump_completion(true).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn permits_completed_capture_to_be_validated_even_if_uiautomator_exits_nonzero() {
        assert!(validate_ui_dump_completion(false).is_ok());
    }

    #[test]
    fn parses_adb_devices_and_states() {
        let devices = parse_devices(
            "List of devices attached\n127.0.0.1:16384 device product:p3q\nphone unauthorized usb:1\nemulator-5554 offline\n",
        );
        assert_eq!(devices.len(), 3);
        assert_eq!(devices[0].serial, "127.0.0.1:16384");
        assert_eq!(devices[1].state, "unauthorized");
        assert_eq!(devices[2].state, "offline");
    }

    #[test]
    fn ignores_adb_startup_banner_and_requires_device_header() {
        let devices = parse_devices(
            "* daemon not running; starting now at tcp:5037 *\nList of devices attached\nphone device\n",
        );
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].serial, "phone");
        assert!(parse_devices("* daemon not running; starting now at tcp:5037 *").is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn foreground_parser_prefers_top_resumed_activity_over_window_focus() {
        let output = "topResumedActivity=ActivityRecord{ab12 u0 com.roblox.client/.MainActivity t12}\nmCurrentFocus=Window{ab13 u0 com.android.launcher/.Launcher}";
        assert_eq!(
            parse_foreground_package(output).as_deref(),
            Some("com.roblox.client")
        );
    }

    #[cfg(windows)]
    #[test]
    fn foreground_parser_falls_back_to_resumed_activity_and_focused_window() {
        let resumed =
            "mResumedActivity: ActivityRecord{ab12 u0 com.roblox.client/.MainActivity t12}";
        assert_eq!(
            parse_foreground_package(resumed).as_deref(),
            Some("com.roblox.client")
        );
        let focused = "mCurrentFocus=Window{ab13 u0 com.android.launcher/.Launcher}";
        assert_eq!(
            parse_foreground_package(focused).as_deref(),
            Some("com.android.launcher")
        );
    }

    #[cfg(windows)]
    #[test]
    fn foreground_parser_prefers_top_display_focus_over_stale_launcher_task() {
        let output = concat!(
            "topResumedActivity=ActivityRecord{ab12 u0 app.lawnchair/.LawnchairLauncher t2}\n",
            "topDisplayFocusedRootTask=Task{ab13 #49 type=standard A=10060:com.roblox.client}"
        );
        assert_eq!(
            parse_foreground_package(output).as_deref(),
            Some("com.roblox.client")
        );
    }

    #[cfg(windows)]
    #[test]
    fn foreground_parser_uses_focused_window_when_multiple_displays_are_reported() {
        let output = concat!(
            "Display 0 mCurrentFocus=null\n",
            "Display 2 mCurrentFocus=Window{ab13 u0 com.roblox.client/com.roblox.client.ActivityNativeMain}"
        );
        assert_eq!(
            parse_foreground_package(output).as_deref(),
            Some("com.roblox.client")
        );
    }

    #[cfg(windows)]
    #[test]
    fn foreground_parser_ignores_permission_denials_and_unrelated_packages() {
        assert_eq!(
            parse_foreground_package("Permission Denial: can't dump ActivityManager"),
            None
        );
        assert_eq!(
            parse_foreground_package("topResumedActivity=ActivityRecord{no-component}"),
            None
        );
    }

    #[test]
    fn detects_only_the_primary_process_not_secondary_or_argument_matches() {
        let output = "USER PID NAME ARGS\nu0_a60 100 com.roblox.client com.roblox.client\nu0_a60 101 com.roblox.client:network com.roblox.client:network\nu0_a60 102 com.roblox.client2 com.roblox.client2\nu0_a60 103 com.example.other com.roblox.client\n";
        assert!(process_list_contains(output, "com.roblox.client"));
        let secondary_only =
            "USER PID NAME ARGS\nu0_a60 101 com.roblox.client:network com.roblox.client:network\n";
        assert!(!process_list_contains(secondary_only, "com.roblox.client"));
        assert!(!process_list_contains(output, "com.example.roblox"));
        let argument_only = "USER PID NAME ARGS\nu0_a60 104 com.example.other com.roblox.client\n";
        assert!(!process_list_contains(argument_only, "com.roblox.client"));
    }
    #[test]
    fn parses_only_positive_numeric_pids_from_pidof_output() {
        assert_eq!(first_pid("1919"), Some("1919"));
        assert_eq!(first_pid("1919 1920"), Some("1919"));
        assert_eq!(first_pid("  1919\n"), Some("1919"));
        assert_eq!(first_pid("0 1919"), Some("1919"));
        assert_eq!(first_pid("not-a-pid"), None);
        assert_eq!(first_pid(""), None);
    }

    #[cfg(windows)]
    #[test]
    fn focused_display_parser_selects_the_display_with_the_roblox_window() {
        let output = concat!(
            "Display: mDisplayId=0 (organized)\n",
            "  mCurrentFocus=Window{ab01 u0 com.android.launcher/.Launcher}\n",
            "Display: mDisplayId=2 (organized)\n",
            "  mCurrentFocus=Window{ab02 u0 com.roblox.client/com.roblox.client.ActivityNativeMain}\n",
        );
        assert_eq!(
            parse_focused_display_id(output, "com.roblox.client"),
            Some(2)
        );
        assert_eq!(parse_focused_display_id(output, "com.example.other"), None);
    }

    #[cfg(windows)]
    #[test]
    fn focused_display_parser_rejects_package_prefix_collisions() {
        let output = concat!(
            "Display: mDisplayId=2 (organized)\n",
            "  mCurrentFocus=Window{ab02 u0 com.roblox.client2/com.roblox.client2.ActivityNativeMain}\n",
        );
        assert_eq!(parse_focused_display_id(output, "com.roblox.client"), None);
    }

    #[cfg(windows)]
    #[test]
    fn physical_display_parser_skips_malformed_viewports_before_valid_match() {
        let output = concat!(
            "mViewports=[",
            "DisplayViewport{type=INTERNAL, malformed=true}, ",
            "DisplayViewport{type=INTERNAL, displayId=2, uniqueId='local:222333', physicalPort=1}",
            "]",
        );
        assert_eq!(
            parse_physical_display_id(output, 2).as_deref(),
            Some("222333")
        );
    }

    #[cfg(windows)]
    #[test]
    fn physical_display_parser_maps_logical_display_to_surfaceflinger_id() {
        let output = concat!(
            "mViewports=[",
            "DisplayViewport{type=INTERNAL, displayId=0, uniqueId='local:111', physicalPort=0}, ",
            "DisplayViewport{type=INTERNAL, displayId=2, uniqueId='local:222333', physicalPort=1}",
            "]",
        );
        assert_eq!(
            parse_physical_display_id(output, 2).as_deref(),
            Some("222333")
        );
        assert_eq!(parse_physical_display_id(output, 3), None);
    }

    #[test]
    fn validates_host_port_and_bracketed_ipv6_endpoints() {
        assert!(validate_endpoint("127.0.0.1").is_err());
        assert!(validate_endpoint("host:0").is_err());
        assert!(validate_endpoint("host:65536").is_err());
        assert!(validate_endpoint("host:5037;whoami").is_err());
        assert!(validate_endpoint("host:5555").is_ok());
        assert!(validate_endpoint("[::1]:5555").is_ok());
        assert!(validate_endpoint("::1:5555").is_err());
    }

    #[test]
    fn validates_six_digit_wireless_debugging_pairing_codes() {
        assert!(validate_pairing_code("123456").is_ok());
        assert!(validate_pairing_code("000000").is_ok());
        assert!(validate_pairing_code("12345").is_err());
        assert!(validate_pairing_code("1234567").is_err());
        assert!(validate_pairing_code("12345a").is_err());
        assert!(validate_pairing_code("").is_err());
    }

    #[test]
    fn rejects_serials_that_could_be_parsed_as_adb_options() {
        assert!(validate_serial("-s").is_err());
        assert!(validate_serial("127.0.0.1:5555").is_ok());
        assert!(validate_serial("phone-01").is_ok());
    }

    #[test]
    fn shell_quote_preserves_query_ampersands_and_escapes_single_quotes() {
        assert_eq!(
            shell_quote("roblox://experiences/start?placeId=123&accessCode=a'b"),
            "'roblox://experiences/start?placeId=123&accessCode=a'\\''b'"
        );
    }

    #[test]
    fn focused_display_parser_handles_hash_prefixed_display_ids() {
        let output = concat!(
            "Display #0\n",
            "  mCurrentFocus=Window{ab01 u0 com.android.launcher/.Launcher}\n",
            "Display #2\n",
            "  mCurrentFocus=Window{ab02 u0 com.roblox.client/com.roblox.client.ActivityNativeMain}\n",
        );
        assert_eq!(
            parse_focused_display_id(output, "com.roblox.client"),
            Some(2)
        );
    }

    #[test]
    fn resumed_display_parser_locates_roblox_on_multi_display_android() {
        let output = "\
Display #7 (activities from top to bottom):
    topResumedActivity=ActivityRecord{157706699 u0 com.termux/.HomeActivity t63}
Display #9 (activities from top to bottom):
    topResumedActivity=ActivityRecord{194315196 u0 com.roblox.client/.ActivityNativeMain t65}
Display #0 (activities from top to bottom):
      topResumedActivity=ActivityRecord{257270639 u0 app.lawnchair/.LawnchairLauncher t2}
";
        assert_eq!(
            parse_resumed_display_id(output, "com.roblox.client"),
            Some(9)
        );
        assert_eq!(parse_resumed_display_id(output, "com.roblox.client2"), None);
    }

    #[test]
    fn classifies_launch_outcomes_safely_and_distinguishes_transport_errors() {
        assert_eq!(
            classify_launch_output(false, Some(0), "Starting: Intent { act=VIEW }", ""),
            LaunchOutcome::Accepted
        );
        assert_eq!(
            classify_launch_output(true, None, "", ""),
            LaunchOutcome::TimedOut
        );
        assert_eq!(
            classify_launch_output(
                false,
                Some(0),
                "Error: Activity not started, unable to resolve Intent { dat=roblox://secret }",
                ""
            ),
            LaunchOutcome::UnresolvedIntent
        );
        assert_eq!(
            classify_launch_output(
                false,
                Some(0),
                "Error type 3\nError: Activity class {com.roblox.clien1/com.roblox.client.ActivityProtocolLaunch} does not exist.",
                ""
            ),
            LaunchOutcome::ActivityMissing
        );
        let denied = classify_launch_output(
            false,
            Some(1),
            "",
            "java.lang.SecurityException: Permission Denial for roblox://experiences/start?placeId=1&accessCode=SECRET123",
        );
        assert!(!denied.safe_reason().contains("SECRET123"));
        assert!(denied.safe_reason().contains("Permission Denial"));

        // Transport errors trigger ADB disconnect clearing; app rejections do not.
        assert!(is_transport_error_message(
            "Android launch request timed out after 20s on the selected device."
        ));
        assert!(is_transport_error_message(
            "Android rejected the launch request (ADB device offline)."
        ));
        assert!(is_transport_error_message(
            "Could not execute ADB for device 127.0.0.1:16384"
        ));
        assert!(!is_transport_error_message(
            "Android rejected the launch request (unable to resolve Roblox launch intent for package)."
        ));
        assert!(!is_transport_error_message(
            "Android rejected the launch request (Android Permission Denial / SecurityException)."
        ));
    }

    #[test]
    fn display_presence_catches_crashed_background_process_and_ignores_transient_system_ui() {
        use crate::login_state::LoginState;

        // Active on a MuMu secondary display even if another package is reported foreground.
        assert_eq!(
            classify_display_presence("com.roblox.client", Some(2), Some("com.mumu.launcher")),
            None
        );
        // Active on single-display phone foreground.
        assert_eq!(
            classify_display_presence("com.roblox.client", None, Some("com.roblox.client")),
            None
        );
        // Zombie/cached process after crash: no resumed display and launcher is foreground.
        assert_eq!(
            classify_display_presence("com.roblox.client", None, Some("com.mumu.launcher")),
            Some(LoginState::Backgrounded)
        );
        assert_eq!(
            classify_display_presence("com.roblox.client", None, Some("com.android.launcher3")),
            Some(LoginState::Backgrounded)
        );
        // Transient Android Settings / permission dialog stays Unknown (no false relaunch).
        assert_eq!(
            classify_display_presence("com.roblox.client", None, Some("com.android.settings")),
            Some(LoginState::Unknown)
        );
        assert_eq!(
            classify_display_presence("com.roblox.client", None, Some("com.android.settings.root")),
            Some(LoginState::Unknown)
        );
        assert_eq!(
            classify_display_presence(
                "com.roblox.client",
                None,
                Some("com.google.android.permissioncontroller")
            ),
            Some(LoginState::Unknown)
        );
        // Unreadable/indeterminate foreground fails closed to Unknown.
        assert_eq!(
            classify_display_presence("com.roblox.client", None, None),
            Some(LoginState::Unknown)
        );
    }
}
