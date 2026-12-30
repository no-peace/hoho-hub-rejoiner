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
const STARTUP_TIMEOUT: Duration = Duration::from_secs(300);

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
    for variable in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(root) = std::env::var_os(variable) {
            let root = PathBuf::from(root);
            candidates.push(root.join("Netease/MuMuPlayer/nx_main/mumu-cli.exe"));
            candidates.push(root.join("Netease/MuMu Player 12/nx_main/mumu-cli.exe"));
        }
    }
    for drive in ["C", "D", "E"] {
        candidates.push(PathBuf::from(format!(
            r"{drive}:\Program Files\Netease\MuMuPlayer\nx_main\mumu-cli.exe"
        )));
        candidates.push(PathBuf::from(format!(
            r"{drive}:\Program Files\Netease\MuMu Player 12\nx_main\mumu-cli.exe"
        )));
        candidates.push(PathBuf::from(format!(
            r"{drive}:\MuMuPlayer\nx_main\mumu-cli.exe"
        )));
    }

    candidates
        .into_iter()
        .find(|candidate| candidate.is_file())
        .context(
            "Could not find MuMu's mumu-cli.exe. Install MuMu Player or set HOHO_MUMU_CLI to its full path.",
        )
}

#[cfg(windows)]
fn run_cli_with_timeout(args: &[&str], timeout: Duration, quiet: bool) -> Result<()> {
    let cli = find_cli()?;
    let output = command::run(&cli.to_string_lossy(), args, timeout)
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

    if !quiet {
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
            adb_host: read_string(&["adb_host", "adb_host_ip", "adbhost"]),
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
    instances_with_timeout(COMMAND_TIMEOUT)
}

#[cfg(windows)]
fn instances_with_timeout(timeout: Duration) -> Result<Vec<MumuInstance>> {
    let cli = find_cli()?;
    let output = command::run(
        &cli.to_string_lossy(),
        &["info", "--vmindex", "all"],
        timeout,
    )
    .context("Could not query MuMu's current instance inventory")?;
    if !output.success() {
        bail!("MuMu could not provide its current instance inventory.");
    }
    parse_instances(&output.stdout)
}

#[cfg(windows)]
enum MumuConnectionState {
    Disconnected,
    Connecting {
        restarting: bool,
        reopening: bool,
        receiver: std::sync::mpsc::Receiver<Result<crate::adb::AdbBackend, String>>,
    },
    Connected(crate::adb::AdbBackend),
}

#[cfg(windows)]
pub struct MumuBackend {
    vm_index: u32,
    auto_start: bool,
    non_blocking_connect: bool,
    state: std::sync::Mutex<MumuConnectionState>,
}

#[cfg(windows)]
impl MumuBackend {
    pub fn new(vm_index: u32, auto_start: bool) -> Self {
        Self {
            vm_index,
            auto_start,
            non_blocking_connect: false,
            state: std::sync::Mutex::new(MumuConnectionState::Disconnected),
        }
    }

    pub fn new_for_monitor(vm_index: u32, auto_start: bool) -> Self {
        Self {
            vm_index,
            auto_start,
            non_blocking_connect: true,
            state: std::sync::Mutex::new(MumuConnectionState::Disconnected),
        }
    }

    fn connect_backend_sync(
        vm_index: u32,
        auto_start: bool,
        timeout: Duration,
    ) -> Result<crate::adb::AdbBackend> {
        let endpoint = ensure_instance_ready(vm_index, auto_start, timeout)?;
        crate::adb::AdbBackend::new(endpoint)
    }

    fn restart_backend_sync(vm_index: u32, timeout: Duration) -> Result<crate::adb::AdbBackend> {
        let deadline = std::time::Instant::now() + timeout;
        let index = vm_index.to_string();
        let cli = find_cli()?;

        // Record any existing ADB endpoint so we can clear stale host sockets before reboot.
        let prior_endpoint = instances_with_timeout(Duration::from_secs(10))
            .ok()
            .and_then(|list| {
                list.into_iter()
                    .find(|instance| instance.vm_index == vm_index)
                    .and_then(|instance| instance.adb_endpoint())
            });

        let restart_res = command::run_bounded(
            &cli.to_string_lossy(),
            &["control", "--vmindex", &index, "restart"],
            Duration::from_secs(30),
            16 * 1024,
            16 * 1024,
        );
        let used_native_restart = restart_res
            .as_ref()
            .is_ok_and(|out| out.output.success() || out.output.timed_out);
        if !used_native_restart {
            let _ = stop_quiet(vm_index);
        } else {
            if let Some(ref endpoint) = prior_endpoint {
                let _ = crate::adb::AdbBackend::disconnect(endpoint);
            }
            // Give MuMu a brief settle window so ensure_instance_ready does not grab
            // the dying pre-restart ADB socket during initial shutdown.
            std::thread::sleep(Duration::from_secs(5));
        }

        let remaining = remaining_timeout(deadline)
            .with_context(|| format!("Timed out restarting MuMu VM {vm_index}"))?;
        let endpoint = ensure_instance_ready(vm_index, true, remaining)?;
        crate::adb::AdbBackend::new(endpoint)
    }

    fn spawn_connect_worker(
        vm_index: u32,
        auto_start: bool,
        timeout: Duration,
    ) -> std::sync::mpsc::Receiver<Result<crate::adb::AdbBackend, String>> {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new()
            .name(format!("mumu-connect-vm-{vm_index}"))
            .spawn(move || {
                let outcome = Self::connect_backend_sync(vm_index, auto_start, timeout)
                    .map_err(|error| format!("{error:#}"));
                let _ = tx.send(outcome);
            });
        rx
    }

    fn spawn_restart_worker(
        vm_index: u32,
        timeout: Duration,
    ) -> std::sync::mpsc::Receiver<Result<crate::adb::AdbBackend, String>> {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new()
            .name(format!("mumu-restart-vm-{vm_index}"))
            .spawn(move || {
                let outcome = Self::restart_backend_sync(vm_index, timeout)
                    .map_err(|error| format!("{error:#}"));
                let _ = tx.send(outcome);
            });
        rx
    }

    fn acquire_adb(&self, timeout: Duration) -> Result<crate::adb::AdbBackend> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| anyhow::anyhow!("MuMu device backend lock was poisoned"))?;

        if let MumuConnectionState::Connecting {
            restarting,
            reopening,
            receiver,
        } = &*guard
        {
            let is_restarting = *restarting;
            let is_reopening = *reopening;
            match receiver.try_recv() {
                Ok(Ok(backend)) => {
                    *guard = MumuConnectionState::Connected(backend.clone());
                    return Ok(backend);
                }
                Ok(Err(message)) => {
                    *guard = MumuConnectionState::Disconnected;
                    bail!("{message}");
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    if is_restarting {
                        bail!(
                            "MuMu VM {} is restarting in the background...",
                            self.vm_index
                        );
                    }
                    if is_reopening {
                        bail!(
                            "MuMu VM {} connection lost; reopening/reconnecting in the background...",
                            self.vm_index
                        );
                    }
                    bail!(
                        "MuMu VM {} is starting/connecting in the background...",
                        self.vm_index
                    );
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    *guard = MumuConnectionState::Disconnected;
                }
            }
        }

        if let MumuConnectionState::Connected(backend) = &*guard {
            return Ok(backend.clone());
        }

        if self.non_blocking_connect {
            let rx = Self::spawn_connect_worker(self.vm_index, self.auto_start, timeout);
            *guard = MumuConnectionState::Connecting {
                restarting: false,
                reopening: false,
                receiver: rx,
            };
            bail!(
                "MuMu VM {} is starting/connecting in the background...",
                self.vm_index
            );
        }

        let backend = Self::connect_backend_sync(self.vm_index, self.auto_start, timeout)?;
        *guard = MumuConnectionState::Connected(backend.clone());
        Ok(backend)
    }

    fn with_backend<T>(
        &self,
        operation: impl Fn(&crate::adb::AdbBackend) -> Result<T>,
    ) -> Result<T> {
        let backend = self.acquire_adb(STARTUP_TIMEOUT)?;
        let first = operation(&backend);
        if first.is_ok() {
            return first;
        }

        // Read-only probes and force-stop are safe to retry after refreshing
        // the ADB transport. In monitor mode, kick off a non-blocking reconnect
        // with the full startup deadline so a crashed or closed MuMu VM can be
        // automatically reopened and booted without stalling other VMs or Ctrl+C.
        if self.non_blocking_connect {
            if let Ok(mut guard) = self.state.lock() {
                let rx =
                    Self::spawn_connect_worker(self.vm_index, self.auto_start, STARTUP_TIMEOUT);
                *guard = MumuConnectionState::Connecting {
                    restarting: false,
                    reopening: true,
                    receiver: rx,
                };
            }
            return first.context(format!(
                "MuMu VM {} connection lost; reopening/reconnecting in the background...",
                self.vm_index
            ));
        }

        let reconnected = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| anyhow::anyhow!("MuMu device backend lock was poisoned"))?;
            let fresh = Self::connect_backend_sync(
                self.vm_index,
                self.auto_start,
                Duration::from_secs(45),
            )
            .context(
                "MuMu ADB operation failed and the device could not be reconnected within 45 seconds",
            )?;
            *guard = MumuConnectionState::Connected(fresh.clone());
            fresh
        };
        operation(&reconnected).context("MuMu ADB operation failed after reconnect")
    }

    /// Run a potentially non-idempotent operation once. Only discard the cached
    /// ADB transport when the error looks like an actual ADB transport drop or
    /// timeout — never on in-Android app rejections (e.g. unresolved intent),
    /// and never replay a launch intent whose first outcome may be unknown.
    fn with_backend_once<T>(
        &self,
        operation: impl FnOnce(&crate::adb::AdbBackend) -> Result<T>,
    ) -> Result<T> {
        let backend = self.acquire_adb(STARTUP_TIMEOUT)?;
        let result = operation(&backend);
        if let Err(ref error) = result {
            let detail = format!("{error:#}");
            if crate::adb::is_transport_error_message(&detail) {
                if let Ok(mut guard) = self.state.lock() {
                    *guard = MumuConnectionState::Disconnected;
                }
            }
        }
        result.context(
            "MuMu launch request failed. Its outcome may be uncertain; it was not automatically repeated.",
        )
    }
}

