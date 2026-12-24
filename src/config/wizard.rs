use super::migrate::{find_legacy_config, migrate_legacy_config};
use super::validate::{parse_public_place_id, valid_discord_webhook, valid_roblox_link};
use super::{AppConfig, TargetConfig};
use crate::{
    ocr,
    paths::AppPaths,
    platform, roblox_api,
    tui::{self, MenuItem, MenuSpec, ProgressSpec, ViewerLine, ViewerSpec},
    ui::{self, Tone},
};
use anyhow::{bail, Context, Result};
use std::{
    fs,
    io::{self, Write},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuOutcome {
    Exit,
    StartTarget(String),
    StartAll,
}

fn speed_label(config: &AppConfig) -> &'static str {
    if config.global.strictness == "fast"
        && config.global.ocr_probe_interval_seconds <= 6
        && config.global.disconnect_confirmations == 1
    {
        "FAST"
    } else if config.global.strictness == "conservative"
        && config.global.ocr_probe_interval_seconds >= 20
    {
        "LOW RAM"
    } else if config.global.strictness == "balanced"
        && config.global.ocr_probe_interval_seconds == 12
        && config.global.disconnect_confirmations == 2
    {
        "BALANCED"
    } else {
        "CUSTOM"
    }
}

fn platform_subtitle() -> &'static str {
    #[cfg(windows)]
    {
        "Windows · MuMuPlayer & ADB Controller"
    }
    #[cfg(not(windows))]
    {
        if platform::can_use_root_shell() {
            "Android · Termux (Root Mode)"
        } else {
            "Android · Termux (Non-Root / ADB)"
        }
    }
}

fn account_device_badge(account: &TargetConfig) -> (String, Tone) {
    if !account.enabled {
        return ("OFF".to_owned(), Tone::Red);
    }
    if let Some(vm) = account.mumu_vm_index {
        return (format!("VM {vm} · ON"), Tone::Green);
    }
    if account.adb_serial.is_some() {
        return ("ADB · ON".to_owned(), Tone::Green);
    }
    #[cfg(windows)]
    {
        ("UNASSIGNED".to_owned(), Tone::Amber)
    }
    #[cfg(not(windows))]
    {
        ("LOCAL · ON".to_owned(), Tone::Cyan)
    }
}

fn account_detail_line(account: &TargetConfig) -> String {
    let game = if account.game.is_empty() {
        "Custom"
    } else {
        &account.game
    };
    let dest = if !account.private_link.is_empty() {
        "Private link (hidden)".to_owned()
    } else if !account.access_code.is_empty() || !account.job_id.is_empty() {
        format!("Private server · Place {}", account.place_id)
    } else if !account.place_id.is_empty() {
        format!("Place {}", account.place_id)
    } else {
        "No destination".to_owned()
    };
    let transport = if let Some(vm) = account.mumu_vm_index {
        format!("MuMu VM {vm} (auto-start: {})", account.mumu_auto_start)
    } else if let Some(serial) = &account.adb_serial {
        format!("ADB {serial}")
    } else {
        #[cfg(windows)]
        {
            "No VM/ADB assigned".to_owned()
        }
        #[cfg(not(windows))]
        {
            "Local Android".to_owned()
        }
    };
    format!("{game} · {dest} · {} · {transport}", account.package)
}

fn prompt_target(
    index: usize,
    detected_packages: &[String],
    games: &std::collections::BTreeMap<String, String>,
) -> Result<TargetConfig> {
    println!();
    ui::info(&format!("Account {index}"));
    let default_name = if index == 1 {
        "Roblox".to_owned()
    } else {
        format!("Roblox {index}")
    };
    let name = prompt_default("Account name", &default_name)?;
    let suggested_package = detected_packages
        .first()
        .map(String::as_str)
        .unwrap_or("com.roblox.client");
    if detected_packages.is_empty() {
        ui::warning("No Roblox package was detected. Keep the suggested package or enter the package installed on this device.");
    } else {
        ui::success(&format!("Detected Roblox package: {suggested_package}"));
    }
    let package = prompt_default("Android package", suggested_package)?;

    let game_entries: Vec<(String, String)> =
        games.iter().map(|(k, v)| (k.clone(), v.clone())).collect();

    let mut game_spec = MenuSpec::new("SELECT ROBLOX EXPERIENCE", env!("CARGO_PKG_VERSION"))
        .subtitle(format!("Configuring destination for '{name}'"))
        .footer("↑↓ Select · Enter Confirm · S Search Roblox · C Custom");

    game_spec = game_spec.item(
        MenuItem::new("Search Roblox games by name")
            .hotkey('s')
            .badge("LIVE API", Tone::Cyan)
            .detail("Search Roblox experiences online and auto-fill Place ID"),
    );

    for (idx, (game_name, place_id)) in game_entries.iter().enumerate() {
        let mut item = MenuItem::new(game_name)
            .badge(format!("ID {place_id}"), Tone::Violet)
            .detail(format!("Saved catalogue game · Place ID {place_id}"));
        if idx < 9 {
            if let Some(digit) = char::from_digit((idx + 1) as u32, 10) {
                item = item.hotkey(digit);
            }
        }
        game_spec = game_spec.item(item);
    }

    game_spec = game_spec.item(
        MenuItem::new("Enter custom game / Place ID")
            .hotkey('c')
            .badge("CUSTOM", Tone::Muted)
            .detail("Type a game name and Place ID, URL, or private server link manually"),
    );

    let (mut game, default_place_id) = match tui::select(&game_spec)? {
        Some(0) => {
            if let Some(found) = prompt_roblox_game_search()? {
                (found.name, found.place_id)
            } else {
                (prompt_default("Game name", "Custom game")?, String::new())
            }
        }
        Some(idx) if idx <= game_entries.len() => {
            let (g_name, g_id) = &game_entries[idx - 1];
            (g_name.clone(), g_id.clone())
        }
        _ => (prompt_default("Game name", "Custom game")?, String::new()),
    };

    let mode_spec = MenuSpec::new("JOIN MODE", env!("CARGO_PKG_VERSION"))
        .subtitle(format!("How should '{name}' join {game}?"))
        .item(
            MenuItem::new("Public experience")
                .hotkey('1')
                .badge("PLACE ID / URL", Tone::Cyan)
                .detail("Join using a numeric Place ID or public roblox.com/games/... URL"),
        )
        .item(
            MenuItem::new("Private server — share / invite link")
                .hotkey('2')
                .badge("SHARE LINK", Tone::Violet)
                .detail("Paste a private server HTTPS share link or roblox:// deeplink"),
        )
        .item(
            MenuItem::new("Private server — Place ID + access code")
                .hotkey('3')
                .badge("ACCESS CODE", Tone::Amber)
                .detail("Join using a Place ID paired with a private server access code"),
        )
        .footer("↑↓ Select · Enter Confirm · Esc Default (Public)");

    let mode = tui::select(&mode_spec)?.map(|idx| idx + 1).unwrap_or(1);

    let (place_id, private_link, access_code, job_id) = match mode {
        1 => {
            let (place_id, verified_name) =
                prompt_verified_place_id("Place ID or public game URL", &default_place_id)?;
            if let Some(official) = verified_name {
                if game.trim().is_empty() || game.eq_ignore_ascii_case("custom game") {
                    game = official;
                }
            }
            (place_id, String::new(), String::new(), String::new())
        }
        2 => {
            let link = loop {
                let link = prompt("Private/share link: ")?;
                if valid_roblox_link(&link) {
                    break link;
                }
                ui::warning("That does not look like a supported Roblox HTTPS or roblox:// link. Try again.");
            };
            (String::new(), link, String::new(), String::new())
        }
        3 => {
            let (place_id, verified_name) = prompt_verified_place_id(
                "Experience Place ID or public game URL",
                &default_place_id,
            )?;
            if let Some(official) = verified_name {
                if game.trim().is_empty() || game.eq_ignore_ascii_case("custom game") {
                    game = official;
                }
            }
            let access_code = loop {
                let value = prompt("Private server access code: ")?;
                if !value.is_empty() {
                    break value;
                }
                ui::warning("The access code cannot be empty.");
            };
            let job_id = prompt("Specific Job ID (optional; press Enter to skip): ")?;
            (place_id, String::new(), access_code, job_id)
        }
        _ => unreachable!(),
    };

    let target = TargetConfig {
        name,
        package,
        game,
        place_id,
        private_link,
        access_code,
        job_id,
        ..TargetConfig::default()
    };
    AppConfig {
        targets: vec![target.clone()],
        ..AppConfig::default()
    }
    .validate()?;
    Ok(target)
}

fn prompt_roblox_game_search() -> Result<Option<roblox_api::RobloxGameInfo>> {
    loop {
        println!();
        let query = prompt("Search Roblox game name (blank to cancel): ")?;
        if query.is_empty() {
            return Ok(None);
        }
        ui::info("Searching Roblox experiences...");
        let outcome = roblox_api::search_games(&query, 10);
        if outcome.results.is_empty() {
            ui::warning("No games matched that search. Try another keyword.");
            continue;
        }

        let mut spec = MenuSpec::new("ROBLOX GAME SEARCH", env!("CARGO_PKG_VERSION"))
            .subtitle(format!("Query: \"{query}\""))
            .chip(format!("{} MATCHES", outcome.results.len()), Tone::Cyan)
            .footer("↑↓ Pick Game · Enter Auto-Fill · R Search Again · Esc Cancel");

        if outcome.from_fallback {
            spec = spec.banner(Some((
                Tone::Amber,
                "Roblox search API unavailable; showing built-in catalog matches.".into(),
            )));
        }

        for (idx, item) in outcome.results.iter().enumerate() {
            let players = roblox_api::format_player_count(item.playing);
            let badge_text = if players.is_empty() {
                format!("ID {}", item.place_id)
            } else {
                players
            };
            let creator_meta = if item.creator.is_empty() {
                format!("Place ID {}", item.place_id)
            } else {
                format!("Place ID {} · by {}", item.place_id, item.creator)
            };
            let mut row = MenuItem::new(&item.name)
                .badge(badge_text, Tone::Green)
                .detail(creator_meta);
            if idx < 9 {
                if let Some(digit) = char::from_digit((idx + 1) as u32, 10) {
                    row = row.hotkey(digit);
                }
            }
            spec = spec.item(row);
        }

        spec = spec
            .item(
                MenuItem::new("Search again")
                    .hotkey('r')
                    .badge("RETRY", Tone::Violet)
                    .detail("Enter a different game keyword"),
            )
            .item(
                MenuItem::new("Cancel")
                    .hotkey('b')
                    .detail("Return without selecting a game"),
            );

        let Some(choice) = tui::select(&spec)? else {
            return Ok(None);
        };
        if choice < outcome.results.len() {
            let selected = &outcome.results[choice];
            ui::success(&format!(
                "Selected {} (Place ID {})",
                selected.name, selected.place_id
            ));
            return Ok(Some(selected.clone()));
        }
        if choice == outcome.results.len() {
            continue;
        }
        return Ok(None);
    }
}

