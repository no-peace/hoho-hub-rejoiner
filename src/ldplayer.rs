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
const LDPLAYER_SUBDIRS: &[&str] = &[
    r"LDPlayer\LDPlayer14",
    r"LDPlayer\LDPlayer9",
    r"LDPlayer\LDPlayer4",
    r"LDPlayer\LDPlayer3.0",
    "LDPlayer",
];

#[cfg(windows)]
const LDPLAYER_CLI_NAMES: &[&str] = &["ldconsole.exe", "dnconsole.exe"];

#[cfg(windows)]
fn find_cli() -> Result<PathBuf> {
    if let Some(explicit) = std::env::var_os("HOHO_LDPLAYER_CLI") {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Ok(path);
        }
        bail!("HOHO_LDPLAYER_CLI does not point to an existing ldconsole.exe/dnconsole.exe file.");
    }

    if let Some(path_var) = std::env::var_os("PATH") {
        for directory in std::env::split_paths(&path_var) {
            for exe in LDPLAYER_CLI_NAMES {
                let candidate = directory.join(exe);
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
    }

    let mut candidates = Vec::new();
    for drive in ["C", "D", "E"] {
        for subdir in LDPLAYER_SUBDIRS {
            for exe in LDPLAYER_CLI_NAMES {
                candidates.push(PathBuf::from(format!(r"{drive}:\{subdir}\{exe}")));
            }
        }
    }
    for variable in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(root) = std::env::var_os(variable) {
            let root = PathBuf::from(root);
            for subdir in LDPLAYER_SUBDIRS {
                for exe in LDPLAYER_CLI_NAMES {
                    candidates.push(root.join(subdir).join(exe));
                }
            }
        }
    }

    candidates
        .into_iter()
        .find(|candidate| candidate.is_file())
        .context(
            "Could not find LDPlayer's ldconsole.exe. Install LDPlayer or set HOHO_LDPLAYER_CLI to its full path.",
        )
}