#[cfg(windows)]
impl crate::device::DeviceBackend for MumuBackend {
    fn name(&self) -> &'static str {
        "MuMu / ADB"
    }

    fn is_package_installed(&self, package: &str) -> Result<bool> {
        self.with_backend(|backend| {
            crate::device::DeviceBackend::is_package_installed(backend, package)
        })
    }

    fn is_process_running(&self, package: &str) -> Result<bool> {
        self.with_backend(|backend| {
            crate::device::DeviceBackend::is_process_running(backend, package)
        })
    }

    fn foreground_package(&self) -> Result<Option<String>> {
        self.with_backend(|backend| backend.foreground_package())
    }

    fn login_state(&self, package: &str) -> Result<crate::login_state::LoginState> {
        // Clone the lightweight ADB transport and release the MuMu mutex before
        // screenshot capture/OCR. Do not discard the cached ADB transport on
        // OCR/UIAutomator errors because those are not transport drops.
        let backend = self.acquire_adb(STARTUP_TIMEOUT)?;
        backend.login_state(package)
    }

    fn session_probe(&self, package: &str) -> Result<crate::device::SessionProbe> {
        let backend = self.acquire_adb(STARTUP_TIMEOUT)?;
        backend.session_probe(package)
    }

    fn launch(&self, target: &crate::config::TargetConfig) -> Result<()> {
        self.with_backend_once(|backend| crate::device::DeviceBackend::launch(backend, target))
    }

    fn force_stop(&self, package: &str) -> Result<bool> {
        self.with_backend(|backend| crate::device::DeviceBackend::force_stop(backend, package))
    }

    fn request_vm_restart(&self) -> Result<bool> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| anyhow::anyhow!("MuMu device backend lock was poisoned"))?;
        if matches!(*guard, MumuConnectionState::Connecting { .. }) {
            return Ok(false);
        }
        if !self.non_blocking_connect {
            let backend = Self::restart_backend_sync(self.vm_index, STARTUP_TIMEOUT)?;
            *guard = MumuConnectionState::Connected(backend);
            return Ok(true);
        }
        let rx = Self::spawn_restart_worker(self.vm_index, STARTUP_TIMEOUT);
        *guard = MumuConnectionState::Connecting {
            restarting: true,
            reopening: false,
            receiver: rx,
        };
        Ok(true)
    }
}