fn prompt_verified_place_id(
    label: &str,
    default_place_id: &str,
) -> Result<(String, Option<String>)> {
    loop {
        let value = prompt_default(label, default_place_id)?;
        let place_id = match parse_public_place_id(&value) {
            Ok(id) => id,
            Err(error) => {
                ui::warning(&format!("{error:#}"));
                continue;
            }
        };
        ui::info(&format!("Verifying Place ID {place_id} on Roblox..."));
        match roblox_api::verify_place_id(&place_id) {
            roblox_api::PlaceLookup::Valid(info) => {
                let players = roblox_api::format_player_count(info.playing);
                let suffix = if players.is_empty() {
                    String::new()
                } else {
                    format!(" · {players}")
                };
                ui::success(&format!(
                    "Verified on Roblox: {} (ID {}{suffix})",
                    info.name, info.place_id
                ));
                return Ok((place_id, Some(info.name)));
            }
            roblox_api::PlaceLookup::NotFound => {
                ui::warning(&format!(
                    "Place ID {place_id} was not found on Roblox. Double-check the number."
                ));
                if prompt_yes_no("Keep this Place ID anyway? [y/N]: ")? {
                    return Ok((place_id, None));
                }
            }
            roblox_api::PlaceLookup::Unavailable(reason) => {
                ui::info(&format!(
                    "Could not verify Place ID online ({reason}); keeping {place_id}."
                ));
                return Ok((place_id, None));
            }
        }
    }
}

fn prompt(label: &str) -> Result<String> {
    print!("{label}");
    io::stdout().flush()?;
    let mut value = String::new();
    if io::stdin().read_line(&mut value)? == 0 {
        bail!("Input ended before setup was completed.");
    }
    Ok(value.trim().to_owned())
}

fn prompt_default(label: &str, default: &str) -> Result<String> {
    let value = prompt(&format!("{label} [{default}]: "))?;
    Ok(if value.is_empty() {
        default.to_owned()
    } else {
        value
    })
}

fn prompt_yes_no(label: &str) -> Result<bool> {
    let answer = prompt(label)?;
    Ok(matches!(answer.to_ascii_lowercase().as_str(), "y" | "yes"))
}

fn prompt_u64(label: &str, default: u64) -> Result<u64> {
    let value = prompt_default(label, &default.to_string())?;
    value
        .parse()
        .with_context(|| format!("{label} must be a whole number"))
}

fn prompt_f64(label: &str, default: f64) -> Result<f64> {
    let value = prompt_default(label, &default.to_string())?;
    value
        .parse()
        .with_context(|| format!("{label} must be a number"))
}

pub fn run_add_target(paths: &AppPaths) -> Result<()> {
    paths.ensure_directories()?;
    let mut config = if paths.config_file.exists() {
        AppConfig::load(&paths.config_file)?
    } else {
        AppConfig::default()
    };
    let detected_packages = platform::installed_roblox_packages();
    let target = prompt_target(config.targets.len() + 1, &detected_packages, &config.games)?;
    if !target.game.is_empty() && !target.place_id.is_empty() {
        config
            .games
            .insert(target.game.clone(), target.place_id.clone());
    }
    config.targets.push(target);
    config.validate()?;
    config.save(&paths.config_file)?;
    ui::success("Account saved.");
    Ok(())
}

pub fn run_setup(paths: &AppPaths) -> Result<()> {
    paths.ensure_directories()?;
    ui::header("Hoho Rejoiner · Setup", env!("CARGO_PKG_VERSION"));
    println!("This guided setup saves Roblox accounts for the start menu.");
    println!("You can add more accounts later with 'rejoiner target add'.");
    println!("Private-server links and access codes are visible while you type.");

    if !paths.config_file.exists() {
        if let Some(source) = find_legacy_config() {
            let raw = fs::read_to_string(&source).with_context(|| {
                format!(
                    "Could not read existing configuration at {}",
                    source.display()
                )
            })?;
            let migrated = migrate_legacy_config(&raw).with_context(|| {
                format!(
                    "Could not import existing configuration from {}",
                    source.display()
                )
            })?;
            migrated.save(&paths.config_file)?;
            ui::success(&format!(
                "Imported existing settings from {}. The source file was left unchanged.",
                source.display()
            ));
            return Ok(());
        }
    }

    let mut config = if paths.config_file.exists() {
        let existing = AppConfig::load(&paths.config_file)?;
        let spec = MenuSpec::new("EXISTING CONFIGURATION FOUND", env!("CARGO_PKG_VERSION"))
            .subtitle(format!(
                "{} saved account(s) detected",
                existing.targets.len()
            ))
            .item(
                MenuItem::new("Add an account")
                    .hotkey('1')
                    .badge("KEEP", Tone::Green)
                    .detail("Keep all existing accounts and settings, and append a new one"),
            )
            .item(
                MenuItem::new("Replace configuration")
                    .hotkey('2')
                    .badge("RESET", Tone::Red)
                    .detail("Start fresh (requires typing REPLACE to confirm)"),
            )
            .item(
                MenuItem::new("Cancel")
                    .hotkey('3')
                    .detail("Exit setup without making changes"),
            )
            .footer("↑↓ Select · Enter Confirm · Esc Cancel");
        match tui::select(&spec)? {
            Some(0) => existing,
            Some(1) => {
                if prompt("Type REPLACE to confirm replacing all accounts and settings: ")?
                    != "REPLACE"
                {
                    ui::info("Existing configuration preserved. Setup cancelled.");
                    return Ok(());
                }
                AppConfig::default()
            }
            _ => {
                ui::info("Setup cancelled. Existing configuration preserved.");
                return Ok(());
            }
        }
    } else {
        AppConfig::default()
    };

    let detected_packages = platform::installed_roblox_packages();
    loop {
        let target = prompt_target(config.targets.len() + 1, &detected_packages, &config.games)?;
        if !target.game.is_empty() && !target.place_id.is_empty() {
            config
                .games
                .insert(target.game.clone(), target.place_id.clone());
        }
        config.targets.push(target);
        if !prompt_yes_no("Add another account? [y/N]: ")? {
            break;
        }
    }

    println!();
    ui::info("Recommended monitoring settings are ready to use.");
    if prompt_yes_no("Customize advanced retry and monitoring settings? [y/N]: ")? {
        config.global.strictness = prompt_default(
            "Detection strictness (fast/aggressive/balanced/conservative)",
            &config.global.strictness,
        )?;
        config.global.healthy_poll_seconds = prompt_f64(
            "Normal polling interval in seconds",
            config.global.healthy_poll_seconds,
        )?;
        config.global.suspect_poll_seconds = prompt_f64(
            "Suspect polling interval in seconds",
            config.global.suspect_poll_seconds,
        )?;
        config.global.loading_timeout_seconds = prompt_u64(
            "Launch verification timeout in seconds",
            config.global.loading_timeout_seconds,
        )?;
        config.global.recovery_cooldown_seconds = prompt_u64(
            "Initial recovery cooldown in seconds",
            config.global.recovery_cooldown_seconds,
        )?;
        config.global.max_backoff_seconds = prompt_u64(
            "Maximum retry backoff in seconds",
            config.global.max_backoff_seconds,
        )?;
        config.global.max_consecutive_failures = u32::try_from(prompt_u64(
            "Maximum consecutive failures before pausing",
            u64::from(config.global.max_consecutive_failures),
        )?)
        .context("Maximum consecutive failures is too large")?;
        config.global.backoff_multiplier = prompt_f64(
            "Exponential backoff multiplier",
            config.global.backoff_multiplier,
        )?;
    }

    if config.global.webhook_url.is_empty()
        && prompt_yes_no("Configure optional Discord notifications? [y/N]: ")?
    {
        config.global.webhook_url =
            rpassword::prompt_password("Discord webhook URL (input hidden): ")?;
    }

    config.validate()?;
    config.save(&paths.config_file)?;
    ui::success(&format!(
        "Setup complete. Saved {} game profile(s).",
        config.targets.len()
    ));
    #[cfg(not(windows))]
    if platform::cross_process_visibility_restricted() && !platform::can_use_root_shell() {
        println!();
        ui::warning("Android restricts local /proc visibility for non-root Termux on this device.");
        ui::info("To auto-monitor Roblox on a non-root phone without a PC:");
        println!("  1. Install ADB in Termux: pkg install android-tools");
        println!("  2. Enable Android Wireless Debugging (Developer options)");
        println!("  3. Open 'rejoiner' -> Wireless Debugging Setup (or run 'rejoiner guide')");
    }
    ui::info("Run 'rejoiner start' to choose which experience to join.");
    ui::info("Use 'rejoiner target list' to review saved profile names.");
    Ok(())
}

