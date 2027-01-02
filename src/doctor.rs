#[cfg(not(windows))]
use crate::command;
#[cfg(not(windows))]
use crate::platform;
use crate::{
    paths::{self, AppPaths},
    tui::ProgressReporter,
    ui::{self, Tone},
};
use anyhow::{Context, Result};
use serde::Serialize;
#[cfg(not(windows))]
use std::time::Duration;
use std::{
    env, fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, Serialize)]
pub struct Check {
    pub name: &'static str,
    pub status: &'static str,
    pub detail: String,
}

#[derive(Clone, Debug)]
pub struct DoctorSummary {
    pub checks: Vec<Check>,
    pub notes: Vec<String>,
    pub remediation_steps: Vec<String>,
    pub report_path: PathBuf,
    pub failures: usize,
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
    ui::header("Hoho Rejoiner · Windows Doctor", env!("CARGO_PKG_VERSION"));
    #[cfg(not(windows))]
    ui::header("Hoho Rejoiner · Device Doctor", env!("CARGO_PKG_VERSION"));

    let summary = collect_with_progress(paths, check_root, &ProgressReporter::noop())?;
    println!();
    for check in &summary.checks {
        match check.status {
            "PASS" => ui::success(&format!("{} · {}", check.name, check.detail)),
            "FAIL" => ui::error(&format!("{} · {}", check.name, check.detail)),
            "INFO" => ui::info(&format!("{} · {}", check.name, check.detail)),
            _ => ui::warning(&format!("{} · {}", check.name, check.detail)),
        }
    }
    for note in &summary.notes {
        ui::info(note);
    }
    if !summary.remediation_steps.is_empty() {
        println!();
        ui::warning("Action required · How to meet non-root Android requirements:");
        for line in &summary.remediation_steps {
            println!("{line}");
        }
        println!();
    }
    ui::success(&format!(
        "Temporary diagnostic report saved: {}",
        summary.report_path.display()
    ));
    if summary.failures > 0 {
        ui::warning("This environment is not ready for normal operation.");
    }
    Ok(())
}

pub fn collect_with_progress(
    paths: &AppPaths,
    check_root: bool,
    progress: &ProgressReporter,
) -> Result<DoctorSummary> {
    #[cfg(windows)]
    {
        collect_windows(paths, check_root, progress)
    }
    #[cfg(not(windows))]
    {
        collect_android(paths, check_root, progress)
    }
}

fn check_tone(status: &str) -> Tone {
    match status {
        "PASS" => Tone::Green,
        "FAIL" => Tone::Red,
        "INFO" => Tone::Cyan,
        _ => Tone::Amber,
    }
}

fn write_temp_report(paths: &AppPaths, report: &Report) -> Result<PathBuf> {
    // Clear any legacy persistent reports and older temp snapshots first.
    paths.cleanup_unused_data();
    paths::prune_temp_reports(&paths.report_dir, 0);
    let file = paths.report_dir.join("device-report-latest.json");
    fs::write(&file, serde_json::to_vec_pretty(report)?)
        .with_context(|| format!("Could not save temporary report to {}", file.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600))?;
    }
    Ok(file)
}