#[cfg(any(windows, test))]
const VM_LAUNCH_RETRY_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);

/// Returns true when the VM player is stopped and we should issue a MuMu
/// `control --vmindex <id> launch` request (either the first time it is seen
/// stopped, or again after `VM_LAUNCH_RETRY_INTERVAL` if it remained stopped).
#[cfg(any(windows, test))]
fn should_request_vm_launch(
    player_started: bool,
    last_launch_request: Option<std::time::Instant>,
    now: std::time::Instant,
) -> bool {
    !player_started
        && last_launch_request
            .is_none_or(|last| now.saturating_duration_since(last) >= VM_LAUNCH_RETRY_INTERVAL)
}

#[cfg(windows)]
fn request_vm_launch(vm_index: u32, deadline: std::time::Instant) -> Result<()> {
    let remaining = remaining_timeout(deadline)?;
    let index = vm_index.to_string();
    let cli = find_cli()?;
    let launch = command::run_bounded(
        &cli.to_string_lossy(),
        &["control", "--vmindex", &index, "launch"],
        remaining.min(Duration::from_secs(60)),
        16 * 1024,
        16 * 1024,
    )
    .with_context(|| format!("Could not request startup for MuMu VM {vm_index}"))?;

    // A timeout is ambiguous: MuMu may have accepted the request before
    // its CLI stopped responding. Continue observing the VM instead of
    // treating the timeout as proof that startup failed.
    if !launch.output.success() && !launch.output.timed_out {
        let detail = if !launch.output.stderr.trim().is_empty() {
            launch.output.stderr.trim()
        } else if !launch.output.stdout.trim().is_empty() {
            launch.output.stdout.trim()
        } else {
            "MuMu CLI rejected the startup request"
        };
        if launch.stdout_truncated || launch.stderr_truncated {
            bail!("Could not start MuMu VM {vm_index}: {detail} (CLI output was truncated)");
        }
        bail!("Could not start MuMu VM {vm_index}: {detail}");
    }
    Ok(())
}

