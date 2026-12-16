#[cfg(not(windows))]
use crate::command;
#[cfg(not(windows))]
use crate::platform;
use crate::{paths::AppPaths, ui};
use anyhow::{Context, Result};
use serde::Serialize;
#[cfg(not(windows))]
use std::time::Duration;
use std::{
    env, fs,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Serialize)]
struct Check {
    name: &'static str,
    status: &'static str,
    detail: String,
}
#[derive(Serialize)]
struct DeviceInfo {
    manufacturer: String,
    brand: String,
    model: String,
    product: String,
    android_version: String,
    android_sdk: String,
    termux_version: String,
    prefix: String,
    free_storage_mb: Option<u64>,
    roblox_packages: Vec<String>,
}
#[derive(Serialize)]
struct Report {
    application: &'static str,
    version: &'static str,
    generated_unix: u64,
    platform: String,
    architecture: &'static str,
    device: DeviceInfo,
    checks: Vec<Check>,
    notes: Vec<String>,
}
pub fn run(paths: &AppPaths, check_root: bool) -> Result<()> {
    #[cfg(windows)]
    {
        run_windows(paths, check_root)
    }
    #[cfg(not(windows))]
    {
        run_android(paths, check_root)
    }
}

#[cfg(not(windows))]
fn run_android(paths: &AppPaths, check_root: bool) -> Result<()> {
    paths.ensure_directories()?;
    ui::header("Hoho Rejoiner · Device Doctor", env!("CARGO_PKG_VERSION"));
    let mut checks = Vec::new();
    let mut notes = Vec::new();
    let termux = env::var("TERMUX_VERSION").is_ok()
        || env::var("PREFIX")
            .map(|value| value.contains("com.termux"))
            .unwrap_or(false)
        || std::path::Path::new("/data/data/com.termux").exists();
    checks.push(Check {
        name: "Termux environment",
        status: if termux { "PASS" } else { "FAIL" },
        detail: if termux {
            "Termux markers detected".into()
        } else {
            "Termux was not detected; run this inside Termux on Android".into()
        },
    });

    let android_version = getprop("ro.build.version.release");
    let android_sdk = getprop("ro.build.version.sdk");
    let android = android_version != "unknown" || android_sdk != "unknown";
    checks.push(Check {
        name: "Android system",
        status: if android { "PASS" } else { "WARN" },
        detail: format!("Android {}; SDK {}", android_version, android_sdk),
    });

    for command in [
        "pkg",
        "pm",
        "am",
        "pidof",
        "ps",
        "getprop",
        "git",
        "cargo",
        "rustc",
        "termux-wake-lock",
    ] {
        let found = find_on_path(command);
        let required = ["pkg", "pm", "am"].contains(&command);
        let status = if found {
            "PASS"
        } else if required {
            "WARN"
        } else {
            "INFO"
        };
        checks.push(Check {
            name: match command {
                "pkg" => "Termux package manager",
                "pm" => "Android package manager",
                "am" => "Android activity manager",
                "pidof" => "Process lookup",
                "ps" => "Process-list fallback",
                "getprop" => "Android property reader",
                "git" => "Git",
                "cargo" => "Rust build tool",
                "termux-wake-lock" => "Optional wake lock",
                _ => "Rust compiler",
            },
            status,
            detail: if found {
                format!("{command} is available on PATH")
            } else {
                format!("{command} was not found on PATH")
            },
        });
    }

    let prefix = env::var("PREFIX").unwrap_or_else(|_| "(not set)".into());
    checks.push(Check {
        name: "Termux PREFIX",
        status: if termux && prefix != "(not set)" {
            "PASS"
        } else {
            "WARN"
        },
        detail: prefix.clone(),
    });
    let free_storage_mb = free_storage_mb();
    checks.push(Check {
        name: "Available storage",
        status: match free_storage_mb {
            Some(value) if value >= 700 => "PASS",
            Some(_) => "WARN",
            None => "WARN",
        },
        detail: free_storage_mb
            .map(|value| format!("{value} MB available"))
            .unwrap_or_else(|| "Could not determine free storage".into()),
    });

    let configuration_check = match crate::config::AppConfig::load(&paths.config_file) {
        Ok(config) => Check { name: "Application configuration", status: "PASS",
            detail: format!("Valid configuration with {} target(s)", config.targets.len()) },
        Err(_) => Check { name: "Application configuration", status: "WARN",
            detail: "Configuration is missing or invalid; run rejoiner setup and rejoiner config validate".into() },
    };
    checks.push(configuration_check);

    if check_root && termux {
        let root_check = match command::run("su", &["-c", "id"], Duration::from_secs(20)) {
            Ok(output) if output.success() && output.stdout.contains("uid=0") => Check {
                name: "Root availability",
                status: "PASS",
                detail: "Root manager granted an identity with uid=0".into(),
            },
            Ok(_) => Check {
                name: "Root availability",
                status: "WARN",
                detail: "Root was not granted or the su command did not return uid=0".into(),
            },
            Err(_) => Check {
                name: "Root availability",
                status: "WARN",
                detail: "No usable su command was available or the root check timed out".into(),
            },
        };
        checks.push(root_check);
    } else if check_root {
        checks.push(Check {
            name: "Root availability",
            status: "WARN",
            detail: "Root availability can only be checked from Termux on Android.".into(),
        });
    } else {
        checks.push(Check {
            name: "Root availability",
            status: "INFO",
            detail: "Not checked. Root access is not required for normal operation.".into(),
        });
    }

    let roblox_packages = platform::installed_roblox_packages();
    if termux {
        let restricted = platform::cross_process_visibility_restricted();
        checks.push(Check {
            name: "Cross-process /proc visibility",
            status: if restricted { "WARN" } else { "INFO" },
            detail: if restricted {
                "Termux can read its own /proc entry but cannot read /proc/1/status. Android may be restricting cross-process visibility; process absence cannot be trusted safely.".into()
            } else {
                "The basic PID 1 visibility probe did not detect a restriction. This does not guarantee that every application process is visible.".into()
            },
        });
    }

    checks.push(Check {
        name: "Roblox app packages",
        status: if roblox_packages.is_empty() {
            "WARN"
        } else {
            "PASS"
        },
        detail: if roblox_packages.is_empty() {
            "No installed package with 'roblox' in its identifier was detected".into()
        } else {
            format!(
                "Detected {} package(s): {}",
                roblox_packages.len(),
                roblox_packages.join(", ")
            )
        },
    });

    if !termux {
        notes.push("Run this command inside the Termux application on Android.".into());
    }
    if android && !find_on_path("pm") {
        notes.push(
            "Android package discovery and process checks may be unavailable in this environment."
                .into(),
        );
    }
    if free_storage_mb.is_some_and(|value| value < 700) {
        notes.push(
            "Less than 700 MB is available. Free storage before compiling or upgrading.".into(),
        );
    }
    if !find_on_path("termux-wake-lock") {
        notes.push("Optional: install the Termux:API add-on and termux-api package if you need wake-lock support.".into());
    }
    if !check_root {
        notes.push("Root access is optional. Use rejoiner doctor --check-root only if you explicitly want to request a root availability check.".into());
    }
    notes.push("Screen-level disconnect detection is not inferred from process status.".into());

    let device = DeviceInfo {
        manufacturer: getprop("ro.product.manufacturer"),
        brand: getprop("ro.product.brand"),
        model: getprop("ro.product.model"),
        product: getprop("ro.product.name"),
        android_version,
        android_sdk,
        termux_version: env::var("TERMUX_VERSION").unwrap_or_else(|_| "unknown".into()),
        prefix,
        free_storage_mb,
        roblox_packages,
    };
    let generated = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let report = Report {
        application: "Hoho Rejoiner",
        version: env!("CARGO_PKG_VERSION"),
        generated_unix: generated,
        platform: env::consts::OS.into(),
        architecture: env::consts::ARCH,
        device,
        checks,
        notes,
    };
    println!();
    let mut failures = 0;
    for check in &report.checks {
        match check.status {
            "PASS" => ui::success(&format!("{} · {}", check.name, check.detail)),
            "FAIL" => {
                failures += 1;
                ui::error(&format!("{} · {}", check.name, check.detail));
            }
            "INFO" => ui::info(&format!("{} · {}", check.name, check.detail)),
            _ => ui::warning(&format!("{} · {}", check.name, check.detail)),
        }
    }
    for note in &report.notes {
        ui::info(note);
    }
    let file = paths
        .report_dir
        .join(format!("device-report-{generated}.json"));
    fs::write(&file, serde_json::to_vec_pretty(&report)?)
        .with_context(|| format!("Could not save report to {}", file.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600))?;
    }
    ui::success(&format!("Diagnostic report saved: {}", file.display()));
    if failures > 0 {
        ui::warning("This environment is not ready for normal operation.");
    }
    Ok(())
}

