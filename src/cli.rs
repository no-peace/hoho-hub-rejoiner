#[cfg(windows)]
use crate::{adb, mumu};
use crate::{commands, config, control, doctor, paths::AppPaths, ui, update};
use anyhow::Result;
use clap::{Parser, Subcommand};
use std::io::IsTerminal;

pub(super) const VERSION: &str = env!("CARGO_PKG_VERSION");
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
    /// Probe PID-scoped logcat access for a running package; raw logs are discarded.
    LogcatProbe { serial: String, package: String },
}
#[cfg(windows)]
#[derive(Debug, Subcommand)]
pub(super) enum LoginCommands {
    /// Inspect the login UI of an already-running assigned device; never starts MuMu.
    Status { account: String },
}

#[cfg(windows)]
#[derive(Debug, Subcommand)]
pub(super) enum CredentialCommands {
    /// Save or replace the login for a configured account.
    Set { account: String },
    /// Check whether a configured account has saved credentials.
    Status { account: String },
    /// Remove saved credentials for a configured account.
    Remove { account: String },
}
#[derive(Debug, Subcommand)]
pub(super) enum TargetCommands {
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
pub fn run() -> Result<()> {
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
            Some(account) => return commands::start_monitor(&paths, Some(&account), false),
            None => return Ok(()),
        }
    }
    match cli.command.unwrap_or(Commands::Status { json: false }) {
        Commands::Doctor { check_root } => doctor::run(&paths, check_root),
        Commands::Setup => config::run_setup(&paths),
        Commands::Validate => commands::validate_config(&paths),
        Commands::Config { command } => match command {
            ConfigCommands::Validate => commands::validate_config(&paths),
            ConfigCommands::Show => commands::show_config(&paths),
        },
        Commands::Status { json } => commands::show_status(&paths, json),
        Commands::Start { target, all } => commands::start_monitor(&paths, target.as_deref(), all),
        Commands::Restart => commands::restart_monitor(&paths),
        Commands::Stop => {
            control::request_stop(&paths)?;
            ui::success("Stop request accepted. The monitor is shutting down.");
            Ok(())
        }
        Commands::Test { target } => commands::test_target(&paths, &target),
        Commands::Logs { lines } => commands::show_logs(&paths, lines),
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
            AdbCommands::LogcatProbe { serial, package } => {
                adb::AdbBackend::probe_logcat(&serial, &package)
            }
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
        Commands::Login { command } => commands::manage_login_status(&paths, command),
        #[cfg(windows)]
        Commands::Credentials { command } => commands::manage_credentials(&paths, command),
        Commands::Target { command } => commands::manage_target(&paths, command),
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