#[cfg(not(windows))]
fn collect_android(
    paths: &AppPaths,
    check_root: bool,
    progress: &ProgressReporter,
) -> Result<DoctorSummary> {
    paths.ensure_directories()?;
    progress.set_detail(
        10,
        "Checking Termux & Android environment...",
        "Inspecting PATH and system properties",
    );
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
        "adb",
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
                "adb" => "ADB (Wireless Debugging)",
                "git" => "Git",
                "cargo" => "Rust build tool",
                "termux-wake-lock" => "Optional wake lock",
                _ => "Rust compiler",
            },
            status,
            detail: if found {
                format!("{command} is available on PATH")
            } else if command == "adb" {
                "adb not installed (optional; install with 'pkg install android-tools' for non-root Wireless Debugging)".into()
            } else {
                format!("{command} was not found on PATH")
            },
        });
    }

    let ocr_ready = crate::ocr::is_available();
    let eng_ready = ocr_ready && crate::ocr::has_english_traineddata();
    checks.push(Check {
        name: "Local OCR (tesseract)",
        status: if eng_ready {
            "PASS"
        } else if ocr_ready {
            "WARN"
        } else {
            "INFO"
        },
        detail: if eng_ready {
            "tesseract and eng.traineddata found; error-code-first disconnect OCR is enabled (set HOHO_TESSERACT_LANGS to add languages)".into()
        } else if ocr_ready {
            "tesseract found, but eng.traineddata is missing; reinstall tesseract ('pkg reinstall -y tesseract') or set TESSDATA_PREFIX".into()
        } else {
            "tesseract not found (optional; install with 'pkg install -y tesseract' for disconnect-screen OCR)".into()
        },
    });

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
        let root_check = match command::run(
            "su",
            &["-c", "unset LD_LIBRARY_PATH LD_PRELOAD; id"],
            Duration::from_secs(20),
        ) {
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

    let loaded_config = crate::config::AppConfig::load(&paths.config_file).ok();
    let roblox_packages = platform::installed_roblox_packages();
    let mut unmet_android_steps: Vec<String> = Vec::new();
    if termux {
        let restricted = platform::cross_process_visibility_restricted();
        let adb_installed = crate::adb::AdbBackend::is_available();
        let ready_serials: Vec<String> = if adb_installed {
            crate::adb::AdbBackend::list_devices()
                .ok()
                .map(|devices| {
                    devices
                        .into_iter()
                        .filter(|d| d.state == "device")
                        .map(|d| d.serial)
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let first_enabled = loaded_config
            .as_ref()
            .and_then(|cfg| cfg.targets.iter().find(|t| t.enabled));
        let assigned_serial = first_enabled.and_then(|t| t.adb_serial.clone());
        let assigned_ready = assigned_serial
            .as_deref()
            .is_some_and(|serial| ready_serials.iter().any(|ready| ready == serial));

        let root_shell_ready = restricted && platform::can_use_root_shell();
        checks.push(Check {
            name: "Cross-process /proc visibility",
            status: if restricted && !assigned_ready && !root_shell_ready {
                "WARN"
            } else {
                "INFO"
            },
            detail: if restricted && assigned_ready {
                format!(
                    "Local /proc is restricted, but Wireless Debugging ADB is ready ({} device(s)) and assigned.",
                    ready_serials.len()
                )
            } else if root_shell_ready {
                "Local /proc is restricted for non-root, but root shell access is available for process checks.".into()
            } else if restricted {
                "Termux can read its own /proc entry but cannot read /proc/1/status. Wireless Debugging ADB (or the Android APK) is required on non-root Android 11-15.".into()
            } else {
                "The basic PID 1 visibility probe did not detect a restriction. This does not guarantee that every application process is visible.".into()
            },
        });

        let report = platform::NonRootRequirementReport {
            account_name: first_enabled
                .map(|t| t.name.clone())
                .unwrap_or_else(|| "Main Phone".into()),
            adb_installed,
            assigned_serial,
            ready_adb_serials: ready_serials,
            proc_restricted: restricted && !root_shell_ready,
        };
        if let Some(steps) = platform::non_root_remediation_steps(&report) {
            unmet_android_steps = steps;
        }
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
    progress.set_detail(
        90,
        "Writing temporary diagnostic report...",
        "Cleaning old reports",
    );
    let failures = checks.iter().filter(|c| c.status == "FAIL").count();
    let report = Report {
        application: "Hoho Rejoiner",
        version: env!("CARGO_PKG_VERSION"),
        generated_unix: generated,
        platform: env::consts::OS.into(),
        architecture: env::consts::ARCH,
        device,
        checks: checks.clone(),
        notes: notes.clone(),
    };
    let report_path = write_temp_report(paths, &report)?;
    for check in &checks {
        progress.log(
            check_tone(check.status),
            format!("{} · {}", check.name, check.detail),
        );
    }
    progress.set(100, "Diagnostics complete");
    Ok(DoctorSummary {
        checks,
        notes,
        remediation_steps: unmet_android_steps,
        report_path,
        failures,
    })
}

#[cfg(windows)]
fn collect_windows(
    paths: &AppPaths,
    _check_root: bool,
    progress: &ProgressReporter,
) -> Result<DoctorSummary> {
    use crate::{adb::AdbBackend, config::AppConfig, device::DeviceBackend, ldplayer, mumu};
    use std::collections::HashMap;

    paths.ensure_directories()?;
    let mut checks = Vec::new();
    let mut notes = Vec::new();

    progress.set_detail(
        10,
        "Checking Windows host & OCR...",
        "Probing Windows.Media.Ocr",
    );
    let host_check = Check {
        name: "Windows host",
        status: "PASS",
        detail: format!("{} · {}", env::consts::OS, env::consts::ARCH),
    };
    progress.log(
        check_tone(host_check.status),
        format!("{} · {}", host_check.name, host_check.detail),
    );
    checks.push(host_check);

    let ocr_check = match crate::ocr::probe_windows_ocr_status() {
        crate::ocr::WindowsOcrStatus::Available { language } => Check {
            name: "Windows OCR",
            status: "PASS",
            detail: format!(
                "Windows.Media.Ocr ready ({language}); error-code-first disconnect OCR is enabled"
            ),
        },
        crate::ocr::WindowsOcrStatus::TesseractFallback => Check {
            name: "Windows OCR",
            status: "PASS",
            detail:
                "Local tesseract.exe fallback ready; error-code-first disconnect OCR is enabled"
                    .into(),
        },
        crate::ocr::WindowsOcrStatus::MissingLanguagePack => {
            notes.push(
                "Install a Windows OCR language pack (Settings -> Time & language -> Language & region, or Admin PowerShell: Add-WindowsCapability -Online -Name \"Language.OCR~~~en-US~0.0.1.0\"), or run 'rejoiner config ocr --install-fallback' to install Tesseract OCR automatically."
                    .into(),
            );
            Check {
                name: "Windows OCR",
                status: "WARN",
                detail:
                    "Windows OCR language pack is unavailable; disconnect-screen OCR is disabled"
                        .into(),
            }
        }
        crate::ocr::WindowsOcrStatus::RuntimeUnavailable { code, dll_present } => {
            if dll_present {
                notes.push(
                    "Windows.Media.Ocr is not registered on this PC. Run DISM /Online /Cleanup-Image /RestoreHealth and sfc /scannow (then restart), or run 'rejoiner config ocr --install-fallback' to install Tesseract OCR automatically. Crash/exit recovery still works without OCR."
                        .into(),
                );
            } else {
                notes.push(
                    "Windows.Media.Ocr.dll is missing (common on Windows N/KN without Media Feature Pack or stripped/custom Windows ISOs). Run 'rejoiner config ocr --install-fallback' to install Tesseract OCR automatically (or install Media Feature Pack on N/KN). Crash/exit recovery still works without OCR."
                        .into(),
                );
            }
            Check {
                name: "Windows OCR",
                status: "WARN",
                detail: if dll_present {
                    format!(
                        "Windows.Media.Ocr runtime is not registered ({code}); disconnect-screen OCR is disabled"
                    )
                } else {
                    format!(
                        "Windows.Media.Ocr.dll is missing ({code}); disconnect-screen OCR is disabled"
                    )
                },
            }
        }
    };
    progress.log(
        check_tone(ocr_check.status),
        format!("{} · {}", ocr_check.name, ocr_check.detail),
    );
    checks.push(ocr_check);

    progress.set_detail(30, "Scanning ADB devices...", "Running adb devices");
    let adb_devices = match AdbBackend::list_devices() {
        Ok(devices) => {
            let ready = devices
                .iter()
                .filter(|device| device.state == "device")
                .count();
            let check = Check {
                name: "ADB executable",
                status: "PASS",
                detail: format!(
                    "ADB found; {} device(s) ready, {} other state(s)",
                    ready,
                    devices.len().saturating_sub(ready)
                ),
            };
            progress.log(
                check_tone(check.status),
                format!("{} · {}", check.name, check.detail),
            );
            checks.push(check);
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
            let check = Check {
                name: "ADB executable",
                status: "WARN",
                detail: format!("{error:#}"),
            };
            progress.log(
                check_tone(check.status),
                format!("{} · {}", check.name, check.detail),
            );
            checks.push(check);
            notes.push(
                "Install Android platform-tools, add adb.exe to PATH, or configure HOHO_ADB."
                    .into(),
            );
            Vec::new()
        }
    };

    progress.set_detail(
        50,
        "Inspecting MuMuPlayer & LDPlayer instances...",
        "Querying emulator inventories",
    );
    let mumu_instances = match mumu::instances() {
        Ok(instances) => {
            let check = Check {
                name: "MuMu Player",
                status: "PASS",
                detail: format!("MuMu inventory detected {} instance(s)", instances.len()),
            };
            progress.log(
                check_tone(check.status),
                format!("{} · {}", check.name, check.detail),
            );
            checks.push(check);
            instances
        }
        Err(error) => {
            let check = Check {
                name: "MuMu Player",
                status: "INFO",
                detail: format!("{error:#}"),
            };
            progress.log(
                check_tone(check.status),
                format!("{} · {}", check.name, check.detail),
            );
            checks.push(check);
            Vec::new()
        }
    };

    let ldplayer_instances = match ldplayer::instances() {
        Ok(instances) => {
            let check = Check {
                name: "LDPlayer",
                status: "PASS",
                detail: format!(
                    "LDPlayer inventory detected {} instance(s)",
                    instances.len()
                ),
            };
            progress.log(
                check_tone(check.status),
                format!("{} · {}", check.name, check.detail),
            );
            checks.push(check);
            instances
        }
        Err(error) => {
            let check = Check {
                name: "LDPlayer",
                status: "INFO",
                detail: format!("{error:#}"),
            };
            progress.log(
                check_tone(check.status),
                format!("{} · {}", check.name, check.detail),
            );
            checks.push(check);
            Vec::new()
        }
    };

    if mumu_instances.is_empty() && ldplayer_instances.is_empty() {
        notes.push(
            "Install MuMu Player (or set HOHO_MUMU_CLI) or LDPlayer (or set HOHO_LDPLAYER_CLI) if you intend to use managed emulator accounts."
                .into(),
        );
    }

    progress.set_detail(
        68,
        "Validating saved configuration...",
        "Checking config.json",
    );
    let config = match AppConfig::load(&paths.config_file) {
        Ok(config) => {
            let check = Check {
                name: "Application configuration",
                status: "PASS",
                detail: format!(
                    "Valid configuration with {} account(s)",
                    config.targets.len()
                ),
            };
            progress.log(
                check_tone(check.status),
                format!("{} · {}", check.name, check.detail),
            );
            checks.push(check);
            Some(config)
        }
        Err(_) => {
            let check = Check {
                name: "Application configuration",
                status: "WARN",
                detail: "Configuration is missing or invalid; run rejoiner setup and rejoiner config validate".into(),
            };
            progress.log(
                check_tone(check.status),
                format!("{} · {}", check.name, check.detail),
            );
            checks.push(check);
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
    let ldplayer_by_index: HashMap<u32, &ldplayer::LdPlayerInstance> = ldplayer_instances
        .iter()
        .map(|instance| (instance.vm_index, instance))
        .collect();

    if let Some(config) = config {
        progress.set_detail(
            82,
            "Checking assigned VM / ADB targets...",
            "Verifying Roblox packages on running devices",
        );
        let assigned = config
            .targets
            .iter()
            .filter(|target| {
                target.mumu_vm_index.is_some()
                    || target.ldplayer_instance.is_some()
                    || target.adb_serial.is_some()
            })
            .count();
        let unassigned = config.targets.len().saturating_sub(assigned);
        let assign_check = Check {
            name: "Account device assignments",
            status: if unassigned == 0 { "PASS" } else { "WARN" },
            detail: format!(
                "{assigned} assigned account(s), {unassigned} without a Windows device assignment"
            ),
        };
        progress.log(
            check_tone(assign_check.status),
            format!("{} · {}", assign_check.name, assign_check.detail),
        );
        checks.push(assign_check);

        let mut checked = 0usize;
        let mut installed = 0usize;
        let mut unavailable = 0usize;
        for target in config.targets.iter().filter(|target| target.enabled) {
            let serial = if let Some(vm_index) = target.mumu_vm_index {
                instances_by_index
                    .get(&vm_index)
                    .and_then(|instance| instance.adb_endpoint())
            } else if let Some(vm_index) = target.ldplayer_instance {
                ldplayer_by_index
                    .get(&vm_index)
                    .filter(|instance| instance.player_started())
                    .map(|_| {
                        let emu = ldplayer::adb_emulator_serial(vm_index);
                        let tcp = ldplayer::adb_tcp_endpoint(vm_index);
                        if ready_serials.contains(emu.as_str()) {
                            emu
                        } else {
                            tcp
                        }
                    })
            } else {
                target.adb_serial.clone()
            };
            let Some(serial) = serial else {
                unavailable += 1;
                notes.push(format!(
                    "Account '{}': its assigned emulator VM or ADB serial is unavailable.",
                    target.name
                ));
                continue;
            };
            if !ready_serials.contains(serial.as_str()) {
                if target.mumu_vm_index.is_some() || target.ldplayer_instance.is_some() {
                    if let Err(error) = AdbBackend::connect_quiet(&serial) {
                        unavailable += 1;
                        notes.push(format!(
                            "Account '{}': could not connect to its emulator ADB endpoint: {error:#}",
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
        let pkg_check = Check {
            name: "Roblox installation on assigned devices",
            status: if checked == 0 {
                "WARN"
            } else if installed == checked && unavailable == 0 {
                "PASS"
            } else {
                "WARN"
            },
            detail: format!(
                "{installed} installation(s) confirmed across {checked} checked device(s); {unavailable} assigned device(s) offline/stopped"
            ),
        };
        progress.log(
            check_tone(pkg_check.status),
            format!("{} · {}", pkg_check.name, pkg_check.detail),
        );
        checks.push(pkg_check);
    }

    notes.push(
        "A running Roblox process does not prove that an experience server is connected.".into(),
    );
    notes.push(
        "This diagnostic does not start MuMu/LDPlayer instances or modify Roblox account sign-in state."
            .into(),
    );

    progress.set_detail(
        94,
        "Writing temporary report...",
        "Cleaning old reports & stale files",
    );
    let generated = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let failures = checks.iter().filter(|c| c.status == "FAIL").count();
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
        checks: checks.clone(),
        notes: notes.clone(),
    };

    let report_path = write_temp_report(paths, &report)?;
    progress.set(100, "Diagnostics complete");
    Ok(DoctorSummary {
        checks,
        notes,
        remediation_steps: Vec::new(),
        report_path,
        failures,
    })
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