#[cfg(windows)]
fn run_cli_with_timeout(args: &[&str], timeout: Duration, quiet: bool) -> Result<()> {
    let cli = find_cli()?;
    let output = command::run(&cli.to_string_lossy(), args, timeout)
        .with_context(|| format!("Could not execute LDPlayer CLI at {}", cli.display()))?;

    if !output.success() {
        let detail = if output.timed_out {
            "LDPlayer CLI command timed out.".to_owned()
        } else if !output.stderr.trim().is_empty() {
            output.stderr.trim().to_owned()
        } else if !output.stdout.trim().is_empty() {
            output.stdout.trim().to_owned()
        } else {
            format!(
                "LDPlayer CLI exited with status {}.",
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
pub struct LdPlayerInstance {
    pub vm_index: u32,
    pub name: String,
    pub top_hwnd: u64,
    pub bind_hwnd: u64,
    pub android_started: bool,
    pub pid: i64,
    pub vbox_pid: i64,
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
}

pub fn adb_emulator_serial(vm_index: u32) -> String {
    let port = 5554_u32.saturating_add(vm_index.saturating_mul(2));
    format!("emulator-{port}")
}

pub fn adb_tcp_endpoint(vm_index: u32) -> String {
    let port = 5555_u32.saturating_add(vm_index.saturating_mul(2));
    format!("127.0.0.1:{port}")
}

impl LdPlayerInstance {
    pub fn player_started(&self) -> bool {
        self.pid > 0 || self.vbox_pid > 0 || self.top_hwnd > 0 || self.android_started
    }

    pub fn adb_endpoint(&self) -> Option<String> {
        if self.player_started() {
            Some(adb_emulator_serial(self.vm_index))
        } else {
            None
        }
    }
}

/// Parse `ldconsole.exe list2` output:
/// `index,title,top_hwnd,bind_hwnd,android_started,pid,vbox_pid,width,height,dpi`
/// (also accepts older 7-column output without width/height/dpi).
pub fn parse_instances(output: &str) -> Result<Vec<LdPlayerInstance>> {
    let mut instances = Vec::new();
    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((index_str, rest)) = line.split_once(',') else {
            continue;
        };
        let Ok(vm_index) = index_str.trim().parse::<u32>() else {
            continue;
        };

        let parts: Vec<&str> = rest.split(',').collect();
        if parts.len() >= 9 {
            // Last 8 columns are numeric; everything before them is the title (preserving commas).
            let tail_start = parts.len() - 8;
            let name = parts[..tail_start].join(",").trim().to_owned();
            let top_hwnd = parts[tail_start].trim().parse::<u64>();
            let bind_hwnd = parts[tail_start + 1].trim().parse::<u64>();
            let android_started = parts[tail_start + 2].trim().parse::<u32>();
            let pid = parts[tail_start + 3].trim().parse::<i64>();
            let vbox_pid = parts[tail_start + 4].trim().parse::<i64>();
            let width = parts[tail_start + 5].trim().parse::<u32>();
            let height = parts[tail_start + 6].trim().parse::<u32>();
            let dpi = parts[tail_start + 7].trim().parse::<u32>();
            if let (
                Ok(top_hwnd),
                Ok(bind_hwnd),
                Ok(android_started),
                Ok(pid),
                Ok(vbox_pid),
                Ok(width),
                Ok(height),
                Ok(dpi),
            ) = (
                top_hwnd,
                bind_hwnd,
                android_started,
                pid,
                vbox_pid,
                width,
                height,
                dpi,
            ) {
                instances.push(LdPlayerInstance {
                    vm_index,
                    name: if name.is_empty() {
                        format!("LDPlayer {vm_index}")
                    } else {
                        name
                    },
                    top_hwnd,
                    bind_hwnd,
                    android_started: android_started != 0,
                    pid,
                    vbox_pid,
                    width,
                    height,
                    dpi,
                });
                continue;
            }
        }

        if parts.len() >= 6 {
            let tail_start = parts.len() - 5;
            let name = parts[..tail_start].join(",").trim().to_owned();
            let top_hwnd = parts[tail_start].trim().parse::<u64>();
            let bind_hwnd = parts[tail_start + 1].trim().parse::<u64>();
            let android_started = parts[tail_start + 2].trim().parse::<u32>();
            let pid = parts[tail_start + 3].trim().parse::<i64>();
            let vbox_pid = parts[tail_start + 4].trim().parse::<i64>();
            if let (Ok(top_hwnd), Ok(bind_hwnd), Ok(android_started), Ok(pid), Ok(vbox_pid)) =
                (top_hwnd, bind_hwnd, android_started, pid, vbox_pid)
            {
                instances.push(LdPlayerInstance {
                    vm_index,
                    name: if name.is_empty() {
                        format!("LDPlayer {vm_index}")
                    } else {
                        name
                    },
                    top_hwnd,
                    bind_hwnd,
                    android_started: android_started != 0,
                    pid,
                    vbox_pid,
                    width: 0,
                    height: 0,
                    dpi: 0,
                });
            }
        }
    }

    instances.sort_by_key(|instance| instance.vm_index);
    instances.dedup_by_key(|instance| instance.vm_index);
    if instances.is_empty() {
        bail!("LDPlayer inventory contained no recognizable VM records.");
    }
    Ok(instances)
}

#[cfg(windows)]
pub fn instances() -> Result<Vec<LdPlayerInstance>> {
    instances_with_timeout(COMMAND_TIMEOUT)
}

#[cfg(windows)]
fn instances_with_timeout(timeout: Duration) -> Result<Vec<LdPlayerInstance>> {
    let cli = find_cli()?;
    let output = command::run(&cli.to_string_lossy(), &["list2"], timeout)
        .context("Could not query LDPlayer's current instance inventory")?;
    if !output.success() {
        bail!("LDPlayer could not provide its current instance inventory.");
    }
    parse_instances(&output.stdout)
}

#[cfg(windows)]
pub fn resolve_adb_serial(vm_index: u32) -> Result<String> {
    let emulator = adb_emulator_serial(vm_index);
    let tcp = adb_tcp_endpoint(vm_index);

    if let Ok(devices) = crate::adb::AdbBackend::list_devices() {
        if devices
            .iter()
            .any(|device| device.serial == emulator && device.state == "device")
        {
            return Ok(emulator);
        }
        if devices
            .iter()
            .any(|device| device.serial == tcp && device.state == "device")
        {
            return Ok(tcp);
        }
    }

    crate::adb::AdbBackend::connect_quiet(&tcp)?;
    if let Ok(devices) = crate::adb::AdbBackend::list_devices() {
        if devices
            .iter()
            .any(|device| device.serial == emulator && device.state == "device")
        {
            return Ok(emulator);
        }
        if devices
            .iter()
            .any(|device| device.serial == tcp && device.state == "device")
        {
            return Ok(tcp);
        }
    }
    Ok(tcp)
}

#[cfg(windows)]
enum LdPlayerConnectionState {
    Disconnected,
    Connecting {
        restarting: bool,
        reopening: bool,
        receiver: std::sync::mpsc::Receiver<Result<crate::adb::AdbBackend, String>>,
    },
    Connected(crate::adb::AdbBackend),
}

#[cfg(windows)]
pub struct LdPlayerBackend {
    vm_index: u32,
    auto_start: bool,
    non_blocking_connect: bool,
    state: std::sync::Mutex<LdPlayerConnectionState>,
}

#[cfg(windows)]
impl LdPlayerBackend {
    pub fn new(vm_index: u32, auto_start: bool) -> Self {
        Self {
            vm_index,
            auto_start,
            non_blocking_connect: false,
            state: std::sync::Mutex::new(LdPlayerConnectionState::Disconnected),
        }
    }

    pub fn new_for_monitor(vm_index: u32, auto_start: bool) -> Self {
        Self {
            vm_index,
            auto_start,
            non_blocking_connect: true,
            state: std::sync::Mutex::new(LdPlayerConnectionState::Disconnected),
        }
    }

    fn connect_backend_sync(
        vm_index: u32,
        auto_start: bool,
        timeout: Duration,
    ) -> Result<crate::adb::AdbBackend> {
        let serial = ensure_instance_ready(vm_index, auto_start, timeout)?;
        crate::adb::AdbBackend::new(serial)
    }

    fn restart_backend_sync(vm_index: u32, timeout: Duration) -> Result<crate::adb::AdbBackend> {
        let deadline = std::time::Instant::now() + timeout;
        let index = vm_index.to_string();
        let cli = find_cli()?;
        let tcp_endpoint = adb_tcp_endpoint(vm_index);

        let reboot_res = command::run_bounded(
            &cli.to_string_lossy(),
            &["reboot", "--index", &index],
            Duration::from_secs(30),
            16 * 1024,
            16 * 1024,
        );
        let used_native_reboot = reboot_res
            .as_ref()
            .is_ok_and(|out| out.output.success() || out.output.timed_out);
        if !used_native_reboot {
            let _ = stop_quiet(vm_index);
        } else {
            let _ = crate::adb::AdbBackend::disconnect(&tcp_endpoint);
            // Give LDPlayer a brief settle window so ensure_instance_ready does not grab
            // the dying pre-restart ADB socket during initial shutdown.
            std::thread::sleep(Duration::from_secs(5));
        }

        let remaining = remaining_timeout(deadline)
            .with_context(|| format!("Timed out restarting LDPlayer VM {vm_index}"))?;
        let serial = ensure_instance_ready(vm_index, true, remaining)?;
        crate::adb::AdbBackend::new(serial)
    }

    fn spawn_connect_worker(
        vm_index: u32,
        auto_start: bool,
        timeout: Duration,
    ) -> std::sync::mpsc::Receiver<Result<crate::adb::AdbBackend, String>> {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new()
            .name(format!("ldplayer-connect-vm-{vm_index}"))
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
            .name(format!("ldplayer-restart-vm-{vm_index}"))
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
            .map_err(|_| anyhow::anyhow!("LDPlayer device backend lock was poisoned"))?;

        if let LdPlayerConnectionState::Connecting {
            restarting,
            reopening,
            receiver,
        } = &*guard
        {
            let is_restarting = *restarting;
            let is_reopening = *reopening;
            match receiver.try_recv() {
                Ok(Ok(backend)) => {
                    *guard = LdPlayerConnectionState::Connected(backend.clone());
                    return Ok(backend);
                }
                Ok(Err(message)) => {
                    *guard = LdPlayerConnectionState::Disconnected;
                    bail!("{message}");
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    if is_restarting {
                        bail!(
                            "LDPlayer VM {} is restarting in the background...",
                            self.vm_index
                        );
                    }
                    if is_reopening {
                        bail!(
                            "LDPlayer VM {} connection lost; reopening/reconnecting in the background...",
                            self.vm_index
                        );
                    }
                    bail!(
                        "LDPlayer VM {} is starting/connecting in the background...",
                        self.vm_index
                    );
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    *guard = LdPlayerConnectionState::Disconnected;
                }
            }
        }

        if let LdPlayerConnectionState::Connected(backend) = &*guard {
            return Ok(backend.clone());
        }

        if self.non_blocking_connect {
            let rx = Self::spawn_connect_worker(self.vm_index, self.auto_start, timeout);
            *guard = LdPlayerConnectionState::Connecting {
                restarting: false,
                reopening: false,
                receiver: rx,
            };
            bail!(
                "LDPlayer VM {} is starting/connecting in the background...",
                self.vm_index
            );
        }

        let backend = Self::connect_backend_sync(self.vm_index, self.auto_start, timeout)?;
        *guard = LdPlayerConnectionState::Connected(backend.clone());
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

        if self.non_blocking_connect {
            if let Ok(mut guard) = self.state.lock() {
                let rx =
                    Self::spawn_connect_worker(self.vm_index, self.auto_start, STARTUP_TIMEOUT);
                *guard = LdPlayerConnectionState::Connecting {
                    restarting: false,
                    reopening: true,
                    receiver: rx,
                };
            }
            return first.context(format!(
                "LDPlayer VM {} connection lost; reopening/reconnecting in the background...",
                self.vm_index
            ));
        }

        let reconnected = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| anyhow::anyhow!("LDPlayer device backend lock was poisoned"))?;
            let fresh = Self::connect_backend_sync(
                self.vm_index,
                self.auto_start,
                Duration::from_secs(45),
            )
            .context(
                "LDPlayer ADB operation failed and the device could not be reconnected within 45 seconds",
            )?;
            *guard = LdPlayerConnectionState::Connected(fresh.clone());
            fresh
        };
        operation(&reconnected).context("LDPlayer ADB operation failed after reconnect")
    }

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
                    *guard = LdPlayerConnectionState::Disconnected;
                }
            }
        }
        result.context(
            "LDPlayer launch request failed. Its outcome may be uncertain; it was not automatically repeated.",
        )
    }
}

