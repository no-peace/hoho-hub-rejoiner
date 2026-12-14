use crate::command;
use crate::{paths::AppPaths, platform, ui};
use anyhow::{Context, Result};
use serde::Serialize;
use std::{
    env, fs,
    time::{Duration, SystemTime, UNIX_EPOCH},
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

fn getprop(key: &str) -> String {
    command_output("getprop", &[key], Duration::from_secs(2)).unwrap_or_else(|| "unknown".into())
}
fn command_output(program: &str, args: &[&str], timeout: Duration) -> Option<String> {
    let output = command::run(program, args, timeout).ok()?;
    if !output.success() {
        return None;
    }
    let text = output.stdout.trim().to_owned();
    (!text.is_empty()).then_some(text)
}
fn find_on_path(program: &str) -> bool {
    env::var_os("PATH")
        .map(|paths| env::split_paths(&paths).any(|directory| directory.join(program).is_file()))
        .unwrap_or(false)
}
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
