#[cfg(windows)]
mod adb;
mod command;
mod config;
mod control;
#[cfg(windows)]
mod credentials;
mod device;
mod doctor;
mod fsutil;
#[cfg(windows)]
mod login_state;
mod monitor;
#[cfg(windows)]
mod mumu;
mod paths;
mod platform;
mod ui;
mod update;
mod webhook;
use crate::{
    config::AppConfig,
    device::{DeviceBackend, LocalBackend},
    paths::AppPaths,
};
use anyhow::Result;
use clap::{Parser, Subcommand};
use std::io::IsTerminal;
const VERSION: &str = env!("CARGO_PKG_VERSION");
#[derive(Debug, Parser)]
#[command(
    name = "rejoiner",
    version = VERSION,
    about = "Roblox experience recovery for Android/Termux and Windows/MuMuPlayer"
)]
#[command(styles = ui::clap_styles())]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
    /// Disable terminal colors.
    #[arg(long, global = true)]
    no_color: bool,
}
#[derive(Debug, Subcommand)]
enum ConfigCommands {
    /// Show effective settings while redacting all private values.
    Show,
    /// Validate the saved configuration.
    Validate,
}
#[cfg(windows)]
#[derive(Debug, Subcommand)]
enum MumuCommands {
    /// Discover MuMu instances and display their current state and ADB endpoints.
    List,
    /// Start one MuMu instance by its VM index.
    Start { vm_index: u32 },
    /// Shut down one MuMu instance by its VM index.
    Stop { vm_index: u32 },
    /// Parse the current MuMu inventory and print its live ADB endpoints.
    Endpoints,
}
#[cfg(windows)]
#[derive(Debug, Subcommand)]
enum AdbCommands {
    /// List ADB devices and their current connection states.
    List,
    /// Connect to a Wi-Fi/cloud-phone/emulator endpoint in host:port form.
    Connect { endpoint: String },
}
#[cfg(windows)]
#[derive(Debug, Subcommand)]
enum LoginCommands {
    /// Inspect the login UI of an already-running assigned device; never starts MuMu.
    Status { account: String },
}

