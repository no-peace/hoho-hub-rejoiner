use crate::{
    adb, commands, config, control, doctor, monitor, paths::AppPaths, roblox_api, tui, ui,
    uninstall, update,
};
#[cfg(windows)]
use crate::{ldplayer, mumu};
use anyhow::Result;
use clap::{Parser, Subcommand};

pub(super) const VERSION: &str = env!("CARGO_PKG_VERSION");
#[derive(Debug, Parser)]
#[command(
    name = "rejoiner",
    version = VERSION,
    about = "Roblox experience recovery for Android/Termux and Windows (MuMuPlayer / LDPlayer)"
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
pub(super) enum ConfigCommands {
    /// Show effective settings while redacting all private values.
    Show,
    /// Validate the saved configuration.
    Validate,
    /// Configure monitor speed / join timing via a preset (fast, balanced, conservative) or individual flags.
    Speed {
        /// Optional preset: fast, balanced (default), or conservative.
        preset: Option<String>,
        /// Absence detection strictness: fast, aggressive, balanced, or conservative.
        #[arg(long)]
        strictness: Option<String>,
        /// Normal process-check interval in seconds (0.2-3600).
        #[arg(long)]
        healthy_poll: Option<f64>,
        /// Fast re-check interval in seconds while Roblox appears absent (0.2-3600).
        #[arg(long)]
        suspect_poll: Option<f64>,
        /// Error-screen OCR scan interval in seconds (3-300).
        #[arg(long)]
        ocr_interval: Option<u64>,
        /// Consecutive disconnect OCR detections before rejoining (1-5).
        #[arg(long)]
        confirmations: Option<u32>,
        /// Cooldown between recovery launches in seconds (1-86400).
        #[arg(long)]
        cooldown: Option<u64>,
        /// Launch verification timeout in seconds (5-3600).
        #[arg(long)]
        loading_timeout: Option<u64>,
    },
    /// Configure disconnect-screen OCR engine, scan region, or install Windows Tesseract fallback.
    Ocr {
        /// OCR engine: auto (default), windows, tesseract, or off (crash-only).
        #[arg(long)]
        engine: Option<String>,
        /// OCR scan region: full (default) or center (modal-only, ignores corner chat/HUD).
        #[arg(long)]
        region: Option<String>,
        /// On Windows, install local Tesseract OCR fallback via winget (UB-Mannheim.TesseractOCR).
        #[cfg(windows)]
        #[arg(long)]
        install_fallback: bool,
    },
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
enum LdPlayerCommands {
    /// Discover LDPlayer instances and display their current state and ADB serials.
    List,
    /// Start one LDPlayer instance by its VM index.
    Start { vm_index: u32 },
    /// Shut down one LDPlayer instance by its VM index.
    Stop { vm_index: u32 },
}
#[derive(Debug, Subcommand)]
enum AdbCommands {
    /// List ADB devices and their current connection states.
    List,
    /// Pair with Android 11+ Wireless Debugging (HOST:PORT and 6-digit pairing code).
    Pair {
        endpoint: String,
        /// Optional 6-digit pairing code (if omitted, prompted with hidden input).
        #[arg(long)]
        code: Option<String>,
    },
    /// Connect to a Wireless Debugging, Wi-Fi, cloud-phone, or emulator endpoint in host:port form.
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

#[derive(Debug, Subcommand)]
pub(super) enum TargetCommands {
    /// List saved game profiles without displaying private values.
    List,
    /// Add a game profile through guided prompts.
    Add,
    /// Remove a saved profile by its name or unambiguous package identifier.
    Remove { name: String },
    /// Enable a saved game profile.
    Enable { name: String },
    /// Disable a saved game profile.
    Disable { name: String },
    /// Assign an ADB / Wireless Debugging serial to a profile. Omit the serial to switch back to local Android mode.
    Device {
        name: String,
        serial: Option<String>,
    },
    #[cfg(windows)]
    /// Assign a MuMu VM index to an account. Omit the index to clear the assignment.
    Mumu { name: String, vm_index: Option<u32> },
    #[cfg(windows)]
    /// Assign an LDPlayer VM index to an account, or pass 'clear' (or omit) to clear it.
    Ldplayer {
        name: String,
        vm_index: Option<String>,
    },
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
    /// Discover, pair, or connect Android devices through ADB / Wireless Debugging.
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
    /// Manage LDPlayer instances on the Windows host.
    Ldplayer {
        #[command(subcommand)]
        command: LdPlayerCommands,
    },
    #[cfg(windows)]
    /// Inspect Roblox login UI state without entering credentials or starting an emulator.
    Login {
        #[command(subcommand)]
        command: LoginCommands,
    },
    /// Manage saved Roblox game profiles.
    Target {
        #[command(subcommand)]
        command: TargetCommands,
    },
    /// Search Roblox games by name and print their Place IDs.
    Search {
        /// Game name or keywords to search for.
        #[arg(required = true)]
        query: Vec<String>,
        /// Maximum number of suggestions to display (1-25).
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Verify a Roblox Place ID against Roblox's public API and display the experience name.
    Verify {
        /// Numeric Place ID to check.
        place_id: String,
    },
    /// Show step-by-step setup guides for non-root phones (Termux Wireless Debugging and Android APK).
    Guide,
    /// Completely remove Hoho Rejoiner, its saved data, logs, PATH/alias entries, and executable.
    Uninstall {
        /// Skip the interactive UNINSTALL confirmation prompt.
        #[arg(long)]
        yes: bool,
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
    if cli.command.is_none() && tui::is_interactive() {
        let tui_session = tui::TerminalGuard::enter().ok();
        let mut exit_summary: Option<String> = None;

        if update::is_due_for_check(&paths) {
            match config::show_startup_update_check(&paths) {
                Ok(true) => {
                    drop(tui_session);
                    let msg = if cfg!(windows) {
                        "Update downloaded and scheduled — relaunch Hoho Rejoiner in a moment."
                    } else {
                        "Update installed — relaunch Hoho Rejoiner to use the new version."
                    };
                    tui::print_goodbye(Some(msg));
                    return Ok(());
                }
                Ok(false) => {}
                Err(error) => {
                    let _ = config::show_error_screen("UPDATE CHECK FAILED", &error);
                }
            }
        }

        loop {
            match config::run_menu(&paths)? {
                config::MenuOutcome::StartTarget(account) => {
                    match commands::start_monitor_outcome(&paths, Some(&account), false) {
                        Ok(Some(outcome)) => {
                            exit_summary = Some(format!(
                                "Monitor session ended · Uptime {} · Confirmed cold starts: {}",
                                monitor::format_monitor_uptime(outcome.uptime_secs),
                                outcome.total_launches
                            ));
                            if !config::show_monitor_stopped_screen(&outcome)? {
                                break;
                            }
                        }
                        Ok(None) => {}
                        Err(error) => {
                            config::show_error_screen("COULD NOT START MONITOR", &error)?;
                        }
                    }
                }
                config::MenuOutcome::StartAll => {
                    match commands::start_monitor_outcome(&paths, None, true) {
                        Ok(Some(outcome)) => {
                            exit_summary = Some(format!(
                                "Monitor session ended · Uptime {} · Confirmed cold starts: {}",
                                monitor::format_monitor_uptime(outcome.uptime_secs),
                                outcome.total_launches
                            ));
                            if !config::show_monitor_stopped_screen(&outcome)? {
                                break;
                            }
                        }
                        Ok(None) => {}
                        Err(error) => {
                            config::show_error_screen("COULD NOT START MONITOR", &error)?;
                        }
                    }
                }
                config::MenuOutcome::Exit => break,
            }
        }

        drop(tui_session);
        tui::print_goodbye(exit_summary.as_deref());
        return Ok(());
    }
    match cli.command.unwrap_or(Commands::Status { json: false }) {
        Commands::Doctor { check_root } => doctor::run(&paths, check_root),
        Commands::Setup => config::run_setup(&paths),
        Commands::Validate => commands::validate_config(&paths),
        Commands::Config { command } => match command {
            ConfigCommands::Validate => commands::validate_config(&paths),
            ConfigCommands::Show => commands::show_config(&paths),
            ConfigCommands::Speed {
                preset,
                strictness,
                healthy_poll,
                suspect_poll,
                ocr_interval,
                confirmations,
                cooldown,
                loading_timeout,
            } => commands::configure_speed(
                &paths,
                preset.as_deref(),
                strictness.as_deref(),
                healthy_poll,
                suspect_poll,
                ocr_interval,
                confirmations,
                cooldown,
                loading_timeout,
            ),
            ConfigCommands::Ocr {
                engine,
                region,
                #[cfg(windows)]
                install_fallback,
            } => commands::configure_ocr(
                &paths,
                engine.as_deref(),
                region.as_deref(),
                #[cfg(windows)]
                install_fallback,
            ),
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
        Commands::Adb { command } => match command {
            AdbCommands::List => {
                let devices = adb::AdbBackend::list_devices()?;
                if devices.is_empty() {
                    println!(
                        "No ADB devices found. Connect a device or run 'rejoiner adb connect HOST:PORT'."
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
            AdbCommands::Pair { endpoint, code } => {
                let pairing_code = match code {
                    Some(value) => value,
                    None => rpassword::prompt_password(
                        "6-digit Wireless Debugging pairing code (input hidden): ",
                    )?,
                };
                adb::AdbBackend::pair(&endpoint, &pairing_code)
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
        Commands::Ldplayer { command } => match command {
            LdPlayerCommands::List => ldplayer::list(),
            LdPlayerCommands::Start { vm_index } => ldplayer::start(vm_index),
            LdPlayerCommands::Stop { vm_index } => ldplayer::stop(vm_index),
        },
        #[cfg(windows)]
        Commands::Login { command } => commands::manage_login_status(&paths, command),
        Commands::Target { command } => commands::manage_target(&paths, command),
        Commands::Search { query, limit } => {
            let joined = query.join(" ");
            let outcome = roblox_api::search_games(&joined, limit);
            if outcome.results.is_empty() {
                ui::warning(&format!("No Roblox games found for '{joined}'."));
                return Ok(());
            }
            if outcome.from_fallback {
                ui::info("Roblox search API unavailable; showing built-in catalog matches:");
            }
            for (index, item) in outcome.results.iter().enumerate() {
                let players = roblox_api::format_player_count(item.playing);
                let meta = match (players.is_empty(), item.creator.is_empty()) {
                    (false, false) => format!(" · {players} · {}", item.creator),
                    (false, true) => format!(" · {players}"),
                    (true, false) => format!(" · {}", item.creator),
                    (true, true) => String::new(),
                };
                println!(
                    "  {:>2}. {} — Place ID {}{meta}",
                    index + 1,
                    item.name,
                    item.place_id
                );
            }
            Ok(())
        }
        Commands::Verify { place_id } => {
            match roblox_api::verify_place_id(&place_id) {
                roblox_api::PlaceLookup::Valid(info) => {
                    let players = roblox_api::format_player_count(info.playing);
                    let suffix = if players.is_empty() {
                        String::new()
                    } else {
                        format!(" · {players}")
                    };
                    ui::success(&format!(
                        "Verified: {} (Place ID {}{suffix})",
                        info.name, info.place_id
                    ));
                }
                roblox_api::PlaceLookup::NotFound => {
                    anyhow::bail!("Place ID '{}' was not found on Roblox.", place_id.trim());
                }
                roblox_api::PlaceLookup::Unavailable(reason) => {
                    ui::warning(&format!("Could not verify Place ID right now: {reason}"));
                }
            }
            Ok(())
        }
        Commands::Guide => {
            config::print_setup_guides();
            Ok(())
        }
        Commands::Uninstall { yes } => {
            let _ = uninstall::run(&paths, yes)?;
            Ok(())
        }
        Commands::Version => {
            println!("Hoho Rejoiner v{VERSION}");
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