#[cfg(windows)]
pub fn ensure_instance_ready(vm_index: u32, auto_start: bool, timeout: Duration) -> Result<String> {
    let deadline = std::time::Instant::now() + timeout;
    // MuMu can be slow to expose its inventory immediately after the player
    // process is launched. Retry transient inventory failures until the same
    // startup deadline used by the ADB/Android readiness checks.
    let initial = loop {
        let remaining = remaining_timeout(deadline).with_context(|| {
            format!("Timed out waiting for MuMu VM {vm_index} to appear in the instance inventory")
        })?;
        match instances_with_timeout(remaining.min(Duration::from_secs(15))) {
            Ok(instances) => {
                break instances
                    .into_iter()
                    .find(|instance| instance.vm_index == vm_index)
                    .with_context(|| format!("MuMu VM {vm_index} does not exist"))?;
            }
            Err(error) => {
                let remaining = remaining_timeout(deadline).with_context(|| {
                    format!(
                        "Timed out waiting for MuMu VM {vm_index} inventory; last error: {error:#}"
                    )
                })?;
                std::thread::sleep(remaining.min(Duration::from_secs(2)));
            }
        }
    };

    let mut last_launch_request: Option<std::time::Instant> = None;
    if !initial.player_started {
        if !auto_start {
            bail!(
                "MuMu VM {vm_index} is stopped and automatic start is disabled for this account."
            );
        }
        request_vm_launch(vm_index, deadline)?;
        last_launch_request = Some(std::time::Instant::now());
    }

    let mut last_state = format!(
        "player={}, Android={}, state={}",
        if initial.player_started {
            "running"
        } else {
            "stopped"
        },
        if initial.android_started {
            "started"
        } else {
            "stopped"
        },
        initial.player_state.as_deref().unwrap_or("unknown")
    );
    loop {
        let remaining = remaining_timeout(deadline).with_context(|| {
            format!("Timed out waiting for MuMu VM {vm_index}; last observed state: {last_state}")
        })?;
        let current_instances = match instances_with_timeout(remaining.min(Duration::from_secs(10)))
        {
            Ok(instances) => instances,
            Err(error) => {
                last_state = format!("instance inventory temporarily unavailable: {error:#}");
                std::thread::sleep(remaining.min(Duration::from_secs(2)));
                continue;
            }
        };
        let current = match current_instances
            .into_iter()
            .find(|instance| instance.vm_index == vm_index)
        {
            Some(instance) => instance,
            None => {
                last_state = format!("VM {vm_index} not currently present in inventory");
                std::thread::sleep(remaining.min(Duration::from_secs(2)));
                continue;
            }
        };
        last_state = format!(
            "player={}, Android={}, state={}",
            if current.player_started {
                "running"
            } else {
                "stopped"
            },
            if current.android_started {
                "started"
            } else {
                "stopped"
            },
            current.player_state.as_deref().unwrap_or("unknown")
        );

        // If the VM finished crashing/closing after our initial inventory check
        // (or remained stopped past the retry interval), request launch now so
        // closed/crashed VMs are always reopened automatically.
        let now = std::time::Instant::now();
        if !current.player_started {
            if !auto_start {
                bail!(
                    "MuMu VM {vm_index} is stopped and automatic start is disabled for this account."
                );
            }
            if should_request_vm_launch(current.player_started, last_launch_request, now) {
                if let Some(ref endpoint) = current.adb_endpoint() {
                    let _ = crate::adb::AdbBackend::disconnect(endpoint);
                }
                request_vm_launch(vm_index, deadline)?;
                last_launch_request = Some(std::time::Instant::now());
            }
        }

        let last_adb_error = if current.player_started && current.android_started {
            if let Some(endpoint) = current.adb_endpoint() {
                match crate::adb::AdbBackend::connect_quiet(&endpoint)
                    .and_then(|()| crate::adb::AdbBackend::new(endpoint.clone()))
                {
                    Ok(backend) => match backend.is_boot_completed() {
                        Ok(true) => return Ok(endpoint),
                        Ok(false) => "Android is still booting".to_owned(),
                        Err(error) => {
                            let _ = crate::adb::AdbBackend::disconnect(&endpoint);
                            format!("{error:#}")
                        }
                    },
                    Err(error) => {
                        let _ = crate::adb::AdbBackend::disconnect(&endpoint);
                        format!("{error:#}")
                    }
                }
            } else {
                "MuMu has not reported an ADB endpoint yet".to_owned()
            }
        } else {
            "MuMu player or Android is not ready yet".to_owned()
        };

        let remaining = remaining_timeout(deadline).with_context(|| {
            format!(
                "Timed out waiting for MuMu VM {vm_index}: {last_adb_error}; last observed state: {last_state}"
            )
        })?;
        std::thread::sleep(remaining.min(Duration::from_secs(2)));
    }
}

