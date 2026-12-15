#[cfg(windows)]
use crate::command;
#[cfg(windows)]
use anyhow::Context;
use anyhow::{bail, Result};
#[cfg(windows)]
use std::{path::PathBuf, time::Duration};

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
        .context(
            "Could not find MuMu's mumu-cli.exe. Install MuMu Player or set HOHO_MUMU_CLI to its full path.",
        )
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MumuInstance {
    pub vm_index: u32,
    pub name: String,
    pub player_started: bool,
    pub android_started: bool,
    pub player_state: Option<String>,
    pub adb_host: Option<String>,
    pub adb_port: Option<u16>,
}

impl MumuInstance {
    pub fn adb_endpoint(&self) -> Option<String> {
        let host = self.adb_host.as_deref()?;
        let port = self.adb_port?;
        Some(format!("{host}:{port}"))
    }
}

pub fn parse_instances(output: &str) -> Result<Vec<MumuInstance>> {
    let value: serde_json::Value = serde_json::from_str(output)
        .context("MuMu returned an unsupported instance inventory format")?;
    let mut instances = Vec::new();
    collect_json_instances(&value, None, &mut instances);
    instances.sort_by_key(|instance| instance.vm_index);
    instances.dedup_by_key(|instance| instance.vm_index);
    if instances.is_empty() {
        bail!("MuMu inventory contained no recognizable VM records.");
    }
    Ok(instances)
}

fn collect_json_instances(
    value: &serde_json::Value,
    fallback_index: Option<u32>,
    instances: &mut Vec<MumuInstance>,
) {
    let Some(object) = value.as_object() else {
        if let Some(items) = value.as_array() {
            for item in items {
                collect_json_instances(item, None, instances);
            }
        }
        return;
    };

    let read_string = |keys: &[&str]| {
        keys.iter()
            .find_map(|key| object.get(*key).and_then(serde_json::Value::as_str))
            .map(str::to_owned)
    };
    let read_bool = |keys: &[&str]| {
        keys.iter()
            .find_map(|key| object.get(*key).and_then(serde_json::Value::as_bool))
            .unwrap_or(false)
    };
    let index = ["index", "vm_index", "vmindex"]
        .iter()
        .find_map(|key| {
            object.get(*key).and_then(|value| {
                value
                    .as_u64()
                    .and_then(|number| u32::try_from(number).ok())
                    .or_else(|| value.as_str()?.parse::<u32>().ok())
            })
        })
        .or(fallback_index);
    let name = read_string(&["name", "vm_name", "display_name"]);
    if let (Some(vm_index), Some(name)) = (index, name) {
        let adb_port = ["adb_port", "adbport"]
            .iter()
            .find_map(|key| {
                object.get(*key).and_then(|value| {
                    value
                        .as_u64()
                        .and_then(|number| u16::try_from(number).ok())
                        .or_else(|| value.as_str()?.parse::<u16>().ok())
                })
            })
            .filter(|port| *port > 0);
        instances.push(MumuInstance {
            vm_index,
            name,
            player_started: read_bool(&["is_process_started", "process_started"]),
            android_started: read_bool(&["is_android_started", "android_started"]),
            player_state: read_string(&["player_state", "state"]),
            adb_host: read_string(&["adb_host", "adbhost"]),
            adb_port,
        });
        return;
    }

    for (key, child) in object {
        let child_index = key.parse::<u32>().ok().or(fallback_index);
        collect_json_instances(child, child_index, instances);
    }
}

/// Print MuMu's own live instance inventory. ADB endpoints are intentionally
/// read from the current inventory; they are not derived from VM indexes.
#[cfg(windows)]
pub fn instances() -> Result<Vec<MumuInstance>> {
    let cli = find_cli()?;
    let output = command::run(
        &cli.to_string_lossy(),
        &["info", "--vmindex", "all"],
        COMMAND_TIMEOUT,
    )
    .context("Could not query MuMu's current instance inventory")?;
    if !output.success() {
        bail!("MuMu could not provide its current instance inventory.");
    }
    parse_instances(&output.stdout)
}

