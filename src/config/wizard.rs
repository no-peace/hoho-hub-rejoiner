use super::migrate::{find_legacy_config, migrate_legacy_config};
use super::validate::{parse_public_place_id, valid_discord_webhook, valid_roblox_link};
use super::{AppConfig, TargetConfig};
use crate::{paths::AppPaths, platform, ui};
use anyhow::{bail, Context, Result};
use std::{
    fs,
    io::{self, Write},
};

fn secret_status(value: &str) -> &'static str {
    if value.is_empty() {
        "not configured"
    } else {
        "configured (hidden)"
    }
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

    println!();
    println!("  Select a game from your catalogue or add a custom one:");
    let game_entries: Vec<_> = games.iter().collect();
    for (index, (game_name, place_id)) in game_entries.iter().enumerate() {
        println!("  {}. {} ({})", index + 1, game_name, place_id);
    }
    println!("  C. Custom game");
    let game_choice = prompt("Game choice: ")?;
    let (game, default_place_id) = if let Ok(number) = game_choice.parse::<usize>() {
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
            let place_id = loop {
                let value = prompt_default("Place ID or public game URL", &default_place_id)?;
                match parse_public_place_id(&value) {
                    Ok(place_id) => break place_id,
                    Err(error) => ui::warning(&format!("{error:#}")),
                }
            };
            (place_id, String::new(), String::new(), String::new())
        }
        2 => {
            let link = loop {
                let link = rpassword::prompt_password("Private/share link (input hidden): ")?;
                if valid_roblox_link(&link) {
                    break link;
                }
                ui::warning("That does not look like a supported Roblox HTTPS or roblox:// link. Try again.");
            };
            (String::new(), link, String::new(), String::new())
        }
        3 => {
            let place_id = loop {
                let value =
                    prompt_default("Experience Place ID or public game URL", &default_place_id)?;
                match parse_public_place_id(&value) {
                    Ok(place_id) => break place_id,
                    Err(error) => ui::warning(&format!("{error:#}")),
                }
            };
            let access_code = loop {
                let value =
                    rpassword::prompt_password("Private server access code (input hidden): ")?;
                if !value.is_empty() {
                    break value;
                }
                ui::warning("The access code cannot be empty.");
            };
            let job_id = rpassword::prompt_password("Specific Job ID (optional; input hidden): ")?;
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
    println!("Private-server links, access codes, Job IDs, and webhook URLs are hidden while you type and are not shown in account summaries.");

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
            "Detection strictness (aggressive/balanced/conservative)",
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
    ui::info("Run 'rejoiner start' to choose which experience to join.");
    ui::info("Use 'rejoiner target list' to review saved profile names.");
    Ok(())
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
        let config = AppConfig::load(&paths.config_file)?;
        println!();
        ui::header("Hoho Rejoiner", env!("CARGO_PKG_VERSION"));
        println!("  1. Start Monitoring");
        println!("  2. Manage Accounts");
        println!("  3. Manage Games");
        println!("  4. Settings");
        println!("  5. Check for Updates");
        println!("  6. Diagnostics");
        println!("  7. Exit");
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
            "4" => manage_settings_menu(paths)?,
            "5" => match crate::update::check_and_prompt(paths, true) {
                Ok(crate::update::CheckResult::Current) => ui::success("You are up to date."),
                Ok(crate::update::CheckResult::Disabled) => {
                    ui::info("Updates are currently disabled by the maintainer.")
                }
                Ok(crate::update::CheckResult::Unavailable) => {
                    ui::warning("Update check is unavailable.")
                }
                Ok(crate::update::CheckResult::Available(version)) => ui::success(&format!(
                    "Downloaded update v{version}. Close Rejoiner so the replacement can complete."
                )),
                Ok(crate::update::CheckResult::Declined(version)) => {
                    ui::info(&format!("Update v{version} skipped."))
                }
                Ok(crate::update::CheckResult::NotInteractive) => {
                    ui::info("Run 'rejoiner update' in an interactive Termux session.")
                }
                Ok(crate::update::CheckResult::Throttled) => {
                    ui::info("Update check was performed recently.")
                }
                Err(error) => ui::warning(&format!(
                    "Update failed; current version is unchanged: {error:#}"
                )),
            },
            "6" => {
                ui::info("Running device diagnostics...");
                crate::doctor::run(paths, false)?;
            }
            "7" | "q" | "Q" => return Ok(None),
            _ => ui::warning("Choose a number from 1 to 7."),
        }
    }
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
                println!(
                    "     Private link: {}",
                    secret_status(&account.private_link)
                );
            }
            if !account.access_code.is_empty() {
                println!("     Access code: {}", secret_status(&account.access_code));
            }
            if !account.job_id.is_empty() {
                println!("     Job ID: {}", secret_status(&account.job_id));
            }
        }
        #[cfg(windows)]
        println!("\n  A. Add account\n  M. Assign MuMu instance\n  T. Toggle account\n  D. Delete account\n  B. Back");
        #[cfg(not(windows))]
        println!("\n  A. Add account\n  T. Toggle account\n  D. Delete account\n  B. Back");
        match prompt("Choose an option: ")?
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "a" => run_add_target(paths)?,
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
                let number = prompt_number("Account number", 1, updated.targets.len().max(1))?;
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
                    updated.save(&paths.config_file).ok();
                } else {
                    updated.save(&paths.config_file)?;
                }
                ui::success(&format!("Removed account '{name}'."));
            }
            "b" => return Ok(()),
            _ => ui::warning("Choose A, M, T, D, or B."),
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
        println!("\n  A. Add game\n  D. Delete game\n  B. Back");
        match prompt("Choose an option: ")?
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "a" => {
                let name = prompt("Game name: ")?;
                if name.trim().is_empty() {
                    ui::warning("Game name cannot be empty.");
                    continue;
                }
                let place_id = loop {
                    let value = prompt("Place ID: ")?;
                    match parse_public_place_id(&value) {
                        Ok(value) => break value,
                        Err(error) => ui::warning(&format!("{error:#}")),
                    }
                };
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
            _ => ui::warning("Choose A, D, or B."),
        }
    }
}

