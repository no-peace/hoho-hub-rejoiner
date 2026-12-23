use super::migrate::{find_legacy_config, migrate_legacy_config};
use super::validate::{parse_public_place_id, valid_discord_webhook, valid_roblox_link};
use super::{AppConfig, TargetConfig};
use crate::{paths::AppPaths, platform, roblox_api, ui};
use anyhow::{bail, Context, Result};
use std::{
    fs,
    io::{self, Write},
};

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

    println!();
    println!("  Select a game from your catalogue, search Roblox by name, or enter a custom one:");
    let game_entries: Vec<_> = games.iter().collect();
    for (index, (game_name, place_id)) in game_entries.iter().enumerate() {
        println!("  {}. {} ({})", index + 1, game_name, place_id);
    }
    println!("  S. Search Roblox games by name (auto-fills Place ID)");
    println!("  C. Custom game");
    let game_choice = prompt("Game choice: ")?;
    let (mut game, default_place_id) = if game_choice.eq_ignore_ascii_case("s") {
        if let Some(found) = prompt_roblox_game_search()? {
            (found.name, found.place_id)
        } else {
            (prompt_default("Game name", "Custom game")?, String::new())
        }
    } else if let Ok(number) = game_choice.parse::<usize>() {
        if let Some((name, place_id)) = game_entries.get(number.saturating_sub(1)) {
            ((*name).to_string(), (*place_id).to_string())
        } else {
            ui::warning("That game number is not in the catalogue.");
            (prompt_default("Game name", "Custom game")?, String::new())
        }
    } else {
        (prompt_default("Game name", "Custom game")?, String::new())
    };

    println!();
    println!("  How do you join this experience?");
    println!("  1. Public experience — Place ID or public Roblox game URL");
    println!("  2. Private server — private/share invite link");
    println!("  3. Private server — Place ID plus access code");
    let mode = prompt_number("Choose 1, 2, or 3", 1, 3)?;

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
        if outcome.from_fallback {
            ui::info("Roblox search API unavailable; showing built-in catalog matches:");
        }
        for (idx, item) in outcome.results.iter().enumerate() {
            let players = roblox_api::format_player_count(item.playing);
            let meta = match (players.is_empty(), item.creator.is_empty()) {
                (false, false) => format!(" · {players} · {}", item.creator),
                (false, true) => format!(" · {players}"),
                (true, false) => format!(" · {}", item.creator),
                (true, true) => String::new(),
            };
            println!(
                "  {:>2}. {} — ID {}{meta}",
                idx + 1,
                item.name,
                item.place_id
            );
        }
        println!("   R. Search again   B. Cancel");
        let pick = prompt("Select a game number: ")?;
        if pick.eq_ignore_ascii_case("r") {
            continue;
        }
        if pick.eq_ignore_ascii_case("b") || pick.is_empty() {
            return Ok(None);
        }
        if let Ok(number) = pick.parse::<usize>() {
            if let Some(selected) = outcome.results.get(number.saturating_sub(1)) {
                ui::success(&format!(
                    "Selected {} (Place ID {})",
                    selected.name, selected.place_id
                ));
                return Ok(Some(selected.clone()));
            }
        }
        ui::warning("Invalid selection.");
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
fn prompt_number(label: &str, minimum: usize, maximum: usize) -> Result<usize> {
    loop {
        let value = prompt(&format!("{label} [{minimum}-{maximum}]: "))?;
        match value.parse::<usize>() {
            Ok(number) if (minimum..=maximum).contains(&number) => return Ok(number),
            _ => ui::warning(&format!("Enter a number from {minimum} to {maximum}.")),
        }
    }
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
    let mut config = AppConfig::load(&paths.config_file)?;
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
    ui::success("Account added and saved. Use 'rejoiner start' to choose it.");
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
        println!();
        ui::info(&format!(
            "Found an existing configuration with {} saved account(s).",
            existing.targets.len()
        ));
        println!("  1. Add an account (keep current accounts and settings)");
        println!("  2. Replace the configuration");
        println!("  3. Cancel");
        match prompt_number("Choose an option", 1, 3)? {
            1 => existing,
            2 => {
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

pub fn print_setup_guides() {
    println!();
    ui::header("Non-Root Android Setup Guides", env!("CARGO_PKG_VERSION"));
    println!("OPTION 1 · Termux + Wireless Debugging (No PC, No Root, Android 11+)");
    println!("  Best for automatic crash recovery in Termux on modern Android.");
    println!("  1. In Termux, install ADB once:   pkg install android-tools");
    println!("  2. On your phone: Settings -> About phone -> tap Build number 7 times.");
    println!("  3. Open Settings -> System -> Developer options -> Wireless debugging.");
    println!("  4. Turn ON Wireless debugging (stay connected to Wi-Fi).");
    println!("  5. Open Settings and Termux side-by-side in Split Screen so the code stays live:");
    println!("     - Tap 'Pair device with pairing code' to get PAIRING_IP:PORT and 6-digit code.");
    println!("     - In Termux run: rejoiner adb pair PAIRING_IP:PORT");
    println!("       (or use Menu -> Wireless Debugging Setup -> 1. Pair this phone)");
    println!("  6. Read the main 'IP address & Port' on the Wireless debugging screen:");
    println!("     - Connect: rejoiner adb connect IP:PORT");
    println!("     - Assign:  rejoiner target device \"Account Name\" IP:PORT");
    println!("  7. Start monitoring: rejoiner start");
    println!("     Tip: if your phone reboots and changes the Wireless Debugging port, just");
    println!("     reconnect and re-assign the new IP:PORT (no need to pair again).");
    println!();
    println!("OPTION 2 · Hoho Rejoiner Android APK (No PC, No Root, No Termux)");
    println!("  Best if you want a graphical app that detects disconnect popups directly.");
    println!("  1. Install the Hoho Rejoiner APK on your phone and open it.");
    println!(
        "  2. Enter package 'com.roblox.client' and your Place ID or private link, then Save."
    );
    println!("  3. Android 13-15 'Restricted settings' note:");
    println!("     If Android greys out Accessibility, open Settings -> Apps -> Hoho Rejoiner ->");
    println!("     tap the 3-dot menu (top right) -> 'Allow restricted settings'.");
    println!("  4. Tap 'Step 1 · Enable Accessibility' and enable Hoho Rejoiner.");
    println!("  5. Tap 'Step 2 · Allow Unrestricted Battery' and 'Step 3 · Allow Display Over Other Apps'.");
    println!("  6. Tap 'Start monitoring' and verify with 'Test rejoin now' anytime.");
    println!("  Note: Do not run the APK monitor and Termux CLI monitor at the same time.");
    println!();
    println!("PC USERS · Windows + MuMuPlayer");
    println!(
        "  Use the separate Windows build (rejoiner-windows-x86_64-v{}.exe) on your PC.",
        env!("CARGO_PKG_VERSION")
    );
    println!(
        "  It adds MuMu VM auto-start, visual disconnect/kick/ban checks, and multi-VM isolation."
    );
}

pub fn run_menu(paths: &AppPaths) -> Result<Option<String>> {
    paths.ensure_directories()?;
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

    loop {
        if !paths.config_file.exists() {
            ui::info("No saved configuration exists. Run 'rejoiner setup' to add accounts.");
            return Ok(None);
        }
        let config = AppConfig::load(&paths.config_file)?;
        println!();
        ui::header("Hoho Rejoiner", env!("CARGO_PKG_VERSION"));
        #[cfg(not(windows))]
        {
            if platform::cross_process_visibility_restricted() && !platform::can_use_root_shell() {
                let has_adb_assigned = config
                    .targets
                    .iter()
                    .any(|t| t.enabled && t.adb_serial.is_some());
                if !crate::adb::AdbBackend::is_available() {
                    ui::warning("Non-root setup needed: install ADB ('pkg install android-tools'), then open option 4.");
                } else if !has_adb_assigned {
                    ui::warning("Non-root setup needed: open option 4 (Wireless Debugging Setup) before starting monitor.");
                }
            }
            println!("  1. Start Monitoring");
            println!("  2. Manage Accounts");
            println!("  3. Manage Games");
            println!("  4. Wireless Debugging Setup (No-Root Phone)");
            println!("  5. Setup Guides (Termux & Android APK)");
            println!("  6. Settings");
            println!("  7. Check for Updates");
            println!("  8. Diagnostics");
            println!("  9. Exit");
        }
        #[cfg(windows)]
        {
            println!("  1. Start Monitoring");
            println!("  2. Manage Accounts");
            println!("  3. Manage Games");
            println!("  4. Settings");
            println!("  5. Check for Updates");
            println!("  6. Diagnostics");
            println!("  7. Setup Guides");
            println!("  8. Exit");
        }
        println!();
        match prompt("Choose an option: ")?.trim() {
            "1" => {
                if config.targets.is_empty() {
                    ui::warning("No accounts configured. Add an account first.");
                    continue;
                }
                println!("\n  Select account:");
                for (index, account) in config.targets.iter().enumerate() {
                    println!(
                        "  {}. {} · {} · {}",
                        index + 1,
                        account.name,
                        account.game,
                        if account.enabled {
                            "enabled"
                        } else {
                            "disabled"
                        }
                    );
                }
                println!("  B. Back");
                let choice = prompt("Account number: ")?;
                if choice.eq_ignore_ascii_case("b") {
                    continue;
                }
                let Ok(index) = choice.parse::<usize>() else {
                    ui::warning("Enter a valid account number.");
                    continue;
                };
                let Some(account) = config.targets.get(index.saturating_sub(1)) else {
                    ui::warning("That account number does not exist.");
                    continue;
                };
                if !account.enabled {
                    ui::warning("That account is disabled. Enable it in Manage Accounts first.");
                    continue;
                }
                return Ok(Some(account.name.clone()));
            }
            "2" => manage_accounts_menu(paths)?,
            "3" => manage_games_menu(paths)?,
            #[cfg(not(windows))]
            "4" => wireless_debugging_setup_menu(paths)?,
            #[cfg(not(windows))]
            "5" => print_setup_guides(),
            #[cfg(not(windows))]
            "6" => {
                if manage_settings_menu(paths)? {
                    return Ok(None);
                }
            }
            #[cfg(not(windows))]
            "7" => {
                if run_update_check_from_menu(paths) {
                    return Ok(None);
                }
            }
            #[cfg(not(windows))]
            "8" => {
                ui::info("Running device diagnostics...");
                crate::doctor::run(paths, false)?;
            }
            #[cfg(not(windows))]
            "9" | "q" | "Q" => return Ok(None),
            #[cfg(windows)]
            "4" => {
                if manage_settings_menu(paths)? {
                    return Ok(None);
                }
            }
            #[cfg(windows)]
            "5" => {
                if run_update_check_from_menu(paths) {
                    return Ok(None);
                }
            }
            #[cfg(windows)]
            "6" => {
                ui::info("Running device diagnostics...");
                crate::doctor::run(paths, false)?;
            }
            #[cfg(windows)]
            "7" => print_setup_guides(),
            #[cfg(windows)]
            "8" | "q" | "Q" => return Ok(None),
            _ => {
                #[cfg(not(windows))]
                ui::warning("Choose a number from 1 to 9.");
                #[cfg(windows)]
                ui::warning("Choose a number from 1 to 8.");
            }
        }
    }
}

/// Returns `true` when the menu should exit so an installed/scheduled update can take effect.
fn run_update_check_from_menu(paths: &AppPaths) -> bool {
    match crate::update::check_and_prompt(paths, true) {
        Ok(crate::update::CheckResult::Current) => ui::success("You are up to date."),
        Ok(crate::update::CheckResult::Disabled) => {
            ui::info("Updates are currently disabled by the maintainer.")
        }
        Ok(crate::update::CheckResult::Unavailable) => ui::warning("Update check is unavailable."),
        Ok(crate::update::CheckResult::Available(version)) => {
            #[cfg(windows)]
            {
                ui::success(&format!(
                    "Downloaded update v{version}. Exiting so the replacement can complete; relaunch Rejoiner in a moment."
                ));
                return true;
            }
            #[cfg(not(windows))]
            {
                ui::success(&format!(
                    "Installed update v{version}. Relaunch Rejoiner to use the new version."
                ));
                return true;
            }
        }
        Ok(crate::update::CheckResult::Declined(version)) => {
            ui::info(&format!("Update v{version} skipped."))
        }
        Ok(crate::update::CheckResult::NotInteractive) => {
            ui::info("Run 'rejoiner update' in an interactive terminal session.")
        }
        Ok(crate::update::CheckResult::Throttled) => {
            ui::info("Update check was performed recently.")
        }
        Err(error) => ui::warning(&format!(
            "Update failed; current version is unchanged: {error:#}"
        )),
    }
    false
}

#[cfg(not(windows))]
fn wireless_debugging_setup_menu(paths: &AppPaths) -> Result<()> {
    loop {
        println!();
        ui::header(
            "Wireless Debugging Setup (No-Root Phone)",
            env!("CARGO_PKG_VERSION"),
        );
        println!("  Use Android's built-in Wireless Debugging so Termux can detect Roblox");
        println!("  crashes without root or a PC (Android 11-15).");
        println!();
        if crate::adb::AdbBackend::is_available() {
            ui::success("ADB executable detected on PATH.");
        } else {
            ui::warning("ADB is not installed yet. In Termux, run: pkg install android-tools");
        }
        println!();
        println!("  1. Pair this phone (first-time 6-digit Wireless Debugging code)");
        println!("  2. Connect to Wireless Debugging (IP:PORT) and assign to an account");
        println!("  3. Assign an already-connected ADB device to an account");
        println!("  4. List connected ADB devices");
        println!("  5. Show full step-by-step setup guide");
        println!("  B. Back");
        println!();
        match prompt("Choose an option: ")?
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "1" => {
                println!("  Open Developer options -> Wireless debugging -> Pair device with pairing code.");
                println!("  Tip: Use Split Screen so the pairing port and code stay active.");
                let endpoint = prompt("Pairing IP:PORT (example 192.168.1.5:37123): ")?;
                if endpoint.is_empty() {
                    continue;
                }
                let code = rpassword::prompt_password("6-digit pairing code (input hidden): ")?;
                match crate::adb::AdbBackend::pair(&endpoint, &code) {
                    Ok(()) => ui::success(
                        "Paired! Now choose option 2 using the main Wireless Debugging IP:PORT.",
                    ),
                    Err(error) => ui::warning(&format!("{error:#}")),
                }
            }
            "2" => {
                println!("  Read the main 'IP address & Port' on the Wireless debugging screen.");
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
                            assign_adb_serial_to_account(paths, Some(&endpoint))?;
                        }
                    }
                    Err(error) => ui::warning(&format!("{error:#}")),
                }
            }
            "3" => assign_adb_serial_to_account(paths, None)?,
            "4" => match crate::adb::AdbBackend::list_devices() {
                Ok(devices) if devices.is_empty() => {
                    ui::info("No ADB devices connected yet. Choose option 1 or 2 first.");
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
            },
            "5" => print_setup_guides(),
            "b" => return Ok(()),
            _ => ui::warning("Choose 1-5 or B."),
        }
    }
}