pub fn setup_guide_viewer_spec() -> ViewerSpec {
    #[cfg(windows)]
    {
        ViewerSpec::new("WINDOWS SETUP GUIDE", env!("CARGO_PKG_VERSION"))
            .subtitle("Windows · MuMuPlayer & ADB Controller")
            .chip("WINDOWS", Tone::Cyan)
            .line(ViewerLine::heading("1. MuMuPlayer & ADB Readiness"))
            .line(ViewerLine::entry(
                Tone::Cyan,
                "•",
                "Install MuMuPlayer and Android platform-tools (adb.exe on PATH or HOHO_ADB).",
            ))
            .line(ViewerLine::entry(
                Tone::Cyan,
                "•",
                "Optional: set HOHO_MUMU_CLI if MuMu is installed in a custom folder.",
            ))
            .line(ViewerLine::Blank)
            .line(ViewerLine::heading("2. Accounts & VM Binding"))
            .line(ViewerLine::entry(
                Tone::Green,
                "•",
                "Open Manage Accounts -> pick an account -> Assign MuMuPlayer VM (auto-starts VM and tracks ADB port).",
            ))
            .line(ViewerLine::entry(
                Tone::Green,
                "•",
                "Or bind a direct ADB serial / IP:PORT for external Android devices.",
            ))
            .line(ViewerLine::Blank)
            .line(ViewerLine::heading("3. Visual OCR & Monitoring"))
            .line(ViewerLine::entry(
                Tone::Violet,
                "•",
                "Install a Windows OCR language pack (Settings -> Time & language -> Language & region) for disconnect/kick/ban detection.",
            ))
            .line(ViewerLine::entry(
                Tone::Violet,
                "•",
                "Use Start Monitoring for single-account or bulk VM monitoring, and 'rejoiner stop' from another terminal to stop cleanly.",
            ))
            .line(ViewerLine::Divider)
            .line(ViewerLine::kv(
                "CLI Binary",
                format!("rejoiner-windows-x86_64-v{}.exe", env!("CARGO_PKG_VERSION")),
                Tone::Bright,
            ))
            .line(ViewerLine::kv("Temp Reports", "%TEMP%\\hoho-rejoiner\\reports", Tone::Muted))
            .allow_retry(false)
            .footer("↑↓ Scroll · PgUp/PgDn · Enter / Esc Back")
    }

    #[cfg(not(windows))]
    {
        ViewerSpec::new("ANDROID SETUP GUIDES", env!("CARGO_PKG_VERSION"))
            .subtitle("Termux Wireless Debugging & Standalone APK")
            .chip("ANDROID", Tone::Green)
            .line(ViewerLine::heading("OPTION 1 · Termux + Wireless Debugging (No PC, No Root)"))
            .line(ViewerLine::entry(
                Tone::Cyan,
                "1.",
                "In Termux: pkg update -y && pkg install -y android-tools",
            ))
            .line(ViewerLine::entry(
                Tone::Cyan,
                "2.",
                "Developer options -> Wireless debugging -> Pair device with pairing code (Split Screen).",
            ))
            .line(ViewerLine::entry(
                Tone::Cyan,
                "3.",
                "Connect: rejoiner adb connect IP:PORT",
            ))
            .line(ViewerLine::entry(
                Tone::Cyan,
                "4.",
                "Assign: rejoiner target device \"Account Name\" IP:PORT",
            ))
            .line(ViewerLine::entry(
                Tone::Cyan,
                "5.",
                "Start monitoring: rejoiner start",
            ))
            .line(ViewerLine::Blank)
            .line(ViewerLine::heading("OPTION 2 · Standalone Android APK (No Termux, No Root)"))
            .line(ViewerLine::entry(
                Tone::Green,
                "1.",
                "Install the Hoho Rejoiner APK and enter package + Place ID or private link.",
            ))
            .line(ViewerLine::entry(
                Tone::Green,
                "2.",
                "Android 13-15: if Accessibility is greyed out, Settings -> Apps -> Hoho Rejoiner -> 3-dot menu -> Allow restricted settings.",
            ))
            .line(ViewerLine::entry(
                Tone::Green,
                "3.",
                "Enable Accessibility, Unrestricted Battery, and Display Over Other Apps, then tap Start monitoring.",
            ))
            .allow_retry(false)
            .footer("↑↓ Scroll · PgUp/PgDn · Enter / Esc Back")
    }
}

pub fn print_setup_guides() {
    let spec = setup_guide_viewer_spec();
    let _ = tui::show_viewer(&spec);
}

pub fn run_menu(paths: &AppPaths) -> Result<MenuOutcome> {
    paths.ensure_directories()?;
    paths.cleanup_unused_data();
    if !paths.config_file.exists() {
        if let Some(source) = find_legacy_config() {
            let raw = fs::read_to_string(&source)?;
            let imported = migrate_legacy_config(&raw).with_context(|| {
                format!(
                    "Could not import legacy configuration from {}",
                    source.display()
                )
            })?;
            imported.save(&paths.config_file)?;
            ui::success(&format!(
                "Imported {} account(s) and {} game(s) from your old configuration.",
                imported.targets.len(),
                imported.games.len()
            ));
        } else {
            ui::header("Hoho Rejoiner · First setup", env!("CARGO_PKG_VERSION"));
            ui::info("No accounts are configured yet. Let's add your first Roblox account.");
            run_setup(paths)?;
        }
    }

    let mut banner: Option<(Tone, String)> = None;
    let mut last_idx: usize = 0;

    loop {
        if !paths.config_file.exists() {
            ui::info("No saved configuration exists. Run 'rejoiner setup' to add accounts.");
            return Ok(MenuOutcome::Exit);
        }
        let config = AppConfig::load(&paths.config_file)?;
        let enabled_count = config.targets.iter().filter(|t| t.enabled).count();
        let total_count = config.targets.len();
        let ocr_ready = ocr::is_available();

        #[cfg(not(windows))]
        if banner.is_none()
            && platform::cross_process_visibility_restricted()
            && !platform::can_use_root_shell()
        {
            let has_adb_assigned = config
                .targets
                .iter()
                .any(|t| t.enabled && t.adb_serial.is_some());
            if !crate::adb::AdbBackend::is_available() {
                banner = Some((
                    Tone::Amber,
                    "Non-root setup needed: install ADB ('pkg install android-tools'), then open Wireless Debugging Setup.".into(),
                ));
            } else if !has_adb_assigned {
                banner = Some((
                    Tone::Amber,
                    "Non-root setup needed: open Wireless Debugging Setup before starting monitor."
                        .into(),
                ));
            }
        }

        let mut spec = MenuSpec::new("HOHO REJOINER", env!("CARGO_PKG_VERSION"))
            .subtitle(platform_subtitle())
            .chip(
                format!("{enabled_count}/{total_count} ON"),
                if enabled_count > 0 {
                    Tone::Green
                } else {
                    Tone::Amber
                },
            )
            .chip(speed_label(&config), Tone::Cyan)
            .chip(
                if ocr_ready { "OCR READY" } else { "NO OCR" },
                if ocr_ready { Tone::Violet } else { Tone::Muted },
            )
            .banner(banner.take())
            .initial_selection(last_idx)
            .footer("↑↓ Navigate · Enter Select · 1-9 Hotkeys · Esc / Q Exit");

        #[cfg(windows)]
        {
            spec = spec
                .item(
                    MenuItem::new("Start Monitoring")
                        .hotkey('1')
                        .badge(format!("{enabled_count} READY"), Tone::Green)
                        .detail("Launch single account or bulk-monitor all enabled MuMu VMs"),
                )
                .item(
                    MenuItem::new("Manage Accounts")
                        .hotkey('2')
                        .badge(format!("{total_count} SAVED"), Tone::Cyan)
                        .detail("Add accounts, bind MuMu VMs or ADB devices, enable/disable, or delete"),
                )
                .item(
                    MenuItem::new("Manage Games")
                        .hotkey('3')
                        .badge(format!("{} GAMES", config.games.len()), Tone::Violet)
                        .detail("Search Roblox experiences live or manage your saved Place ID catalogue"),
                )
                .item(
                    MenuItem::new("Settings & Speed Presets")
                        .hotkey('4')
                        .badge(speed_label(&config), Tone::Cyan)
                        .detail("Switch Fast / Balanced / Low RAM presets, strictness, Discord webhook, or uninstall"),
                )
                .item(
                    MenuItem::new("Check for Updates")
                        .hotkey('5')
                        .badge("STABLE", Tone::Violet)
                        .detail("Verify and install SHA-256 checked releases from GitHub"),
                )
                .item(
                    MenuItem::new("Diagnostics (Doctor)")
                        .hotkey('6')
                        .badge(if ocr_ready { "OK" } else { "CHECK" }, Tone::Green)
                        .detail("Inspect MuMuPlayer VMs, ADB readiness, Windows OCR, and config health"),
                )
                .item(
                    MenuItem::new("Setup Guides")
                        .hotkey('7')
                        .detail("Step-by-step guides for Windows MuMu, Termux Wireless Debugging, and Android APK"),
                )
                .item(
                    MenuItem::new("Exit")
                        .hotkey('q')
                        .detail("Close Hoho Rejoiner cleanly"),
                );
        }

        #[cfg(not(windows))]
        {
            spec = spec
                .item(
                    MenuItem::new("Start Monitoring")
                        .hotkey('1')
                        .badge(format!("{enabled_count} READY"), Tone::Green)
                        .detail("Launch Roblox and watch for crashes, loading stalls, and disconnects"),
                )
                .item(
                    MenuItem::new("Manage Accounts")
                        .hotkey('2')
                        .badge(format!("{total_count} SAVED"), Tone::Cyan)
                        .detail("Add accounts, bind Wireless Debugging ADB devices, toggle, or delete"),
                )
                .item(
                    MenuItem::new("Manage Games")
                        .hotkey('3')
                        .badge(format!("{} GAMES", config.games.len()), Tone::Violet)
                        .detail("Search Roblox experiences live or manage your saved Place ID catalogue"),
                )
                .item(
                    MenuItem::new("Wireless Debugging Setup")
                        .hotkey('4')
                        .badge("NO-ROOT", Tone::Amber)
                        .detail("Pair and connect Android 11-15 Wireless Debugging without root or a PC"),
                )
                .item(
                    MenuItem::new("Setup Guides")
                        .hotkey('5')
                        .detail("Step-by-step guides for Termux Wireless Debugging and standalone Android APK"),
                )
                .item(
                    MenuItem::new("Settings & Speed Presets")
                        .hotkey('6')
                        .badge(speed_label(&config), Tone::Cyan)
                        .detail("Switch Fast / Balanced / Low RAM presets, strictness, Discord webhook, or uninstall"),
                )
                .item(
                    MenuItem::new("Check for Updates")
                        .hotkey('7')
                        .badge("STABLE", Tone::Violet)
                        .detail("Verify and install SHA-256 checked releases from GitHub"),
                )
                .item(
                    MenuItem::new("Diagnostics (Doctor)")
                        .hotkey('8')
                        .badge(if ocr_ready { "OK" } else { "CHECK" }, Tone::Green)
                        .detail("Inspect Termux environment, ADB/root access, Tesseract OCR, and config health"),
                )
                .item(
                    MenuItem::new("Exit")
                        .hotkey('q')
                        .detail("Close Hoho Rejoiner cleanly"),
                );
        }

        let Some(choice) = tui::select(&spec)? else {
            return Ok(MenuOutcome::Exit);
        };
        last_idx = choice;

        #[cfg(windows)]
        match choice {
            0 => match start_monitoring_picker(&config)? {
                Some(outcome) => return Ok(outcome),
                None => continue,
            },
            1 => manage_accounts_menu(paths)?,
            2 => manage_games_menu(paths)?,
            3 => {
                if manage_settings_menu(paths)? {
                    return Ok(MenuOutcome::Exit);
                }
            }
            4 => {
                if run_update_check_from_menu(paths)? {
                    return Ok(MenuOutcome::Exit);
                }
            }
            5 => {
                run_doctor_from_menu(paths, false)?;
            }
            6 => {
                print_setup_guides();
            }
            _ => return Ok(MenuOutcome::Exit),
        }

        #[cfg(not(windows))]
        match choice {
            0 => match start_monitoring_picker(&config)? {
                Some(outcome) => return Ok(outcome),
                None => continue,
            },
            1 => manage_accounts_menu(paths)?,
            2 => manage_games_menu(paths)?,
            3 => wireless_debugging_setup_menu(paths)?,
            4 => {
                print_setup_guides();
            }
            5 => {
                if manage_settings_menu(paths)? {
                    return Ok(MenuOutcome::Exit);
                }
            }
            6 => {
                if run_update_check_from_menu(paths)? {
                    return Ok(MenuOutcome::Exit);
                }
            }
            7 => {
                run_doctor_from_menu(paths, false)?;
            }
            _ => return Ok(MenuOutcome::Exit),
        }
    }
}

