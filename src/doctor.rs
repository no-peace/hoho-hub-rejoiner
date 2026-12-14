use anyhow::{Context, Result};
use serde::Serialize;
use std::{env, fs, process::Command, time::{SystemTime, UNIX_EPOCH}};
use crate::{paths::AppPaths, ui};

#[derive(Serialize)]
struct Check { name: &'static str, status: &'static str, detail: String }
#[derive(Serialize)]
struct Report {
    application: &'static str, version: &'static str, generated_unix: u64,
    platform: String, architecture: &'static str, checks: Vec<Check>, notes: Vec<String>,
}
pub fn run(paths: &AppPaths) -> Result<()> {
    paths.ensure_directories()?;
    ui::header("Hoho Rejoiner · Device Doctor", env!("CARGO_PKG_VERSION"));
    let mut checks = Vec::new(); let mut notes = Vec::new();
    let termux = env::var("TERMUX_VERSION").is_ok()
        || env::var("PREFIX").map(|v| v.contains("com.termux")).unwrap_or(false)
        || std::path::Path::new("/data/data/com.termux").exists();
    checks.push(Check { name: "Termux environment", status: if termux { "PASS" } else { "FAIL" },
        detail: if termux { "Termux markers detected".into() } else { "Termux was not detected; this application targets Termux on Android".into() } });
    let android_version = command_output("getprop", &["ro.build.version.release"]);
    let android_sdk = command_output("getprop", &["ro.build.version.sdk"]);
    let android = android_version.is_some() || android_sdk.is_some();
    checks.push(Check { name: "Android system", status: if android { "PASS" } else { "WARN" },
        detail: format!("Version: {}; SDK: {}", android_version.as_deref().unwrap_or("unknown"), android_sdk.as_deref().unwrap_or("unknown")) });
    for command in ["pkg", "pm", "am", "pidof"] {
        let found = find_on_path(command);
        checks.push(Check { name: match command { "pkg" => "Termux package manager", "pm" => "Android package manager",
            "am" => "Android activity manager", _ => "Process lookup" },
            status: if found { "PASS" } else { "WARN" },
            detail: if found { format!("{command} is available on PATH") } else { format!("{command} was not found on PATH") } });
    }
    checks.push(Check { name: "Termux PREFIX", status: if termux { "PASS" } else { "WARN" },
        detail: env::var("PREFIX").unwrap_or_else(|_| "(not set)".into()) });
    if !termux { notes.push("Run this command inside the Termux application on Android.".into()); }
    if android && !find_on_path("pm") { notes.push("Package discovery may be limited until Android package-manager access is available.".into()); }
    notes.push("Root access is optional. The diagnostic does not request root approval.".into());
    notes.push("Screen-level disconnect detection is not inferred from process status.".into());
    let generated = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let report = Report { application: "Hoho Rejoiner", version: env!("CARGO_PKG_VERSION"),
        generated_unix: generated, platform: env::consts::OS.into(), architecture: env::consts::ARCH,
        checks, notes };
    println!(); let mut failures = 0;
    for check in &report.checks {
        match check.status {
            "PASS" => ui::success(&format!("{} · {}", check.name, check.detail)),
            "FAIL" => { failures += 1; ui::error(&format!("{} · {}", check.name, check.detail)); },
            _ => ui::warning(&format!("{} · {}", check.name, check.detail)),
        }
    }
    for note in &report.notes { ui::info(note); }
    let file = paths.report_dir.join(format!("device-report-{generated}.json"));
    fs::write(&file, serde_json::to_vec_pretty(&report)?)
        .with_context(|| format!("Could not save report to {}", file.display()))?;
    ui::success(&format!("Diagnostic report saved: {}", file.display()));
    if failures > 0 { ui::warning("This environment is not ready for normal operation."); }
    Ok(())
}
fn command_output(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() { return None; }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!text.is_empty()).then_some(text)
}
fn find_on_path(program: &str) -> bool {
    env::var_os("PATH").into_iter().flat_map(|paths| env::split_paths(&paths))
        .any(|directory| directory.join(program).is_file())
}
