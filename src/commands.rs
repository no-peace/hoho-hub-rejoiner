#[cfg(any(windows, target_os = "android"))]
use crate::adb;
#[cfg(windows)]
use crate::cli::LoginCommands;
use crate::cli::{TargetCommands, VERSION};
#[cfg(not(windows))]
use crate::platform;
use crate::{
    config::{self, AppConfig},
    control,
    device::{DeviceBackend, LocalBackend},
    monitor,
    paths::AppPaths,
    ui,
};
#[cfg(windows)]
use crate::{ldplayer, login_state, mumu};
use anyhow::Result;
use std::io::IsTerminal;

pub(super) fn show_status(paths: &AppPaths, json: bool) -> Result<()> {
    let config = AppConfig::load(&paths.config_file).ok();
    let monitor_snapshot = std::fs::read(paths.data_dir.join("status.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    let monitor_active = control::is_monitor_active(paths);
    let monitor_state = if monitor_active {
        "running"
    } else {
        monitor_snapshot
            .as_ref()
            .and_then(|value| value.get("running"))
            .and_then(serde_json::Value::as_bool)
            .map(|running| {
                if running {
                    "stopped (last snapshot was running)"
                } else {
                    "stopped"
                }
            })
            .unwrap_or("no monitor snapshot")
    };
    let snapshot_targets = monitor_snapshot
        .as_ref()
        .and_then(|value| value.get("targets"))
        .and_then(serde_json::Value::as_array);
    let snapshot = serde_json::json!({
        "application": "Hoho Rejoiner", "version": VERSION, "monitor": monitor_state,
        "monitor_active": if cfg!(any(unix, windows)) { Some(monitor_active) } else { None::<bool> }, "last_monitor_snapshot": monitor_snapshot.clone(),
        "configuration": if config.is_some() { "valid" } else { "not_configured_or_invalid" },
        "targets": config.as_ref().map(|value| value.targets.iter().map(|target| serde_json::json!({
            "name": target.name, "package": target.package, "enabled": target.enabled
        })).collect::<Vec<_>>()).unwrap_or_default()
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&snapshot)?);
        return Ok(());
    }
    ui::header("Hoho Rejoiner", VERSION);
    println!("  Monitor        {monitor_state}");
    if monitor_active {
        if let Some(uptime) = monitor_snapshot
            .as_ref()
            .and_then(|value| value.get("uptime_seconds"))
            .and_then(serde_json::Value::as_u64)
        {
            println!("  Uptime         {}", format_uptime(uptime));
        }
    }
    match config {
        Some(value) => {
            ui::success(&format!(
                "Configuration valid · {} profile(s)",
                value.targets.len()
            ));
            for target in value.targets {
                let runtime = snapshot_targets.and_then(|items| {
                    items.iter().find(|item| {
                        item.get("package").and_then(serde_json::Value::as_str)
                            == Some(target.package.as_str())
                            && item.get("name").and_then(serde_json::Value::as_str)
                                == Some(target.name.as_str())
                    })
                });
                let state = runtime
                    .and_then(|item| item.get("state"))
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("not observed");
                let launches = runtime
                    .and_then(|item| item.get("launches_started"))
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0);
                println!(
                    "  {:<22} {} · {} · {} · launches: {}",
                    target.name,
                    target.package,
                    if target.enabled {
                        "enabled"
                    } else {
                        "disabled"
                    },
                    state,
                    launches
                );
                if let Some(error) = runtime
                    .and_then(|item| item.get("last_error"))
                    .and_then(serde_json::Value::as_str)
                    .filter(|value| !value.is_empty())
                {
                    println!("    ! {error}");
                }
            }
        }
        None => {
            ui::warning("No valid configuration found.");
            println!("  Run rejoiner setup to save game profiles.");
        }
    }
    println!();
    println!("  Start          rejoiner start");
    println!("  Diagnostics    rejoiner doctor");
    #[cfg(any(unix, windows))]
    println!("  Stop           Ctrl+C or rejoiner stop in another terminal session");
    #[cfg(not(any(unix, windows)))]
    println!("  Stop           Ctrl+C");
    Ok(())
}

pub(super) fn test_target(paths: &AppPaths, query: &str) -> Result<()> {
    let config = AppConfig::load(&paths.config_file)?;
    #[cfg(windows)]
    let mut config = config;
    let target_index = find_target_index(&config, query)?;
    #[cfg(windows)]
    if config.targets[target_index].mumu_vm_index.is_none()
        && config.targets[target_index].ldplayer_instance.is_none()
        && config.targets[target_index].adb_serial.is_none()
    {
        assign_default_mumu_instances(paths, &mut config)?;
    }
    let target = &config.targets[target_index];
    if !target.enabled {
        anyhow::bail!(
            "Profile '{}' is disabled. Enable it in your configuration first.",
            target.name
        );
    }
    let backend = build_backend(target)?;
    if !backend.is_package_installed(&target.package)? {
        anyhow::bail!("The configured Android package is not installed on the selected device.");
    }
    backend.launch(target)?;
    ui::success(&format!(
        "Android accepted the launch request for '{}'. This does not confirm a server join and is not counted by the monitor.",
        target.name
    ));
    Ok(())
}
#[cfg(windows)]
fn assign_default_mumu_instances(paths: &AppPaths, config: &mut AppConfig) -> Result<()> {
    let needs_assignment = config.targets.iter().any(|target| {
        target.enabled
            && target.mumu_vm_index.is_none()
            && target.ldplayer_instance.is_none()
            && target.adb_serial.is_none()
    });
    if !needs_assignment {
        return Ok(());
    }

    match mumu::instances() {
        Ok(instances) => {
            if assign_unbound_mumu_instances(&mut config.targets, &instances) {
                config.validate()?;
                config.save(&paths.config_file)?;
                if !crate::tui::is_interactive() {
                    ui::success("Default MuMu assignments saved to the account configuration.");
                }
            }
            Ok(())
        }
        Err(mumu_error) => {
            if let Ok(ld_instances) = ldplayer::instances() {
                if assign_unbound_ldplayer_instances(&mut config.targets, &ld_instances) {
                    config.validate()?;
                    config.save(&paths.config_file)?;
                    if !crate::tui::is_interactive() {
                        ui::success(
                            "Default LDPlayer assignments saved to the account configuration.",
                        );
                    }
                }
                return Ok(());
            }
            Err(mumu_error)
        }
    }
}