#[cfg(windows)]
impl crate::device::DeviceBackend for LdPlayerBackend {
    fn name(&self) -> &'static str {
        "LDPlayer / ADB"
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
            .map_err(|_| anyhow::anyhow!("LDPlayer device backend lock was poisoned"))?;
        if matches!(*guard, LdPlayerConnectionState::Connecting { .. }) {
            return Ok(false);
        }
        if !self.non_blocking_connect {
            let backend = Self::restart_backend_sync(self.vm_index, STARTUP_TIMEOUT)?;
            *guard = LdPlayerConnectionState::Connected(backend);
            return Ok(true);
        }
        let rx = Self::spawn_restart_worker(self.vm_index, STARTUP_TIMEOUT);
        *guard = LdPlayerConnectionState::Connecting {
            restarting: true,
            reopening: false,
            receiver: rx,
        };
        Ok(true)
    }
}

#[cfg(any(windows, test))]
const VM_LAUNCH_RETRY_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);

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
        &["launch", "--index", &index],
        remaining.min(Duration::from_secs(60)),
        16 * 1024,
        16 * 1024,
    )
    .with_context(|| format!("Could not request startup for LDPlayer VM {vm_index}"))?;

    if !launch.output.success() && !launch.output.timed_out {
        let detail = if !launch.output.stderr.trim().is_empty() {
            launch.output.stderr.trim()
        } else if !launch.output.stdout.trim().is_empty() {
            launch.output.stdout.trim()
        } else {
            "LDPlayer CLI rejected the startup request"
        };
        if launch.stdout_truncated || launch.stderr_truncated {
            bail!("Could not start LDPlayer VM {vm_index}: {detail} (CLI output was truncated)");
        }
        bail!("Could not start LDPlayer VM {vm_index}: {detail}");
    }
    Ok(())
}