fn start_monitoring_picker(config: &AppConfig) -> Result<Option<MenuOutcome>> {
    if config.targets.is_empty() {
        ui::warning("No accounts configured. Add an account first.");
        return Ok(None);
    }

    let enabled_count = config.targets.iter().filter(|t| t.enabled).count();
    let mut banner: Option<(Tone, String)> = None;

    loop {
        let mut spec = MenuSpec::new("START MONITORING", env!("CARGO_PKG_VERSION"))
            .subtitle("Choose an account to monitor or start all enabled profiles")
            .chip(
                format!("{enabled_count}/{} ON", config.targets.len()),
                if enabled_count > 0 {
                    Tone::Green
                } else {
                    Tone::Amber
                },
            )
            .banner(banner.take())
            .footer("↑↓ Select · Enter Launch · A Start All · Esc Back");

        let bulk_first = enabled_count > 1;
        if bulk_first {
            spec = spec.item(
                MenuItem::new(format!("Start ALL enabled accounts ({enabled_count})"))
                    .hotkey('a')
                    .badge("BULK", Tone::Cyan)
                    .detail("Launch and monitor every enabled account in parallel"),
            );
        }

        let offset = usize::from(bulk_first);
        for (idx, account) in config.targets.iter().enumerate() {
            let (badge_text, badge_tone) = account_device_badge(account);
            let mut item = MenuItem::new(&account.name)
                .badge(badge_text, badge_tone)
                .detail(account_detail_line(account));
            if idx < 9 {
                if let Some(digit) = char::from_digit((idx + 1) as u32, 10) {
                    item = item.hotkey(digit);
                }
            }
            spec = spec.item(item);
        }

        spec = spec.item(
            MenuItem::new("Back")
                .hotkey('b')
                .detail("Return to Main Menu"),
        );

        let Some(choice) = tui::select(&spec)? else {
            return Ok(None);
        };

        if bulk_first && choice == 0 {
            return Ok(Some(MenuOutcome::StartAll));
        }
        if choice == spec.items.len().saturating_sub(1) {
            return Ok(None);
        }
        let target_idx = choice.saturating_sub(offset);
        if let Some(account) = config.targets.get(target_idx) {
            if !account.enabled {
                banner = Some((
                    Tone::Amber,
                    format!(
                        "'{}' is disabled. Enable it in Manage Accounts first.",
                        account.name
                    ),
                ));
                continue;
            }
            return Ok(Some(MenuOutcome::StartTarget(account.name.clone())));
        }
    }
}

fn run_doctor_from_menu(paths: &AppPaths, check_root: bool) -> Result<()> {
    loop {
        let paths_owned = paths.clone();
        let prog_spec = ProgressSpec::new("RUNNING DIAGNOSTICS", env!("CARGO_PKG_VERSION"))
            .subtitle(platform_subtitle())
            .initial_stage("Preparing environment checks...");
        let summary = tui::run_with_progress(&prog_spec, move |reporter| {
            crate::doctor::collect_with_progress(&paths_owned, check_root, &reporter)
        })?;

        let pass_count = summary.checks.iter().filter(|c| c.status == "PASS").count();
        let warn_count = summary
            .checks
            .iter()
            .filter(|c| c.status != "PASS" && c.status != "INFO")
            .count();

        let mut viewer = ViewerSpec::new("DIAGNOSTICS (DOCTOR)", env!("CARGO_PKG_VERSION"))
            .subtitle(platform_subtitle())
            .chip(format!("{pass_count} PASS"), Tone::Green)
            .chip(
                format!("{warn_count} WARN"),
                if warn_count == 0 {
                    Tone::Green
                } else {
                    Tone::Amber
                },
            )
            .banner(Some(if summary.failures > 0 {
                (Tone::Red, "One or more required checks failed.".into())
            } else if warn_count > 0 {
                (
                    Tone::Amber,
                    "Completed with warnings; review items below.".into(),
                )
            } else {
                (Tone::Green, "All checks passed.".into())
            }))
            .allow_retry(true)
            .footer("↑↓ Scroll · R Re-Run · Enter / Esc Back");

        viewer = viewer.line(ViewerLine::heading("CHECKS"));
        for check in &summary.checks {
            let (tone, icon) = match check.status {
                "PASS" => (Tone::Green, "✓"),
                "FAIL" => (Tone::Red, "✕"),
                "INFO" => (Tone::Cyan, "›"),
                _ => (Tone::Amber, "!"),
            };
            viewer = viewer.line(ViewerLine::entry(
                tone,
                icon,
                format!("{} · {}", check.name, check.detail),
            ));
        }

        if !summary.notes.is_empty() {
            viewer = viewer.line(ViewerLine::Blank);
            viewer = viewer.line(ViewerLine::heading("NOTES"));
            for note in &summary.notes {
                viewer = viewer.line(ViewerLine::entry(Tone::Muted, "›", note));
            }
        }

        if !summary.remediation_steps.is_empty() {
            viewer = viewer.line(ViewerLine::Blank);
            viewer = viewer.line(ViewerLine::heading("REMEDIATION"));
            for step in &summary.remediation_steps {
                viewer = viewer.line(ViewerLine::entry(Tone::Amber, "!", step));
            }
        }

        viewer = viewer.line(ViewerLine::Divider);
        viewer = viewer.line(ViewerLine::kv(
            "Temp report",
            summary.report_path.display().to_string(),
            Tone::Cyan,
        ));

        match tui::show_viewer(&viewer)? {
            tui::ViewerOutcome::Retry => continue,
            tui::ViewerOutcome::Back => return Ok(()),
        }
    }
}

/// Returns `true` when the menu should exit so an installed/scheduled update can take effect.
fn run_update_check_from_menu(paths: &AppPaths) -> Result<bool> {
    loop {
        let paths_owned = paths.clone();
        let prog_spec = ProgressSpec::new("CHECKING FOR UPDATES", env!("CARGO_PKG_VERSION"))
            .subtitle("GitHub Stable Channel · IPv4-first")
            .initial_stage("Connecting to GitHub...");
        let check = tui::run_with_progress(&prog_spec, move |reporter| {
            crate::update::check_manifest_with_progress(&paths_owned, true, &reporter)
        })?;

        match check {
            crate::update::ManifestCheck::Current { local, latest } => {
                let viewer = ViewerSpec::new("UPDATE CHECK", env!("CARGO_PKG_VERSION"))
                    .subtitle("GitHub Stable Channel")
                    .chip("UP TO DATE", Tone::Green)
                    .banner(Some((
                        Tone::Green,
                        "You are running the latest release.".into(),
                    )))
                    .line(ViewerLine::kv(
                        "Installed",
                        format!("v{local}"),
                        Tone::Bright,
                    ))
                    .line(ViewerLine::kv(
                        "Latest stable",
                        format!("v{latest}"),
                        Tone::Green,
                    ))
                    .allow_retry(true)
                    .footer("↑↓ Scroll · R Re-Check · Enter / Esc Back");
                if tui::show_viewer(&viewer)? == tui::ViewerOutcome::Retry {
                    continue;
                }
                return Ok(false);
            }
            crate::update::ManifestCheck::Disabled { version } => {
                let viewer = ViewerSpec::new("UPDATE CHECK", env!("CARGO_PKG_VERSION"))
                    .subtitle("GitHub Stable Channel")
                    .chip("PAUSED", Tone::Amber)
                    .banner(Some((
                        Tone::Amber,
                        "Updates are currently disabled by the maintainer.".into(),
                    )))
                    .line(ViewerLine::kv(
                        "Manifest version",
                        format!("v{version}"),
                        Tone::Muted,
                    ))
                    .allow_retry(true)
                    .footer("↑↓ Scroll · R Re-Check · Enter / Esc Back");
                if tui::show_viewer(&viewer)? == tui::ViewerOutcome::Retry {
                    continue;
                }
                return Ok(false);
            }
            crate::update::ManifestCheck::Unavailable(reason) => {
                let viewer = ViewerSpec::new("UPDATE CHECK", env!("CARGO_PKG_VERSION"))
                    .subtitle("GitHub Stable Channel")
                    .chip("OFFLINE", Tone::Red)
                    .banner(Some((Tone::Amber, "Update check is unavailable.".into())))
                    .line(ViewerLine::entry(Tone::Amber, "!", reason))
                    .line(ViewerLine::text(
                        "Check your network connection or firewall and press R to retry.",
                    ))
                    .allow_retry(true)
                    .footer("↑↓ Scroll · R Retry · Enter / Esc Back");
                if tui::show_viewer(&viewer)? == tui::ViewerOutcome::Retry {
                    continue;
                }
                return Ok(false);
            }
            crate::update::ManifestCheck::Available(update) => {
                let confirm_spec = MenuSpec::new("UPDATE AVAILABLE", env!("CARGO_PKG_VERSION"))
                    .subtitle("Verified SHA-256 GitHub Release")
                    .chip(format!("v{}", update.remote), Tone::Green)
                    .summary(format!("Installed: v{}  ->  Available: v{}", update.local, update.remote))
                    .item(
                        MenuItem::new(format!("Download and install v{}", update.remote))
                            .hotkey('1')
                            .badge("INSTALL", Tone::Green)
                            .detail("Download binary, verify SHA-256 checksum, and schedule replacement"),
                    )
                    .item(
                        MenuItem::new("Skip this update")
                            .hotkey('2')
                            .detail("Keep current version and return to menu"),
                    )
                    .footer("↑↓ Select · Enter Confirm · Esc Cancel");
                match tui::select(&confirm_spec)? {
                    Some(0) => {
                        let paths_owned = paths.clone();
                        let update_owned = update.clone();
                        let dl_spec =
                            ProgressSpec::new("INSTALLING UPDATE", env!("CARGO_PKG_VERSION"))
                                .subtitle(format!("v{} -> v{}", update.local, update.remote))
                                .initial_stage("Preparing download...");
                        match tui::run_with_progress(&dl_spec, move |reporter| {
                            crate::update::install_update_with_progress(
                                &paths_owned,
                                &update_owned,
                                &reporter,
                            )
                        }) {
                            Ok(()) => {
                                let msg = if cfg!(windows) {
                                    format!(
                                        "Downloaded v{}. Exiting so replacement can finish.",
                                        update.remote
                                    )
                                } else {
                                    format!(
                                        "Installed v{}. Relaunch Rejoiner to apply.",
                                        update.remote
                                    )
                                };
                                let viewer =
                                    ViewerSpec::new("UPDATE READY", env!("CARGO_PKG_VERSION"))
                                        .chip("INSTALLED", Tone::Green)
                                        .banner(Some((Tone::Green, msg)))
                                        .line(ViewerLine::kv(
                                            "Version",
                                            format!("v{}", update.remote),
                                            Tone::Green,
                                        ))
                                        .footer("Press Enter / Esc to exit and apply update");
                                let _ = tui::show_viewer(&viewer);
                                return Ok(true);
                            }
                            Err(error) => {
                                let viewer =
                                    ViewerSpec::new("UPDATE FAILED", env!("CARGO_PKG_VERSION"))
                                        .chip("FAILED", Tone::Red)
                                        .banner(Some((
                                            Tone::Red,
                                            "Update installation failed.".into(),
                                        )))
                                        .line(ViewerLine::entry(
                                            Tone::Red,
                                            "✕",
                                            format!("{error:#}"),
                                        ))
                                        .allow_retry(true)
                                        .footer("↑↓ Scroll · R Retry · Enter / Esc Back");
                                if tui::show_viewer(&viewer)? == tui::ViewerOutcome::Retry {
                                    continue;
                                }
                                return Ok(false);
                            }
                        }
                    }
                    _ => {
                        crate::update::record_declined_check(paths);
                        return Ok(false);
                    }
                }
            }
        }
    }
}