#[cfg(windows)]
pub fn ensure_instance_ready(vm_index: u32, auto_start: bool, timeout: Duration) -> Result<String> {
    let initial = instances()?
        .into_iter()
        .find(|instance| instance.vm_index == vm_index)
        .with_context(|| format!("MuMu VM {vm_index} does not exist"))?;
    if !initial.player_started {
        if !auto_start {
            bail!(
                "MuMu VM {vm_index} is stopped and automatic start is disabled for this account."
            );
        }
        start(vm_index)?;
    }

    let deadline = std::time::Instant::now() + timeout;
    let mut last_adb_error = String::new();
    loop {
        let current = instances()?
            .into_iter()
            .find(|instance| instance.vm_index == vm_index)
            .with_context(|| {
                format!("MuMu VM {vm_index} disappeared from the instance inventory")
            })?;
        if current.player_started && current.android_started {
            if let Some(endpoint) = current.adb_endpoint() {
                match crate::adb::AdbBackend::connect(&endpoint)
                    .and_then(|()| crate::adb::AdbBackend::new(endpoint.clone()))
                {
                    Ok(backend) => match backend.is_boot_completed() {
                        Ok(true) => return Ok(endpoint),
                        Ok(false) => last_adb_error = "Android is still booting".into(),
                        Err(error) => last_adb_error = format!("{error:#}"),
                    },
                    Err(error) => last_adb_error = format!("{error:#}"),
                }
            } else {
                last_adb_error = "MuMu has not reported an ADB endpoint yet".into();
            }
        } else {
            last_adb_error = "MuMu player or Android is not ready yet".into();
        }

        if std::time::Instant::now() >= deadline {
            bail!("Timed out waiting for MuMu VM {vm_index} to become ready: {last_adb_error}");
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(windows)]
pub fn list() -> Result<()> {
    let instances = instances()?;
    println!(
        "{:<8} {:<24} {:<12} {:<12} ADB",
        "VM", "NAME", "PLAYER", "ANDROID"
    );
    for instance in instances {
        println!(
            "{:<8} {:<24} {:<12} {:<12} {}",
            instance.vm_index,
            instance.name,
            if instance.player_started {
                "running"
            } else {
                "stopped"
            },
            if instance.android_started {
                "ready"
            } else {
                "stopped"
            },
            instance
                .adb_endpoint()
                .unwrap_or_else(|| "not reported".into())
        );
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn list() -> Result<()> {
    bail!("MuMu host management is available only in the Windows build of Rejoiner.")
}

#[cfg(not(windows))]
pub fn ensure_instance_ready(
    _vm_index: u32,
    _auto_start: bool,
    _timeout: std::time::Duration,
) -> Result<String> {
    bail!("MuMu host management is available only in the Windows build of Rejoiner.")
}

#[cfg(not(windows))]
pub fn instances() -> Result<Vec<MumuInstance>> {
    bail!("MuMu host management is available only in the Windows build of Rejoiner.")
}

/// Ask MuMu to start one explicitly selected VM. This reports command
/// acceptance only; readiness and ADB connectivity are verified separately.
#[cfg(windows)]
pub fn start(vm_index: u32) -> Result<()> {
    let index = vm_index.to_string();
    run_cli(&["control", "--vmindex", &index, "launch"])
}

#[cfg(not(windows))]
pub fn start(_vm_index: u32) -> Result<()> {
    bail!("MuMu host management is available only in the Windows build of Rejoiner.")
}

/// Ask MuMu to shut down one explicitly selected VM.
#[cfg(windows)]
pub fn stop(vm_index: u32) -> Result<()> {
    let index = vm_index.to_string();
    run_cli(&["control", "--vmindex", &index, "shutdown"])
}

#[cfg(not(windows))]
pub fn stop(_vm_index: u32) -> Result<()> {
    bail!("MuMu host management is available only in the Windows build of Rejoiner.")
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
                .unwrap_or("")
                .trim_start_matches(|character: char| {
                    character.is_whitespace() || matches!(character, ':' | '=')
                });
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
#[cfg(windows)]
pub fn adb_endpoints() -> Result<Vec<String>> {
    let endpoints: Vec<String> = instances()?
        .into_iter()
        .filter_map(|instance| instance.adb_endpoint())
        .collect();
    if endpoints.is_empty() {
        bail!("No running MuMu instance currently reports an ADB endpoint. Start the instance and retry.");
    }
    Ok(endpoints)
}

#[cfg(not(windows))]
pub fn adb_endpoints() -> Result<Vec<String>> {
    bail!("MuMu ADB inventory is available only in the Windows build of Rejoiner.");
}
#[cfg(test)]
mod adb_inventory_tests {
    use super::parse_adb_endpoints;

    #[test]
    fn parses_typed_mumu_instances_and_preserves_vm_to_endpoint_mapping() {
        let output = r#"{"0":{"index":"0","name":"Main","is_process_started":true,"is_android_started":true,"adb_host":"127.0.0.1","adb_port":16384,"player_state":"start_finished"},"1":{"index":"1","name":"Alt","is_process_started":false,"is_android_started":false}}"#;
        let instances = super::parse_instances(output).unwrap();
        assert_eq!(instances.len(), 2);
        assert_eq!(instances[0].vm_index, 0);
        assert_eq!(instances[0].name, "Main");
        assert_eq!(
            instances[0].adb_endpoint().as_deref(),
            Some("127.0.0.1:16384")
        );
        assert_eq!(instances[1].vm_index, 1);
        assert_eq!(instances[1].name, "Alt");
        assert_eq!(instances[1].adb_endpoint(), None);
    }

    #[test]
    fn rejects_unknown_mumu_inventory_shapes_instead_of_guessing() {
        assert!(super::parse_instances(r#"{"message":"not an inventory"}"#).is_err());
    }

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