#[cfg(windows)]
#[derive(Debug, Subcommand)]
enum CredentialCommands {
    /// Save or replace the login for a configured account.
    Set { account: String },
    /// Check whether a configured account has saved credentials.
    Status { account: String },
    /// Remove saved credentials for a configured account.
    Remove { account: String },
}
#[derive(Debug, Subcommand)]
enum TargetCommands {
    /// List saved game profiles without displaying private values.
    List,
    /// Add a game profile through guided prompts with hidden private values.
    Add,
    /// Remove a saved profile by its name or unambiguous package identifier.
    Remove { name: String },
    /// Enable a saved game profile.
    Enable { name: String },
    /// Disable a saved game profile.
    Disable { name: String },
    #[cfg(windows)]
    /// Assign an ADB serial to a profile.
    Device {
        name: String,
        serial: Option<String>,
    },
    #[cfg(windows)]
    /// Assign a MuMu VM index to an account. Omit the index to clear the assignment.
    Mumu { name: String, vm_index: Option<u32> },
}
#[derive(Debug, Subcommand)]
enum Commands {
    /// Check Termux, Android, permissions, and required commands.
    Doctor {
        /// Explicitly request a root availability check from the root manager.
        #[arg(long)]
        check_root: bool,
    },
    /// Run guided setup for saved game profiles.
    Setup,
    /// Validate the saved configuration.
    Validate,
    /// Inspect or validate configuration without exposing secrets.
    Config {
        #[command(subcommand)]
        command: ConfigCommands,
    },
    /// Show the current monitor state and configured targets.
    Status {
        /// Print stable machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Choose a saved game profile and start monitoring it. Use --all to monitor every enabled profile.
    Start {
        /// Start one profile directly by its friendly name or Android package.
        #[arg(long, conflicts_with = "all")]
        target: Option<String>,
        /// Skip the profile picker and monitor every enabled profile.
        #[arg(long)]
        all: bool,
    },
    /// Stop the active monitor and start it again in the foreground.
    Restart,
    /// Request a graceful stop from another Rejoiner terminal session.
    Stop,
    /// Send one manual launch request for a configured target (does not count as a monitor launch).
    Test { target: String },
    /// Check the latest published version and show safe upgrade instructions.
    Update,
    /// Print the most recent monitor log entries.
    Logs {
        #[arg(long, default_value_t = 100)]
        lines: usize,
    },
    #[cfg(windows)]
    /// Discover or connect Android devices through ADB.
    Adb {
        #[command(subcommand)]
        command: AdbCommands,
    },
    #[cfg(windows)]
    /// Manage MuMu Player instances on the Windows host.
    Mumu {
        #[command(subcommand)]
        command: MumuCommands,
    },
    #[cfg(windows)]
    /// Inspect Roblox login UI state without entering credentials or starting an emulator.
    Login {
        #[command(subcommand)]
        command: LoginCommands,
    },
    #[cfg(windows)]
    /// Manage optional Roblox login credentials stored in Windows Credential Manager.
    Credentials {
        #[command(subcommand)]
        command: CredentialCommands,
    },
    /// Manage saved Roblox game profiles.
    Target {
        #[command(subcommand)]
        command: TargetCommands,
    },
    /// Print application and configuration paths.
    Paths,
    /// Print the installed product version.
    Version,
}
fn main() {
    if let Err(error) = run() {
        ui::error(&format!("{error:#}"));
        std::process::exit(1);
    }
}
fn run() -> Result<()> {
    let cli = Cli::parse();
    ui::set_color_enabled(!cli.no_color);
    let paths = AppPaths::discover()?;
    if cli.command.is_none() && std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
        match update::check_and_prompt(&paths, false) {
            Ok(update::CheckResult::Available(version)) => {
                ui::success(&format!(
                    "Downloaded update v{version}. Close Rejoiner so the replacement can complete, then relaunch it."
                ));
            }
            Ok(update::CheckResult::Declined(version)) => {
                ui::info(&format!(
                    "Update v{version} skipped. You can install it later from the main menu."
                ));
            }
            Ok(update::CheckResult::Unavailable) => {
                ui::info("Update check unavailable; continuing with the installed version.");
            }
            Ok(update::CheckResult::Current)
            | Ok(update::CheckResult::Disabled)
            | Ok(update::CheckResult::NotInteractive)
            | Ok(update::CheckResult::Throttled) => {}
            Err(error) => ui::warning(&format!(
                "Update check failed; continuing normally: {error:#}"
            )),
        }
        match config::run_menu(&paths)? {
            Some(account) => return start_monitor(&paths, Some(&account), false),
            None => return Ok(()),
        }
    }
    match cli.command.unwrap_or(Commands::Status { json: false }) {
        Commands::Doctor { check_root } => doctor::run(&paths, check_root),
        Commands::Setup => config::run_setup(&paths),
        Commands::Validate => validate_config(&paths),
        Commands::Config { command } => match command {
            ConfigCommands::Validate => validate_config(&paths),
            ConfigCommands::Show => show_config(&paths),
        },
        Commands::Status { json } => show_status(&paths, json),
        Commands::Start { target, all } => start_monitor(&paths, target.as_deref(), all),
        Commands::Restart => restart_monitor(&paths),
        Commands::Stop => {
            control::request_stop(&paths)?;
            ui::success("Stop request accepted. The monitor is shutting down.");
            Ok(())
        }
        Commands::Test { target } => test_target(&paths, &target),
        Commands::Logs { lines } => show_logs(&paths, lines),
        Commands::Update => update::run(),
        #[cfg(windows)]
        Commands::Adb { command } => match command {
            AdbCommands::List => {
                let devices = adb::AdbBackend::list_devices()?;
                if devices.is_empty() {
                    println!(
                        "No ADB devices found. Connect a device or run rejoiner adb connect HOST:PORT."
                    );
                }
                for device in devices {
                    println!(
                        "{:<28} {:<14} {}",
                        device.serial, device.state, device.details
                    );
                }
                Ok(())
            }
            AdbCommands::Connect { endpoint } => adb::AdbBackend::connect(&endpoint),
        },
        #[cfg(windows)]
        Commands::Mumu { command } => match command {
            MumuCommands::List => mumu::list(),
            MumuCommands::Start { vm_index } => mumu::start(vm_index),
            MumuCommands::Stop { vm_index } => mumu::stop(vm_index),
            MumuCommands::Endpoints => {
                for instance in mumu::instances()? {
                    match instance.adb_endpoint() {
                        Some(endpoint) => {
                            println!("VM {} ({})  {}", instance.vm_index, instance.name, endpoint)
                        }
                        None => println!(
                            "VM {} ({})  ADB endpoint unavailable",
                            instance.vm_index, instance.name
                        ),
                    }
                }
                Ok(())
            }
        },
        #[cfg(windows)]
        Commands::Login { command } => manage_login_status(&paths, command),
        #[cfg(windows)]
        Commands::Credentials { command } => manage_credentials(&paths, command),
        Commands::Target { command } => manage_target(&paths, command),
        Commands::Version => {
            println!("Hoho Rejoiner v{}", VERSION);
            Ok(())
        }
        Commands::Paths => {
            println!("Config   : {}", paths.config_file.display());
            println!("Data     : {}", paths.data_dir.display());
            println!(
                "Logs     : {}",
                paths.log_dir.join("rejoiner.log").display()
            );
            println!("Reports  : {}", paths.report_dir.display());
            println!("Runtime  : {}", paths.runtime_dir.display());
            Ok(())
        }
    }
}
fn show_status(paths: &AppPaths, json: bool) -> Result<()> {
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

fn test_target(paths: &AppPaths, query: &str) -> Result<()> {
    let mut config = AppConfig::load(&paths.config_file)?;
    #[cfg(windows)]
    assign_default_mumu_instances(paths, &mut config)?;
    let target_index = find_target_index(&config, query)?;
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
        target.enabled && target.mumu_vm_index.is_none() && target.adb_serial.is_none()
    });
    if !needs_assignment {
        return Ok(());
    }

    let instances = mumu::instances()?;
    if assign_unbound_mumu_instances(&mut config.targets, &instances) {
        config.validate()?;
        config.save(&paths.config_file)?;
        ui::success("Default MuMu assignments saved to the account configuration.");
    }

    Ok(())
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
        target.enabled && target.mumu_vm_index.is_none() && target.adb_serial.is_none()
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
        ui::info(&format!(
            "Default assignment: account '{}' → MuMu VM {} ({}).",
            target.name, instance.vm_index, instance.name
        ));
    }

    changed
}

