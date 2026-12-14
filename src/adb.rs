use crate::{command, config::TargetConfig, device::DeviceBackend, platform};
use anyhow::{bail, Context, Result};
use std::{path::PathBuf, time::Duration};

const ADB_TIMEOUT: Duration = Duration::from_secs(8);
const ROOT_TIMEOUT: Duration = Duration::from_secs(5);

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
    pub fn new(serial: impl Into<String>) -> Result<Self> {
        let serial = serial.into();
        validate_serial(&serial)?;
        let adb_path = find_adb()?;
        let state = command::run(
            &adb_path.to_string_lossy(),
            &["-s", &serial, "get-state"],
            ADB_TIMEOUT,
        )?;
        if !state.success() || state.stdout.trim() != "device" {
            bail!(
                "ADB serial '{}' is not connected and ready. Run 'rejoiner adb list' and select a device in the 'device' state.",
                serial
            );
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

    fn shell(&self, args: &[&str]) -> Result<command::CommandOutput> {
        let mut command_args = Vec::with_capacity(args.len() + 1);
        command_args.push("shell");
        command_args.extend_from_slice(args);
        self.run(&command_args, ADB_TIMEOUT)
    }

    fn root_available(&self) -> bool {
        // Root requests are bounded and never block normal non-root recovery.
        let root = self.run(&["root"], ROOT_TIMEOUT);
        if !matches!(root, Ok(ref output) if output.success()) {
            return false;
        }
        matches!(
            self.shell(&["id"]),
            Ok(output)
                if output.success()
                    && output.stdout.split_whitespace().any(|part| {
                        part == "uid=0(root)" || part.starts_with("uid=0(")
                    })
        )
    }

    pub fn list_devices() -> Result<Vec<AdbDevice>> {
        let adb = find_adb()?;
        let output = command::run(&adb.to_string_lossy(), &["devices", "-l"], ADB_TIMEOUT)?;
        if !output.success() {
            bail!(
                "ADB device discovery failed (exit status {}).",
                output.status.code().unwrap_or(-1)
            );
        }
        Ok(parse_devices(&output.stdout))
    }

    pub fn connect(endpoint: &str) -> Result<()> {
        validate_endpoint(endpoint)?;
        let adb = find_adb()?;
        let output = command::run(&adb.to_string_lossy(), &["connect", endpoint], ADB_TIMEOUT)?;
        let text = format!("{} {}", output.stdout, output.stderr).to_ascii_lowercase();
        if !output.success()
            || text.contains("unable to connect")
            || text.contains("failed to connect")
        {
            bail!("ADB could not connect to the requested endpoint.");
        }
        println!(
            "ADB connection request completed for {endpoint}. Check the device state with 'rejoiner adb list'."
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
        Ok(output.success()
            && output
                .stdout
                .lines()
                .any(|line| line.trim().starts_with("package:")))
    }

    fn is_process_running(&self, package: &str) -> Result<bool> {
        if !platform::valid_package(package) {
            bail!("Invalid Android package identifier");
        }
        let pid = self.shell(&["pidof", package])?;
        if pid.success() && !pid.stdout.trim().is_empty() {
            return Ok(true);
        }
        let ps = self.shell(&["ps", "-A"])?;
        if !ps.success() {
            return Ok(false);
        }
        Ok(ps.stdout.lines().skip(1).any(|line| {
            line.split_whitespace().any(|column| {
                let name = column.rsplit('/').next().unwrap_or(column);
                name == package
                    || name
                        .strip_prefix(package)
                        .is_some_and(|suffix| suffix.starts_with(':'))
            })
        }))
    }

    fn launch(&self, target: &TargetConfig) -> Result<()> {
        if !platform::valid_package(&target.package) {
            bail!("Invalid Android package identifier");
        }
        let link = platform::target_link(target)?;
        let output = self.shell(&[
            "am",
            "start",
            "-a",
            "android.intent.action.VIEW",
            "-d",
            &link,
            "-p",
            &target.package,
        ])?;
        if !output.success()
            || format!("{}{}", output.stdout, output.stderr)
                .to_ascii_lowercase()
                .contains("error:")
        {
            // Android may echo private links. Never include raw ADB output in errors or logs.
            bail!(
                "Android rejected the launch request (exit status {}).",
                output.status.code().unwrap_or(-1)
            );
        }
        Ok(())
    }

    fn force_stop(&self, package: &str) -> Result<bool> {
        if !platform::valid_package(package) {
            bail!("Invalid Android package identifier");
        }
        if !self.root_available() {
            return Ok(false);
        }
        let output = self.shell(&["am", "force-stop", package])?;
        if !output.success() {
            bail!("Android force-stop failed on the selected ADB device.");
        }
        Ok(true)
    }
}

pub fn parse_devices(output: &str) -> Vec<AdbDevice> {
    let lines: Vec<&str> = output.lines().collect();
    let start = lines
        .iter()
        .position(|line| line.trim() == "List of devices attached")
        .map(|index| index + 1)
        .unwrap_or(0);
    lines
        .iter()
        .skip(start)
        .filter_map(|line| {
            let mut columns = line.split_whitespace();
            let serial = columns.next()?;
            let state = columns.next()?;
            if serial.is_empty() || state.is_empty() || line.starts_with('*') || serial == "List" {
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

fn validate_serial(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 256
        || value.starts_with('-')
        || value.chars().any(|character| character.is_whitespace() || character.is_control())
    {
        bail!("ADB serial is empty or invalid.");
    }
    Ok(())
}

fn validate_endpoint(value: &str) -> Result<()> {
    let Some((host, port)) = value.rsplit_once(':') else {
        bail!("ADB endpoint must use host:port format.");
    };
    if host.is_empty()
        || !host.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(character, '.' | '-' | ':' | '[' | ']')
        })
    {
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
                if let Ok(versions) = std::fs::read_dir(install.join("nx_device")) {
                    for version in versions.flatten() {
                        let candidate = version.path().join("shell/adb.exe");
                        if candidate.is_file() {
                            return Ok(candidate);
                        }
                    }
                }
                let main_adb = install.join("nx_main/adb.exe");
                if main_adb.is_file() {
                    return Ok(main_adb);
                }
            }
        }
    }
    bail!(
        "ADB executable was not found. Install Android platform-tools, add adb to PATH, or set HOHO_ADB to its full path."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn parses_devices_after_adb_daemon_startup_banner() {
        let devices = parse_devices(
            "* daemon not running; starting now at tcp:5037 *\nList of devices attached\nphone device\n",
        );
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].serial, "phone");
    }

    #[test]
    fn rejects_invalid_endpoints() {
        assert!(validate_endpoint("127.0.0.1").is_err());
        assert!(validate_endpoint("host:0").is_err());
        assert!(validate_endpoint("host:65536").is_err());
        assert!(validate_endpoint("host:5037;whoami").is_err());
        assert!(validate_endpoint("host:5555").is_ok());
    }
}