#[cfg(windows)]
fn remaining_timeout(deadline: std::time::Instant) -> Result<Duration> {
    deadline
        .checked_duration_since(std::time::Instant::now())
        .filter(|remaining| !remaining.is_zero())
        .context("MuMu startup deadline expired")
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

/// Start one explicitly selected VM and wait until Android is booted and
/// reachable through the ADB endpoint reported by MuMu.
#[cfg(windows)]
pub fn start(vm_index: u32) -> Result<()> {
    let endpoint = ensure_instance_ready(vm_index, true, STARTUP_TIMEOUT)?;
    println!("MuMu VM {vm_index} is ready at {endpoint}.");
    Ok(())
}

/// Shut down one explicitly selected VM and verify that both the player and
/// Android have stopped. This never affects other MuMu instances.
#[cfg(windows)]
pub fn stop(vm_index: u32) -> Result<()> {
    stop_inner(vm_index, false)
}

/// Quiet variant used inside the live monitor dashboard so ANSI output is not torn.
#[cfg(windows)]
pub fn stop_quiet(vm_index: u32) -> Result<()> {
    stop_inner(vm_index, true)
}

#[cfg(windows)]
fn stop_inner(vm_index: u32, quiet: bool) -> Result<()> {
    let initial = instances()?
        .into_iter()
        .find(|instance| instance.vm_index == vm_index)
        .with_context(|| format!("MuMu VM {vm_index} does not exist"))?;
    if !initial.player_started && !initial.android_started {
        if !quiet {
            println!("MuMu VM {vm_index} is already stopped.");
        }
        return Ok(());
    }

    let index = vm_index.to_string();
    run_cli_with_timeout(
        &["control", "--vmindex", &index, "shutdown"],
        Duration::from_secs(30),
        quiet,
    )
    .with_context(|| format!("MuMu did not accept the shutdown request for VM {vm_index}"))?;

    let deadline = std::time::Instant::now() + Duration::from_secs(45);
    let mut last_state = format!(
        "player={}, Android={}",
        if initial.player_started {
            "running"
        } else {
            "stopped"
        },
        if initial.android_started {
            "started"
        } else {
            "stopped"
        }
    );
    loop {
        let remaining = remaining_timeout(deadline).with_context(|| {
            format!(
                "Timed out waiting for MuMu VM {vm_index} to stop; last observed state: {last_state}"
            )
        })?;
        let current = instances_with_timeout(remaining.min(Duration::from_secs(10)))?
            .into_iter()
            .find(|instance| instance.vm_index == vm_index)
            .with_context(|| {
                format!(
                    "MuMu VM {vm_index} disappeared during shutdown; last observed state: {last_state}"
                )
            })?;
        last_state = format!(
            "player={}, Android={}",
            if current.player_started {
                "running"
            } else {
                "stopped"
            },
            if current.android_started {
                "started"
            } else {
                "stopped"
            }
        );
        if !current.player_started && !current.android_started {
            if !quiet {
                println!("MuMu VM {vm_index} has stopped.");
            }
            return Ok(());
        }
        let remaining = remaining_timeout(deadline).with_context(|| {
            format!(
                "Timed out waiting for MuMu VM {vm_index} to stop; last observed state: {last_state}"
            )
        })?;
        std::thread::sleep(remaining.min(Duration::from_secs(2)));
    }
}

/// Extract live ADB endpoints from MuMu's info output. Ports are always read
/// from the current inventory; no VM-index-to-port assumptions are made.
#[cfg(test)]
mod adb_inventory_tests {
    #[test]
    fn parses_typed_mumu_instances_and_preserves_vm_to_endpoint_mapping() {
        let output = r#"{"0":{"index":"0","name":"Main","is_process_started":true,"is_android_started":true,"adb_host_ip":"127.0.0.1","adb_port":16384,"player_state":"start_finished"},"1":{"index":"1","name":"Alt","is_process_started":false,"is_android_started":false}}"#;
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
    fn reopens_stopped_vm_immediately_and_retries_after_thirty_seconds() {
        let now = std::time::Instant::now();
        // Running VM never requests launch.
        assert!(!super::should_request_vm_launch(true, None, now));
        // Stopped VM (e.g. after crash/close) requests launch immediately.
        assert!(super::should_request_vm_launch(false, None, now));
        // Avoid spamming launch while MuMu is starting up.
        assert!(!super::should_request_vm_launch(
            false,
            Some(now),
            now + std::time::Duration::from_secs(29)
        ));
        // Retry if still stopped after 30s.
        assert!(super::should_request_vm_launch(
            false,
            Some(now),
            now + std::time::Duration::from_secs(30)
        ));
    }
}