fn build_backend(target: &crate::config::TargetConfig) -> Result<Box<dyn DeviceBackend>> {
    #[cfg(windows)]
    {
        if let Some(vm_index) = target.mumu_vm_index {
            return Ok(Box::new(mumu::MumuBackend::new(
                vm_index,
                target.mumu_auto_start,
            )));
        }
        if let Some(serial) = &target.adb_serial {
            return Ok(Box::new(adb::AdbBackend::new(serial.clone())?));
        }
        anyhow::bail!(
            "Windows account '{}' has no device assignment. Assign a MuMu instance in Manage Accounts or use 'rejoiner target mumu ACCOUNT VM_INDEX'.",
            target.name
        );
    }

    #[cfg(target_os = "android")]
    {
        if target.mumu_vm_index.is_some() || target.adb_serial.is_some() {
            anyhow::bail!("ADB and MuMu host assignments are supported only by the Windows build.");
        }
        Ok(Box::new(LocalBackend))
    }

    #[cfg(not(any(windows, target_os = "android")))]
    {
        let _ = target;
        anyhow::bail!("Rejoiner supports Android/Termux and Windows/MuMuPlayer builds only.");
    }
}

fn show_logs(paths: &AppPaths, requested_lines: usize) -> Result<()> {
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
fn manage_login_status(paths: &AppPaths, command: LoginCommands) -> Result<()> {
    let config = AppConfig::load(&paths.config_file)?;
    match command {
        LoginCommands::Status { account } => {
            let index = find_target_index(&config, &account)?;
            let target = &config.targets[index];
            let backend: Box<dyn DeviceBackend> = if let Some(vm_index) = target.mumu_vm_index {
                // Inspection must never start an emulator as a side effect.
                Box::new(mumu::MumuBackend::new(vm_index, false))
            } else if let Some(serial) = &target.adb_serial {
                Box::new(adb::AdbBackend::new(serial.clone())?)
            } else {
                anyhow::bail!(
                    "Account '{}' has no Windows ADB or MuMu assignment.",
                    target.name
                );
            };

            if !backend.is_package_installed(&target.package)? {
                anyhow::bail!(
                    "Package '{}' is not installed on the assigned device.",
                    target.package
                );
            }

            let state = backend.login_state()?;
            println!("Account : {}", target.name);
            println!("Device  : {}", backend.name());
            println!("Login UI: {}", state.label());
            match state {
                login_state::LoginState::LikelyLoggedIn => ui::warning(
                    "This is a UI-based indication only. It does not prove a Roblox server session.",
                ),
                login_state::LoginState::Unknown => ui::warning(
                    "The screen did not provide enough reliable evidence. Sign in manually if needed.",
                ),
                login_state::LoginState::ChallengeRequired => ui::warning(
                    "Complete the Roblox verification challenge manually.",
                ),
                _ => {}
            }
            Ok(())
        }
    }
}

#[cfg(windows)]
fn manage_credentials(paths: &AppPaths, command: CredentialCommands) -> Result<()> {
    use std::io::Write;

    let config = AppConfig::load(&paths.config_file)?;
    match command {
        CredentialCommands::Set { account } => {
            let index = find_target_index(&config, &account)?;
            let account_name = config.targets[index].name.clone();
            print!("Roblox username for '{account_name}': ");
            std::io::stdout().flush()?;
            let mut username = String::new();
            if std::io::stdin().read_line(&mut username)? == 0 {
                anyhow::bail!("No username received; credential setup cancelled.");
            }
            let username = username.trim().to_owned();
            let password = zeroize::Zeroizing::new(rpassword::prompt_password(
                "Roblox password (input hidden): ",
            )?);
            if password.is_empty() {
                anyhow::bail!("Password cannot be empty.");
            }
            credentials::set(&account_name, &username, password)?;
            ui::success(&format!(
                "Credentials saved in Windows Credential Manager for '{account_name}'."
            ));
            ui::info(
                "Credentials are stored for this Windows user and are not written to config.json.",
            );
            Ok(())
        }
        CredentialCommands::Status { account } => {
            let index = find_target_index(&config, &account)?;
            let account_name = &config.targets[index].name;
            if credentials::status(account_name)? {
                ui::success(&format!("Credentials are saved for '{account_name}'."));
            } else {
                ui::info(&format!("No saved credentials for '{account_name}'."));
            }
            Ok(())
        }
        CredentialCommands::Remove { account } => {
            let index = find_target_index(&config, &account)?;
            let account_name = &config.targets[index].name;
            if credentials::remove(account_name)? {
                ui::success(&format!("Saved credentials removed for '{account_name}'."));
            } else {
                ui::info(&format!(
                    "No saved credentials existed for '{account_name}'."
                ));
            }
            Ok(())
        }
    }
}

fn manage_target(paths: &AppPaths, command: TargetCommands) -> Result<()> {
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
            if prompt_confirmation(&format!("Type REMOVE to delete target '{}': ", label))?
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
            config.validate()?;
            config.save(&paths.config_file)?;
            ui::success(&format!("Removed profile '{}'.", label));
            Ok(())
        }
        TargetCommands::Enable { name } => set_target_enabled(paths, &name, true),
        TargetCommands::Disable { name } => set_target_enabled(paths, &name, false),
        #[cfg(windows)]
        TargetCommands::Device { name, serial } => {
            set_target_device(paths, &name, serial.as_deref())
        }
        #[cfg(windows)]
        TargetCommands::Mumu { name, vm_index } => set_target_mumu(paths, &name, vm_index),
    }
}