#[cfg(windows)]
fn assign_unbound_mumu_instances(
    targets: &mut [crate::config::TargetConfig],
    instances: &[mumu::MumuInstance],
) -> bool {
    use std::collections::HashSet;

    // Reserve every explicitly assigned VM first. Sort the inventory here as
    // well, so allocation remains deterministic even if MuMu changes its
    // response ordering.
    let mut assigned: HashSet<u32> = targets
        .iter()
        .filter_map(|target| target.mumu_vm_index)
        .collect();
    let mut available: Vec<&mumu::MumuInstance> = instances.iter().collect();
    available.sort_by_key(|instance| instance.vm_index);

    let mut changed = false;
    for target in targets.iter_mut().filter(|target| {
        target.enabled
            && target.mumu_vm_index.is_none()
            && target.ldplayer_instance.is_none()
            && target.adb_serial.is_none()
    }) {
        let Some(instance) = available
            .iter()
            .find(|instance| !assigned.contains(&instance.vm_index))
        else {
            break;
        };

        target.mumu_vm_index = Some(instance.vm_index);
        target.mumu_auto_start = true;
        assigned.insert(instance.vm_index);
        changed = true;
        if !crate::tui::is_interactive() {
            ui::info(&format!(
                "Default assignment: account '{}' → MuMu VM {} ({}).",
                target.name, instance.vm_index, instance.name
            ));
        }
    }

    changed
}

#[cfg(windows)]
fn assign_unbound_ldplayer_instances(
    targets: &mut [crate::config::TargetConfig],
    instances: &[ldplayer::LdPlayerInstance],
) -> bool {
    use std::collections::HashSet;

    let mut assigned: HashSet<u32> = targets
        .iter()
        .filter_map(|target| target.ldplayer_instance)
        .collect();
    let mut available: Vec<&ldplayer::LdPlayerInstance> = instances.iter().collect();
    available.sort_by_key(|instance| instance.vm_index);

    let mut changed = false;
    for target in targets.iter_mut().filter(|target| {
        target.enabled
            && target.mumu_vm_index.is_none()
            && target.ldplayer_instance.is_none()
            && target.adb_serial.is_none()
    }) {
        let Some(instance) = available
            .iter()
            .find(|instance| !assigned.contains(&instance.vm_index))
        else {
            break;
        };

        target.ldplayer_instance = Some(instance.vm_index);
        target.ldplayer_auto_start = true;
        assigned.insert(instance.vm_index);
        changed = true;
        if !crate::tui::is_interactive() {
            ui::info(&format!(
                "Default assignment: account '{}' → LDPlayer VM {} ({}).",
                target.name, instance.vm_index, instance.name
            ));
        }
    }

    changed
}

fn build_backend(target: &crate::config::TargetConfig) -> Result<Box<dyn DeviceBackend>> {
    build_backend_for_mode(target, false)
}

fn build_backend_for_mode(
    target: &crate::config::TargetConfig,
    for_monitor: bool,
) -> Result<Box<dyn DeviceBackend>> {
    #[cfg(windows)]
    {
        if let Some(vm_index) = target.mumu_vm_index {
            return Ok(Box::new(if for_monitor {
                mumu::MumuBackend::new_for_monitor(vm_index, target.mumu_auto_start)
            } else {
                mumu::MumuBackend::new(vm_index, target.mumu_auto_start)
            }));
        }
        if let Some(vm_index) = target.ldplayer_instance {
            return Ok(Box::new(if for_monitor {
                ldplayer::LdPlayerBackend::new_for_monitor(vm_index, target.ldplayer_auto_start)
            } else {
                ldplayer::LdPlayerBackend::new(vm_index, target.ldplayer_auto_start)
            }));
        }
        if let Some(serial) = &target.adb_serial {
            return Ok(Box::new(adb::AdbBackend::new(serial.clone())?));
        }
        anyhow::bail!(
            "Windows account '{}' has no device assignment. Assign a MuMu or LDPlayer VM in Manage Accounts, or run 'rejoiner target mumu ACCOUNT VM_INDEX' / 'rejoiner target ldplayer ACCOUNT VM_INDEX'.",
            target.name
        );
    }

    #[cfg(target_os = "android")]
    {
        if target.mumu_vm_index.is_some() {
            anyhow::bail!("MuMu host assignments are supported only by the Windows build.");
        }
        if target.ldplayer_instance.is_some() {
            anyhow::bail!("LDPlayer host assignments are supported only by the Windows build.");
        }
        if let Some(serial) = &target.adb_serial {
            match adb::AdbBackend::new(serial.clone()) {
                Ok(backend) => return Ok(Box::new(backend)),
                Err(error) => {
                    print_android_requirement_help(target);
                    return Err(error);
                }
            }
        }
        if for_monitor
            && platform::cross_process_visibility_restricted()
            && !platform::can_use_root_shell()
        {
            print_android_requirement_help(target);
            anyhow::bail!(
                "Non-root Android monitoring requirements are not met yet for '{}'. Follow the steps above and try again.",
                target.name
            );
        }
        Ok(Box::new(LocalBackend))
    }

    #[cfg(not(any(windows, target_os = "android")))]
    {
        let _ = (target, for_monitor);
        anyhow::bail!("Rejoiner supports Android/Termux and Windows/MuMuPlayer builds only.");
    }
}

