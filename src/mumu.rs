use anyhow::{bail, Result};

#[cfg(windows)]
use anyhow::Context;
#[cfg(windows)]
use std::{path::PathBuf, time::Duration};
#[cfg(windows)]
use crate::command;

#[cfg(windows)]
const COMMAND_TIMEOUT: Duration = Duration::from_secs(90);

#[cfg(windows)]
fn find_cli() -> Result<PathBuf> {
    if let Some(explicit) = std::env::var_os("HOHO_MUMU_CLI") {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Ok(path);
        }
        bail!("HOHO_MUMU_CLI does not point to an existing mumu-cli.exe file.");
    }

    let mut candidates = Vec::new();
    for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(root) = std::env::var_os(variable) {
            let root = PathBuf::from(root);
            candidates.push(root.join("Netease/MuMuPlayer/nx_main/mumu-cli.exe"));
            candidates.push(root.join("Netease/MuMu Player 12/nx_main/mumu-cli.exe"));
        }
    }
    candidates.push(PathBuf::from(
        r"C:\Program Files\Netease\MuMuPlayer\nx_main\mumu-cli.exe",
    ));

    candidates
        .into_iter()
        .find(|candidate| candidate.is_file())
        .context("Could not find MuMu's mumu-cli.exe. Install MuMu Player or set HOHO_MUMU_CLI to its full path.")
}

#[cfg(windows)]
fn run_cli(args: &[&str]) -> Result<()> {
    let cli = find_cli()?;
    let output = command::run(&cli.to_string_lossy(), args, COMMAND_TIMEOUT)
        .with_context(|| format!("Could not execute MuMu CLI at {}", cli.display()))?;

    if !output.success() {
        let detail = if output.timed_out {
            "MuMu CLI command timed out.".to_owned()
        } else if !output.stderr.trim().is_empty() {
            output.stderr.trim().to_owned()
        } else if !output.stdout.trim().is_empty() {
            output.stdout.trim().to_owned()
        } else {
            format!(
                "MuMu CLI exited with status {}.",
                output.status.code().unwrap_or(-1)
            )
        };
        bail!("{detail}");
    }

    if !output.stdout.trim().is_empty() {
        print!("{}", output.stdout);
        if !output.stdout.ends_with('\n') {
            println!();
        }
    }
    if !output.stderr.trim().is_empty() {
        eprint!("{}", output.stderr);
        if !output.stderr.ends_with('\n') {
            eprintln!();
        }
    }
    Ok(())
}

/// Print MuMu's own live instance inventory. ADB endpoints are intentionally
/// read from this inventory later; they are not derived from VM indexes.
pub fn list() -> Result<()> {
    #[cfg(windows)]
    {
        return run_cli(&["info", "--vmindex", "all"]);
    }
    #[cfg(not(windows))]
    {
        bail!("MuMu host management is available only in the Windows build of Rejoiner.");
    }
}

/// Ask MuMu to start one explicitly selected VM. This reports command
/// acceptance only; readiness and ADB connectivity are verified separately.
pub fn start(vm_index: u32) -> Result<()> {
    #[cfg(windows)]
    {
        let index = vm_index.to_string();
        return run_cli(&["control", "--vmindex", &index, "launch"]);
    }
    #[cfg(not(windows))]
    {
        let _ = vm_index;
        bail!("MuMu host management is available only in the Windows build of Rejoiner.");
    }
}

/// Ask MuMu to shut down one explicitly selected VM.
pub fn stop(vm_index: u32) -> Result<()> {
    #[cfg(windows)]
    {
        let index = vm_index.to_string();
        return run_cli(&["control", "--vmindex", &index, "shutdown"]);
    }
    #[cfg(not(windows))]
    {
        let _ = vm_index;
        bail!("MuMu host management is available only in the Windows build of Rejoiner.");
    }
}
