mod command;
mod config;
mod control;
mod doctor;
mod paths;
mod platform;
mod monitor;
mod ui;
use anyhow::Result;
use clap::{Parser, Subcommand};
use crate::{config::AppConfig, paths::AppPaths};
const VERSION: &str = env!("CARGO_PKG_VERSION");
#[derive(Debug, Parser)]
#[command(name = "rejoiner", version = VERSION, about = "Roblox experience recovery for Android and Termux")]
#[command(styles = ui::clap_styles())]
struct Cli {
    #[command(subcommand)] command: Option<Commands>,
    /// Disable terminal colors.
    #[arg(long, global = true)] no_color: bool,
}
#[derive(Debug, Subcommand)]
enum Commands {
    /// Check Termux, Android, permissions, and required commands.
    Doctor,
    /// Create or edit the target configuration.
    Setup,
    /// Validate the saved configuration.
    Validate,
    /// Show the current monitor state and configured targets.
    Status { /// Print stable machine-readable JSON.
        #[arg(long)] json: bool
    },
    /// Start foreground monitoring. Press Ctrl+C to stop.
    Start,
    /// Request a graceful stop from another Termux session.
    Stop,
    /// Print application and configuration paths.
    Paths,
}
fn main() {
    if let Err(error) = run() { ui::error(&format!("{error:#}")); std::process::exit(1); }
}
fn run() -> Result<()> {
    let cli = Cli::parse();
    ui::set_color_enabled(!cli.no_color);
    let paths = AppPaths::discover()?;
    match cli.command.unwrap_or(Commands::Status { json: false }) {
        Commands::Doctor => doctor::run(&paths),
        Commands::Setup => config::run_setup(&paths),
        Commands::Validate => {
            let config = AppConfig::load(&paths.config_file)?;
            config.validate()?;
            ui::success(&format!("Configuration is valid ({} target(s)).", config.targets.len()));
            Ok(())
        }
        Commands::Status { json } => show_status(&paths, json),
        Commands::Start => {
            if !platform::is_termux() {
                anyhow::bail!("Hoho Rejoiner must be started inside Termux on Android. Run rejoiner doctor for diagnostics.");
            }
            let config = AppConfig::load(&paths.config_file)?;
            config.validate()?;
            monitor::run(config, &paths)
        }
        Commands::Stop => {
            control::request_stop(&paths)?;
            ui::success("Stop request accepted. The monitor is shutting down.");
            Ok(())
        },
        Commands::Paths => {
            println!("Config   : {}", paths.config_file.display());
            println!("Data     : {}", paths.data_dir.display());
            println!("Logs     : {}", paths.log_dir.display());
            println!("Reports  : {}", paths.report_dir.display());
            println!("Runtime  : {}", paths.runtime_dir.display());
            Ok(())
        }
    }
}
fn show_status(paths: &AppPaths, json: bool) -> Result<()> {
    let config = AppConfig::load(&paths.config_file).ok();
    let monitor_snapshot = std::fs::read(paths.data_dir.join("status.json")).ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    let monitor_state = monitor_snapshot.as_ref().and_then(|value| value.get("running"))
        .and_then(serde_json::Value::as_bool).map(|running| if running { "running (last snapshot; may be stale)" } else { "stopped" })
        .unwrap_or("no monitor snapshot");
    let snapshot = serde_json::json!({
        "application": "Hoho Rejoiner", "version": VERSION, "monitor": monitor_state,
        "last_monitor_snapshot": monitor_snapshot,
        "configuration": if config.is_some() { "valid" } else { "not_configured_or_invalid" },
        "targets": config.as_ref().map(|value| value.targets.iter().map(|target| serde_json::json!({
            "name": target.name, "package": target.package, "enabled": target.enabled
        })).collect::<Vec<_>>()).unwrap_or_default()
    });
    if json { println!("{}", serde_json::to_string_pretty(&snapshot)?); return Ok(()); }
    ui::header("Hoho Rejoiner", VERSION);
    println!("  Monitor        {monitor_state}");
    match config {
        Some(value) => {
            ui::success(&format!("Configuration valid · {} target(s)", value.targets.len()));
            for target in value.targets {
                println!("  {:<22} {} · {}", target.name, target.package, if target.enabled { "enabled" } else { "disabled" });
            }
        }
        None => {
            ui::warning("No valid configuration found.");
            println!("  Run rejoiner setup to configure Roblox targets.");
        }
    }
    println!();
    println!("  Start          rejoiner start");
    println!("  Diagnostics    rejoiner doctor");
    println!("  Stop           Ctrl+C or rejoiner stop in a second Termux session");
    Ok(())
}