#[cfg(target_os = "android")]
fn print_android_requirement_help(target: &crate::config::TargetConfig) {
    let adb_installed = adb::AdbBackend::is_available();
    let ready_adb_serials = if adb_installed {
        adb::AdbBackend::list_devices()
            .ok()
            .map(|devices| {
                devices
                    .into_iter()
                    .filter(|device| device.state == "device")
                    .map(|device| device.serial)
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let report = platform::NonRootRequirementReport {
        account_name: target.name.clone(),
        adb_installed,
        assigned_serial: target.adb_serial.clone(),
        ready_adb_serials,
        proc_restricted: platform::cross_process_visibility_restricted(),
    };
    if let Some(lines) = platform::non_root_remediation_steps(&report) {
        if !crate::tui::is_interactive() {
            println!();
            ui::header("Requirements Not Met (Non-Root Phone)", VERSION);
            for line in lines {
                println!("{line}");
            }
            println!();
        }
    }
}

pub(super) fn show_logs(paths: &AppPaths, requested_lines: usize) -> Result<()> {
    let path = paths.log_dir.join("rejoiner.log");
    let backup = paths.log_dir.join("rejoiner.log.1");
    if !path.exists() && !backup.exists() {
        ui::info("No monitor log has been written yet.");
        return Ok(());
    }
    let mut content = String::new();
    if backup.exists() {
        content.push_str(&std::fs::read_to_string(&backup)?);
    }
    if path.exists() {
        content.push_str(&std::fs::read_to_string(&path)?);
    }
    let lines: Vec<&str> = content.lines().collect();
    let count = requested_lines.clamp(1, 5000);
    for line in lines
        .iter()
        .rev()
        .take(count)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        println!("{line}");
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn manage_login_status(paths: &AppPaths, command: LoginCommands) -> Result<()> {
    let config = AppConfig::load(&paths.config_file)?;
    match command {
        LoginCommands::Status { account } => {
            let index = find_target_index(&config, &account)?;
            let target = &config.targets[index];
            let backend: Box<dyn DeviceBackend> = if let Some(vm_index) = target.mumu_vm_index {
                // Inspection must never start an emulator as a side effect.
                Box::new(mumu::MumuBackend::new(vm_index, false))
            } else if let Some(vm_index) = target.ldplayer_instance {
                Box::new(ldplayer::LdPlayerBackend::new(vm_index, false))
            } else if let Some(serial) = &target.adb_serial {
                Box::new(adb::AdbBackend::new(serial.clone())?)
            } else {
                anyhow::bail!(
                    "Account '{}' has no Windows ADB, MuMu, or LDPlayer assignment.",
                    target.name
                );
            };

            if !backend.is_package_installed(&target.package)? {
                anyhow::bail!(
                    "Package '{}' is not installed on the assigned device.",
                    target.package
                );
            }

            let process_running = backend.is_process_running(&target.package)?;
            let foreground = backend.foreground_package()?;
            let probe = if process_running {
                backend.session_probe(&target.package)?
            } else {
                crate::device::SessionProbe {
                    state: login_state::LoginState::Unknown,
                    detected_place_id: None,
                    detected_game_name: None,
                    foreground_label: crate::roblox_logcat::classify_foreground_label(
                        foreground.as_deref(),
                        &target.package,
                    ),
                    foreground_package: foreground.clone(),
                }
            };
            let state = probe.state;
            let live_game_display = match (&probe.detected_game_name, &probe.detected_place_id) {
                (Some(name), Some(pid)) => Some(format!("{name} (Place ID {pid})")),
                (Some(name), None) => Some(name.clone()),
                (None, Some(pid)) => Some(format!("Place {pid}")),
                (None, None) => None,
            };
            let experience_state = if !process_running {
                probe
                    .foreground_label
                    .clone()
                    .unwrap_or_else(|| "Home".to_owned())
            } else {
                match state {
                    login_state::LoginState::ExperienceDisconnected => {
                        "Disconnected (explicit Roblox disconnect UI)".to_owned()
                    }
                    login_state::LoginState::ExperienceKicked => {
                        "Kicked from this experience".to_owned()
                    }
                    login_state::LoginState::ExperienceBanned => {
                        "Banned from this experience".to_owned()
                    }
                    login_state::LoginState::ExperienceActive => live_game_display
                        .clone()
                        .unwrap_or_else(|| "Inside experience (engine verified)".to_owned()),
                    login_state::LoginState::HomeScreen => "Roblox (Home)".to_owned(),
                    login_state::LoginState::Backgrounded => probe
                        .foreground_label
                        .clone()
                        .unwrap_or_else(|| "Home (backgrounded)".to_owned()),
                    login_state::LoginState::LoggedOut => {
                        "Not in experience (login required)".to_owned()
                    }
                    login_state::LoginState::ChallengeRequired => {
                        "Blocked by verification challenge".to_owned()
                    }
                    login_state::LoginState::NetworkError => "Network error UI detected".to_owned(),
                    login_state::LoginState::Loading => match &probe.detected_game_name {
                        Some(name) => format!("Joining {name}..."),
                        None => match &probe.detected_place_id {
                            Some(pid) => format!("Joining Place {pid}..."),
                            None => "Roblox".to_owned(),
                        },
                    },
                    login_state::LoginState::LikelyLoggedIn => "Roblox".to_owned(),
                    login_state::LoginState::Unknown => "Roblox".to_owned(),
                }
            };
            println!("Account         : {}", target.name);
            println!("Device          : {}", backend.name());
            println!(
                "Process         : {}",
                if process_running { "running" } else { "absent" }
            );
            println!(
                "Foreground      : {}",
                foreground.as_deref().unwrap_or("Unknown")
            );
            println!("Screen state    : {}", state.label());
            println!("Experience state: {experience_state}");
            if let Some(detected) = live_game_display {
                println!("Detected game   : {detected}");
            }
            if !process_running {
                ui::warning("Roblox process is not running on the assigned device.");
            } else {
                match state {
                    login_state::LoginState::LikelyLoggedIn => ui::warning(
                        "This is a UI-based indication only. It does not prove a Roblox server session.",
                    ),
                    login_state::LoginState::Unknown => ui::warning(
                        "No reliable login or experience indicators were available on this screen. Unknown does not mean logged out.",
                    ),
                    login_state::LoginState::ChallengeRequired => ui::warning(
                        "Complete the Roblox verification challenge manually.",
                    ),
                    login_state::LoginState::ExperienceDisconnected => ui::warning(
                        "An explicit Roblox experience-disconnect message was detected. This result is read-only and has not triggered recovery.",
                    ),
                    login_state::LoginState::ExperienceActive => ui::success(
                        "Roblox engine logs confirm an active live experience session.",
                    ),
                    login_state::LoginState::HomeScreen => ui::warning(
                        "Roblox appears to be sitting on the Home/Charts screen instead of inside an experience.",
                    ),
                    login_state::LoginState::Backgrounded => ui::warning(
                        "Roblox process is running in the background with no active window (likely crashed to launcher).",
                    ),
                    _ => {}
                }
            }
            Ok(())
        }
    }
}

pub(super) fn manage_target(paths: &AppPaths, command: TargetCommands) -> Result<()> {
    match command {
        TargetCommands::Add => config::run_add_target(paths),
        TargetCommands::List => {
            let config = AppConfig::load(&paths.config_file)?;
            println!(
                "{:<22} {:<36} {:<30} {:<20} STATE",
                "ACCOUNT", "PACKAGE", "DESTINATION", "DEVICE"
            );
            for target in config.targets {
                let destination = profile_destination_summary(&target);
                let device = target
                    .mumu_vm_index
                    .map(|index| format!("MuMu VM {index}"))
                    .or_else(|| {
                        target
                            .ldplayer_instance
                            .map(|index| format!("LDPlayer VM {index}"))
                    })
                    .or_else(|| {
                        target
                            .adb_serial
                            .as_ref()
                            .map(|serial| format!("ADB {serial}"))
                    })
                    .unwrap_or_else(|| "local Android".into());
                println!(
                    "{:<22} {:<36} {} · {} · {}",
                    target.name,
                    target.package,
                    destination,
                    device,
                    if target.enabled {
                        "enabled"
                    } else {
                        "disabled"
                    }
                );
            }
            Ok(())
        }
        TargetCommands::Remove { name } => {
            let mut config = AppConfig::load(&paths.config_file)?;
            let index = find_target_index(&config, &name)?;
            let label = config.targets[index].name.clone();
            if prompt_confirmation(&format!("Type REMOVE to delete target '{label}': "))?
                != "REMOVE"
            {
                ui::info("Target removal cancelled.");
                return Ok(());
            }
            config.targets.remove(index);
            if config.targets.is_empty() {
                std::fs::remove_file(&paths.config_file)?;
                ui::success("Removed the final target and cleared the configuration. Run rejoiner setup to add targets again.");
                return Ok(());
            }
            if !config.targets.iter().any(|target| target.enabled) {
                config.targets[0].enabled = true;
                ui::info(&format!(
                    "Enabled remaining profile '{}' so configuration stays valid.",
                    config.targets[0].name
                ));
            }
            config.validate()?;
            config.save(&paths.config_file)?;
            ui::success(&format!("Removed profile '{label}'."));
            Ok(())
        }
        TargetCommands::Enable { name } => set_target_enabled(paths, &name, true),
        TargetCommands::Disable { name } => set_target_enabled(paths, &name, false),
        TargetCommands::Device { name, serial } => {
            set_target_device(paths, &name, serial.as_deref())
        }
        #[cfg(windows)]
        TargetCommands::Mumu { name, vm_index } => set_target_mumu(paths, &name, vm_index),
        #[cfg(windows)]
        TargetCommands::Ldplayer { name, vm_index } => {
            let parsed = match vm_index.as_deref().map(str::trim) {
                None | Some("") => None,
                Some(raw) if raw.eq_ignore_ascii_case("clear") || raw.eq_ignore_ascii_case("none") => {
                    None
                }
                Some(raw) => Some(raw.parse::<u32>().map_err(|_| {
                    anyhow::anyhow!(
                        "Invalid LDPlayer VM index '{raw}'. Pass a non-negative integer (e.g. 0) or 'clear'."
                    )
                })?),
            };
            set_target_ldplayer(paths, &name, parsed)
        }
    }
}

fn validate_all_profiles(config: &AppConfig) -> Result<()> {
    let enabled = config.targets.iter().filter(|target| target.enabled);
    if cfg!(windows) {
        let mut assigned_device_packages = std::collections::HashSet::new();
        for target in enabled {
            let device = if let Some(vm_index) = target.mumu_vm_index {
                format!("mumu:{vm_index}")
            } else if let Some(vm_index) = target.ldplayer_instance {
                format!("ldplayer:{vm_index}")
            } else if let Some(serial) = &target.adb_serial {
                format!("adb:{}", serial.to_ascii_lowercase())
            } else {
                anyhow::bail!(
                    "Windows account '{}' has no device assignment. Assign a MuMu or LDPlayer VM with 'rejoiner target mumu ACCOUNT VM_INDEX' or 'rejoiner target ldplayer ACCOUNT VM_INDEX'.",
                    target.name
                );
            };
            let key = (device, target.package.to_ascii_lowercase());
            if !assigned_device_packages.insert(key) {
                anyhow::bail!(
                    "'rejoiner start --all' cannot monitor multiple accounts that use the same Roblox package ('{}') on the same emulator VM or ADB device. Use a cloned package name or a different VM/device.",
                    target.package
                );
            }
        }
        return Ok(());
    }

    let mut device_packages = std::collections::HashSet::new();
    for target in enabled {
        let key = (
            target
                .adb_serial
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase(),
            target.package.to_ascii_lowercase(),
        );
        if !device_packages.insert(key) {
            anyhow::bail!("'rejoiner start --all' cannot monitor multiple accounts that use the same Roblox app package on the same Android device. Select one account, use separate ADB devices, or run separate Roblox installations.");
        }
    }
    Ok(())
}

fn find_target_index(config: &AppConfig, query: &str) -> Result<usize> {
    if let Some(index) = config
        .targets
        .iter()
        .position(|target| target.name.eq_ignore_ascii_case(query))
    {
        return Ok(index);
    }
    let mut matches = config
        .targets
        .iter()
        .enumerate()
        .filter(|(_, target)| target.package.eq_ignore_ascii_case(query));
    let Some((index, _)) = matches.next() else {
        anyhow::bail!(
            "No saved profile matches '{query}'. Run 'rejoiner target list' to see profile names."
        );
    };
    if matches.next().is_some() {
        anyhow::bail!(
            "More than one saved profile uses package '{query}'. Use a unique profile name instead."
        );
    }
    Ok(index)
}

fn prompt_confirmation(label: &str) -> Result<String> {
    use std::io::Write;
    print!("{label}");
    std::io::stdout().flush()?;
    let mut value = String::new();
    std::io::stdin().read_line(&mut value)?;
    Ok(value.trim().to_owned())
}

fn set_target_enabled(paths: &AppPaths, name: &str, enabled: bool) -> Result<()> {
    let mut config = AppConfig::load(&paths.config_file)?;
    let index = find_target_index(&config, name)?;
    config.targets[index].enabled = enabled;
    let label = config.targets[index].name.clone();
    config.validate()?;
    config.save(&paths.config_file)?;
    ui::success(&format!(
        "Profile '{}' {}.",
        label,
        if enabled { "enabled" } else { "disabled" }
    ));
    Ok(())
}

fn set_target_device(paths: &AppPaths, name: &str, serial: Option<&str>) -> Result<()> {
    if serial.is_some_and(|value| {
        value.is_empty()
            || value.len() > 256
            || value.starts_with('-')
            || value.chars().any(|c| c.is_whitespace() || c.is_control())
    }) {
        anyhow::bail!("ADB serial is invalid.");
    }
    let mut config = AppConfig::load(&paths.config_file)?;
    let index = find_target_index(&config, name)?;
    config.targets[index].adb_serial = serial.map(str::to_owned);
    if serial.is_some() {
        config.targets[index].mumu_vm_index = None;
        config.targets[index].ldplayer_instance = None;
    }
    let label = config.targets[index].name.clone();
    config.validate()?;
    config.save(&paths.config_file)?;
    match serial {
        Some(value) => ui::success(&format!(
            "Profile '{label}' now uses ADB / Wireless Debugging device {value}."
        )),
        None => {
            #[cfg(windows)]
            ui::success(&format!(
                "Cleared ADB device assignment for profile '{label}'."
            ));
            #[cfg(not(windows))]
            ui::success(&format!("Profile '{label}' now uses local Android mode."));
        }
    }
    Ok(())
}
#[cfg(windows)]
fn set_target_mumu(paths: &AppPaths, name: &str, vm_index: Option<u32>) -> Result<()> {
    let mut config = AppConfig::load(&paths.config_file)?;
    let index = find_target_index(&config, name)?;
    if let Some(vm_index) = vm_index {
        let package = config.targets[index].package.to_ascii_lowercase();
        if config
            .targets
            .iter()
            .enumerate()
            .any(|(other_index, target)| {
                other_index != index
                    && target.mumu_vm_index == Some(vm_index)
                    && target.package.to_ascii_lowercase() == package
            })
        {
            anyhow::bail!(
                "MuMu VM {vm_index} already has an account using package '{}'. Use a cloned package name or a different MuMu VM.",
                config.targets[index].package
            );
        }
        config.targets[index].adb_serial = None;
        config.targets[index].ldplayer_instance = None;
        config.targets[index].mumu_vm_index = Some(vm_index);
        config.targets[index].mumu_auto_start = true;
    } else {
        config.targets[index].mumu_vm_index = None;
    }
    let label = config.targets[index].name.clone();
    config.validate()?;
    config.save(&paths.config_file)?;
    match vm_index {
        Some(value) => ui::success(&format!(
            "Account '{label}' is assigned to MuMu VM {value}."
        )),
        None => ui::success(&format!(
            "Cleared the MuMu VM assignment for account '{label}'."
        )),
    }
    Ok(())
}

#[cfg(windows)]
fn set_target_ldplayer(paths: &AppPaths, name: &str, vm_index: Option<u32>) -> Result<()> {
    let mut config = AppConfig::load(&paths.config_file)?;
    let index = find_target_index(&config, name)?;
    if let Some(vm_index) = vm_index {
        let package = config.targets[index].package.to_ascii_lowercase();
        if config
            .targets
            .iter()
            .enumerate()
            .any(|(other_index, target)| {
                other_index != index
                    && target.ldplayer_instance == Some(vm_index)
                    && target.package.to_ascii_lowercase() == package
            })
        {
            anyhow::bail!(
                "LDPlayer VM {vm_index} already has an account using package '{}'. Use a cloned package name or a different LDPlayer VM.",
                config.targets[index].package
            );
        }
        config.targets[index].adb_serial = None;
        config.targets[index].mumu_vm_index = None;
        config.targets[index].ldplayer_instance = Some(vm_index);
        config.targets[index].ldplayer_auto_start = true;
    } else {
        config.targets[index].ldplayer_instance = None;
    }
    let label = config.targets[index].name.clone();
    config.validate()?;
    config.save(&paths.config_file)?;
    match vm_index {
        Some(value) => ui::success(&format!(
            "Account '{label}' is assigned to LDPlayer VM {value}."
        )),
        None => ui::success(&format!(
            "Cleared the LDPlayer VM assignment for account '{label}'."
        )),
    }
    Ok(())
}

pub(super) fn validate_config(paths: &AppPaths) -> Result<()> {
    let config = AppConfig::load(&paths.config_file)?;
    config.validate()?;
    ui::success(&format!(
        "Configuration is valid ({} target(s)).",
        config.targets.len()
    ));
    Ok(())
}

fn profile_destination_summary(target: &crate::config::TargetConfig) -> String {
    if !target.private_link.is_empty() {
        "private link configured".into()
    } else if !target.access_code.is_empty() || !target.job_id.is_empty() {
        if target.place_id.is_empty() {
            "private server details configured".into()
        } else {
            format!(
                "private server details configured · Place ID {}",
                target.place_id
            )
        }
    } else if !target.place_id.is_empty() {
        format!("Place ID {}", target.place_id)
    } else {
        "destination not configured".into()
    }
}

pub(super) fn show_config(paths: &AppPaths) -> Result<()> {
    let config = AppConfig::load(&paths.config_file)?;
    println!("Hoho Rejoiner configuration");
    println!("Schema version             {}", config.schema_version);
    println!("Detection strictness       {}", config.global.strictness);
    println!(
        "Healthy polling            {:.2}s",
        config.global.healthy_poll_seconds
    );
    println!(
        "Suspect polling            {:.2}s",
        config.global.suspect_poll_seconds
    );
    println!(
        "Launch verification        {}s",
        config.global.loading_timeout_seconds
    );
    println!(
        "Recovery cooldown          {}s",
        config.global.recovery_cooldown_seconds
    );
    println!(
        "Error-screen OCR interval  {}s",
        config.global.ocr_probe_interval_seconds
    );
    println!(
        "Disconnect confirmations   {}",
        config.global.disconnect_confirmations
    );
    println!(
        "Multi-VM launch stagger    {}s",
        config.global.launch_stagger_seconds
    );
    println!("OCR engine                 {}", config.global.ocr_engine);
    println!("OCR scan region            {}", config.global.ocr_region);
    println!(
        "Maximum backoff            {}s",
        config.global.max_backoff_seconds
    );
    println!(
        "Maximum consecutive fails  {}",
        config.global.max_consecutive_failures
    );
    println!(
        "Backoff multiplier         {:.2}",
        config.global.backoff_multiplier
    );
    println!(
        "Discord notifications      {}",
        if config.global.webhook_url.is_empty() {
            "disabled"
        } else {
            "configured"
        }
    );
    println!("Accounts                   {}", config.targets.len());
    for target in config.targets {
        println!(
            "  - {} · {} · {} · game: {}",
            target.name,
            target.package,
            if target.enabled {
                "enabled"
            } else {
                "disabled"
            },
            target.game
        );
        println!(
            "      Destination: {}",
            profile_destination_summary(&target)
        );
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn configure_speed(
    paths: &AppPaths,
    preset: Option<&str>,
    strictness: Option<&str>,
    healthy_poll: Option<f64>,
    suspect_poll: Option<f64>,
    ocr_interval: Option<u64>,
    confirmations: Option<u32>,
    cooldown: Option<u64>,
    loading_timeout: Option<u64>,
) -> Result<()> {
    let mut config = AppConfig::load(&paths.config_file)?;
    let mut changed = false;

    if let Some(preset_name) = preset {
        config
            .global
            .apply_speed_preset(preset_name)
            .map_err(anyhow::Error::msg)?;
        changed = true;
    }
    if let Some(value) = strictness {
        config.global.strictness = value.trim().to_ascii_lowercase();
        changed = true;
    }
    if let Some(value) = healthy_poll {
        config.global.healthy_poll_seconds = value;
        changed = true;
    }
    if let Some(value) = suspect_poll {
        config.global.suspect_poll_seconds = value;
        changed = true;
    }
    if let Some(value) = ocr_interval {
        config.global.ocr_probe_interval_seconds = value;
        changed = true;
    }
    if let Some(value) = confirmations {
        config.global.disconnect_confirmations = value;
        changed = true;
    }
    if let Some(value) = cooldown {
        config.global.recovery_cooldown_seconds = value;
        changed = true;
    }
    if let Some(value) = loading_timeout {
        config.global.loading_timeout_seconds = value;
        changed = true;
    }

    if !changed {
        ui::info("Current speed & timing settings:");
        println!("  Strictness                 {}", config.global.strictness);
        println!(
            "  Healthy poll               {:.2}s",
            config.global.healthy_poll_seconds
        );
        println!(
            "  Suspect poll               {:.2}s",
            config.global.suspect_poll_seconds
        );
        println!(
            "  Error-screen OCR interval  {}s",
            config.global.ocr_probe_interval_seconds
        );
        println!(
            "  Disconnect confirmations   {}",
            config.global.disconnect_confirmations
        );
        println!(
            "  Recovery cooldown          {}s",
            config.global.recovery_cooldown_seconds
        );
        println!(
            "  Launch timeout             {}s",
            config.global.loading_timeout_seconds
        );
        println!();
        println!("Use 'rejoiner config speed fast', 'rejoiner config speed balanced', or 'rejoiner config speed conservative',");
        println!("or pass flags such as --ocr-interval 6 --confirmations 1 --cooldown 5 --healthy-poll 0.8.");
        return Ok(());
    }

    config.validate()?;
    config.save(&paths.config_file)?;
    ui::success(&format!(
        "Speed settings saved · strictness={} · poll={}s/{}s · OCR={}s · confirmations={} · cooldown={}s · timeout={}s",
        config.global.strictness,
        config.global.healthy_poll_seconds,
        config.global.suspect_poll_seconds,
        config.global.ocr_probe_interval_seconds,
        config.global.disconnect_confirmations,
        config.global.recovery_cooldown_seconds,
        config.global.loading_timeout_seconds,
    ));
    Ok(())
}

pub(super) fn configure_ocr(
    paths: &AppPaths,
    engine: Option<&str>,
    region: Option<&str>,
    #[cfg(windows)] install_fallback: bool,
) -> Result<()> {
    #[cfg(windows)]
    if install_fallback {
        ui::info(
            "Installing local Tesseract OCR fallback via winget (UB-Mannheim.TesseractOCR)...",
        );
        let installed = crate::ocr::install_windows_tesseract_fallback()?;
        ui::success(&format!(
            "Tesseract OCR fallback ready at {}",
            installed.display()
        ));
    }

    let mut config = AppConfig::load(&paths.config_file)?;
    let mut changed = false;

    if let Some(value) = engine {
        config.global.ocr_engine = value.trim().to_ascii_lowercase();
        changed = true;
    }
    if let Some(value) = region {
        let normalized = value.trim().to_ascii_lowercase();
        config.global.ocr_region = if normalized == "modal" || normalized == "modal-only" {
            "center".into()
        } else {
            normalized
        };
        changed = true;
    }

    if !changed {
        let active_engine = crate::ocr::OcrEngineMode::from_config(&config.global.ocr_engine);
        let ready = crate::ocr::is_available_for(active_engine);
        ui::info("Current disconnect-screen OCR settings:");
        println!("  OCR engine      {}", config.global.ocr_engine);
        println!("  OCR region      {}", config.global.ocr_region);
        println!(
            "  Status          {}",
            if active_engine == crate::ocr::OcrEngineMode::Off {
                "disabled (crash-only mode)"
            } else if ready {
                "ready"
            } else {
                "unavailable"
            }
        );
        println!();
        println!("Examples:");
        println!("  rejoiner config ocr --engine auto --region center");
        println!("  rejoiner config ocr --engine off");
        #[cfg(windows)]
        println!("  rejoiner config ocr --install-fallback");
        return Ok(());
    }

    config.validate()?;
    config.save(&paths.config_file)?;
    ui::success(&format!(
        "OCR settings saved · engine={} · region={}",
        config.global.ocr_engine, config.global.ocr_region
    ));
    Ok(())
}

pub(super) fn start_monitor(
    paths: &AppPaths,
    requested_target: Option<&str>,
    all: bool,
) -> Result<()> {
    if let Some(outcome) = start_monitor_outcome(paths, requested_target, all)? {
        if crate::tui::is_interactive() {
            let summary = format!(
                "Monitoring stopped · Uptime {} · Confirmed cold starts: {}",
                monitor::format_monitor_uptime(outcome.uptime_secs),
                outcome.total_launches
            );
            crate::tui::print_goodbye(Some(&summary));
        }
    }
    Ok(())
}

pub(super) fn start_monitor_outcome(
    paths: &AppPaths,
    requested_target: Option<&str>,
    all: bool,
) -> Result<Option<monitor::MonitorOutcome>> {
    let mut config = AppConfig::load(&paths.config_file)?;
    config.validate()?;
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut selected = if let Some(query) = requested_target {
        let target = &config.targets[find_target_index(&config, query)?];
        if !target.enabled {
            anyhow::bail!(
                "Account '{}' is disabled. Enable it with 'rejoiner target enable'.",
                target.name
            );
        }
        Some(target.clone())
    } else if all {
        None
    } else {
        match select_profile(&config)? {
            ProfileSelection::Target(target) => Some(*target),
            ProfileSelection::All => None,
            ProfileSelection::Cancel => return Ok(None),
        }
    };

    #[cfg(windows)]
    {
        let needs_mumu_default = match &selected {
            Some(target) => {
                target.mumu_vm_index.is_none()
                    && target.ldplayer_instance.is_none()
                    && target.adb_serial.is_none()
            }
            None => config.targets.iter().any(|target| {
                target.enabled
                    && target.mumu_vm_index.is_none()
                    && target.ldplayer_instance.is_none()
                    && target.adb_serial.is_none()
            }),
        };
        if needs_mumu_default {
            assign_default_mumu_instances(paths, &mut config)?;
            if let Some(target) = &selected {
                if let Some(updated) = config
                    .targets
                    .iter()
                    .find(|item| item.name.eq_ignore_ascii_case(&target.name))
                {
                    selected = Some(updated.clone());
                }
            }
        }
    }

    if selected.is_none() {
        validate_all_profiles(&config)?;
    }

    if let Some(target) = &selected {
        config.targets = vec![target.clone()];
    }

    // Resolve one backend per account. On Windows each account is isolated to
    // its assigned MuMu VM; on Android the local backend is shared in behavior
    // but independently instantiated for each account runtime.
    let mut backends: Vec<Box<dyn DeviceBackend>> = Vec::with_capacity(config.targets.len());
    for target in &config.targets {
        let backend: Box<dyn DeviceBackend> = if target.enabled {
            build_backend_for_mode(target, true)?
        } else {
            Box::new(LocalBackend)
        };
        backends.push(backend);
    }

    let outcome = monitor::run(config, paths, selected, backends)?;
    Ok(Some(outcome))
}
enum ProfileSelection {
    Target(Box<crate::config::TargetConfig>),
    All,
    Cancel,
}

fn select_profile(config: &AppConfig) -> Result<ProfileSelection> {
    if !std::io::stdin().is_terminal() {
        anyhow::bail!("The account picker needs an interactive terminal. Use 'rejoiner start --target NAME' or 'rejoiner start --all'.");
    }

    let enabled_count = config
        .targets
        .iter()
        .filter(|target| target.enabled)
        .count();
    let mut banner: Option<(ui::Tone, String)> = None;

    loop {
        let mut spec = crate::tui::MenuSpec::new("START MONITORING", env!("CARGO_PKG_VERSION"))
            .subtitle("Select an account or launch all enabled profiles")
            .chip(
                format!("{enabled_count}/{} ON", config.targets.len()),
                if enabled_count > 0 {
                    ui::Tone::Green
                } else {
                    ui::Tone::Amber
                },
            )
            .banner(banner.take())
            .footer("↑↓ Select · Enter Launch · A Start All · Esc Cancel");

        if enabled_count > 1 {
            spec = spec.item(
                crate::tui::MenuItem::new(format!("Start ALL enabled accounts ({enabled_count})"))
                    .hotkey('a')
                    .badge("BULK", ui::Tone::Cyan)
                    .detail("Monitor every enabled profile in parallel with live HUD dashboard"),
            );
        }

        let offset = usize::from(enabled_count > 1);
        for (index, target) in config.targets.iter().enumerate() {
            let device_badge = if let Some(vm) = target.mumu_vm_index {
                format!("VM {vm}")
            } else if let Some(vm) = target.ldplayer_instance {
                format!("LD {vm}")
            } else if target.adb_serial.is_some() {
                "ADB".to_owned()
            } else if target.enabled {
                "ON".to_owned()
            } else {
                "OFF".to_owned()
            };
            let badge_tone = if !target.enabled {
                ui::Tone::Red
            } else if target.mumu_vm_index.is_some()
                || target.ldplayer_instance.is_some()
                || target.adb_serial.is_some()
            {
                ui::Tone::Green
            } else {
                ui::Tone::Cyan
            };
            let game_label = if target.game.is_empty() {
                "Custom".to_owned()
            } else {
                target.game.clone()
            };
            let detail = format!(
                "{} · {} · {}",
                game_label,
                profile_destination_summary(target),
                target.package
            );
            let mut item = crate::tui::MenuItem::new(&target.name)
                .badge(device_badge, badge_tone)
                .detail(detail);
            if index < 9 {
                if let Some(digit) = char::from_digit((index + 1) as u32, 10) {
                    item = item.hotkey(digit);
                }
            }
            spec = spec.item(item);
        }

        if enabled_count <= 1 {
            spec = spec.item(
                crate::tui::MenuItem::new(format!("Start all enabled profiles ({enabled_count})"))
                    .hotkey('a')
                    .badge("ALL", ui::Tone::Cyan)
                    .disabled(enabled_count == 0)
                    .detail("Launch all enabled profiles"),
            );
        }

        spec = spec.item(
            crate::tui::MenuItem::new("Cancel")
                .hotkey('0')
                .detail("Return without starting monitor"),
        );

        let Some(choice) = crate::tui::select(&spec)? else {
            if !crate::tui::is_interactive() {
                ui::info("Start cancelled.");
            }
            return Ok(ProfileSelection::Cancel);
        };

        let is_bulk = if enabled_count > 1 {
            choice == 0
        } else {
            choice == config.targets.len()
        };
        let is_cancel = choice == spec.items.len().saturating_sub(1);

        if is_cancel {
            if !crate::tui::is_interactive() {
                ui::info("Start cancelled.");
            }
            return Ok(ProfileSelection::Cancel);
        }
        if is_bulk {
            if enabled_count == 0 {
                banner = Some((
                    ui::Tone::Amber,
                    "There are no enabled profiles to monitor.".into(),
                ));
                continue;
            }
            validate_all_profiles(config)?;
            if !crate::tui::is_interactive() {
                ui::success(&format!(
                    "Bulk monitoring selected: {enabled_count} enabled profile(s)."
                ));
            }
            return Ok(ProfileSelection::All);
        }

        let target_idx = choice.saturating_sub(offset);
        if let Some(target) = config.targets.get(target_idx) {
            if !target.enabled {
                banner = Some((
                    ui::Tone::Amber,
                    format!(
                        "'{}' is disabled. Enable it in Manage Accounts first.",
                        target.name
                    ),
                ));
                continue;
            }
            if !crate::tui::is_interactive() {
                ui::success(&format!("Selected '{}' · {}", target.name, target.package));
            }
            return Ok(ProfileSelection::Target(Box::new(target.clone())));
        }
    }
}

fn restart_has_interactive_terminal() -> bool {
    restart_has_interactive_terminal_for(
        std::io::stdin().is_terminal(),
        std::io::stdout().is_terminal(),
    )
}

fn restart_has_interactive_terminal_for(stdin_is_terminal: bool, stdout_is_terminal: bool) -> bool {
    stdin_is_terminal && stdout_is_terminal
}

pub(super) fn restart_monitor(paths: &AppPaths) -> Result<()> {
    #[cfg(not(windows))]
    if !platform::is_termux() {
        anyhow::bail!("Hoho Rejoiner must be restarted inside Termux on Android.");
    }
    // Do not stop a healthy monitor until we know the replacement can be
    // selected. In a non-interactive shell the profile picker cannot run.
    if !restart_has_interactive_terminal() {
        anyhow::bail!(
            "Restart needs an interactive terminal for the account picker. The existing monitor was left running. Use 'rejoiner stop' and then 'rejoiner start --target NAME' or 'rejoiner start --all' from a non-interactive shell."
        );
    }
    if control::is_monitor_active(paths) {
        control::request_stop(paths)?;
        for _ in 0..250 {
            if !control::is_monitor_active(paths) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if control::is_monitor_active(paths) {
            anyhow::bail!("The active monitor did not stop within 25 seconds. Use Ctrl+C in its session and retry.");
        }
    }
    start_monitor(paths, None, false)
}

fn format_uptime(seconds: u64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let remaining = seconds % 60;
    format!("{hours:02}h {minutes:02}m {remaining:02}s")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TargetConfig;

    fn profiles() -> AppConfig {
        AppConfig {
            targets: vec![
                TargetConfig {
                    name: "Public".into(),
                    package: "com.roblox.client".into(),
                    place_id: "123".into(),
                    ..TargetConfig::default()
                },
                TargetConfig {
                    name: "Private".into(),
                    package: "com.roblox.client".into(),
                    private_link: "https://www.roblox.com/share?code=secret".into(),
                    ..TargetConfig::default()
                },
            ],
            ..AppConfig::default()
        }
    }

    #[test]
    fn restart_requires_both_interactive_input_and_output() {
        assert!(restart_has_interactive_terminal_for(true, true));
        assert!(!restart_has_interactive_terminal_for(true, false));
        assert!(!restart_has_interactive_terminal_for(false, true));
        assert!(!restart_has_interactive_terminal_for(false, false));
    }

    #[test]
    fn destination_summary_redacts_private_values() {
        let private_link = TargetConfig {
            private_link: "https://www.roblox.com/share?code=very-secret".into(),
            access_code: String::new(),
            job_id: String::new(),
            ..TargetConfig::default()
        };
        let private_code = TargetConfig {
            place_id: "12345".into(),
            access_code: "secret-access-code".into(),
            job_id: "secret-job-id".into(),
            ..TargetConfig::default()
        };

        let link_summary = profile_destination_summary(&private_link);
        let code_summary = profile_destination_summary(&private_code);

        assert!(link_summary.contains("private link configured"));
        assert!(!link_summary.contains("very-secret"));
        assert!(code_summary.contains("Place ID 12345"));
        assert!(code_summary.contains("private server details configured"));
        assert!(!code_summary.contains("secret-access-code"));
        assert!(!code_summary.contains("secret-job-id"));
    }

    #[test]
    fn profile_name_resolves_when_multiple_profiles_share_a_package() {
        let config = profiles();
        assert_eq!(find_target_index(&config, "Private").unwrap(), 1);
    }

    #[test]
    fn package_lookup_is_rejected_when_ambiguous() {
        let config = profiles();
        assert!(find_target_index(&config, "com.roblox.client")
            .unwrap_err()
            .to_string()
            .contains("More than one saved profile"));
    }

    #[cfg(not(windows))]
    #[test]
    fn all_mode_rejects_duplicate_enabled_packages() {
        let config = profiles();
        assert!(validate_all_profiles(&config).is_err());
    }

    #[cfg(not(windows))]
    #[test]
    fn all_mode_accepts_distinct_enabled_packages() {
        let mut config = profiles();
        config.targets[1].package = "com.roblox.alternate".into();
        assert!(validate_all_profiles(&config).is_ok());
    }

    #[cfg(windows)]
    fn test_mumu_instance(index: u32) -> mumu::MumuInstance {
        mumu::MumuInstance {
            vm_index: index,
            name: format!("VM {index}"),
            player_started: false,
            android_started: false,
            player_state: None,
            adb_host: None,
            adb_port: None,
        }
    }

    #[cfg(windows)]
    #[test]
    fn default_mumu_assignment_allocates_instances_in_account_order() {
        let mut config = profiles();
        let instances = vec![
            test_mumu_instance(2),
            test_mumu_instance(0),
            test_mumu_instance(1),
        ];

        assert!(assign_unbound_mumu_instances(
            &mut config.targets,
            &instances
        ));
        assert_eq!(config.targets[0].mumu_vm_index, Some(0));
        assert_eq!(config.targets[1].mumu_vm_index, Some(1));
        assert!(config.targets.iter().all(|target| target.mumu_auto_start));
    }

    #[cfg(windows)]
    #[test]
    fn default_mumu_assignment_preserves_existing_and_manual_devices() {
        let mut config = profiles();
        config.targets[0].mumu_vm_index = Some(2);
        config.targets[1].adb_serial = Some("127.0.0.1:5555".into());
        let instances = vec![
            test_mumu_instance(1),
            test_mumu_instance(2),
            test_mumu_instance(0),
        ];

        assert!(!assign_unbound_mumu_instances(
            &mut config.targets,
            &instances
        ));
        assert_eq!(config.targets[0].mumu_vm_index, Some(2));
        assert_eq!(
            config.targets[1].adb_serial.as_deref(),
            Some("127.0.0.1:5555")
        );
    }

    #[cfg(windows)]
    #[test]
    fn default_mumu_assignment_skips_reserved_instances() {
        let mut config = profiles();
        config.targets[0].mumu_vm_index = Some(0);
        let instances = vec![test_mumu_instance(1), test_mumu_instance(0)];

        assert!(assign_unbound_mumu_instances(
            &mut config.targets,
            &instances
        ));
        assert_eq!(config.targets[0].mumu_vm_index, Some(0));
        assert_eq!(config.targets[1].mumu_vm_index, Some(1));
    }

    #[cfg(windows)]
    #[test]
    fn windows_all_mode_accepts_same_roblox_package_on_distinct_mumu_instances() {
        let mut config = profiles();
        config.targets[0].mumu_vm_index = Some(0);
        config.targets[1].mumu_vm_index = Some(1);
        assert!(validate_all_profiles(&config).is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn windows_all_mode_rejects_accounts_without_device_assignments() {
        let config = profiles();
        assert!(validate_all_profiles(&config).is_err());
    }
}