#[cfg(not(windows))]
fn wireless_debugging_setup_menu(paths: &AppPaths) -> Result<()> {
    let mut banner: Option<(Tone, String)> = None;
    loop {
        let adb_ready = crate::adb::AdbBackend::is_available();
        let spec = MenuSpec::new("WIRELESS DEBUGGING SETUP", env!("CARGO_PKG_VERSION"))
            .subtitle("No-Root Phone Setup (Android 11-15)")
            .chip(
                if adb_ready {
                    "ADB READY"
                } else {
                    "ADB MISSING"
                },
                if adb_ready { Tone::Green } else { Tone::Red },
            )
            .banner(banner.take().or_else(|| {
                if adb_ready {
                    None
                } else {
                    Some((
                        Tone::Amber,
                        "ADB not found. In Termux run: pkg install android-tools".into(),
                    ))
                }
            }))
            .item(
                MenuItem::new("Pair this phone (6-digit pairing code)")
                    .hotkey('1')
                    .badge("STEP 1", Tone::Cyan)
                    .detail("Open Developer options -> Wireless debugging in Split Screen"),
            )
            .item(
                MenuItem::new("Connect to Wireless Debugging (IP:PORT)")
                    .hotkey('2')
                    .badge("STEP 2", Tone::Green)
                    .detail("Connect to the main Wireless Debugging port and assign to an account"),
            )
            .item(
                MenuItem::new("Assign connected ADB device to account")
                    .hotkey('3')
                    .badge("BIND", Tone::Violet)
                    .detail("Link an already-connected ADB serial to a saved Roblox account"),
            )
            .item(
                MenuItem::new("List connected ADB devices")
                    .hotkey('4')
                    .detail("Inspect currently connected ADB endpoints and status"),
            )
            .item(
                MenuItem::new("Show full step-by-step setup guide")
                    .hotkey('5')
                    .detail("Display complete Wireless Debugging instructions"),
            )
            .item(
                MenuItem::new("Back")
                    .hotkey('b')
                    .detail("Return to Main Menu"),
            )
            .footer("↑↓ Select · Enter Confirm · 1-5 Hotkeys · Esc Back");

        let Some(choice) = tui::select(&spec)? else {
            return Ok(());
        };
        match choice {
            0 => {
                println!();
                ui::info("Open Developer options -> Wireless debugging -> Pair device with pairing code.");
                println!("  Tip: Use Split Screen so the pairing port and code stay active.");
                let endpoint = prompt("Pairing IP:PORT (example 192.168.1.5:37123): ")?;
                if endpoint.is_empty() {
                    continue;
                }
                let code = rpassword::prompt_password("6-digit pairing code (input hidden): ")?;
                match crate::adb::AdbBackend::pair(&endpoint, &code) {
                    Ok(()) => {
                        banner = Some((
                            Tone::Green,
                            "Paired! Now choose Step 2 with your main Wireless Debugging IP:PORT."
                                .into(),
                        ));
                    }
                    Err(error) => {
                        banner = Some((Tone::Amber, format!("{error:#}")));
                    }
                }
            }
            1 => {
                println!();
                ui::info("Read the main 'IP address & Port' on the Wireless debugging screen.");
                let endpoint = prompt("Wireless Debugging IP:PORT (example 127.0.0.1:41234): ")?;
                if endpoint.is_empty() {
                    continue;
                }
                match crate::adb::AdbBackend::connect(&endpoint) {
                    Ok(()) => {
                        if prompt_yes_no(
                            "Assign this Wireless Debugging endpoint to an account now? [y/N]: ",
                        )
                        .unwrap_or(false)
                        {
                            if let Some(msg) =
                                assign_adb_serial_to_account(paths, None, Some(&endpoint))?
                            {
                                banner = Some(msg);
                            }
                        } else {
                            banner = Some((Tone::Green, format!("Connected to {endpoint}.")));
                        }
                    }
                    Err(error) => {
                        banner = Some((Tone::Amber, format!("{error:#}")));
                    }
                }
            }
            2 => {
                if let Some(msg) = assign_adb_serial_to_account(paths, None, None)? {
                    banner = Some(msg);
                }
            }
            3 => {
                println!();
                ui::header("Connected ADB Devices", env!("CARGO_PKG_VERSION"));
                match crate::adb::AdbBackend::list_devices() {
                    Ok(devices) if devices.is_empty() => {
                        ui::info("No ADB devices connected yet. Choose Step 1 or Step 2 first.");
                    }
                    Ok(devices) => {
                        for device in devices {
                            println!(
                                "  {:<28} {:<14} {}",
                                device.serial, device.state, device.details
                            );
                        }
                    }
                    Err(error) => ui::warning(&format!("{error:#}")),
                }
                tui::pause_for_enter("Press Enter to return...");
            }
            4 => {
                print_setup_guides();
                tui::pause_for_enter("Press Enter to return...");
            }
            _ => return Ok(()),
        }
    }
}

fn pick_account_index(config: &AppConfig, title: &str, subtitle: &str) -> Result<Option<usize>> {
    if config.targets.is_empty() {
        return Ok(None);
    }
    let mut spec = MenuSpec::new(title, env!("CARGO_PKG_VERSION"))
        .subtitle(subtitle)
        .footer("↑↓ Select Account · Enter Confirm · Esc Cancel");
    for (idx, account) in config.targets.iter().enumerate() {
        let (badge_text, badge_tone) = account_device_badge(account);
        let mut item = MenuItem::new(&account.name)
            .badge(badge_text, badge_tone)
            .detail(account_detail_line(account));
        if idx < 9 {
            if let Some(digit) = char::from_digit((idx + 1) as u32, 10) {
                item = item.hotkey(digit);
            }
        }
        spec = spec.item(item);
    }
    spec = spec.item(MenuItem::new("Cancel").hotkey('b'));
    let Some(choice) = tui::select(&spec)? else {
        return Ok(None);
    };
    if choice >= config.targets.len() {
        return Ok(None);
    }
    Ok(Some(choice))
}