#[cfg(windows)]
fn run_windows(paths: &AppPaths, check_root: bool) -> Result<()> {
    use crate::{adb::AdbBackend, config::AppConfig, device::DeviceBackend, mumu};
    use std::collections::HashMap;

    paths.ensure_directories()?;
    ui::header("Hoho Rejoiner · Windows Doctor", env!("CARGO_PKG_VERSION"));
    let mut checks = Vec::new();
    let mut notes = Vec::new();

    checks.push(Check {
        name: "Windows host",
        status: "PASS",
        detail: format!("{} · {}", env::consts::OS, env::consts::ARCH),
    });

    let adb_devices = match AdbBackend::list_devices() {
        Ok(devices) => {
            let ready = devices
                .iter()
                .filter(|device| device.state == "device")
                .count();
            checks.push(Check {
                name: "ADB executable",
                status: "PASS",
                detail: format!(
                    "ADB found; {} device(s) ready, {} other state(s)",
                    ready,
                    devices.len().saturating_sub(ready)
                ),
            });
            for device in &devices {
                if device.state != "device" {
                    notes.push(format!(
                        "ADB device '{}' is {}; authorise it or reconnect it before use.",
                        device.serial, device.state
                    ));
                }
            }
            devices
        }
        Err(error) => {
            checks.push(Check {
                name: "ADB executable",
                status: "WARN",
                detail: format!("{error:#}"),
            });
            notes.push(
                "Install Android platform-tools, add adb.exe to PATH, or configure HOHO_ADB."
                    .into(),
            );
            Vec::new()
        }
    };

    let mumu_instances = match mumu::instances() {
        Ok(instances) => {
            checks.push(Check {
                name: "MuMu Player",
                status: "PASS",
                detail: format!("MuMu inventory detected {} instance(s)", instances.len()),
            });
            instances
        }
        Err(error) => {
            checks.push(Check {
                name: "MuMu Player",
                status: "WARN",
                detail: format!("{error:#}"),
            });
            notes.push("Install MuMu Player or configure HOHO_MUMU_CLI if you intend to use MuMu accounts.".into());
            Vec::new()
        }
    };

    let config = match AppConfig::load(&paths.config_file) {
        Ok(config) => {
            checks.push(Check {
                name: "Application configuration",
                status: "PASS",
                detail: format!(
                    "Valid configuration with {} account(s)",
                    config.targets.len()
                ),
            });
            Some(config)
        }
        Err(_) => {
            checks.push(Check {
                name: "Application configuration",
                status: "WARN",
                detail: "Configuration is missing or invalid; run rejoiner setup and rejoiner config validate".into(),
            });
            None
        }
    };

    let ready_serials: std::collections::HashSet<&str> = adb_devices
        .iter()
        .filter(|device| device.state == "device")
        .map(|device| device.serial.as_str())
        .collect();
    let instances_by_index: HashMap<u32, &mumu::MumuInstance> = mumu_instances
        .iter()
        .map(|instance| (instance.vm_index, instance))
        .collect();

    if let Some(config) = config {
        let assigned = config
            .targets
            .iter()
            .filter(|target| target.mumu_vm_index.is_some() || target.adb_serial.is_some())
            .count();
        let unassigned = config.targets.len().saturating_sub(assigned);
        checks.push(Check {
            name: "Account device assignments",
            status: if unassigned == 0 { "PASS" } else { "WARN" },
            detail: format!(
                "{assigned} assigned account(s), {unassigned} without a Windows device assignment"
            ),
        });

        let mut checked = 0usize;
        let mut installed = 0usize;
        let mut unavailable = 0usize;
        for target in config.targets.iter().filter(|target| target.enabled) {
            let serial = if let Some(vm_index) = target.mumu_vm_index {
                instances_by_index
                    .get(&vm_index)
                    .and_then(|instance| instance.adb_endpoint())
            } else {
                target.adb_serial.clone()
            };
            let Some(serial) = serial else {
                unavailable += 1;
                notes.push(format!(
                    "Account '{}': its assigned MuMu instance or ADB serial is unavailable.",
                    target.name
                ));
                continue;
            };
            if !ready_serials.contains(serial.as_str()) {
                if target.mumu_vm_index.is_some() {
                    if let Err(error) = AdbBackend::connect(&serial) {
                        unavailable += 1;
                        notes.push(format!(
                            "Account '{}': could not connect to its MuMu ADB endpoint: {error:#}",
                            target.name
                        ));
                        continue;
                    }
                } else {
                    unavailable += 1;
                    notes.push(format!(
                        "Account '{}': ADB device '{}' is not in the ready state.",
                        target.name, serial
                    ));
                    continue;
                }
            }
            let backend = match AdbBackend::new(serial.clone()) {
                Ok(backend) => backend,
                Err(error) => {
                    unavailable += 1;
                    notes.push(format!(
                        "Account '{}': ADB device is unavailable: {error:#}",
                        target.name
                    ));
                    continue;
                }
            };
            checked += 1;
            match backend.is_package_installed(&target.package) {
                Ok(true) => installed += 1,
                Ok(false) => notes.push(format!(
                    "Account '{}': Roblox package '{}' is not installed on device '{}'.",
                    target.name, target.package, serial
                )),
                Err(error) => notes.push(format!(
                    "Account '{}': package check failed: {error:#}",
                    target.name
                )),
            }
        }
        checks.push(Check {
            name: "Roblox app packages",
            status: if checked == 0 { "WARN" } else if installed == checked && unavailable == 0 { "PASS" } else { "WARN" },
            detail: format!("{installed} installed package(s) confirmed across {checked} checked account device(s); {unavailable} device(s) unavailable"),
        });
    }

    if check_root {
        checks.push(Check {
            name: "Root availability",
            status: "INFO",
            detail:
                "Root checks apply only to Android/Termux; Windows uses ADB device authorisation."
                    .into(),
        });
    } else {
        checks.push(Check {
            name: "Root availability",
            status: "INFO",
            detail: "Not applicable to the Windows host. Android root is optional.".into(),
        });
    }

    notes.push(
        "A running Roblox process does not prove that an experience server is connected.".into(),
    );
    notes.push(
        "This diagnostic does not start MuMu instances or modify Roblox account sign-in state."
            .into(),
    );

    let generated = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let report = Report {
        application: "Hoho Rejoiner",
        version: env!("CARGO_PKG_VERSION"),
        generated_unix: generated,
        platform: env::consts::OS.into(),
        architecture: env::consts::ARCH,
        device: DeviceInfo {
            manufacturer: "unknown".into(),
            brand: "unknown".into(),
            model: "Windows host".into(),
            product: "Windows".into(),
            android_version: "not applicable".into(),
            android_sdk: "not applicable".into(),
            termux_version: "not applicable".into(),
            prefix: "not applicable".into(),
            free_storage_mb: None,
            roblox_packages: Vec::new(),
        },
        checks,
        notes,
    };

    println!();
    for check in &report.checks {
        match check.status {
            "PASS" => ui::success(&format!("{} · {}", check.name, check.detail)),
            "FAIL" => ui::error(&format!("{} · {}", check.name, check.detail)),
            "INFO" => ui::info(&format!("{} · {}", check.name, check.detail)),
            _ => ui::warning(&format!("{} · {}", check.name, check.detail)),
        }
    }
    for note in &report.notes {
        ui::info(note);
    }
    let file = paths
        .report_dir
        .join(format!("device-report-{generated}.json"));
    fs::write(&file, serde_json::to_vec_pretty(&report)?)
        .with_context(|| format!("Could not save report to {}", file.display()))?;
    ui::success(&format!("Diagnostic report saved: {}", file.display()));
    Ok(())
}

#[cfg(not(windows))]
fn getprop(key: &str) -> String {
    command_output("getprop", &[key], Duration::from_secs(2)).unwrap_or_else(|| "unknown".into())
}
#[cfg(not(windows))]
fn command_output(program: &str, args: &[&str], timeout: Duration) -> Option<String> {
    let output = command::run(program, args, timeout).ok()?;
    if !output.success() {
        return None;
    }
    let text = output.stdout.trim().to_owned();
    (!text.is_empty()).then_some(text)
}
#[cfg(not(windows))]
fn find_on_path(program: &str) -> bool {
    env::var_os("PATH")
        .map(|paths| env::split_paths(&paths).any(|directory| directory.join(program).is_file()))
        .unwrap_or(false)
}
#[cfg(not(windows))]
fn free_storage_mb() -> Option<u64> {
    let home = env::var("HOME").ok()?;
    let output = command_output("df", &["-Pk", &home], Duration::from_secs(4))?;
    let row = output.lines().last()?;
    let columns: Vec<&str> = row.split_whitespace().collect();
    let available_kb = columns
        .get(columns.len().checked_sub(3)?)?
        .parse::<u64>()
        .ok()?;
    Some(available_kb / 1024)
}