fn validate_all_profiles(config: &AppConfig) -> Result<()> {
    let enabled = config.targets.iter().filter(|target| target.enabled);
    if cfg!(windows) {
        let mut assigned_devices = std::collections::HashSet::new();
        for target in enabled {
            let device = if let Some(vm_index) = target.mumu_vm_index {
                format!("mumu:{vm_index}")
            } else if let Some(serial) = &target.adb_serial {
                format!("adb:{serial}")
            } else {
                anyhow::bail!(
                    "Windows account '{}' has no device assignment. Assign a MuMu VM with 'rejoiner target mumu ACCOUNT VM_INDEX'.",
                    target.name
                );
            };
            if !assigned_devices.insert(device) {
                anyhow::bail!(
                    "Each enabled Windows account must use a different MuMu VM or ADB device."
                );
            }
        }
        return Ok(());
    }

    let mut packages = std::collections::HashSet::new();
    for target in enabled {
        if !packages.insert(target.package.to_ascii_lowercase()) {
            anyhow::bail!("'rejoiner start --all' cannot monitor multiple accounts that use the same Roblox app package on one Android device. Select one account or run separate Roblox installations.");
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
            "No saved profile matches '{}'. Run 'rejoiner target list' to see profile names.",
            query
        );
    };
    if matches.next().is_some() {
        anyhow::bail!(
            "More than one saved profile uses package '{}'. Use a unique profile name instead.",
            query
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
    }
    let label = config.targets[index].name.clone();
    config.validate()?;
    config.save(&paths.config_file)?;
    match serial {
        Some(value) => ui::success(&format!(
            "Profile '{}' now uses ADB device {}.",
            label, value
        )),
        None => ui::success(&format!("Profile '{}' now uses local Termux mode.", label)),
    }
    Ok(())
}
fn set_target_mumu(paths: &AppPaths, name: &str, vm_index: Option<u32>) -> Result<()> {
    if !cfg!(windows) {
        anyhow::bail!("MuMu VM assignments are available only in the Windows build.");
    }
    let mut config = AppConfig::load(&paths.config_file)?;
    let index = find_target_index(&config, name)?;
    if let Some(vm_index) = vm_index {
        if config
            .targets
            .iter()
            .enumerate()
            .any(|(other_index, target)| {
                other_index != index && target.mumu_vm_index == Some(vm_index)
            })
        {
            anyhow::bail!("MuMu VM {vm_index} is already assigned to another account.");
        }
        config.targets[index].adb_serial = None;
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

fn validate_config(paths: &AppPaths) -> Result<()> {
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

fn show_config(paths: &AppPaths) -> Result<()> {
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

fn start_monitor(paths: &AppPaths, requested_target: Option<&str>, all: bool) -> Result<()> {
    let mut config = AppConfig::load(&paths.config_file)?;
    config.validate()?;
    #[cfg(windows)]
    assign_default_mumu_instances(paths, &mut config)?;
    let selected = if let Some(query) = requested_target {
        let target = &config.targets[find_target_index(&config, query)?];
        if !target.enabled {
            anyhow::bail!(
                "Account '{}' is disabled. Enable it with 'rejoiner target enable'.",
                target.name
            );
        }
        Some(target.clone())
    } else if all {
        validate_all_profiles(&config)?;
        None
    } else {
        match select_profile(&config)? {
            Some(target) => Some(target),
            None => return Ok(()),
        }
    };

    if let Some(target) = &selected {
        config.targets = vec![target.clone()];
    }

    // Resolve one backend per account. On Windows each account is isolated to
    // its assigned MuMu VM; on Android the local backend is shared in behavior
    // but independently instantiated for each account runtime.
    let mut backends: Vec<Box<dyn DeviceBackend>> = Vec::with_capacity(config.targets.len());
    for target in &config.targets {
        let backend: Box<dyn DeviceBackend> = if target.enabled {
            build_backend(target)?
        } else {
            Box::new(LocalBackend)
        };
        backends.push(backend);
    }

    monitor::run(config, paths, selected, backends)
}
fn select_profile(config: &AppConfig) -> Result<Option<crate::config::TargetConfig>> {
    use std::io::{IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        anyhow::bail!("The account picker needs an interactive terminal. Use 'rejoiner start --target NAME' or 'rejoiner start --all'.");
    }

    println!();
    ui::header("Choose an account", env!("CARGO_PKG_VERSION"));
    println!("Select the Roblox account and its assigned game to launch and monitor.");
    println!();

    for (index, target) in config.targets.iter().enumerate() {
        let kind = format!("{} · {}", target.game, profile_destination_summary(target));
        let state = if target.enabled {
            "enabled"
        } else {
            "disabled"
        };
        println!(
            "  {:>2}. {:<24} {} · {}",
            index + 1,
            target.name,
            kind,
            state
        );
    }
    println!("   0. Cancel");
    println!();

    loop {
        print!("Choose a profile [0-{}]: ", config.targets.len());
        std::io::stdout().flush()?;
        let mut input = String::new();
        if std::io::stdin().read_line(&mut input)? == 0 {
            anyhow::bail!("No selection received; start cancelled.");
        }
        let choice = input.trim().parse::<usize>();
        match choice {
            Ok(0) => {
                ui::info("Start cancelled.");
                return Ok(None);
            }
            Ok(index) if (1..=config.targets.len()).contains(&index) => {
                let target = &config.targets[index - 1];
                if !target.enabled {
                    ui::warning(&format!(
                        "'{}' is disabled. Enable it with: rejoiner target enable \"{}\"",
                        target.name, target.name
                    ));
                    continue;
                }
                println!();
                ui::success(&format!("Selected '{}' · {}", target.name, target.package));
                return Ok(Some(target.clone()));
            }
            _ => ui::warning("Enter one of the listed account numbers, or 0 to cancel."),
        }
    }
}

fn restart_monitor(paths: &AppPaths) -> Result<()> {
    #[cfg(not(windows))]
    if !platform::is_termux() {
        anyhow::bail!("Hoho Rejoiner must be restarted inside Termux on Android.");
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

[executed on device: LAPTOP-IMF92QBC (efda119c-91a6-4721-8982-4dac3bec9988)]