fn assign_adb_serial_to_account(
    paths: &AppPaths,
    preselected_account: Option<usize>,
    prefilled_serial: Option<&str>,
) -> Result<Option<(Tone, String)>> {
    let mut updated = AppConfig::load(&paths.config_file)?;
    if updated.targets.is_empty() {
        return Ok(Some((
            Tone::Amber,
            "Add an account before assigning an ADB device.".into(),
        )));
    }

    let account_idx = match preselected_account {
        Some(idx) if idx < updated.targets.len() => idx,
        _ => match pick_account_index(
            &updated,
            "ASSIGN ADB DEVICE",
            "Select which Roblox account to bind to an ADB serial or IP:PORT",
        )? {
            Some(idx) => idx,
            None => return Ok(None),
        },
    };

    let account_name = updated.targets[account_idx].name.clone();
    let chosen_serial: Option<String> = if let Some(serial) = prefilled_serial {
        Some(serial.to_owned())
    } else {
        let devices = match crate::adb::AdbBackend::list_devices() {
            Ok(devices) => devices,
            Err(error) => {
                ui::warning(&format!("Could not list ADB devices: {error:#}"));
                Vec::new()
            }
        };

        let mut spec = MenuSpec::new("CHOOSE ADB DEVICE", env!("CARGO_PKG_VERSION"))
            .subtitle(format!("Target account: {account_name}"))
            .chip(format!("{} FOUND", devices.len()), Tone::Cyan)
            .footer("↑↓ Select Device · Enter Bind · M Manual · 0 Clear · Esc Cancel");

        for (idx, device) in devices.iter().enumerate() {
            let tone = if device.state == "device" {
                Tone::Green
            } else {
                Tone::Amber
            };
            let mut item = MenuItem::new(&device.serial)
                .badge(device.state.to_uppercase(), tone)
                .detail(if device.details.is_empty() {
                    "Connected ADB endpoint".to_owned()
                } else {
                    device.details.clone()
                });
            if idx < 9 {
                if let Some(digit) = char::from_digit((idx + 1) as u32, 10) {
                    item = item.hotkey(digit);
                }
            }
            spec = spec.item(item);
        }

        spec = spec
            .item(
                MenuItem::new("Enter serial / IP:PORT manually")
                    .hotkey('m')
                    .badge("MANUAL", Tone::Violet)
                    .detail("Type a USB serial or Wireless Debugging host:port address"),
            )
            .item(
                MenuItem::new("Clear ADB assignment")
                    .hotkey('0')
                    .badge("UNBIND", Tone::Amber)
                    .detail("Remove the saved ADB device from this account"),
            )
            .item(MenuItem::new("Cancel").hotkey('b'));

        let Some(choice) = tui::select(&spec)? else {
            return Ok(None);
        };

        if choice < devices.len() {
            Some(devices[choice].serial.clone())
        } else if choice == devices.len() {
            println!();
            let manual = prompt("ADB serial or IP:PORT: ")?;
            if manual.is_empty() {
                return Ok(Some((Tone::Cyan, "Assignment unchanged.".into())));
            }
            Some(manual)
        } else if choice == devices.len() + 1 {
            None
        } else {
            return Ok(None);
        }
    };

    updated.targets[account_idx].adb_serial = chosen_serial.clone();
    if chosen_serial.is_some() {
        updated.targets[account_idx].mumu_vm_index = None;
    }
    updated.validate()?;
    updated.save(&paths.config_file)?;
    let msg = match chosen_serial {
        Some(serial) => format!("Account '{account_name}' now uses ADB device {serial}."),
        None => {
            #[cfg(windows)]
            {
                format!("Cleared ADB assignment for '{account_name}'.")
            }
            #[cfg(not(windows))]
            {
                format!("Cleared ADB assignment for '{account_name}' (local Android mode).")
            }
        }
    };
    Ok(Some((Tone::Green, msg)))
}

#[cfg(windows)]
fn assign_mumu_to_account(
    paths: &AppPaths,
    preselected_account: Option<usize>,
) -> Result<Option<(Tone, String)>> {
    let mut updated = AppConfig::load(&paths.config_file)?;
    if updated.targets.is_empty() {
        return Ok(Some((
            Tone::Amber,
            "Add an account before assigning a MuMu instance.".into(),
        )));
    }

    let account_idx = match preselected_account {
        Some(idx) if idx < updated.targets.len() => idx,
        _ => match pick_account_index(
            &updated,
            "ASSIGN MUMU INSTANCE",
            "Select which Roblox account to bind to a MuMuPlayer VM",
        )? {
            Some(idx) => idx,
            None => return Ok(None),
        },
    };

    let account_name = updated.targets[account_idx].name.clone();
    let instances = match crate::mumu::instances() {
        Ok(list) => list,
        Err(error) => {
            return Ok(Some((
                Tone::Amber,
                format!("Could not discover MuMuPlayer VMs: {error:#}"),
            )));
        }
    };
    let adb_devices = crate::adb::AdbBackend::list_devices().unwrap_or_default();

    let mut spec = MenuSpec::new("CHOOSE MUMU VM", env!("CARGO_PKG_VERSION"))
        .subtitle(format!("Target account: {account_name}"))
        .chip(format!("{} VMs", instances.len()), Tone::Cyan)
        .footer("↑↓ Select VM · Enter Bind · 0 Unassign · Esc Cancel");

    for (idx, instance) in instances.iter().enumerate() {
        let endpoint = instance.adb_endpoint();
        let adb_state = endpoint
            .as_deref()
            .and_then(|ep| adb_devices.iter().find(|d| d.serial == ep))
            .map(|d| d.state.as_str())
            .unwrap_or(if endpoint.is_some() {
                "not connected"
            } else {
                "stopped"
            });
        let assigned_other = updated
            .targets
            .iter()
            .enumerate()
            .find(|(other_idx, acc)| {
                *other_idx != account_idx && acc.mumu_vm_index == Some(instance.vm_index)
            })
            .map(|(_, acc)| acc.name.as_str());
        let assigned_self = updated.targets[account_idx].mumu_vm_index == Some(instance.vm_index);

        let (badge_text, badge_tone) = if assigned_self {
            ("CURRENT".to_owned(), Tone::Cyan)
        } else if assigned_other.is_some() {
            ("IN USE".to_owned(), Tone::Red)
        } else if instance.android_started {
            ("READY".to_owned(), Tone::Green)
        } else if instance.player_started {
            ("BOOTING".to_owned(), Tone::Amber)
        } else {
            ("STOPPED".to_owned(), Tone::Muted)
        };

        let owner_note = if assigned_self {
            "assigned to this account".to_owned()
        } else if let Some(owner) = assigned_other {
            format!("already assigned to {owner}")
        } else {
            "unassigned · auto-start enabled".to_owned()
        };

        let mut item = MenuItem::new(format!("VM {} · {}", instance.vm_index, instance.name))
            .badge(badge_text, badge_tone)
            .detail(format!(
                "Player: {} · Android: {} · ADB: {} · {owner_note}",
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
                adb_state
            ));
        if idx < 9 {
            if let Some(digit) = char::from_digit((idx + 1) as u32, 10) {
                item = item.hotkey(digit);
            }
        }
        spec = spec.item(item);
    }

    spec = spec
        .item(
            MenuItem::new("Remove MuMu assignment")
                .hotkey('0')
                .badge("UNBIND", Tone::Amber)
                .detail("Clear this account's MuMuPlayer VM link"),
        )
        .item(MenuItem::new("Cancel").hotkey('b'));

    let Some(choice) = tui::select(&spec)? else {
        return Ok(None);
    };

    if choice == instances.len() {
        updated.targets[account_idx].mumu_vm_index = None;
        updated.validate()?;
        updated.save(&paths.config_file)?;
        return Ok(Some((
            Tone::Green,
            format!("Removed MuMu assignment for '{account_name}'."),
        )));
    }
    if choice > instances.len() {
        return Ok(None);
    }

    let instance = &instances[choice];
    let vm_index = instance.vm_index;
    if updated
        .targets
        .iter()
        .enumerate()
        .any(|(idx, other)| idx != account_idx && other.mumu_vm_index == Some(vm_index))
    {
        return Ok(Some((
            Tone::Amber,
            format!("MuMu VM {vm_index} is already assigned to another account."),
        )));
    }

    let account = &mut updated.targets[account_idx];
    account.adb_serial = None;
    account.mumu_vm_index = Some(vm_index);
    account.mumu_auto_start = true;
    updated.validate()?;
    updated.save(&paths.config_file)?;

    let extra = if !instance.player_started {
        " (will auto-start when monitoring begins)"
    } else {
        ""
    };
    Ok(Some((
        Tone::Green,
        format!(
            "Assigned '{account_name}' -> MuMu VM {vm_index} ({}){extra}.",
            instance.name
        ),
    )))
}

fn toggle_account(paths: &AppPaths, idx: usize) -> Result<(Tone, String)> {
    let mut updated = AppConfig::load(&paths.config_file)?;
    let Some(account) = updated.targets.get_mut(idx) else {
        return Ok((Tone::Amber, "Account no longer exists.".into()));
    };
    account.enabled = !account.enabled;
    let name = account.name.clone();
    let enabled = account.enabled;
    if !updated.targets.iter().any(|target| target.enabled) {
        return Ok((
            Tone::Amber,
            "At least one account must remain enabled.".into(),
        ));
    }
    updated.save(&paths.config_file)?;
    Ok((
        Tone::Green,
        format!(
            "Account '{name}' {}.",
            if enabled { "enabled" } else { "disabled" }
        ),
    ))
}

/// Returns `(removed_last_account, status_banner)`.
fn delete_account(paths: &AppPaths, idx: usize) -> Result<(bool, (Tone, String))> {
    let mut updated = AppConfig::load(&paths.config_file)?;
    let Some(target) = updated.targets.get(idx) else {
        return Ok((false, (Tone::Amber, "Account no longer exists.".into())));
    };
    let name = target.name.clone();
    println!();
    if prompt(&format!("Type DELETE to remove '{name}': "))? != "DELETE" {
        return Ok((false, (Tone::Cyan, "Deletion cancelled.".into())));
    }
    updated.targets.remove(idx);
    if updated.targets.is_empty() {
        let _ = fs::remove_file(&paths.config_file);
        ui::success(&format!(
            "Removed final account '{name}' and cleared configuration. Run Setup to add accounts again."
        ));
        return Ok((
            true,
            (Tone::Green, format!("Removed final account '{name}'.")),
        ));
    }
    let mut msg = format!("Removed account '{name}'.");
    if !updated.targets.iter().any(|target| target.enabled) {
        updated.targets[0].enabled = true;
        msg = format!(
            "Removed '{name}' and enabled '{}' so configuration stays valid.",
            updated.targets[0].name
        );
    }
    updated.save(&paths.config_file)?;
    Ok((false, (Tone::Green, msg)))
}