fn assign_adb_serial_to_account(paths: &AppPaths, prefilled_serial: Option<&str>) -> Result<()> {
    let mut updated = AppConfig::load(&paths.config_file)?;
    if updated.targets.is_empty() {
        ui::warning("Add an account before assigning an ADB device.");
        return Ok(());
    }
    println!("\n  Saved accounts:");
    for (index, account) in updated.targets.iter().enumerate() {
        println!(
            "  {}. {} ({})",
            index + 1,
            account.name,
            account.adb_serial.as_deref().unwrap_or("local Android")
        );
    }
    let account_number = prompt_number("Account number", 1, updated.targets.len())?;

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
        println!("\n  Connected ADB devices:");
        for (index, device) in devices.iter().enumerate() {
            println!("  {}. {} ({})", index + 1, device.serial, device.state);
        }
        println!("  M. Enter serial / IP:PORT manually");
        println!("  0. Clear ADB assignment (use local Android mode)");
        let choice = prompt("Choose a device number, M, or 0: ")?;
        if choice.eq_ignore_ascii_case("m") {
            let manual = prompt("ADB serial or IP:PORT: ")?;
            if manual.is_empty() {
                ui::info("Assignment unchanged.");
                return Ok(());
            }
            Some(manual)
        } else if choice == "0" {
            None
        } else if let Ok(index) = choice.parse::<usize>() {
            if let Some(device) = devices.get(index.saturating_sub(1)) {
                Some(device.serial.clone())
            } else {
                ui::warning("Invalid device number.");
                return Ok(());
            }
        } else {
            ui::warning("Enter a listed number, M, or 0.");
            return Ok(());
        }
    };

    let name = updated.targets[account_number - 1].name.clone();
    updated.targets[account_number - 1].adb_serial = chosen_serial.clone();
    if chosen_serial.is_some() {
        updated.targets[account_number - 1].mumu_vm_index = None;
    }
    updated.validate()?;
    updated.save(&paths.config_file)?;
    match chosen_serial {
        Some(serial) => ui::success(&format!(
            "Account '{name}' now uses ADB / Wireless Debugging device {serial}."
        )),
        None => {
            #[cfg(windows)]
            ui::success(&format!("Cleared ADB assignment for '{name}'."));
            #[cfg(not(windows))]
            ui::success(&format!(
                "Cleared ADB assignment for '{name}' (local Android mode)."
            ));
        }
    }
    Ok(())
}