fn manage_settings_menu(paths: &AppPaths) -> Result<()> {
    let mut config = AppConfig::load(&paths.config_file)?;
    loop {
        println!();
        ui::header("Settings", env!("CARGO_PKG_VERSION"));
        println!("  Detection strictness: {}", config.global.strictness);
        println!("  Normal poll: {}s", config.global.healthy_poll_seconds);
        println!("  Suspect poll: {}s", config.global.suspect_poll_seconds);
        println!(
            "  Discord notifications: {}",
            if config.global.webhook_url.is_empty() {
                "not configured"
            } else {
                "configured"
            }
        );
        println!("\n  1. Change detection strictness\n  2. Change normal check interval\n  3. Configure Discord webhook\n  4. Clear Discord webhook\n  5. Back");
        match prompt("Choose an option: ")?.trim() {
            "1" => {
                println!("  1. Aggressive\n  2. Balanced\n  3. Conservative");
                config.global.strictness = match prompt("Choose: ")?.trim() {
                    "1" => "aggressive",
                    "2" => "balanced",
                    "3" => "conservative",
                    _ => {
                        ui::warning("Invalid selection.");
                        continue;
                    }
                }
                .into();
                config.save(&paths.config_file)?;
            }
            "2" => {
                let interval = prompt_f64(
                    "Normal check interval in seconds",
                    config.global.healthy_poll_seconds,
                )?;
                if !(0.2..=3600.0).contains(&interval) {
                    ui::warning("Choose a value between 0.2 and 3600 seconds.");
                    continue;
                }
                config.global.healthy_poll_seconds = interval;
                config.save(&paths.config_file)?;
                ui::success("Normal check interval updated.");
            }
            "3" => {
                let value = rpassword::prompt_password("Discord webhook URL (input hidden): ")?;
                if !valid_discord_webhook(&value) {
                    ui::warning("That is not a valid Discord webhook URL.");
                    continue;
                }
                config.global.webhook_url = value;
                config.save(&paths.config_file)?;
                ui::success("Discord webhook saved.");
            }
            "4" => {
                config.global.webhook_url.clear();
                config.save(&paths.config_file)?;
                ui::success("Discord webhook cleared.");
            }
            "5" => return Ok(()),
            _ => ui::warning("Choose 1 to 5."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::secret_status;

    #[test]
    fn sensitive_target_values_are_never_returned_for_display() {
        for secret in [
            "https://www.roblox.com/share?code=private-token",
            "private-access-code",
            "private-job-id",
        ] {
            let displayed = secret_status(secret);
            assert_eq!(displayed, "configured (hidden)");
            assert!(!displayed.contains(secret));
        }
    }

    #[test]
    fn empty_sensitive_values_are_reported_as_unconfigured() {
        assert_eq!(secret_status(""), "not configured");
    }
}