fn account_action_menu(paths: &AppPaths, idx: usize) -> Result<(bool, Option<(Tone, String)>)> {
    let config = AppConfig::load(&paths.config_file)?;
    let Some(account) = config.targets.get(idx) else {
        return Ok((false, None));
    };
    let (badge_text, badge_tone) = account_device_badge(account);
    let mut spec = MenuSpec::new(
        format!("ACCOUNT · {}", account.name),
        env!("CARGO_PKG_VERSION"),
    )
    .subtitle(account_detail_line(account))
    .chip(badge_text, badge_tone)
    .footer("↑↓ Select Action · Enter Confirm · Esc Back");

    #[cfg(windows)]
    {
        spec = spec
            .item(
                MenuItem::new("Assign MuMuPlayer VM")
                    .hotkey('m')
                    .badge("MUMU", Tone::Cyan)
                    .detail("Bind this account to a MuMu VM with auto-start support"),
            )
            .item(
                MenuItem::new("Assign ADB device")
                    .hotkey('w')
                    .badge("ADB", Tone::Violet)
                    .detail("Bind directly to a USB phone, Wireless Debugging IP:PORT, or other emulator"),
            )
            .item(
                MenuItem::new(if account.enabled {
                    "Disable account"
                } else {
                    "Enable account"
                })
                .hotkey('t')
                .badge(if account.enabled { "TURN OFF" } else { "TURN ON" }, Tone::Amber)
                .detail("Toggle whether this account is included in bulk monitoring"),
            )
            .item(
                MenuItem::new("Delete account")
                    .hotkey('d')
                    .badge("DELETE", Tone::Red)
                    .detail("Permanently remove this profile from config.json"),
            )
            .item(MenuItem::new("Back").hotkey('b'));
    }

    #[cfg(not(windows))]
    {
        spec = spec
            .item(
                MenuItem::new("Assign ADB / Wireless Debugging device")
                    .hotkey('w')
                    .badge("ADB", Tone::Violet)
                    .detail("Bind this account to a Wireless Debugging IP:PORT or clear back to local mode"),
            )
            .item(
                MenuItem::new(if account.enabled {
                    "Disable account"
                } else {
                    "Enable account"
                })
                .hotkey('t')
                .badge(if account.enabled { "TURN OFF" } else { "TURN ON" }, Tone::Amber)
                .detail("Toggle whether this account is included in monitoring"),
            )
            .item(
                MenuItem::new("Delete account")
                    .hotkey('d')
                    .badge("DELETE", Tone::Red)
                    .detail("Permanently remove this profile from config.json"),
            )
            .item(MenuItem::new("Back").hotkey('b'));
    }

    let Some(choice) = tui::select(&spec)? else {
        return Ok((false, None));
    };

    #[cfg(windows)]
    match choice {
        0 => Ok((false, assign_mumu_to_account(paths, Some(idx))?)),
        1 => Ok((false, assign_adb_serial_to_account(paths, Some(idx), None)?)),
        2 => Ok((false, Some(toggle_account(paths, idx)?))),
        3 => {
            let (removed_last, msg) = delete_account(paths, idx)?;
            Ok((removed_last, Some(msg)))
        }
        _ => Ok((false, None)),
    }

    #[cfg(not(windows))]
    match choice {
        0 => Ok((false, assign_adb_serial_to_account(paths, Some(idx), None)?)),
        1 => Ok((false, Some(toggle_account(paths, idx)?))),
        2 => {
            let (removed_last, msg) = delete_account(paths, idx)?;
            Ok((removed_last, Some(msg)))
        }
        _ => Ok((false, None)),
    }
}

fn manage_accounts_menu(paths: &AppPaths) -> Result<()> {
    let mut banner: Option<(Tone, String)> = None;
    loop {
        if !paths.config_file.exists() {
            return Ok(());
        }
        let config = AppConfig::load(&paths.config_file)?;
        let enabled_count = config.targets.iter().filter(|t| t.enabled).count();

        let mut spec = MenuSpec::new("MANAGE ACCOUNTS", env!("CARGO_PKG_VERSION"))
            .subtitle("Select an account to configure it, or choose an action below")
            .chip(
                format!("{enabled_count}/{} ON", config.targets.len()),
                if enabled_count > 0 {
                    Tone::Green
                } else {
                    Tone::Amber
                },
            )
            .banner(banner.take())
            .footer("↑↓ Navigate · Enter Edit Account · A Add · M/W Assign · Esc Back");

        if config.targets.is_empty() {
            spec = spec.summary("No accounts saved yet. Choose 'Add account' below.");
        }

        for (idx, account) in config.targets.iter().enumerate() {
            let (badge_text, badge_tone) = account_device_badge(account);
            let game = if account.game.is_empty() {
                "Custom"
            } else {
                &account.game
            };
            let mut item = MenuItem::new(format!("{} · {game}", account.name))
                .badge(badge_text, badge_tone)
                .detail(account_detail_line(account));
            if idx < 9 {
                if let Some(digit) = char::from_digit((idx + 1) as u32, 10) {
                    item = item.hotkey(digit);
                }
            }
            spec = spec.item(item);
        }

        let target_count = config.targets.len();
        spec = spec.item(
            MenuItem::new("+ Add new account")
                .hotkey('a')
                .badge("NEW", Tone::Cyan)
                .detail("Add another Roblox profile with game search or custom Place ID / link"),
        );

        #[cfg(windows)]
        {
            spec = spec
                .item(
                    MenuItem::new("Assign MuMu instance")
                        .hotkey('m')
                        .badge("MUMU", Tone::Violet)
                        .detail("Bind an account to a MuMuPlayer VM (auto-tracks ADB port + auto-start)"),
                )
                .item(
                    MenuItem::new("Assign ADB device")
                        .hotkey('w')
                        .badge("ADB", Tone::Muted)
                        .detail("Bind an account to a USB phone, Wireless Debugging IP:PORT, or non-MuMu emulator"),
                );
        }

        #[cfg(not(windows))]
        {
            spec = spec.item(
                MenuItem::new("Assign ADB / Wireless Debugging device")
                    .hotkey('w')
                    .badge("ADB", Tone::Violet)
                    .detail("Bind an account to a Wireless Debugging IP:PORT or clear back to local mode"),
            );
        }

        spec = spec
            .item(
                MenuItem::new("Toggle account ON/OFF")
                    .hotkey('t')
                    .detail("Enable or disable an account without deleting it"),
            )
            .item(
                MenuItem::new("Delete account")
                    .hotkey('d')
                    .badge("REMOVE", Tone::Red)
                    .detail("Remove a saved account profile"),
            )
            .item(
                MenuItem::new("Back")
                    .hotkey('b')
                    .detail("Return to Main Menu"),
            );

        let Some(choice) = tui::select(&spec)? else {
            return Ok(());
        };

        if choice < target_count {
            let (removed_last, msg) = account_action_menu(paths, choice)?;
            if removed_last {
                return Ok(());
            }
            banner = msg;
            continue;
        }

        let action_offset = choice - target_count;
        #[cfg(windows)]
        match action_offset {
            0 => {
                run_add_target(paths)?;
                banner = Some((Tone::Green, "New account added.".into()));
            }
            1 => {
                banner = assign_mumu_to_account(paths, None)?;
            }
            2 => {
                banner = assign_adb_serial_to_account(paths, None, None)?;
            }
            3 => {
                if let Some(idx) = pick_account_index(
                    &config,
                    "TOGGLE ACCOUNT",
                    "Choose which account to enable or disable",
                )? {
                    banner = Some(toggle_account(paths, idx)?);
                }
            }
            4 => {
                if let Some(idx) = pick_account_index(
                    &config,
                    "DELETE ACCOUNT",
                    "Choose which account to permanently remove",
                )? {
                    let (removed_last, msg) = delete_account(paths, idx)?;
                    if removed_last {
                        return Ok(());
                    }
                    banner = Some(msg);
                }
            }
            _ => return Ok(()),
        }

        #[cfg(not(windows))]
        match action_offset {
            0 => {
                run_add_target(paths)?;
                banner = Some((Tone::Green, "New account added.".into()));
            }
            1 => {
                banner = assign_adb_serial_to_account(paths, None, None)?;
            }
            2 => {
                if let Some(idx) = pick_account_index(
                    &config,
                    "TOGGLE ACCOUNT",
                    "Choose which account to enable or disable",
                )? {
                    banner = Some(toggle_account(paths, idx)?);
                }
            }
            3 => {
                if let Some(idx) = pick_account_index(
                    &config,
                    "DELETE ACCOUNT",
                    "Choose which account to permanently remove",
                )? {
                    let (removed_last, msg) = delete_account(paths, idx)?;
                    if removed_last {
                        return Ok(());
                    }
                    banner = Some(msg);
                }
            }
            _ => return Ok(()),
        }
    }
}

fn manage_games_menu(paths: &AppPaths) -> Result<()> {
    let mut banner: Option<(Tone, String)> = None;
    loop {
        let mut config = AppConfig::load(&paths.config_file)?;
        let entries: Vec<(String, String)> = config
            .games
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();

        let mut spec = MenuSpec::new("MANAGE GAMES", env!("CARGO_PKG_VERSION"))
            .subtitle("Saved Roblox experiences catalogue")
            .chip(format!("{} SAVED", entries.len()), Tone::Violet)
            .banner(banner.take())
            .footer("↑↓ Select · S Search Roblox · A Add Manually · D Delete · Esc Back");

        if entries.is_empty() {
            spec = spec.summary("No saved games yet. Search Roblox or add a Place ID below.");
        } else {
            for (name, place_id) in &entries {
                spec = spec.summary(format!("• {name} — Place ID {place_id}"));
            }
        }

        spec = spec
            .item(
                MenuItem::new("Search Roblox games by name")
                    .hotkey('s')
                    .badge("LIVE API", Tone::Cyan)
                    .detail(
                        "Query Roblox experiences and add a verified Place ID to your catalogue",
                    ),
            )
            .item(
                MenuItem::new("Add game manually")
                    .hotkey('a')
                    .badge("PLACE ID", Tone::Green)
                    .detail("Enter a numeric Place ID or public Roblox game URL"),
            )
            .item(
                MenuItem::new("Delete saved game")
                    .hotkey('d')
                    .badge("REMOVE", Tone::Red)
                    .disabled(entries.is_empty())
                    .detail(
                        "Remove an entry from your catalogue (account destinations stay intact)",
                    ),
            )
            .item(
                MenuItem::new("Back")
                    .hotkey('b')
                    .detail("Return to Main Menu"),
            );

        let Some(choice) = tui::select(&spec)? else {
            return Ok(());
        };

        match choice {
            0 => {
                if let Some(found) = prompt_roblox_game_search()? {
                    let saved_name = found.name.clone();
                    config.games.insert(found.name, found.place_id);
                    config.save(&paths.config_file)?;
                    banner = Some((Tone::Green, format!("Saved '{saved_name}' to catalogue.")));
                }
            }
            1 => {
                println!();
                let (place_id, verified_name) =
                    prompt_verified_place_id("Place ID or public game URL", "")?;
                let default_name = verified_name.as_deref().unwrap_or("");
                let name = if default_name.is_empty() {
                    prompt("Game name: ")?
                } else {
                    prompt_default("Game name", default_name)?
                };
                if name.trim().is_empty() {
                    banner = Some((Tone::Amber, "Game name cannot be empty.".into()));
                    continue;
                }
                let trimmed = name.trim().to_owned();
                config.games.insert(trimmed.clone(), place_id);
                config.save(&paths.config_file)?;
                banner = Some((Tone::Green, format!("Saved '{trimmed}' to catalogue.")));
            }
            2 => {
                let mut del_spec = MenuSpec::new("DELETE GAME", env!("CARGO_PKG_VERSION"))
                    .subtitle("Select a catalogue entry to remove")
                    .footer("↑↓ Select · Enter Delete · Esc Cancel");
                for (idx, (name, place_id)) in entries.iter().enumerate() {
                    let mut item = MenuItem::new(name)
                        .badge(format!("ID {place_id}"), Tone::Muted)
                        .detail("Existing account destinations are not affected");
                    if idx < 9 {
                        if let Some(digit) = char::from_digit((idx + 1) as u32, 10) {
                            item = item.hotkey(digit);
                        }
                    }
                    del_spec = del_spec.item(item);
                }
                del_spec = del_spec.item(MenuItem::new("Cancel").hotkey('b'));
                let Some(pick) = tui::select(&del_spec)? else {
                    continue;
                };
                if let Some((name, _)) = entries.get(pick) {
                    println!();
                    if prompt(&format!(
                        "Type DELETE to remove '{name}' from the catalogue: "
                    ))? != "DELETE"
                    {
                        banner = Some((Tone::Cyan, "Deletion cancelled.".into()));
                        continue;
                    }
                    config.games.remove(name);
                    config.save(&paths.config_file)?;
                    banner = Some((Tone::Green, format!("Removed '{name}' from catalogue.")));
                }
            }
            _ => return Ok(()),
        }
    }
}