fn manage_accounts_menu(paths: &AppPaths) -> Result<()> {
    loop {
        let config = AppConfig::load(&paths.config_file)?;
        println!();
        ui::header("Manage Accounts", env!("CARGO_PKG_VERSION"));
        if config.targets.is_empty() {
            println!("  No accounts saved.");
        }
        for (index, account) in config.targets.iter().enumerate() {
            println!(
                "  {}. [{}] {}",
                index + 1,
                if account.enabled { "ON" } else { "OFF" },
                account.name
            );
            println!(
                "     Package: {} · Game: {}",
                account.package,
                if account.game.is_empty() {
                    "Custom"
                } else {
                    &account.game
                }
            );
            println!(
                "     Place ID: {}",
                if account.place_id.is_empty() {
                    "—"
                } else {
                    &account.place_id
                }
            );
            if let Some(vm_index) = account.mumu_vm_index {
                println!(
                    "     MuMu VM: {vm_index} · auto-start: {}",
                    account.mumu_auto_start
                );
            } else if let Some(serial) = &account.adb_serial {
                println!("     ADB device: {serial}");
            }
            if !account.private_link.is_empty() {
                println!("     Private link: configured (hidden)");
            }
            if !account.access_code.is_empty() {
                println!("     Access code: configured (hidden)");
            }
            if !account.job_id.is_empty() {
                println!("     Job ID: configured (hidden)");
            }
        }
        #[cfg(windows)]
        println!("\n  A. Add account\n  M. Assign MuMu instance\n  W. Assign ADB device\n  T. Toggle account\n  D. Delete account\n  B. Back");
        #[cfg(not(windows))]
        println!("\n  A. Add account\n  W. Assign ADB / Wireless Debugging device\n  T. Toggle account\n  D. Delete account\n  B. Back");
        match prompt("Choose an option: ")?
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "a" => run_add_target(paths)?,
            "w" => assign_adb_serial_to_account(paths, None)?,
            #[cfg(windows)]
            "m" => {
                let mut updated = AppConfig::load(&paths.config_file)?;
                if updated.targets.is_empty() {
                    ui::warning("Add an account before assigning a MuMu instance.");
                    continue;
                }

                let account_number = prompt_number("Account number", 1, updated.targets.len())?;
                let instances = crate::mumu::instances()?;
                let adb_devices = match crate::adb::AdbBackend::list_devices() {
                    Ok(devices) => devices,
                    Err(error) => {
                        ui::warning(&format!("Could not inspect ADB readiness: {error:#}"));
                        Vec::new()
                    }
                };

                println!("\n  Available MuMu instances:");
                for (index, instance) in instances.iter().enumerate() {
                    let endpoint = instance.adb_endpoint();
                    let adb_state = endpoint
                        .as_deref()
                        .and_then(|endpoint| {
                            adb_devices.iter().find(|device| device.serial == endpoint)
                        })
                        .map(|device| device.state.as_str())
                        .unwrap_or(if endpoint.is_some() {
                            "not connected"
                        } else {
                            "not reported"
                        });
                    let assigned_to = updated
                        .targets
                        .iter()
                        .find(|account| account.mumu_vm_index == Some(instance.vm_index))
                        .map(|account| account.name.as_str())
                        .unwrap_or("unassigned");
                    println!(
                        "  {}. VM {} · {} · player: {} · Android: {} · ADB: {} · {}",
                        index + 1,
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
                        adb_state,
                        if assigned_to == "unassigned" {
                            assigned_to.to_owned()
                        } else {
                            format!("assigned to {assigned_to}")
                        }
                    );
                }
                println!("  0. Remove this account's MuMu assignment");
                println!();

                let choice = prompt("Choose an instance number (or 0 to unassign): ")?;
                let choice = match choice.trim().parse::<usize>() {
                    Ok(choice) if choice <= instances.len() => choice,
                    _ => {
                        ui::warning("Enter 0 or one of the listed instance numbers.");
                        continue;
                    }
                };

                let name = updated.targets[account_number - 1].name.clone();
                if choice == 0 {
                    updated.targets[account_number - 1].mumu_vm_index = None;
                    updated.validate()?;
                    updated.save(&paths.config_file)?;
                    ui::success(&format!("Removed the MuMu assignment for '{name}'."));
                    continue;
                }

                let instance = &instances[choice - 1];
                let vm_index = instance.vm_index;
                if updated.targets.iter().enumerate().any(|(index, other)| {
                    index != account_number - 1 && other.mumu_vm_index == Some(vm_index)
                }) {
                    ui::warning("That MuMu instance is already assigned to another account. Choose a different instance.");
                    continue;
                }

                let account = &mut updated.targets[account_number - 1];
                account.adb_serial = None;
                account.mumu_vm_index = Some(vm_index);
                account.mumu_auto_start = true;
                updated.validate()?;
                updated.save(&paths.config_file)?;
                ui::success(&format!(
                    "Account '{name}' is assigned to MuMu VM {vm_index} ({}).",
                    instance.name
                ));
                if !instance.player_started {
                    ui::info("This instance is stopped. Hoho Rejoiner will start it automatically when monitoring begins.");
                } else if !instance.android_started || instance.adb_endpoint().is_none() {
                    ui::info("The instance is running but not ADB-ready yet. Readiness will be checked when monitoring begins.");
                }
            }
            "t" => {
                let mut updated = AppConfig::load(&paths.config_file)?;
                if updated.targets.is_empty() {
                    ui::warning("No accounts saved.");
                    continue;
                }
                let number = prompt_number("Account number", 1, updated.targets.len())?;
                if let Some(account) = updated.targets.get_mut(number - 1) {
                    account.enabled = !account.enabled;
                    let name = account.name.clone();
                    let enabled = account.enabled;
                    if !updated.targets.iter().any(|target| target.enabled) {
                        ui::warning("At least one account must remain enabled.");
                        continue;
                    }
                    updated.save(&paths.config_file)?;
                    ui::success(&format!(
                        "Account '{name}' {}.",
                        if enabled { "enabled" } else { "disabled" }
                    ));
                }
            }
            "d" => {
                let mut updated = AppConfig::load(&paths.config_file)?;
                if updated.targets.is_empty() {
                    continue;
                }
                let number = prompt_number("Account number", 1, updated.targets.len())?;
                let name = updated.targets[number - 1].name.clone();
                if prompt(&format!("Type DELETE to remove '{name}': "))? != "DELETE" {
                    ui::info("Deletion cancelled.");
                    continue;
                }
                updated.targets.remove(number - 1);
                if updated.targets.is_empty() {
                    let _ = std::fs::remove_file(&paths.config_file);
                    ui::success(&format!(
                        "Removed final account '{name}' and cleared configuration. Run Setup to add accounts again."
                    ));
                    return Ok(());
                }
                if !updated.targets.iter().any(|target| target.enabled) {
                    updated.targets[0].enabled = true;
                    ui::info(&format!(
                        "Enabled remaining account '{}' so configuration stays valid.",
                        updated.targets[0].name
                    ));
                }
                updated.save(&paths.config_file)?;
                ui::success(&format!("Removed account '{name}'."));
            }
            "b" => return Ok(()),
            _ => {
                #[cfg(windows)]
                ui::warning("Choose A, M, W, T, D, or B.");
                #[cfg(not(windows))]
                ui::warning("Choose A, W, T, D, or B.");
            }
        }
    }
}

