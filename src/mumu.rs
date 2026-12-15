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

/// Extract live ADB endpoints from MuMu's info output. Ports are always read
/// from the current inventory; no VM-index-to-port assumptions are made.
pub fn parse_adb_endpoints(output: &str) -> Vec<String> {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(output) {
        let mut parsed = Vec::new();
        collect_json_endpoints(&value, &mut parsed);
        if !parsed.is_empty() {
            parsed.sort();
            parsed.dedup();
            return parsed;
        }
    }
    let mut endpoints = Vec::new();
    let mut hosts = Vec::new();
    let mut ports = Vec::new();
    for line in output.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("adb") && lower.contains("host") {
            let value = lower
                .find("host")
                .map(|index| &line[index + 4..])
                .unwrap_or("");
            for token in value.split(|character: char| {
                character.is_whitespace() || matches!(character, '|' | ',' | '"' | '{' | '}')
            }) {
                let host = token.trim();
                if (host.contains('.') || host.contains(':'))
                    && host.chars().all(|character| {
                        character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | ':')
                    })
                {
                    hosts.push(host.to_owned());
                }
            }
        }
        if lower.contains("adb") && lower.contains("port") {
            let value = lower
                .find("port")
                .map(|index| &line[index + 4..])
                .unwrap_or("");
            for token in value.split(|character: char| !character.is_ascii_digit()) {
                if token.parse::<u16>().is_ok_and(|port| port > 0) {
                    ports.push(token.to_owned());
                }
            }
        }
        for token in line.split_whitespace() {
            let candidate = token.trim_matches(|character| {
                matches!(character, '"' | ',' | ';' | '(' | ')' | '[' | ']' | '|')
            });
            if let Some((host, port)) = candidate.rsplit_once(':') {
                if port.parse::<u16>().is_ok_and(|value| value > 0) && !host.is_empty() {
                    endpoints.push(format!("{host}:{port}"));
                }
            }
        }
    }
    for (host, port) in hosts.iter().zip(ports.iter()) {
        endpoints.push(format!("{host}:{port}"));
    }
    endpoints.sort();
    endpoints.dedup();
    endpoints
}

fn collect_json_endpoints(value: &serde_json::Value, endpoints: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(object) => {
            let mut host = None;
            let mut port = None;
            for (key, value) in object {
                let normalized: String = key
                    .chars()
                    .filter(|character| character.is_ascii_alphanumeric())
                    .flat_map(char::to_lowercase)
                    .collect();
                if normalized == "adbhost" {
                    host = value.as_str();
                }
                if normalized == "adbport" {
                    port = value
                        .as_u64()
                        .map(|number| number.to_string())
                        .or_else(|| value.as_str().map(str::to_owned));
                }
            }
            if let (Some(host), Some(port)) = (host, port) {
                if port.parse::<u16>().is_ok_and(|number| number > 0) && !host.is_empty() {
                    endpoints.push(format!("{host}:{port}"));
                }
            }
            for child in object.values() {
                collect_json_endpoints(child, endpoints);
            }
        }
        serde_json::Value::Array(items) => {
            for child in items {
                collect_json_endpoints(child, endpoints);
            }
        }
        _ => {}
    }
}

/// Query MuMu's current inventory and return its reported ADB host:port values.
pub fn adb_endpoints() -> Result<Vec<String>> {
    #[cfg(windows)]
    {
        let cli = find_cli()?;
        let output = command::run(
            &cli.to_string_lossy(),
            &["info", "--vmindex", "all"],
            COMMAND_TIMEOUT,
        )?;
        if !output.success() {
            bail!("Could not read MuMu's live instance inventory.");
        }
        let endpoints = parse_adb_endpoints(&output.stdout);
        if endpoints.is_empty() {
            bail!(
                "MuMu inventory did not contain a recognizable ADB host:port. Run rejoiner mumu list and inspect the installed MuMu CLI output."
            );
        }
        return Ok(endpoints);
    }
    #[cfg(not(windows))]
    {
        bail!("MuMu ADB inventory is available only in the Windows build of Rejoiner.");
    }
}
#[cfg(test)]
mod adb_inventory_tests {
    use super::parse_adb_endpoints;

    #[test]
    fn parses_sanitized_mumu_player_15_inventory_table() {
        let output = "| Name | Android Device | Android Device-1 |\n| Android version | 15.0 | 15.0 |\n| ADB host | 127.0.0.1 | 127.0.0.1 |\n| ADB port | 16384 | 16416 |\n| Android started | true | true |";
        assert_eq!(
            parse_adb_endpoints(output),
            vec!["127.0.0.1:16384", "127.0.0.1:16416"]
        );
    }

    #[test]
    fn returns_no_endpoints_for_empty_or_unrelated_inventory() {
        assert!(parse_adb_endpoints("").is_empty());
        assert!(parse_adb_endpoints("VM index: 0\nPlayer state: start_finished").is_empty());
    }

    #[test]
    fn parses_dynamic_host_and_port_fields() {
        let output = "vm_index: 0\nadb_host: 127.0.0.1\nadb_port: 16384\nvm_index: 1\nadb_host: 127.0.0.1\nadb_port: 16416\n";
        assert_eq!(
            parse_adb_endpoints(output),
            vec!["127.0.0.1:16384", "127.0.0.1:16416"]
        );
    }

    #[test]
    fn parses_table_rows_with_multiple_instances() {
        let output = "| ADB host | 127.0.0.1 | 127.0.0.1 |\n| ADB port | 16384 | 16416 |";
        assert_eq!(
            parse_adb_endpoints(output),
            vec!["127.0.0.1:16384", "127.0.0.1:16416"]
        );
    }

    #[test]
    fn parses_json_inventory_objects() {
        let output = r#"{"instances":[{"vm_index":0,"adb_host":"127.0.0.1","adb_port":16384},{"vm_index":1,"adb_host":"127.0.0.1","adb_port":16416}]}"#;
        assert_eq!(
            parse_adb_endpoints(output),
            vec!["127.0.0.1:16384", "127.0.0.1:16416"]
        );
    }

    #[test]
    fn parses_inline_endpoints_without_fixed_port_assumptions() {
        assert_eq!(
            parse_adb_endpoints("ADB endpoint = 10.0.0.8:62001"),
            vec!["10.0.0.8:62001"]
        );
    }
}