fn manage_settings_menu(paths: &AppPaths) -> Result<bool> {
    let mut config = AppConfig::load(&paths.config_file)?;
    let mut banner: Option<(Tone, String)> = None;

    loop {
        let webhook_configured = !config.global.webhook_url.is_empty();
        let spec = MenuSpec::new("SETTINGS & TIMING", env!("CARGO_PKG_VERSION"))
            .subtitle("Recovery speed, OCR cadence, strictness, and webhooks")
            .chip(speed_label(&config), Tone::Cyan)
            .chip(
                if webhook_configured {
                    "WEBHOOK ON"
                } else {
                    "WEBHOOK OFF"
                },
                if webhook_configured {
                    Tone::Green
                } else {
                    Tone::Muted
                },
            )
            .banner(banner.take())
            .summary(format!(
                "Strictness: {} · Poll: {}s / {}s suspect",
                config.global.strictness,
                config.global.healthy_poll_seconds,
                config.global.suspect_poll_seconds
            ))
            .summary(format!(
                "OCR: every {}s ({} confirm) · Cooldown: {}s · Timeout: {}s",
                config.global.ocr_probe_interval_seconds,
                config.global.disconnect_confirmations,
                config.global.recovery_cooldown_seconds,
                config.global.loading_timeout_seconds
            ))
            .item(
                MenuItem::new("Speed preset")
                    .hotkey('1')
                    .badge(speed_label(&config), Tone::Cyan)
                    .detail("One-click Fast, Balanced (default), or Conservative / Low RAM profile"),
            )
            .item(
                MenuItem::new("Custom speed & timing")
                    .hotkey('2')
                    .detail("Fine-tune process poll, OCR interval, disconnect confirmations, and cooldown"),
            )
            .item(
                MenuItem::new("Detection strictness")
                    .hotkey('3')
                    .badge(config.global.strictness.to_uppercase(), Tone::Violet)
                    .detail("Choose how many consecutive missing-process checks trigger a relaunch"),
            )
            .item(
                MenuItem::new("Configure Discord webhook")
                    .hotkey('4')
                    .badge(
                        if webhook_configured { "SET" } else { "NONE" },
                        if webhook_configured {
                            Tone::Green
                        } else {
                            Tone::Muted
                        },
                    )
                    .detail("Receive instant async Discord alerts on crashes, disconnects, kicks, and bans"),
            )
            .item(
                MenuItem::new("Clear Discord webhook")
                    .hotkey('5')
                    .disabled(!webhook_configured)
                    .detail("Remove the stored Discord webhook URL from config.json"),
            )
            .item(
                MenuItem::new("Uninstall Hoho Rejoiner")
                    .hotkey('6')
                    .badge("DANGER", Tone::Red)
                    .detail("Remove binary, saved configuration, logs, and PATH / alias entries"),
            )
            .item(
                MenuItem::new("Back")
                    .hotkey('b')
                    .detail("Return to Main Menu"),
            )
            .footer("↑↓ Select · Enter Confirm · 1-6 Hotkeys · Esc Back");

        let Some(choice) = tui::select(&spec)? else {
            return Ok(false);
        };

        match choice {
            0 => {
                let preset_spec = MenuSpec::new("SPEED PRESET", env!("CARGO_PKG_VERSION"))
                    .subtitle("Choose how aggressively Hoho Rejoiner detects crashes and disconnects")
                    .item(
                        MenuItem::new("Fast")
                            .hotkey('1')
                            .badge("FASTEST", Tone::Green)
                            .detail("0.8s poll · 6s OCR · 1 confirmation · 5s cooldown (best for demos & active farming)"),
                    )
                    .item(
                        MenuItem::new("Balanced (Default)")
                            .hotkey('2')
                            .badge("RECOMMENDED", Tone::Cyan)
                            .detail("1.5s poll · 12s OCR · 2 confirmations · 12s cooldown"),
                    )
                    .item(
                        MenuItem::new("Conservative / Low RAM")
                            .hotkey('3')
                            .badge("LOW CPU", Tone::Violet)
                            .detail("3.0s poll · 20s OCR · 2 confirmations · 20s cooldown"),
                    )
                    .item(MenuItem::new("Cancel").hotkey('b'))
                    .footer("↑↓ Select Preset · Enter Apply · Esc Cancel");
                let preset = match tui::select(&preset_spec)? {
                    Some(0) => "fast",
                    Some(1) => "balanced",
                    Some(2) => "conservative",
                    _ => continue,
                };
                if let Err(error) = config.global.apply_speed_preset(preset) {
                    banner = Some((Tone::Amber, error));
                    continue;
                }
                config.save(&paths.config_file)?;
                banner = Some((Tone::Green, format!("Applied '{preset}' speed preset.")));
            }
            1 => {
                println!();
                let healthy = prompt_f64(
                    "Normal process-check interval in seconds (0.2-3600)",
                    config.global.healthy_poll_seconds,
                )?;
                let suspect = prompt_f64(
                    "Suspect re-check interval in seconds (0.2-3600)",
                    config.global.suspect_poll_seconds,
                )?;
                let ocr_interval = prompt_u64(
                    "Error-screen OCR scan interval in seconds (3-300)",
                    config.global.ocr_probe_interval_seconds,
                )?;
                let confirmations = prompt_u64(
                    "Disconnect OCR confirmations before rejoin (1-5)",
                    u64::from(config.global.disconnect_confirmations),
                )?;
                let cooldown = prompt_u64(
                    "Recovery cooldown in seconds (1-86400)",
                    config.global.recovery_cooldown_seconds,
                )?;
                let loading = prompt_u64(
                    "Launch verification timeout in seconds (5-3600)",
                    config.global.loading_timeout_seconds,
                )?;
                let mut candidate = config.clone();
                candidate.global.healthy_poll_seconds = healthy;
                candidate.global.suspect_poll_seconds = suspect;
                candidate.global.ocr_probe_interval_seconds = ocr_interval;
                candidate.global.disconnect_confirmations =
                    confirmations.min(u64::from(u32::MAX)) as u32;
                candidate.global.recovery_cooldown_seconds = cooldown;
                candidate.global.loading_timeout_seconds = loading;
                if let Err(error) = candidate.validate() {
                    banner = Some((Tone::Amber, format!("{error:#}")));
                    continue;
                }
                config = candidate;
                config.save(&paths.config_file)?;
                banner = Some((Tone::Green, "Custom speed & timing settings saved.".into()));
            }
            2 => {
                let strict_spec = MenuSpec::new("DETECTION STRICTNESS", env!("CARGO_PKG_VERSION"))
                    .subtitle("Consecutive missing-process checks required before relaunch")
                    .item(
                        MenuItem::new("Fast")
                            .hotkey('1')
                            .badge("1 CHECK", Tone::Green)
                            .detail("Relaunch immediately on the first absent-process check"),
                    )
                    .item(
                        MenuItem::new("Aggressive")
                            .hotkey('2')
                            .badge("2 CHECKS", Tone::Cyan)
                            .detail("Confirm absence across 2 quick checks"),
                    )
                    .item(
                        MenuItem::new("Balanced")
                            .hotkey('3')
                            .badge("3 CHECKS", Tone::Violet)
                            .detail("Default balance between speed and false-positive resistance"),
                    )
                    .item(
                        MenuItem::new("Conservative")
                            .hotkey('4')
                            .badge("4 CHECKS", Tone::Amber)
                            .detail("Wait for 4 consecutive absent checks before relaunching"),
                    )
                    .item(MenuItem::new("Cancel").hotkey('b'))
                    .footer("↑↓ Select · Enter Apply · Esc Cancel");
                let strictness = match tui::select(&strict_spec)? {
                    Some(0) => "fast",
                    Some(1) => "aggressive",
                    Some(2) => "balanced",
                    Some(3) => "conservative",
                    _ => continue,
                };
                config.global.strictness = strictness.into();
                config.save(&paths.config_file)?;
                banner = Some((
                    Tone::Green,
                    format!("Detection strictness set to '{strictness}'."),
                ));
            }
            3 => {
                println!();
                let value = rpassword::prompt_password("Discord webhook URL (input hidden): ")?;
                if !valid_discord_webhook(&value) {
                    banner = Some((
                        Tone::Amber,
                        "That is not a valid Discord webhook URL.".into(),
                    ));
                    continue;
                }
                config.global.webhook_url = value;
                config.save(&paths.config_file)?;
                banner = Some((Tone::Green, "Discord webhook saved.".into()));
            }
            4 => {
                config.global.webhook_url.clear();
                config.save(&paths.config_file)?;
                banner = Some((Tone::Green, "Discord webhook cleared.".into()));
            }
            5 => {
                if crate::uninstall::run(paths, false)? {
                    return Ok(true);
                }
            }
            _ => return Ok(false),
        }
    }
}