fn manage_games_menu(paths: &AppPaths) -> Result<()> {
    loop {
        let mut config = AppConfig::load(&paths.config_file)?;
        println!();
        ui::header("Manage Games", env!("CARGO_PKG_VERSION"));
        if config.games.is_empty() {
            println!(
                "  No saved games. Add one below or add a custom game while creating an account."
            );
        }
        for (index, (name, place_id)) in config.games.iter().enumerate() {
            println!("  {}. {} — {}", index + 1, name, place_id);
        }
        println!("\n  S. Search Roblox games by name\n  A. Add game manually\n  D. Delete game\n  B. Back");
        match prompt("Choose an option: ")?
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "s" => {
                if let Some(found) = prompt_roblox_game_search()? {
                    config.games.insert(found.name, found.place_id);
                    config.save(&paths.config_file)?;
                    ui::success("Game saved to catalogue.");
                }
            }
            "a" => {
                let (place_id, verified_name) =
                    prompt_verified_place_id("Place ID or public game URL", "")?;
                let default_name = verified_name.as_deref().unwrap_or("");
                let name = if default_name.is_empty() {
                    prompt("Game name: ")?
                } else {
                    prompt_default("Game name", default_name)?
                };
                if name.trim().is_empty() {
                    ui::warning("Game name cannot be empty.");
                    continue;
                }
                config.games.insert(name.trim().to_owned(), place_id);
                config.save(&paths.config_file)?;
                ui::success("Game saved.");
            }
            "d" => {
                if config.games.is_empty() {
                    continue;
                }
                let number = prompt_number("Game number", 1, config.games.len())?;
                let name = config
                    .games
                    .keys()
                    .nth(number - 1)
                    .cloned()
                    .unwrap_or_default();
                if prompt(&format!(
                    "Type DELETE to remove '{name}' from the catalogue: "
                ))? != "DELETE"
                {
                    ui::info("Deletion cancelled.");
                    continue;
                }
                config.games.remove(&name);
                config.save(&paths.config_file)?;
                ui::success(
                    "Game removed from the catalogue. Existing account destinations are unchanged.",
                );
            }
            "b" => return Ok(()),
            _ => ui::warning("Choose S, A, D, or B."),
        }
    }
}