#[cfg(windows)]
pub fn ensure_instance_ready(vm_index: u32, auto_start: bool, timeout: Duration) -> Result<String> {
    let deadline = std::time::Instant::now() + timeout;
    let initial = loop {
        let remaining = remaining_timeout(deadline).with_context(|| {
            format!(
                "Timed out waiting for LDPlayer VM {vm_index} to appear in the instance inventory"
            )
        })?;
        match instances_with_timeout(remaining.min(Duration::from_secs(15))) {
            Ok(instances) => {
                break instances
                    .into_iter()
                    .find(|instance| instance.vm_index == vm_index)
                    .with_context(|| format!("LDPlayer VM {vm_index} does not exist"))?;
            }
            Err(error) => {
                let remaining = remaining_timeout(deadline).with_context(|| {
                    format!(
                        "Timed out waiting for LDPlayer VM {vm_index} inventory; last error: {error:#}"
                    )
                })?;
                std::thread::sleep(remaining.min(Duration::from_secs(2)));
            }
        }
    };

    let mut last_launch_request: Option<std::time::Instant> = None;
    if !initial.player_started() {
        if !auto_start {
            bail!(
                "LDPlayer VM {vm_index} is stopped and automatic start is disabled for this account."
            );
        }
        request_vm_launch(vm_index, deadline)?;
        last_launch_request = Some(std::time::Instant::now());
    }

    let mut last_state = format!(
        "player={}, Android={}, pid={}",
        if initial.player_started() {
            "running"
        } else {
            "stopped"
        },
        if initial.android_started {
            "started"
        } else {
            "stopped"
        },
        initial.pid
    );
    loop {
        let remaining = remaining_timeout(deadline).with_context(|| {
            format!(
                "Timed out waiting for LDPlayer VM {vm_index}; last observed state: {last_state}"
            )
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
        let player_started = current.player_started();
        last_state = format!(
            "player={}, Android={}, pid={}",
            if player_started { "running" } else { "stopped" },
            if current.android_started {
                "started"
            } else {
                "stopped"
            },
            current.pid
        );

        let now = std::time::Instant::now();
        if !player_started {
            if !auto_start {
                bail!(
                    "LDPlayer VM {vm_index} is stopped and automatic start is disabled for this account."
                );
            }
            if should_request_vm_launch(player_started, last_launch_request, now) {
                let tcp = adb_tcp_endpoint(vm_index);
                let _ = crate::adb::AdbBackend::disconnect(&tcp);
                request_vm_launch(vm_index, deadline)?;
                last_launch_request = Some(std::time::Instant::now());
            }
        }

        let last_adb_error = if player_started && current.android_started {
            match resolve_adb_serial(vm_index)
                .and_then(|serial| crate::adb::AdbBackend::new(serial.clone()).map(|b| (serial, b)))
            {
                Ok((serial, backend)) => match backend.is_boot_completed() {
                    Ok(true) => return Ok(serial),
                    Ok(false) => "Android is still booting".to_owned(),
                    Err(error) => {
                        if serial.contains(':') {
                            let _ = crate::adb::AdbBackend::disconnect(&serial);
                        }
                        format!("{error:#}")
                    }
                },
                Err(error) => {
                    let tcp = adb_tcp_endpoint(vm_index);
                    let _ = crate::adb::AdbBackend::disconnect(&tcp);
                    format!("{error:#}")
                }
            }
        } else {
            "LDPlayer player or Android is not ready yet".to_owned()
        };

        let remaining = remaining_timeout(deadline).with_context(|| {
            format!(
                "Timed out waiting for LDPlayer VM {vm_index}: {last_adb_error}; last observed state: {last_state}"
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
        .context("LDPlayer startup deadline expired")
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
            if instance.player_started() {
                "running"
            } else {
                "stopped"
            },
            if instance.android_started {
                "ready"
            } else {
                "stopped"
            },
            instance.adb_endpoint().unwrap_or_else(|| "stopped".into())
        );
    }
    Ok(())
}

/// Start one explicitly selected LDPlayer VM and wait until Android is booted
/// and reachable over ADB.
#[cfg(windows)]
pub fn start(vm_index: u32) -> Result<()> {
    let serial = ensure_instance_ready(vm_index, true, STARTUP_TIMEOUT)?;
    println!("LDPlayer VM {vm_index} is ready at {serial}.");
    Ok(())
}

/// Shut down one explicitly selected LDPlayer VM and verify that it has stopped.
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
        .with_context(|| format!("LDPlayer VM {vm_index} does not exist"))?;
    if !initial.player_started() && !initial.android_started {
        if !quiet {
            println!("LDPlayer VM {vm_index} is already stopped.");
        }
        return Ok(());
    }

    let index = vm_index.to_string();
    run_cli_with_timeout(&["quit", "--index", &index], Duration::from_secs(30), quiet)
        .with_context(|| {
            format!("LDPlayer did not accept the shutdown request for VM {vm_index}")
        })?;

    let deadline = std::time::Instant::now() + Duration::from_secs(45);
    let mut last_state = format!(
        "player={}, Android={}",
        if initial.player_started() {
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
                "Timed out waiting for LDPlayer VM {vm_index} to stop; last observed state: {last_state}"
            )
        })?;
        let current = instances_with_timeout(remaining.min(Duration::from_secs(10)))?
            .into_iter()
            .find(|instance| instance.vm_index == vm_index)
            .with_context(|| {
                format!(
                    "LDPlayer VM {vm_index} disappeared during shutdown; last observed state: {last_state}"
                )
            })?;
        last_state = format!(
            "player={}, Android={}",
            if current.player_started() {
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
        if !current.player_started() && !current.android_started {
            if !quiet {
                println!("LDPlayer VM {vm_index} has stopped.");
            }
            return Ok(());
        }
        let remaining = remaining_timeout(deadline).with_context(|| {
            format!(
                "Timed out waiting for LDPlayer VM {vm_index} to stop; last observed state: {last_state}"
            )
        })?;
        std::thread::sleep(remaining.min(Duration::from_secs(2)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ldconsole_list2_running_stopped_and_comma_titles() {
        let output = "\
0,LDPlayer,852484,1115584,1,16060,12568,1600,900,240\r\n\
2,Farm, Alt 2,0,0,0,-1,-1,1280,720,240\r\n\
1,Alt 1,100,200,1,4200,4201,1280,720,240\r\n";

        let instances = parse_instances(output).unwrap();
        assert_eq!(instances.len(), 3);

        assert_eq!(instances[0].vm_index, 0);
        assert_eq!(instances[0].name, "LDPlayer");
        assert!(instances[0].player_started());
        assert!(instances[0].android_started);
        assert_eq!(instances[0].pid, 16060);
        assert_eq!(instances[0].vbox_pid, 12568);
        assert_eq!(instances[0].width, 1600);
        assert_eq!(instances[0].height, 900);
        assert_eq!(instances[0].dpi, 240);
        assert_eq!(
            instances[0].adb_endpoint().as_deref(),
            Some("emulator-5554")
        );

        assert_eq!(instances[1].vm_index, 1);
        assert_eq!(instances[1].name, "Alt 1");
        assert!(instances[1].player_started());
        assert_eq!(
            instances[1].adb_endpoint().as_deref(),
            Some("emulator-5556")
        );

        assert_eq!(instances[2].vm_index, 2);
        assert_eq!(instances[2].name, "Farm, Alt 2");
        assert!(!instances[2].player_started());
        assert!(!instances[2].android_started);
        assert_eq!(instances[2].pid, -1);
        assert_eq!(instances[2].adb_endpoint(), None);
    }

    #[test]
    fn parses_legacy_seven_column_list2_output() {
        let output = "0,LDPlayer,111,222,1,5000,5001\n";
        let instances = parse_instances(output).unwrap();
        assert_eq!(instances.len(), 1);
        assert_eq!(instances[0].vm_index, 0);
        assert_eq!(instances[0].name, "LDPlayer");
        assert!(instances[0].android_started);
        assert_eq!(instances[0].width, 0);
    }

    #[test]
    fn rejects_empty_or_unrecognizable_list2_output() {
        assert!(parse_instances("").is_err());
        assert!(parse_instances("error: ldconsole failed\n").is_err());
    }

    #[test]
    fn maps_ldplayer_vm_indexes_to_deterministic_adb_serials() {
        assert_eq!(adb_emulator_serial(0), "emulator-5554");
        assert_eq!(adb_tcp_endpoint(0), "127.0.0.1:5555");
        assert_eq!(adb_emulator_serial(1), "emulator-5556");
        assert_eq!(adb_tcp_endpoint(1), "127.0.0.1:5557");
        assert_eq!(adb_emulator_serial(5), "emulator-5564");
        assert_eq!(adb_tcp_endpoint(5), "127.0.0.1:5565");
    }

    #[test]
    fn reopens_stopped_vm_immediately_and_retries_after_thirty_seconds() {
        let now = std::time::Instant::now();
        assert!(!should_request_vm_launch(true, None, now));
        assert!(should_request_vm_launch(false, None, now));
        assert!(!should_request_vm_launch(
            false,
            Some(now),
            now + std::time::Duration::from_secs(29)
        ));
        assert!(should_request_vm_launch(
            false,
            Some(now),
            now + std::time::Duration::from_secs(30)
        ));
    }
}