fn manage_settings_menu(paths: &AppPaths) -> Result<bool> {
    let mut config = AppConfig::load(&paths.config_file)?;
    loop {
        println!();
        ui::header("Settings", env!("CARGO_PKG_VERSION"));
        println!("  Detection strictness: {}", config.global.strictness);
        println!(
            "  Process poll: {}s normal / {}s suspect",
            config.global.healthy_poll_seconds, config.global.suspect_poll_seconds
        );
        println!(
            "  Error-screen OCR: every {}s ({} confirmation(s))",
            config.global.ocr_probe_interval_seconds, config.global.disconnect_confirmations
        );
        println!(
            "  Rejoin cooldown: {}s · Launch timeout: {}s",
            config.global.recovery_cooldown_seconds, config.global.loading_timeout_seconds
        );
        println!(
            "  Discord notifications: {}",
            if config.global.webhook_url.is_empty() {
                "not configured"
            } else {
                "configured"
            }
        );
        println!(
            "\n  1. Speed preset (Fast / Balanced / Conservative)\n  2. Custom speed & timing (poll, OCR, confirmations, cooldown)\n  3. Change detection strictness\n  4. Configure Discord webhook\n  5. Clear Discord webhook\n  6. Uninstall Hoho Rejoiner (remove everything)\n  7. Back"
        );
        match prompt("Choose an option: ")?.trim() {
            "1" => {
                println!("  1. Fast (fastest crash/disconnect rejoin: 0.8s poll, 6s OCR, 1 confirmation, 5s cooldown)");
                println!("  2. Balanced — Default (recommended: 1.5s poll, 12s OCR, 2 confirmations, 12s cooldown)");
                println!("  3. Conservative / Low RAM (3.0s poll, 20s OCR, 2 confirmations, 20s cooldown)");
                let preset = match prompt("Choose [1-3]: ")?.trim() {
                    "1" => "fast",
                    "2" => "balanced",
                    "3" => "conservative",
                    _ => {
                        ui::warning("Invalid selection.");
                        continue;
                    }
                };
                if let Err(error) = config.global.apply_speed_preset(preset) {
                    ui::warning(&error);
                    continue;
                }
                config.save(&paths.config_file)?;
                ui::success(&format!("Applied '{preset}' speed preset."));
            }
            "2" => {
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
                    ui::warning(&format!("{error:#}"));
                    continue;
                }
                config = candidate;
                config.save(&paths.config_file)?;
                ui::success("Custom speed & timing settings saved.");
            }
            "3" => {
                println!("  1. Fast (1 absence check)\n  2. Aggressive (2 checks)\n  3. Balanced (3 checks)\n  4. Conservative (4 checks)");
                config.global.strictness = match prompt("Choose [1-4]: ")?.trim() {
                    "1" => "fast",
                    "2" => "aggressive",
                    "3" => "balanced",
                    "4" => "conservative",
                    _ => {
                        ui::warning("Invalid selection.");
                        continue;
                    }
                }
                .into();
                config.save(&paths.config_file)?;
                ui::success("Detection strictness updated.");
            }
            "4" => {
                let value = rpassword::prompt_password("Discord webhook URL (input hidden): ")?;
                if !valid_discord_webhook(&value) {
                    ui::warning("That is not a valid Discord webhook URL.");
                    continue;
                }
                config.global.webhook_url = value;
                config.save(&paths.config_file)?;
                ui::success("Discord webhook saved.");
            }
            "5" => {
                config.global.webhook_url.clear();
                config.save(&paths.config_file)?;
                ui::success("Discord webhook cleared.");
            }
            "6" => {
                if crate::uninstall::run(paths, false)? {
                    return Ok(true);
                }
            }
            "7" => return Ok(false),
            _ => ui::warning("Choose 1 to 7."),
        }
    }
}
