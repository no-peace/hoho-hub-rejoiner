use super::migrate::{find_legacy_config, migrate_legacy_config};
use super::validate::{parse_public_place_id, valid_discord_webhook, valid_roblox_link};
use super::{AppConfig, TargetConfig};
use crate::{
    ocr,
    paths::AppPaths,
    platform, roblox_api,
    tui::{self, InputSpec, MenuItem, MenuSpec, ProgressSpec, ViewerLine, ViewerSpec},
    ui::{self, Tone},
};
use anyhow::{Context, Result};
use std::fs;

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
        "Windows · MuMuPlayer, LDPlayer & ADB Controller"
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
    if let Some(vm) = account.ldplayer_instance {
        return (format!("LD {vm} · ON"), Tone::Green);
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
    } else if let Some(vm) = account.ldplayer_instance {
        format!(
            "LDPlayer VM {vm} (auto-start: {})",
            account.ldplayer_auto_start
        )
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GameDestination {
    pub(crate) game: String,
    pub(crate) place_id: String,
    pub(crate) private_link: String,
    pub(crate) access_code: String,
    pub(crate) job_id: String,
}

impl GameDestination {
    fn public_place(game: impl Into<String>, place_id: impl Into<String>) -> Self {
        Self {
            game: game.into(),
            place_id: place_id.into(),
            private_link: String::new(),
            access_code: String::new(),
            job_id: String::new(),
        }
    }

    pub(crate) fn apply_to(&self, target: &mut TargetConfig) {
        target.game = self.game.clone();
        target.place_id = self.place_id.clone();
        target.private_link = self.private_link.clone();
        target.access_code = self.access_code.clone();
        target.job_id = self.job_id.clone();
    }

    pub(crate) fn summary(&self) -> String {
        if !self.private_link.is_empty() {
            format!("{} (Private Server link)", self.game)
        } else if !self.access_code.is_empty() {
            format!("{} (Place ID {} + access code)", self.game, self.place_id)
        } else {
            format!("{} (Place ID {})", self.game, self.place_id)
        }
    }

    fn matches_target(&self, target: &TargetConfig) -> bool {
        if !self.private_link.is_empty() {
            target.private_link == self.private_link
        } else if !self.access_code.is_empty() {
            target.place_id == self.place_id
                && target.access_code == self.access_code
                && target.job_id == self.job_id
        } else {
            target.place_id == self.place_id
                && target.private_link.is_empty()
                && target.access_code.is_empty()
        }
    }
}

/// Interactive game switcher invoked right from the live Monitor HUD without stopping monitoring.
/// Lets the user pick a new game (search Roblox, saved games, Place ID/URL, or private link),
/// then asks for explicit confirmation before returning the destination to save and launch.
pub(crate) fn prompt_live_game_change(
    account_name: &str,
    current_game: &str,
    games: &std::collections::BTreeMap<String, String>,
) -> Result<Option<GameDestination>> {
    let Some(dest) = prompt_game_destination(
        &format!("'{account_name}'"),
        games,
        "Live Switch · Step 1 of 2",
        "Live Switch · Step 2 of 2",
    )?
    else {
        return Ok(None);
    };

    let current_label = if current_game.trim().is_empty() {
        "Current experience"
    } else {
        current_game.trim()
    };
    let confirm_spec = MenuSpec::new(
        format!("CONFIRM GAME SWITCH · {account_name}"),
        env!("CARGO_PKG_VERSION"),
    )
    .subtitle(format!("{current_label}  ->  {}", dest.summary()))
    .banner(Some((
        Tone::Cyan,
        "Other accounts will keep monitoring while this account switches games.".to_owned(),
    )))
    .item(
        MenuItem::new("Confirm & Run New Game Now")
            .hotkey('y')
            .badge("RUN", Tone::Green)
            .detail(
                "Save to config, close current Roblox game, and launch the new game immediately",
            ),
    )
    .item(
        MenuItem::new("Cancel (Keep Current Game)")
            .hotkey('n')
            .badge("CANCEL", Tone::Muted)
            .detail("Return to live monitor without changing anything"),
    )
    .footer("Y / Enter Confirm & Run  ·  N / Esc Cancel");

    match tui::select(&confirm_spec)? {
        Some(0) => Ok(Some(dest)),
        _ => Ok(None),
    }
}

fn target_uses_catalog_game(target: &TargetConfig, game_name: &str, place_id: &str) -> bool {
    (!place_id.is_empty() && target.place_id == place_id)
        || (!game_name.is_empty() && target.game.eq_ignore_ascii_case(game_name))
}

fn target_short_label(target: &TargetConfig) -> String {
    if let Some(vm) = target.mumu_vm_index {
        format!("{} (VM {vm})", target.name)
    } else if let Some(vm) = target.ldplayer_instance {
        format!("{} (LD {vm})", target.name)
    } else if let Some(serial) = &target.adb_serial {
        format!("{} ({serial})", target.name)
    } else {
        target.name.clone()
    }
}

fn apply_destination_to_account(
    config: &mut AppConfig,
    account_idx: usize,
    dest: &GameDestination,
) -> Result<(String, bool)> {
    let account = config
        .targets
        .get_mut(account_idx)
        .context("Selected account no longer exists.")?;
    dest.apply_to(account);
    let account_name = account.name.clone();
    let enabled = account.enabled;
    if !dest.game.is_empty() && !dest.place_id.is_empty() {
        config
            .games
            .insert(dest.game.clone(), dest.place_id.clone());
    }
    config.validate()?;
    Ok((account_name, enabled))
}

fn apply_destination_to_accounts(
    config: &mut AppConfig,
    dest: &GameDestination,
    enabled_only: bool,
) -> Result<usize> {
    let mut updated = 0usize;
    for target in &mut config.targets {
        if enabled_only && !target.enabled {
            continue;
        }
        dest.apply_to(target);
        updated += 1;
    }
    if !dest.game.is_empty() && !dest.place_id.is_empty() {
        config
            .games
            .insert(dest.game.clone(), dest.place_id.clone());
    }
    config.validate()?;
    Ok(updated)
}

#[cfg(windows)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BulkVmApplyResult {
    updated_accounts: usize,
    bound_existing_accounts: usize,
    created_vms: usize,
}

#[cfg(windows)]
fn unique_vm_account_name(existing: &[TargetConfig], vm_index: u32, vm_name: &str) -> String {
    let trimmed = vm_name.trim();
    let raw_base = if trimmed.is_empty() {
        format!("MuMu VM {vm_index}")
    } else {
        format!("VM {vm_index} · {trimmed}")
    };
    let cleaned: String = raw_base
        .chars()
        .filter(|c| !c.is_control())
        .take(72)
        .collect::<String>()
        .trim()
        .to_owned();
    let candidate = if cleaned.is_empty() {
        format!("MuMu VM {vm_index}")
    } else {
        cleaned
    };
    if !existing
        .iter()
        .any(|t| t.name.eq_ignore_ascii_case(&candidate))
    {
        return candidate;
    }
    for n in 2..=999 {
        let numbered = format!("{candidate} ({n})");
        if !existing
            .iter()
            .any(|t| t.name.eq_ignore_ascii_case(&numbered))
        {
            return numbered;
        }
    }
    format!("MuMu VM {vm_index} #{:04}", existing.len() + 1)
}

#[cfg(windows)]
fn upsert_mumu_vm_with_destination(
    config: &mut AppConfig,
    vm_index: u32,
    vm_name: &str,
    dest: &GameDestination,
) -> Result<(String, bool, bool)> {
    if let Some(existing_idx) = config
        .targets
        .iter()
        .position(|t| t.mumu_vm_index == Some(vm_index))
    {
        let (name, enabled) = apply_destination_to_account(config, existing_idx, dest)?;
        return Ok((name, false, enabled));
    }
    let name = unique_vm_account_name(&config.targets, vm_index, vm_name);
    let mut target = TargetConfig {
        name: name.clone(),
        package: "com.roblox.client".to_owned(),
        mumu_vm_index: Some(vm_index),
        mumu_auto_start: true,
        ..TargetConfig::default()
    };
    dest.apply_to(&mut target);
    if !dest.game.is_empty() && !dest.place_id.is_empty() {
        config
            .games
            .insert(dest.game.clone(), dest.place_id.clone());
    }
    config.targets.push(target);
    config.validate()?;
    Ok((name, true, true))
}

#[cfg(windows)]
fn apply_destination_to_all_accounts_and_vms(
    config: &mut AppConfig,
    instances: &[crate::mumu::MumuInstance],
    dest: &GameDestination,
    enabled_only: bool,
) -> Result<BulkVmApplyResult> {
    use std::collections::HashSet;

    let mut assigned_vms: HashSet<u32> = config
        .targets
        .iter()
        .filter_map(|t| t.mumu_vm_index)
        .collect();
    let mut sorted: Vec<&crate::mumu::MumuInstance> = instances.iter().collect();
    sorted.sort_by_key(|inst| inst.vm_index);

    let mut updated_accounts = 0usize;
    let mut bound_existing_accounts = 0usize;
    for target in &mut config.targets {
        if enabled_only && !target.enabled {
            continue;
        }
        dest.apply_to(target);
        updated_accounts += 1;

        // Bind unbound accounts to available VMs first so Start ALL never fails on orphaned accounts.
        if target.mumu_vm_index.is_none() && target.adb_serial.is_none() {
            if let Some(free_vm) = sorted
                .iter()
                .find(|inst| !assigned_vms.contains(&inst.vm_index))
            {
                target.mumu_vm_index = Some(free_vm.vm_index);
                target.mumu_auto_start = true;
                assigned_vms.insert(free_vm.vm_index);
                bound_existing_accounts += 1;
            }
        }
    }

    let mut created_vms = 0usize;
    for inst in sorted {
        if assigned_vms.contains(&inst.vm_index) {
            continue;
        }
        let name = unique_vm_account_name(&config.targets, inst.vm_index, &inst.name);
        let mut target = TargetConfig {
            name,
            package: "com.roblox.client".to_owned(),
            mumu_vm_index: Some(inst.vm_index),
            mumu_auto_start: true,
            ..TargetConfig::default()
        };
        dest.apply_to(&mut target);
        config.targets.push(target);
        assigned_vms.insert(inst.vm_index);
        created_vms += 1;
    }

    if !dest.game.is_empty() && !dest.place_id.is_empty() {
        config
            .games
            .insert(dest.game.clone(), dest.place_id.clone());
    }
    config.validate()?;
    Ok(BulkVmApplyResult {
        updated_accounts,
        bound_existing_accounts,
        created_vms,
    })
}

fn prompt_join_mode_for_game(
    subject_label: &str,
    mut game: String,
    default_place_id: &str,
    step_prefix: &str,
) -> Result<Option<GameDestination>> {
    let subtitle = if step_prefix.is_empty() {
        format!("How should {subject_label} join {game}?")
    } else {
        format!("{step_prefix} · How should {subject_label} join {game}?")
    };
    let mode_spec = MenuSpec::new("JOIN MODE", env!("CARGO_PKG_VERSION"))
        .subtitle(subtitle)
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
        .footer("↑↓ Select · Enter Confirm · Esc Cancel");

    let Some(mode_idx) = tui::select(&mode_spec)? else {
        return Ok(None);
    };
    let mode = mode_idx + 1;

    let (place_id, private_link, access_code, job_id) = match mode {
        1 => {
            let Some((place_id, verified_name)) =
                prompt_verified_place_id("Place ID or public game URL", default_place_id)?
            else {
                return Ok(None);
            };
            if let Some(official) = verified_name {
                if game.trim().is_empty() || game.eq_ignore_ascii_case("custom game") {
                    game = official;
                }
            }
            (place_id, String::new(), String::new(), String::new())
        }
        2 => {
            let Some(link) = prompt_private_share_link(subject_label, &game)? else {
                return Ok(None);
            };
            (String::new(), link, String::new(), String::new())
        }
        3 => {
            let Some((place_id, verified_name)) = prompt_verified_place_id(
                "Experience Place ID or public game URL",
                default_place_id,
            )?
            else {
                return Ok(None);
            };
            if let Some(official) = verified_name {
                if game.trim().is_empty() || game.eq_ignore_ascii_case("custom game") {
                    game = official;
                }
            }
            let Some((access_code, job_id)) = prompt_private_access_code(subject_label, &place_id)?
            else {
                return Ok(None);
            };
            (place_id, String::new(), access_code, job_id)
        }
        _ => unreachable!(),
    };

    Ok(Some(GameDestination {
        game,
        place_id,
        private_link,
        access_code,
        job_id,
    }))
}

fn prompt_private_share_link(subject_label: &str, game: &str) -> Result<Option<String>> {
    let mut err_banner: Option<(Tone, String)> = None;
    loop {
        let link_spec = InputSpec::new("PRIVATE SERVER LINK", env!("CARGO_PKG_VERSION"))
            .subtitle(format!("{subject_label} · {game}"))
            .label("Private / share link")
            .placeholder("https://www.roblox.com/share?code=... or roblox://...")
            .hint("Paste a supported Roblox HTTPS share link or roblox:// deeplink.")
            .banner(err_banner.take());
        let Some(link) = tui::prompt_input(&link_spec)? else {
            return Ok(None);
        };
        if valid_roblox_link(&link) {
            return Ok(Some(link));
        }
        err_banner = Some((
            Tone::Amber,
            "That does not look like a supported Roblox HTTPS or roblox:// link.".into(),
        ));
    }
}

fn prompt_private_access_code(
    subject_label: &str,
    place_id: &str,
) -> Result<Option<(String, String)>> {
    let mut err_banner: Option<(Tone, String)> = None;
    let access_code = loop {
        let ac_spec = InputSpec::new("PRIVATE SERVER ACCESS CODE", env!("CARGO_PKG_VERSION"))
            .subtitle(format!("{subject_label} · Place ID {place_id}"))
            .label("Private server access code")
            .placeholder("Paste access code")
            .banner(err_banner.take());
        let Some(value) = tui::prompt_input(&ac_spec)? else {
            return Ok(None);
        };
        if !value.is_empty() {
            break value;
        }
        err_banner = Some((Tone::Amber, "The access code cannot be empty.".into()));
    };
    let job_spec = InputSpec::new("SPECIFIC JOB ID (OPTIONAL)", env!("CARGO_PKG_VERSION"))
        .subtitle(format!("{subject_label} · Place ID {place_id}"))
        .label("Job ID (leave blank to skip)")
        .placeholder("Optional server Job ID");
    let Some(job_id) = tui::prompt_input(&job_spec)? else {
        return Ok(None);
    };
    Ok(Some((access_code, job_id)))
}

fn prompt_private_destination_for_game(
    game: &str,
    default_place_id: &str,
) -> Result<Option<GameDestination>> {
    let spec = MenuSpec::new("PRIVATE SERVER MODE", env!("CARGO_PKG_VERSION"))
        .subtitle(format!("Game: {game} (Place ID {default_place_id})"))
        .item(
            MenuItem::new("Private server — share / invite link")
                .hotkey('1')
                .badge("SHARE LINK", Tone::Violet)
                .detail("Paste a private server HTTPS share link or roblox:// deeplink"),
        )
        .item(
            MenuItem::new("Private server — Place ID + access code")
                .hotkey('2')
                .badge("ACCESS CODE", Tone::Amber)
                .detail(format!(
                    "Use Place ID {default_place_id} with a private server access code"
                )),
        )
        .item(MenuItem::new("Cancel").hotkey('b'))
        .footer("↑↓ Select · Enter Confirm · Esc Cancel");

    match tui::select(&spec)? {
        Some(0) => {
            let Some(link) = prompt_private_share_link("Private Server", game)? else {
                return Ok(None);
            };
            Ok(Some(GameDestination {
                game: game.to_owned(),
                place_id: String::new(),
                private_link: link,
                access_code: String::new(),
                job_id: String::new(),
            }))
        }
        Some(1) => {
            let Some((access_code, job_id)) = prompt_private_access_code(game, default_place_id)?
            else {
                return Ok(None);
            };
            Ok(Some(GameDestination {
                game: game.to_owned(),
                place_id: default_place_id.to_owned(),
                private_link: String::new(),
                access_code,
                job_id,
            }))
        }
        _ => Ok(None),
    }
}

fn prompt_game_destination(
    subject_label: &str,
    games: &std::collections::BTreeMap<String, String>,
    step_select_prefix: &str,
    step_mode_prefix: &str,
) -> Result<Option<GameDestination>> {
    let game_entries: Vec<(String, String)> =
        games.iter().map(|(k, v)| (k.clone(), v.clone())).collect();

    let subtitle = if step_select_prefix.is_empty() {
        format!("Configuring destination for {subject_label}")
    } else {
        format!("{step_select_prefix} · Configuring destination for {subject_label}")
    };

    let mut game_spec = MenuSpec::new("SELECT ROBLOX EXPERIENCE", env!("CARGO_PKG_VERSION"))
        .subtitle(subtitle)
        .footer("↑↓ Select · Enter Confirm · S Search Roblox · C Custom · Esc Cancel");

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

    let Some(game_choice) = tui::select(&game_spec)? else {
        return Ok(None);
    };
    let (game, default_place_id) = if game_choice == 0 {
        let Some(found) = prompt_roblox_game_search()? else {
            return Ok(None);
        };
        (found.name, found.place_id)
    } else if game_choice <= game_entries.len() {
        let (g_name, g_id) = &game_entries[game_choice - 1];
        (g_name.clone(), g_id.clone())
    } else {
        let custom_spec = InputSpec::new("CUSTOM GAME", env!("CARGO_PKG_VERSION"))
            .subtitle(format!("Target: {subject_label}"))
            .label("Game name")
            .initial("Custom game")
            .placeholder("e.g. Blox Fruits");
        let Some(raw_game) = tui::prompt_input(&custom_spec)? else {
            return Ok(None);
        };
        let game_name = if raw_game.is_empty() {
            "Custom game".to_owned()
        } else {
            raw_game
        };
        (game_name, String::new())
    };

    prompt_join_mode_for_game(subject_label, game, &default_place_id, step_mode_prefix)
}

#[cfg(windows)]
fn prompt_optional_mumu_vm(
    account_name: &str,
    existing_targets: &[TargetConfig],
) -> Result<Option<u32>> {
    let instances = match crate::mumu::instances() {
        Ok(list) if !list.is_empty() => list,
        _ => return Ok(None),
    };
    let mut spec = MenuSpec::new("ASSIGN MUMU VM (OPTIONAL)", env!("CARGO_PKG_VERSION"))
        .subtitle(format!(
            "Step 5 of 5 · Bind '{account_name}' to a MuMuPlayer VM"
        ))
        .chip(format!("{} VMs", instances.len()), Tone::Cyan)
        .footer("↑↓ Select VM · Enter Bind · 0 / Esc Skip");

    for (idx, instance) in instances.iter().enumerate() {
        let owner = existing_targets
            .iter()
            .find(|t| t.mumu_vm_index == Some(instance.vm_index))
            .map(|t| t.name.as_str());
        let (badge_text, badge_tone) = if owner.is_some() {
            ("IN USE".to_owned(), Tone::Red)
        } else if instance.android_started {
            ("READY".to_owned(), Tone::Green)
        } else if instance.player_started {
            ("BOOTING".to_owned(), Tone::Amber)
        } else {
            ("STOPPED".to_owned(), Tone::Muted)
        };
        let detail = if let Some(used_by) = owner {
            format!("Already assigned to {used_by}")
        } else {
            format!(
                "Unassigned · {} · auto-start enabled",
                if instance.player_started {
                    "running"
                } else {
                    "stopped"
                }
            )
        };
        let mut item = MenuItem::new(format!("VM {} · {}", instance.vm_index, instance.name))
            .badge(badge_text, badge_tone)
            .disabled(owner.is_some())
            .detail(detail);
        if idx < 9 {
            if let Some(digit) = char::from_digit((idx + 1) as u32, 10) {
                item = item.hotkey(digit);
            }
        }
        spec = spec.item(item);
    }

    spec = spec.item(
        MenuItem::new("Skip (assign VM later)")
            .hotkey('0')
            .badge("SKIP", Tone::Muted)
            .detail("Save account without binding a MuMu VM right now"),
    );

    let Some(choice) = tui::select(&spec)? else {
        return Ok(None);
    };
    Ok(instances.get(choice).map(|inst| inst.vm_index))
}

fn detect_wizard_roblox_packages() -> Vec<String> {
    let mut found = platform::installed_roblox_packages();
    for pkg in crate::adb::AdbBackend::detect_connected_roblox_packages() {
        if !found
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&pkg))
        {
            found.push(pkg);
        }
    }
    found
}

fn prompt_target(
    index: usize,
    detected_packages: &[String],
    games: &std::collections::BTreeMap<String, String>,
    #[cfg_attr(not(windows), allow(unused_variables))] existing_targets: &[TargetConfig],
) -> Result<Option<TargetConfig>> {
    let default_name = if index == 1 {
        "Roblox".to_owned()
    } else {
        format!("Roblox {index}")
    };
    let total_steps = if cfg!(windows) { 5 } else { 4 };
    let name_spec = InputSpec::new(format!("ADD ACCOUNT {index}"), env!("CARGO_PKG_VERSION"))
        .subtitle(format!("Step 1 of {total_steps} · Account profile name"))
        .label("Account name")
        .initial(&default_name)
        .placeholder("e.g. Main Account")
        .hint("Enter a friendly name to identify this Roblox profile in the menu.");
    let Some(raw_name) = tui::prompt_input(&name_spec)? else {
        return Ok(None);
    };
    let name = if raw_name.is_empty() {
        default_name
    } else {
        raw_name
    };

    let package = if !detected_packages.is_empty() {
        let mut spec = MenuSpec::new(format!("ADD ACCOUNT · {name}"), env!("CARGO_PKG_VERSION"))
            .subtitle(format!(
                "Step 2 of {total_steps} · Android package (auto-detected)"
            ));
        for (i, pkg) in detected_packages.iter().enumerate() {
            let (badge, tone) = if pkg.eq_ignore_ascii_case("com.roblox.client") {
                ("ROBLOX", Tone::Cyan)
            } else {
                ("CLONE", Tone::Green)
            };
            let mut item = MenuItem::new(pkg.clone())
                .badge(badge, tone)
                .detail("Detected on connected device — press Enter to select.");
            if i < 9 {
                if let Some(digit) = char::from_digit((i + 1) as u32, 10) {
                    item = item.hotkey(digit);
                }
            }
            spec = spec.item(item);
        }
        spec = spec.item(
            MenuItem::new("Enter custom package name...")
                .hotkey('C')
                .badge("CUSTOM", Tone::Muted)
                .detail("Type any cloned Android package name manually (e.g. com.roblox.clien1)."),
        );
        let Some(choice) = tui::select(&spec)? else {
            return Ok(None);
        };
        if let Some(selected) = detected_packages.get(choice) {
            selected.clone()
        } else {
            let pkg_spec =
                InputSpec::new(format!("ADD ACCOUNT · {name}"), env!("CARGO_PKG_VERSION"))
                    .subtitle(format!(
                        "Step 2 of {total_steps} · Custom Android package identifier"
                    ))
                    .label("Android package")
                    .initial("com.roblox.client")
                    .placeholder("com.roblox.clien1")
                    .hint("Enter the exact Android package name of your cloned Roblox app.");
            let Some(raw_pkg) = tui::prompt_input(&pkg_spec)? else {
                return Ok(None);
            };
            if raw_pkg.is_empty() {
                "com.roblox.client".to_owned()
            } else {
                raw_pkg
            }
        }
    } else {
        let pkg_spec = InputSpec::new(format!("ADD ACCOUNT · {name}"), env!("CARGO_PKG_VERSION"))
            .subtitle(format!(
                "Step 2 of {total_steps} · Android package identifier"
            ))
            .label("Android package")
            .initial("com.roblox.client")
            .placeholder("com.roblox.client")
            .hint("No Roblox package was auto-detected. Keep com.roblox.client or enter a cloned package name.");
        let Some(raw_pkg) = tui::prompt_input(&pkg_spec)? else {
            return Ok(None);
        };
        if raw_pkg.is_empty() {
            "com.roblox.client".to_owned()
        } else {
            raw_pkg
        }
    };

    let Some(dest) = prompt_game_destination(
        &format!("'{name}'"),
        games,
        &format!("Step 3 of {total_steps}"),
        &format!("Step 4 of {total_steps}"),
    )?
    else {
        return Ok(None);
    };

    #[cfg(windows)]
    let (mumu_vm_index, mumu_auto_start) = match prompt_optional_mumu_vm(&name, existing_targets)? {
        Some(vm_idx) => (Some(vm_idx), true),
        None => (None, false),
    };
    #[cfg(not(windows))]
    let (mumu_vm_index, mumu_auto_start) = (None, false);

    let mut target = TargetConfig {
        name,
        package,
        mumu_vm_index,
        mumu_auto_start,
        ..TargetConfig::default()
    };
    dest.apply_to(&mut target);
    AppConfig {
        targets: vec![target.clone()],
        ..AppConfig::default()
    }
    .validate()?;
    Ok(Some(target))
}

fn prompt_roblox_game_search() -> Result<Option<roblox_api::RobloxGameInfo>> {
    let mut search_banner: Option<(Tone, String)> = None;
    let mut last_query = String::new();
    loop {
        let input_spec = InputSpec::new("SEARCH ROBLOX GAMES", env!("CARGO_PKG_VERSION"))
            .subtitle("Search live Roblox experiences by name")
            .label("Game name")
            .initial(&last_query)
            .placeholder("e.g. Blox Fruits")
            .hint("Type a game name and press Enter to search, or press Esc to go back.")
            .banner(search_banner.take());
        let Some(query) = tui::prompt_input(&input_spec)? else {
            return Ok(None);
        };
        if query.is_empty() {
            return Ok(None);
        }
        last_query = query.clone();

        let query_owned = query.clone();
        let prog_spec = ProgressSpec::new("SEARCHING ROBLOX", env!("CARGO_PKG_VERSION"))
            .subtitle(format!("Query: \"{query}\""))
            .initial_stage("Querying Roblox experience search API...");
        let outcome = tui::run_with_progress(&prog_spec, move |reporter| {
            reporter.set_detail(
                35,
                "Searching Roblox experiences...",
                format!("Looking up \"{query_owned}\""),
            );
            let res = roblox_api::search_games(&query_owned, 10);
            reporter.set(100, format!("Found {} match(es)", res.results.len()));
            Ok(res)
        })?;

        if outcome.results.is_empty() {
            search_banner = Some((
                Tone::Amber,
                format!("No games matched \"{query}\". Try another keyword."),
            ));
            continue;
        }

        let mut spec = MenuSpec::new("ROBLOX GAME SEARCH", env!("CARGO_PKG_VERSION"))
            .subtitle(format!("Query: \"{query}\""))
            .chip(format!("{} MATCHES", outcome.results.len()), Tone::Cyan)
            .footer("↑↓ Pick Game · Enter Auto-Fill · R Search Again · Esc Cancel");

        if outcome.from_fallback {
            spec = spec.banner(Some((
                Tone::Amber,
                "Roblox search API unavailable; showing built-in match.".into(),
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
            return Ok(Some(outcome.results[choice].clone()));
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
) -> Result<Option<(String, Option<String>)>> {
    let mut err_banner: Option<(Tone, String)> = None;
    let mut current = default_place_id.to_owned();
    loop {
        let input_spec = InputSpec::new("ROBLOX PLACE ID", env!("CARGO_PKG_VERSION"))
            .subtitle("Verify a numeric Place ID or public Roblox game URL")
            .label(label)
            .initial(&current)
            .placeholder("e.g. 2753915549")
            .hint("Enter a numeric Place ID or paste a public roblox.com/games/... URL.")
            .banner(err_banner.take());
        let Some(value) = tui::prompt_input(&input_spec)? else {
            return Ok(None);
        };
        current = value.clone();
        let place_id = match parse_public_place_id(&value) {
            Ok(id) => id,
            Err(error) => {
                err_banner = Some((Tone::Amber, format!("{error:#}")));
                continue;
            }
        };

        let pid_owned = place_id.clone();
        let prog_spec = ProgressSpec::new("VERIFYING PLACE ID", env!("CARGO_PKG_VERSION"))
            .subtitle(format!("Place ID {place_id}"))
            .initial_stage("Checking Roblox public API...");
        let lookup = tui::run_with_progress(&prog_spec, move |reporter| {
            reporter.set_detail(
                45,
                "Verifying Place ID on Roblox...",
                format!("ID {pid_owned}"),
            );
            let res = roblox_api::verify_place_id(&pid_owned);
            reporter.set(100, "Verification complete");
            Ok(res)
        })?;

        match lookup {
            roblox_api::PlaceLookup::Valid(info) => {
                return Ok(Some((place_id, Some(info.name))));
            }
            roblox_api::PlaceLookup::NotFound => {
                let keep = tui::confirm(
                    "PLACE ID NOT FOUND",
                    format!("Place ID {place_id} was not found on Roblox"),
                    "Double-check the number, or confirm if you still want to keep it.",
                    "Keep this Place ID anyway",
                    "Go back and re-enter",
                    false,
                )?;
                if keep {
                    return Ok(Some((place_id, None)));
                }
            }
            roblox_api::PlaceLookup::Unavailable(_) => {
                return Ok(Some((place_id, None)));
            }
        }
    }
}

fn prompt_u64_hud(title: &str, subtitle: &str, label: &str, default: u64) -> Result<Option<u64>> {
    let mut err_banner: Option<(Tone, String)> = None;
    let mut current = default.to_string();
    loop {
        let spec = InputSpec::new(title, env!("CARGO_PKG_VERSION"))
            .subtitle(subtitle)
            .label(label)
            .initial(&current)
            .banner(err_banner.take());
        let Some(raw) = tui::prompt_input(&spec)? else {
            return Ok(None);
        };
        let value = if raw.is_empty() {
            default.to_string()
        } else {
            raw
        };
        current = value.clone();
        match value.parse::<u64>() {
            Ok(parsed) => return Ok(Some(parsed)),
            Err(_) => {
                err_banner = Some((Tone::Amber, format!("{label} must be a whole number.")));
            }
        }
    }
}

fn prompt_f64_hud(title: &str, subtitle: &str, label: &str, default: f64) -> Result<Option<f64>> {
    let mut err_banner: Option<(Tone, String)> = None;
    let mut current = default.to_string();
    loop {
        let spec = InputSpec::new(title, env!("CARGO_PKG_VERSION"))
            .subtitle(subtitle)
            .label(label)
            .initial(&current)
            .banner(err_banner.take());
        let Some(raw) = tui::prompt_input(&spec)? else {
            return Ok(None);
        };
        let value = if raw.is_empty() {
            default.to_string()
        } else {
            raw
        };
        current = value.clone();
        match value.parse::<f64>() {
            Ok(parsed) => return Ok(Some(parsed)),
            Err(_) => {
                err_banner = Some((Tone::Amber, format!("{label} must be a number.")));
            }
        }
    }
}

fn add_target_interactive(paths: &AppPaths) -> Result<Option<(Tone, String)>> {
    paths.ensure_directories()?;
    let mut config = if paths.config_file.exists() {
        AppConfig::load(&paths.config_file)?
    } else {
        AppConfig::default()
    };
    let detected_packages = detect_wizard_roblox_packages();
    let Some(target) = prompt_target(
        config.targets.len() + 1,
        &detected_packages,
        &config.games,
        &config.targets,
    )?
    else {
        return Ok(None);
    };
    let saved_name = target.name.clone();
    if !target.game.is_empty() && !target.place_id.is_empty() {
        config
            .games
            .insert(target.game.clone(), target.place_id.clone());
    }
    config.targets.push(target);
    config.validate()?;
    config.save(&paths.config_file)?;
    Ok(Some((
        Tone::Green,
        format!("Saved account '{saved_name}'."),
    )))
}

pub fn run_add_target(paths: &AppPaths) -> Result<()> {
    if let Some((_, msg)) = add_target_interactive(paths)? {
        if !tui::is_interactive() {
            ui::success(&msg);
        }
    }
    Ok(())
}

pub fn run_setup(paths: &AppPaths) -> Result<()> {
    paths.ensure_directories()?;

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
            if !tui::is_interactive() {
                ui::success(&format!(
                    "Imported existing settings from {}. The source file was left unchanged.",
                    source.display()
                ));
            }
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
                    .detail("Start fresh and replace all existing accounts and settings"),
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
                let confirmed = tui::confirm(
                    "REPLACE CONFIGURATION",
                    "This will overwrite all saved accounts and settings",
                    format!(
                        "{} existing account(s) will be replaced with a fresh configuration.",
                        existing.targets.len()
                    ),
                    "Confirm Replace",
                    "Cancel",
                    true,
                )?;
                if !confirmed {
                    return Ok(());
                }
                AppConfig::default()
            }
            _ => return Ok(()),
        }
    } else {
        AppConfig::default()
    };

    let detected_packages = detect_wizard_roblox_packages();
    loop {
        let Some(target) = prompt_target(
            config.targets.len() + 1,
            &detected_packages,
            &config.games,
            &config.targets,
        )?
        else {
            if config.targets.is_empty() {
                return Ok(());
            }
            break;
        };
        if !target.game.is_empty() && !target.place_id.is_empty() {
            config
                .games
                .insert(target.game.clone(), target.place_id.clone());
        }
        config.targets.push(target);
        let add_another = tui::confirm(
            "ACCOUNT ADDED",
            format!("{} account(s) configured so far", config.targets.len()),
            "Would you like to add another Roblox account now?",
            "Add another account",
            "Continue to finish setup",
            false,
        )?;
        if !add_another {
            break;
        }
    }

    if config.global.webhook_url.is_empty()
        && tui::confirm(
            "DISCORD NOTIFICATIONS",
            "Optional webhook alerts for crashes, disconnects, kicks, and bans",
            "You can also configure or change this anytime in Settings.",
            "Configure Discord webhook",
            "Skip for now",
            false,
        )?
    {
        let wh_spec = InputSpec::new("DISCORD WEBHOOK", env!("CARGO_PKG_VERSION"))
            .subtitle("Optional notification webhook")
            .label("Discord webhook URL (masked)")
            .placeholder("https://discord.com/api/webhooks/...")
            .masked(true);
        if let Some(url) = tui::prompt_input(&wh_spec)? {
            if valid_discord_webhook(&url) {
                config.global.webhook_url = url;
            }
        }
    }

    config.validate()?;
    config.save(&paths.config_file)?;
    if !tui::is_interactive() {
        ui::success(&format!(
            "Setup complete. Saved {} game profile(s).",
            config.targets.len()
        ));
    }
    Ok(())
}

pub fn setup_guide_viewer_spec() -> ViewerSpec {
    #[cfg(windows)]
    {
        ViewerSpec::new("WINDOWS SETUP GUIDE", env!("CARGO_PKG_VERSION"))
            .subtitle("Windows · MuMuPlayer, LDPlayer & ADB Controller")
            .chip("WINDOWS", Tone::Cyan)
            .line(ViewerLine::heading("1. Emulator & ADB Readiness"))
            .line(ViewerLine::entry(
                Tone::Cyan,
                "•",
                "Install MuMuPlayer or LDPlayer (bundled adb.exe is auto-detected, or put platform-tools on PATH / HOHO_ADB).",
            ))
            .line(ViewerLine::entry(
                Tone::Cyan,
                "•",
                "Optional: set HOHO_MUMU_CLI or HOHO_LDPLAYER_CLI if your emulator is installed in a custom folder.",
            ))
            .line(ViewerLine::Blank)
            .line(ViewerLine::heading("2. Accounts & VM Binding"))
            .line(ViewerLine::entry(
                Tone::Green,
                "•",
                "Open Manage Accounts -> pick an account -> Assign MuMuPlayer VM or Assign LDPlayer VM (auto-starts VM and tracks ADB).",
            ))
            .line(ViewerLine::entry(
                Tone::Green,
                "•",
                "Or bind a direct ADB serial / IP:PORT for external Android devices.",
            ))
            .line(ViewerLine::Blank)
            .line(ViewerLine::heading("3. Engine Detection, OCR & Live Controls"))
            .line(ViewerLine::entry(
                Tone::Violet,
                "•",
                "Engine logcat verifies any Roblox game automatically; Windows OCR (or Tesseract fallback) guards disconnect/kick/ban modals.",
            ))
            .line(ViewerLine::entry(
                Tone::Violet,
                "•",
                "Multi-VM startups stagger automatically (Settings -> Custom timing). Inside the live HUD: ↑↓ Select · P Pause/Resume · G Switch Game · S/Esc Stop.",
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

pub fn show_startup_update_check(paths: &AppPaths) -> Result<bool> {
    let paths_owned = paths.clone();
    let prog_spec = ProgressSpec::new("CHECKING FOR UPDATES", env!("CARGO_PKG_VERSION"))
        .subtitle("GitHub Stable Channel · IPv4-first")
        .initial_stage("Checking for updates...");
    let check = tui::run_with_progress(&prog_spec, move |reporter| {
        crate::update::check_manifest_with_progress(&paths_owned, false, &reporter)
    })?;
    match check {
        crate::update::ManifestCheck::Available(update) => {
            prompt_and_install_update_hud(paths, &update)
        }
        _ => Ok(false),
    }
}

/// Shows an in-HUD summary screen after monitoring stops.
/// Returns `Ok(true)` to return to the Main Menu, or `Ok(false)` to exit the app.
pub fn show_monitor_stopped_screen(outcome: &crate::monitor::MonitorOutcome) -> Result<bool> {
    let uptime = crate::monitor::format_monitor_uptime(outcome.uptime_secs);
    let (banner_tone, banner_msg) = if outcome.all_targets_stopped {
        (
            Tone::Amber,
            "All enabled targets stopped or became unavailable. Thank you for using Hoho Rejoiner!"
                .into(),
        )
    } else {
        (
            Tone::Green,
            "Monitoring stopped cleanly. Thank you for using Hoho Rejoiner!".into(),
        )
    };

    let spec = MenuSpec::new("MONITORING STOPPED", env!("CARGO_PKG_VERSION"))
        .subtitle("Session complete · All temporary screenshots cleaned")
        .chip(format!("UP {uptime}"), Tone::Cyan)
        .chip(format!("{} LAUNCHES", outcome.total_launches), Tone::Violet)
        .banner(Some((banner_tone, banner_msg)))
        .summary(format!(
            "Session uptime: {uptime} · Confirmed cold starts: {}",
            outcome.total_launches
        ))
        .item(
            MenuItem::new("Return to Main Menu")
                .hotkey('1')
                .badge("MENU", Tone::Cyan)
                .detail("Go back to Hoho Rejoiner main menu"),
        )
        .item(
            MenuItem::new("Exit Hoho Rejoiner")
                .hotkey('q')
                .badge("EXIT", Tone::Muted)
                .detail("Close Hoho Rejoiner cleanly"),
        )
        .initial_selection(0)
        .footer("↑↓ Select · Enter Confirm · 1 Menu · Q / Esc Exit");

    Ok(matches!(tui::select(&spec)?, Some(0)))
}

pub fn show_error_screen(title: &str, error: &anyhow::Error) -> Result<()> {
    let mut viewer = ViewerSpec::new(title, env!("CARGO_PKG_VERSION"))
        .subtitle(platform_subtitle())
        .chip("ERROR", Tone::Red)
        .banner(Some((
            Tone::Red,
            "Action could not be completed. Review the details below.".into(),
        )))
        .footer("↑↓ Scroll · Enter / Esc Return to Main Menu");

    for line in format!("{error:#}").lines() {
        viewer = viewer.line(ViewerLine::entry(Tone::Amber, "!", line));
    }

    let _ = tui::show_viewer(&viewer)?;
    Ok(())
}

fn prompt_and_install_update_hud(
    paths: &AppPaths,
    update: &crate::update::AvailableUpdate,
) -> Result<bool> {
    let confirm_spec = MenuSpec::new("UPDATE AVAILABLE", env!("CARGO_PKG_VERSION"))
        .subtitle("Verified SHA-256 GitHub Release")
        .chip(format!("v{}", update.remote), Tone::Green)
        .summary(format!(
            "Installed: v{}  ->  Available: v{}",
            update.local, update.remote
        ))
        .item(
            MenuItem::new(format!("Download and install v{}", update.remote))
                .hotkey('1')
                .badge("INSTALL", Tone::Green)
                .detail("Download binary, verify SHA-256 checksum, and schedule replacement"),
        )
        .item(
            MenuItem::new("Skip this update")
                .hotkey('2')
                .detail("Keep current version and continue to menu"),
        )
        .footer("↑↓ Select · Enter Confirm · Esc Skip");
    match tui::select(&confirm_spec)? {
        Some(0) => {
            let paths_owned = paths.clone();
            let update_owned = update.clone();
            let dl_spec = ProgressSpec::new("INSTALLING UPDATE", env!("CARGO_PKG_VERSION"))
                .subtitle(format!("v{} -> v{}", update.local, update.remote))
                .initial_stage("Preparing download...");
            match tui::run_with_progress(&dl_spec, move |reporter| {
                crate::update::install_update_with_progress(&paths_owned, &update_owned, &reporter)
            }) {
                Ok(()) => {
                    let msg = if cfg!(windows) {
                        format!(
                            "Downloaded v{}. Thank you for using Hoho Rejoiner! Exiting so replacement can finish.",
                            update.remote
                        )
                    } else {
                        format!(
                            "Installed v{}. Thank you for using Hoho Rejoiner! Relaunch Rejoiner to apply.",
                            update.remote
                        )
                    };
                    let viewer = ViewerSpec::new("UPDATE READY", env!("CARGO_PKG_VERSION"))
                        .chip("INSTALLED", Tone::Green)
                        .banner(Some((Tone::Green, msg)))
                        .line(ViewerLine::kv(
                            "Version",
                            format!("v{}", update.remote),
                            Tone::Green,
                        ))
                        .footer("Press Enter / Esc to exit and apply update");
                    let _ = tui::show_viewer(&viewer);
                    Ok(true)
                }
                Err(error) => {
                    show_error_screen("UPDATE FAILED", &error)?;
                    Ok(false)
                }
            }
        }
        _ => {
            crate::update::record_declined_check(paths);
            Ok(false)
        }
    }
}

pub fn run_menu(paths: &AppPaths) -> Result<MenuOutcome> {
    paths.ensure_directories()?;
    paths.cleanup_unused_data();
    let mut banner: Option<(Tone, String)> = None;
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
            banner = Some((
                Tone::Green,
                format!(
                    "Imported {} account(s) and {} game(s) from your old configuration.",
                    imported.targets.len(),
                    imported.games.len()
                ),
            ));
        } else {
            if !tui::is_interactive() {
                ui::header("Hoho Rejoiner · First setup", env!("CARGO_PKG_VERSION"));
                ui::info("No accounts are configured yet. Let's add your first Roblox account.");
            }
            run_setup(paths)?;
        }
    }

    let mut last_idx: usize = 0;

    loop {
        if !paths.config_file.exists() {
            if !tui::is_interactive() {
                ui::info("No saved configuration exists. Run 'rejoiner setup' to add accounts.");
            }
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
        let viewer = ViewerSpec::new("START MONITORING", env!("CARGO_PKG_VERSION"))
            .chip("NO ACCOUNTS", Tone::Amber)
            .banner(Some((
                Tone::Amber,
                "No accounts configured yet. Add an account in Manage Accounts first.".into(),
            )))
            .footer("Press Enter / Esc to return to Main Menu");
        let _ = tui::show_viewer(&viewer);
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
                return prompt_and_install_update_hud(paths, &update);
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
                let ep_spec = InputSpec::new("PAIR WIRELESS DEBUGGING", env!("CARGO_PKG_VERSION"))
                    .subtitle("Developer options -> Wireless debugging -> Pair with pairing code")
                    .label("Pairing IP:PORT")
                    .placeholder("e.g. 192.168.1.5:37123")
                    .hint("Use Split Screen so the pairing port and 6-digit code stay active.");
                let Some(endpoint) = tui::prompt_input(&ep_spec)? else {
                    continue;
                };
                if endpoint.is_empty() {
                    continue;
                }
                let code_spec = InputSpec::new("6-DIGIT PAIRING CODE", env!("CARGO_PKG_VERSION"))
                    .subtitle(format!("Pairing with {endpoint}"))
                    .label("6-digit pairing code (masked)")
                    .placeholder("123456")
                    .masked(true);
                let Some(code) = tui::prompt_input(&code_spec)? else {
                    continue;
                };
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
                let ep_spec =
                    InputSpec::new("CONNECT WIRELESS DEBUGGING", env!("CARGO_PKG_VERSION"))
                        .subtitle(
                            "Read the main IP address & Port on the Wireless debugging screen",
                        )
                        .label("Wireless Debugging IP:PORT")
                        .placeholder("e.g. 127.0.0.1:41234");
                let Some(endpoint) = tui::prompt_input(&ep_spec)? else {
                    continue;
                };
                if endpoint.is_empty() {
                    continue;
                }
                match crate::adb::AdbBackend::connect(&endpoint) {
                    Ok(()) => {
                        if tui::confirm(
                            "ADB CONNECTED",
                            format!("Connected to {endpoint}"),
                            "Assign this Wireless Debugging endpoint to an account now?",
                            "Assign to an account",
                            "Not now",
                            false,
                        )? {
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
                let mut viewer =
                    ViewerSpec::new("CONNECTED ADB DEVICES", env!("CARGO_PKG_VERSION"))
                        .subtitle("Current ADB endpoints and states")
                        .footer("↑↓ Scroll · Enter / Esc Back");
                match crate::adb::AdbBackend::list_devices() {
                    Ok(devices) if devices.is_empty() => {
                        viewer = viewer.banner(Some((
                            Tone::Amber,
                            "No ADB devices connected yet. Choose Step 1 or Step 2 first.".into(),
                        )));
                    }
                    Ok(devices) => {
                        viewer = viewer.chip(format!("{} FOUND", devices.len()), Tone::Cyan);
                        for device in devices {
                            let tone = if device.state == "device" {
                                Tone::Green
                            } else {
                                Tone::Amber
                            };
                            viewer = viewer.line(ViewerLine::entry(
                                tone,
                                "•",
                                format!(
                                    "{} · {} · {}",
                                    device.serial, device.state, device.details
                                ),
                            ));
                        }
                    }
                    Err(error) => {
                        viewer = viewer.banner(Some((Tone::Amber, format!("{error:#}"))));
                    }
                }
                let _ = tui::show_viewer(&viewer);
            }
            4 => {
                print_setup_guides();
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
        let (devices, adb_err_banner) = match crate::adb::AdbBackend::list_devices() {
            Ok(devices) => (devices, None),
            Err(error) => (
                Vec::new(),
                Some((
                    Tone::Amber,
                    format!("Could not list ADB devices: {error:#}"),
                )),
            ),
        };

        let mut spec = MenuSpec::new("CHOOSE ADB DEVICE", env!("CARGO_PKG_VERSION"))
            .subtitle(format!("Target account: {account_name}"))
            .chip(format!("{} FOUND", devices.len()), Tone::Cyan)
            .banner(adb_err_banner)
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
            let manual_spec = InputSpec::new("MANUAL ADB DEVICE", env!("CARGO_PKG_VERSION"))
                .subtitle(format!("Target account: {account_name}"))
                .label("ADB serial or IP:PORT")
                .placeholder("e.g. 127.0.0.1:16384 or 192.168.1.5:41234");
            let Some(manual) = tui::prompt_input(&manual_spec)? else {
                return Ok(None);
            };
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
        updated.targets[account_idx].ldplayer_instance = None;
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
    account.ldplayer_instance = None;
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

#[cfg(windows)]
fn assign_ldplayer_to_account(
    paths: &AppPaths,
    preselected_account: Option<usize>,
) -> Result<Option<(Tone, String)>> {
    let mut updated = AppConfig::load(&paths.config_file)?;
    if updated.targets.is_empty() {
        return Ok(Some((
            Tone::Amber,
            "Add an account before assigning an LDPlayer instance.".into(),
        )));
    }

    let account_idx = match preselected_account {
        Some(idx) if idx < updated.targets.len() => idx,
        _ => match pick_account_index(
            &updated,
            "ASSIGN LDPLAYER INSTANCE",
            "Select which Roblox account to bind to an LDPlayer VM",
        )? {
            Some(idx) => idx,
            None => return Ok(None),
        },
    };

    let account_name = updated.targets[account_idx].name.clone();
    let instances = match crate::ldplayer::instances() {
        Ok(list) => list,
        Err(error) => {
            return Ok(Some((
                Tone::Amber,
                format!("Could not discover LDPlayer VMs: {error:#}"),
            )));
        }
    };
    let adb_devices = crate::adb::AdbBackend::list_devices().unwrap_or_default();

    let mut spec = MenuSpec::new("CHOOSE LDPLAYER VM", env!("CARGO_PKG_VERSION"))
        .subtitle(format!("Target account: {account_name}"))
        .chip(format!("{} VMs", instances.len()), Tone::Cyan)
        .footer("↑↓ Select VM · Enter Bind · 0 Unassign · Esc Cancel");

    for (idx, instance) in instances.iter().enumerate() {
        let emu_serial = crate::ldplayer::adb_emulator_serial(instance.vm_index);
        let tcp_serial = crate::ldplayer::adb_tcp_endpoint(instance.vm_index);
        let adb_state = adb_devices
            .iter()
            .find(|d| d.serial == emu_serial || d.serial == tcp_serial)
            .map(|d| d.state.as_str())
            .unwrap_or(if instance.player_started() {
                "not connected"
            } else {
                "stopped"
            });
        let assigned_other = updated
            .targets
            .iter()
            .enumerate()
            .find(|(other_idx, acc)| {
                *other_idx != account_idx && acc.ldplayer_instance == Some(instance.vm_index)
            })
            .map(|(_, acc)| acc.name.as_str());
        let assigned_self =
            updated.targets[account_idx].ldplayer_instance == Some(instance.vm_index);

        let (badge_text, badge_tone) = if assigned_self {
            ("CURRENT".to_owned(), Tone::Cyan)
        } else if assigned_other.is_some() {
            ("IN USE".to_owned(), Tone::Red)
        } else if instance.android_started {
            ("READY".to_owned(), Tone::Green)
        } else if instance.player_started() {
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

        let mut item = MenuItem::new(format!("LD {} · {}", instance.vm_index, instance.name))
            .badge(badge_text, badge_tone)
            .detail(format!(
                "Player: {} · Android: {} · ADB: {} · {owner_note}",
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
            MenuItem::new("Remove LDPlayer assignment")
                .hotkey('0')
                .badge("UNBIND", Tone::Amber)
                .detail("Clear this account's LDPlayer VM link"),
        )
        .item(MenuItem::new("Cancel").hotkey('b'));

    let Some(choice) = tui::select(&spec)? else {
        return Ok(None);
    };

    if choice == instances.len() {
        updated.targets[account_idx].ldplayer_instance = None;
        updated.validate()?;
        updated.save(&paths.config_file)?;
        return Ok(Some((
            Tone::Green,
            format!("Removed LDPlayer assignment for '{account_name}'."),
        )));
    }
    if choice > instances.len() {
        return Ok(None);
    }

    let instance = &instances[choice];
    let vm_index = instance.vm_index;
    let package = updated.targets[account_idx].package.to_ascii_lowercase();
    if updated.targets.iter().enumerate().any(|(idx, other)| {
        idx != account_idx
            && other.ldplayer_instance == Some(vm_index)
            && other.package.to_ascii_lowercase() == package
    }) {
        return Ok(Some((
            Tone::Amber,
            format!(
                "LDPlayer VM {vm_index} is already assigned to another account using this package."
            ),
        )));
    }

    let account = &mut updated.targets[account_idx];
    account.adb_serial = None;
    account.mumu_vm_index = None;
    account.ldplayer_instance = Some(vm_index);
    account.ldplayer_auto_start = true;
    updated.validate()?;
    updated.save(&paths.config_file)?;

    let extra = if !instance.player_started() {
        " (will auto-start when monitoring begins)"
    } else {
        ""
    };
    Ok(Some((
        Tone::Green,
        format!(
            "Assigned '{account_name}' -> LDPlayer VM {vm_index} ({}){extra}.",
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
    let confirmed = tui::confirm(
        "DELETE ACCOUNT",
        format!("Remove saved account '{name}'?"),
        account_detail_line(target),
        format!("Delete '{name}'"),
        "Cancel",
        true,
    )?;
    if !confirmed {
        return Ok((false, (Tone::Cyan, "Deletion cancelled.".into())));
    }
    updated.targets.remove(idx);
    if updated.targets.is_empty() {
        let _ = fs::remove_file(&paths.config_file);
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

fn change_account_game_hud(paths: &AppPaths, idx: usize) -> Result<Option<(Tone, String)>> {
    let mut config = AppConfig::load(&paths.config_file)?;
    let Some(account) = config.targets.get(idx) else {
        return Ok(Some((Tone::Amber, "Account no longer exists.".into())));
    };
    let account_label = target_short_label(account);
    let Some(dest) = prompt_game_destination(&account_label, &config.games, "", "")? else {
        return Ok(None);
    };
    let (name, enabled) = apply_destination_to_account(&mut config, idx, &dest)?;
    config.save(&paths.config_file)?;
    let suffix = if enabled {
        ""
    } else {
        " (account is disabled)"
    };
    Ok(Some((
        Tone::Green,
        format!("Updated '{name}' -> {}{suffix}.", dest.summary()),
    )))
}

fn assign_destination_to_specific_targets_hud(
    paths: &AppPaths,
    dest: &GameDestination,
) -> Result<Option<(Tone, String)>> {
    #[cfg(windows)]
    let discovered_vms = crate::mumu::instances().unwrap_or_default();

    let mut banner: Option<(Tone, String)> = None;
    let mut last_change: Option<(Tone, String)> = None;

    loop {
        let mut config = AppConfig::load(&paths.config_file)?;

        #[cfg(windows)]
        let unassigned_vms: Vec<&crate::mumu::MumuInstance> = {
            let mut list: Vec<&crate::mumu::MumuInstance> = discovered_vms
                .iter()
                .filter(|inst| {
                    !config
                        .targets
                        .iter()
                        .any(|t| t.mumu_vm_index == Some(inst.vm_index))
                })
                .collect();
            list.sort_by_key(|inst| inst.vm_index);
            list
        };
        #[cfg(not(windows))]
        let unassigned_vms: Vec<()> = Vec::new();

        if config.targets.is_empty() && unassigned_vms.is_empty() {
            return Ok(Some((
                Tone::Amber,
                if cfg!(windows) {
                    "No accounts or MuMu VMs found yet. Add an account in Manage Accounts first."
                        .into()
                } else {
                    "No accounts saved yet. Add an account in Manage Accounts first.".into()
                },
            )));
        }

        let matched_count = config
            .targets
            .iter()
            .filter(|t| dest.matches_target(t))
            .count();

        let title = if cfg!(windows) {
            format!("ASSIGN GAME TO VM / ACCOUNT · {}", dest.game)
        } else {
            format!("ASSIGN GAME TO ACCOUNT · {}", dest.game)
        };
        let footer = if cfg!(windows) {
            "↑↓ Pick VM / Account · Enter Assign · A Apply to ALL · Esc Done"
        } else {
            "↑↓ Pick Account · Enter Assign · A Apply to ALL · Esc Done"
        };

        let mut spec = MenuSpec::new(title, env!("CARGO_PKG_VERSION"))
            .subtitle(format!("Destination: {}", dest.summary()))
            .chip(format!("{matched_count} ASSIGNED"), Tone::Green)
            .banner(banner.take())
            .footer(footer);

        #[cfg(windows)]
        if !unassigned_vms.is_empty() {
            spec = spec.chip(format!("+{} UNBOUND VMs", unassigned_vms.len()), Tone::Cyan);
        }

        for (idx, account) in config.targets.iter().enumerate() {
            let is_assigned = dest.matches_target(account);
            let (badge_text, badge_tone) = if is_assigned {
                if account.enabled {
                    ("ASSIGNED".to_owned(), Tone::Green)
                } else {
                    ("ASSIGNED · OFF".to_owned(), Tone::Amber)
                }
            } else {
                account_device_badge(account)
            };
            let current_game = if account.game.is_empty() {
                "Custom"
            } else {
                &account.game
            };
            let mut item =
                MenuItem::new(format!("{} · {current_game}", target_short_label(account)))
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

        #[cfg(windows)]
        for (vm_idx, inst) in unassigned_vms.iter().enumerate() {
            let hotkey_idx = target_count + vm_idx;
            let state_text = if inst.android_started {
                "ready"
            } else if inst.player_started {
                "booting"
            } else {
                "stopped"
            };
            let mut item = MenuItem::new(format!("VM {} · {}", inst.vm_index, inst.name))
                .badge("ADD VM", Tone::Cyan)
                .detail(format!(
                    "Unassigned MuMu VM ({state_text}) · Select to bind VM {} with {}",
                    inst.vm_index,
                    dest.summary()
                ));
            if hotkey_idx < 9 {
                if let Some(digit) = char::from_digit((hotkey_idx + 1) as u32, 10) {
                    item = item.hotkey(digit);
                }
            }
            spec = spec.item(item);
        }

        let vm_count = unassigned_vms.len();
        let apply_all_idx = target_count + vm_count;

        spec = spec
            .item(
                MenuItem::new(if cfg!(windows) {
                    "Apply to ALL VMs & accounts"
                } else {
                    "Apply to ALL accounts"
                })
                .hotkey('a')
                .badge("ALL", Tone::Green)
                .detail(if cfg!(windows) {
                    "Set this destination across every account and discovered MuMu VM"
                } else {
                    "Set this destination across every saved account"
                }),
            )
            .item(
                MenuItem::new("Done / Back")
                    .hotkey('b')
                    .detail("Finish assigning and return"),
            );

        let Some(choice) = tui::select(&spec)? else {
            return Ok(last_change);
        };

        if choice < target_count {
            let (name, enabled) = apply_destination_to_account(&mut config, choice, dest)?;
            config.save(&paths.config_file)?;
            let note = if enabled { "" } else { " (currently disabled)" };
            let msg = (
                Tone::Green,
                format!("Assigned '{}' -> {name}{note}.", dest.summary()),
            );
            last_change = Some(msg.clone());
            banner = Some(msg);
            continue;
        }

        #[cfg(windows)]
        if choice < apply_all_idx {
            let inst = unassigned_vms[choice - target_count];
            let (name, created, _) =
                upsert_mumu_vm_with_destination(&mut config, inst.vm_index, &inst.name, dest)?;
            config.save(&paths.config_file)?;
            let verb = if created { "Bound" } else { "Updated" };
            let msg = (
                Tone::Green,
                format!(
                    "{verb} '{name}' (VM {}) -> {}.",
                    inst.vm_index,
                    dest.summary()
                ),
            );
            last_change = Some(msg.clone());
            banner = Some(msg);
            continue;
        }

        if choice == apply_all_idx {
            if let Some(msg) = apply_destination_bulk_hud(paths, dest)? {
                last_change = Some(msg.clone());
                banner = Some(msg);
            }
            continue;
        }

        return Ok(last_change);
    }
}

fn apply_destination_bulk_hud(
    paths: &AppPaths,
    dest: &GameDestination,
) -> Result<Option<(Tone, String)>> {
    let mut config = AppConfig::load(&paths.config_file)?;
    let total_accounts = config.targets.len();
    let enabled_accounts = config.targets.iter().filter(|t| t.enabled).count();
    let has_disabled = total_accounts > enabled_accounts;

    #[cfg(windows)]
    {
        let instances = crate::mumu::instances().unwrap_or_default();
        let unassigned_vm_count = instances
            .iter()
            .filter(|inst| {
                !config
                    .targets
                    .iter()
                    .any(|t| t.mumu_vm_index == Some(inst.vm_index))
            })
            .count();
        let unbound_accounts = config
            .targets
            .iter()
            .filter(|t| t.mumu_vm_index.is_none() && t.adb_serial.is_none())
            .count();

        if total_accounts == 0 && instances.is_empty() {
            return Ok(Some((
                Tone::Amber,
                "No accounts or MuMu VMs found yet. Add an account in Manage Accounts first."
                    .into(),
            )));
        }

        if unassigned_vm_count > 0 || has_disabled {
            let mut spec = MenuSpec::new("APPLY GAME TO ALL", env!("CARGO_PKG_VERSION"))
                .subtitle(format!("Destination: {}", dest.summary()))
                .chip(format!("{total_accounts} ACCOUNTS"), Tone::Cyan)
                .chip(format!("{} MUMU VMs", instances.len()), Tone::Violet)
                .footer("↑↓ Choose Scope · Enter Apply · Esc Cancel");

            let all_vms_detail = if unassigned_vm_count > 0 {
                if unbound_accounts > 0 {
                    format!(
                        "Updates all {total_accounts} account(s), binds unbound accounts to free VMs, and adds remaining MuMu VMs"
                    )
                } else {
                    format!(
                        "Updates all {total_accounts} account(s) and auto-adds {unassigned_vm_count} unassigned MuMu VM(s)"
                    )
                }
            } else {
                format!(
                    "Updates every saved account ({total_accounts}) to {}",
                    dest.summary()
                )
            };

            let mut actions: Vec<&'static str> = Vec::new();
            if !instances.is_empty() {
                spec = spec.item(
                    MenuItem::new(format!(
                        "Apply to ALL accounts & ALL MuMu VMs ({} VM{})",
                        instances.len(),
                        if instances.len() == 1 { "" } else { "s" }
                    ))
                    .hotkey('1')
                    .badge("ALL VMS", Tone::Green)
                    .detail(all_vms_detail),
                );
                actions.push("all_vms");
            }
            if total_accounts > 0 {
                let key = char::from_digit((actions.len() + 1) as u32, 10).unwrap_or('2');
                spec = spec.item(
                    MenuItem::new(format!(
                        "Apply to ALL saved accounts only ({total_accounts})"
                    ))
                    .hotkey(key)
                    .badge("SAVED ONLY", Tone::Cyan)
                    .detail("Updates existing accounts without auto-adding unassigned MuMu VMs"),
                );
                actions.push("saved_all");
            }
            if has_disabled && enabled_accounts > 0 {
                let key = char::from_digit((actions.len() + 1) as u32, 10).unwrap_or('3');
                spec = spec.item(
                    MenuItem::new(format!(
                        "Apply to ENABLED accounts only ({enabled_accounts} of {total_accounts})"
                    ))
                    .hotkey(key)
                    .badge("ENABLED ONLY", Tone::Violet)
                    .detail("Updates enabled accounts and leaves disabled profiles untouched"),
                );
                actions.push("enabled_only");
            }
            spec = spec.item(MenuItem::new("Cancel").hotkey('b'));

            let Some(choice) = tui::select(&spec)? else {
                return Ok(None);
            };
            let Some(&action) = actions.get(choice) else {
                return Ok(None);
            };
            match action {
                "all_vms" => {
                    let res = apply_destination_to_all_accounts_and_vms(
                        &mut config,
                        &instances,
                        dest,
                        false,
                    )?;
                    config.save(&paths.config_file)?;
                    let mut parts: Vec<String> = Vec::new();
                    if res.updated_accounts > 0 {
                        parts.push(format!("updated {} account(s)", res.updated_accounts));
                    }
                    if res.bound_existing_accounts > 0 {
                        parts.push(format!(
                            "bound {} unbound account(s) to MuMu VMs",
                            res.bound_existing_accounts
                        ));
                    }
                    if res.created_vms > 0 {
                        parts.push(format!("added {} MuMu VM(s)", res.created_vms));
                    }
                    return Ok(Some((
                        Tone::Green,
                        format!("Applied {} — {}.", dest.summary(), parts.join(", ")),
                    )));
                }
                "saved_all" => {
                    let count = apply_destination_to_accounts(&mut config, dest, false)?;
                    config.save(&paths.config_file)?;
                    return Ok(Some((
                        Tone::Green,
                        format!(
                            "Applied {} to all {count} saved account(s).",
                            dest.summary()
                        ),
                    )));
                }
                "enabled_only" => {
                    let count = apply_destination_to_accounts(&mut config, dest, true)?;
                    config.save(&paths.config_file)?;
                    return Ok(Some((
                        Tone::Green,
                        format!("Applied {} to {count} enabled account(s).", dest.summary()),
                    )));
                }
                _ => return Ok(None),
            }
        }

        let confirmed = tui::confirm(
            "APPLY GAME TO ALL ACCOUNTS / VMS",
            format!("Set all {total_accounts} account(s) to {}?", dest.game),
            format!("Destination: {}", dest.summary()),
            format!("Apply to all {total_accounts}"),
            "Cancel",
            false,
        )?;
        if !confirmed {
            return Ok(None);
        }
        let count = apply_destination_to_accounts(&mut config, dest, false)?;
        config.save(&paths.config_file)?;
        Ok(Some((
            Tone::Green,
            format!("Applied {} to all {count} account(s).", dest.summary()),
        )))
    }

    #[cfg(not(windows))]
    {
        if total_accounts == 0 {
            return Ok(Some((
                Tone::Amber,
                "No accounts saved yet. Add an account in Manage Accounts first.".into(),
            )));
        }
        if has_disabled && enabled_accounts > 0 {
            let spec = MenuSpec::new("APPLY GAME TO ALL ACCOUNTS", env!("CARGO_PKG_VERSION"))
                .subtitle(format!("Destination: {}", dest.summary()))
                .chip(
                    format!("{enabled_accounts}/{total_accounts} ON"),
                    Tone::Cyan,
                )
                .item(
                    MenuItem::new(format!("Apply to ALL saved accounts ({total_accounts})"))
                        .hotkey('1')
                        .badge("ALL", Tone::Green)
                        .detail("Updates both enabled and disabled accounts"),
                )
                .item(
                    MenuItem::new(format!(
                        "Apply to ENABLED accounts only ({enabled_accounts} of {total_accounts})"
                    ))
                    .hotkey('2')
                    .badge("ENABLED ONLY", Tone::Violet)
                    .detail("Updates enabled accounts and leaves disabled profiles untouched"),
                )
                .item(MenuItem::new("Cancel").hotkey('b'))
                .footer("↑↓ Choose Scope · Enter Apply · Esc Cancel");
            match tui::select(&spec)? {
                Some(0) => {
                    let count = apply_destination_to_accounts(&mut config, dest, false)?;
                    config.save(&paths.config_file)?;
                    return Ok(Some((
                        Tone::Green,
                        format!("Applied {} to all {count} account(s).", dest.summary()),
                    )));
                }
                Some(1) => {
                    let count = apply_destination_to_accounts(&mut config, dest, true)?;
                    config.save(&paths.config_file)?;
                    return Ok(Some((
                        Tone::Green,
                        format!("Applied {} to {count} enabled account(s).", dest.summary()),
                    )));
                }
                _ => return Ok(None),
            }
        }
        let confirmed = tui::confirm(
            "APPLY GAME TO ALL ACCOUNTS",
            format!("Set all {total_accounts} account(s) to {}?", dest.game),
            format!("Destination: {}", dest.summary()),
            format!("Apply to all {total_accounts}"),
            "Cancel",
            false,
        )?;
        if !confirmed {
            return Ok(None);
        }
        let count = apply_destination_to_accounts(&mut config, dest, false)?;
        config.save(&paths.config_file)?;
        Ok(Some((
            Tone::Green,
            format!("Applied {} to all {count} account(s).", dest.summary()),
        )))
    }
}

fn bulk_pick_and_apply_game_hud(paths: &AppPaths) -> Result<Option<(Tone, String)>> {
    let config = AppConfig::load(&paths.config_file)?;
    let subject = if cfg!(windows) {
        "all VMs / accounts"
    } else {
        "all accounts"
    };
    let Some(dest) = prompt_game_destination(subject, &config.games, "", "")? else {
        return Ok(None);
    };
    apply_destination_bulk_hud(paths, &dest)
}

fn game_action_menu(
    paths: &AppPaths,
    game_name: &str,
    place_id: &str,
    initial_banner: Option<(Tone, String)>,
) -> Result<Option<(Tone, String)>> {
    let mut banner = initial_banner;
    let public_dest = GameDestination::public_place(game_name, place_id);

    loop {
        let mut config = AppConfig::load(&paths.config_file)?;
        let assigned: Vec<String> = config
            .targets
            .iter()
            .filter(|t| target_uses_catalog_game(t, game_name, place_id))
            .map(target_short_label)
            .collect();

        let assigned_summary = if assigned.is_empty() {
            if cfg!(windows) {
                "Not assigned to any VM / account yet.".to_owned()
            } else {
                "Not assigned to any account yet.".to_owned()
            }
        } else {
            format!("Assigned to ({}): {}", assigned.len(), assigned.join(", "))
        };

        let mut spec = MenuSpec::new(format!("GAME · {game_name}"), env!("CARGO_PKG_VERSION"))
            .subtitle(format!("Place ID {place_id}"))
            .chip(format!("ID {place_id}"), Tone::Violet)
            .chip(
                format!(
                    "{} {}",
                    assigned.len(),
                    if cfg!(windows) { "ASSIGNED" } else { "ACCOUNTS" }
                ),
                if assigned.is_empty() {
                    Tone::Muted
                } else {
                    Tone::Green
                },
            )
            .banner(banner.take())
            .summary(assigned_summary)
            .footer("↑↓ Select Action · 1 Specific VM · 2 All VMs · 3 Private Server · D Delete · Esc Back");

        spec = spec
            .item(
                MenuItem::new(if cfg!(windows) {
                    "Assign to specific VM(s) / account(s)"
                } else {
                    "Assign to specific account(s)"
                })
                .hotkey('1')
                .badge("PICK", Tone::Cyan)
                .detail(if cfg!(windows) {
                    "Choose one or more saved accounts or MuMu VMs to join this public Place ID"
                } else {
                    "Choose one or more saved accounts to join this public Place ID"
                }),
            )
            .item(
                MenuItem::new(if cfg!(windows) {
                    "Apply to ALL VMs & accounts"
                } else {
                    "Apply to ALL accounts"
                })
                .hotkey('2')
                .badge("ALL", Tone::Green)
                .detail(if cfg!(windows) {
                    "Set every saved account (and optionally all MuMu VMs) to this game"
                } else {
                    "Set every saved account to this game"
                }),
            )
            .item(
                MenuItem::new("Assign with Private Server (Link / Code)")
                    .hotkey('3')
                    .badge("PRIVATE", Tone::Violet)
                    .detail("Enter a private server share link or access code, then pick specific VM(s) or ALL"),
            )
            .item(
                MenuItem::new("Delete game from catalogue")
                    .hotkey('d')
                    .badge("REMOVE", Tone::Red)
                    .detail("Remove from saved catalogue (existing account destinations stay intact)"),
            )
            .item(MenuItem::new("Back").hotkey('b'));

        let Some(choice) = tui::select(&spec)? else {
            return Ok(None);
        };

        match choice {
            0 => {
                if let Some(msg) = assign_destination_to_specific_targets_hud(paths, &public_dest)?
                {
                    banner = Some(msg);
                }
            }
            1 => {
                if let Some(msg) = apply_destination_bulk_hud(paths, &public_dest)? {
                    banner = Some(msg);
                }
            }
            2 => {
                let Some(priv_dest) = prompt_private_destination_for_game(game_name, place_id)?
                else {
                    continue;
                };
                let scope_spec = MenuSpec::new("ASSIGN PRIVATE SERVER", env!("CARGO_PKG_VERSION"))
                    .subtitle(priv_dest.summary())
                    .item(
                        MenuItem::new(if cfg!(windows) {
                            "Assign to specific VM(s) / account(s)"
                        } else {
                            "Assign to specific account(s)"
                        })
                        .hotkey('1')
                        .badge("PICK", Tone::Cyan)
                        .detail("Choose which VM(s) or account(s) join this private server"),
                    )
                    .item(
                        MenuItem::new(if cfg!(windows) {
                            "Apply to ALL VMs & accounts"
                        } else {
                            "Apply to ALL accounts"
                        })
                        .hotkey('2')
                        .badge("ALL", Tone::Green)
                        .detail("Join this private server across every VM / account"),
                    )
                    .item(MenuItem::new("Cancel").hotkey('b'))
                    .footer("↑↓ Select Target · Enter Confirm · Esc Cancel");
                match tui::select(&scope_spec)? {
                    Some(0) => {
                        if let Some(msg) =
                            assign_destination_to_specific_targets_hud(paths, &priv_dest)?
                        {
                            banner = Some(msg);
                        }
                    }
                    Some(1) => {
                        if let Some(msg) = apply_destination_bulk_hud(paths, &priv_dest)? {
                            banner = Some(msg);
                        }
                    }
                    _ => {}
                }
            }
            3 => {
                let detail = if assigned.is_empty() {
                    format!("Place ID {place_id} · Existing account destinations are not affected.")
                } else {
                    format!(
                        "Place ID {place_id} · Currently used by: {} (their saved destinations stay intact).",
                        assigned.join(", ")
                    )
                };
                let confirmed = tui::confirm(
                    "DELETE SAVED GAME",
                    format!("Remove '{game_name}' from your saved catalogue?"),
                    detail,
                    format!("Delete '{game_name}'"),
                    "Cancel",
                    true,
                )?;
                if !confirmed {
                    banner = Some((Tone::Cyan, "Deletion cancelled.".into()));
                    continue;
                }
                config.games.remove(game_name);
                config.save(&paths.config_file)?;
                return Ok(Some((
                    Tone::Green,
                    format!("Removed '{game_name}' from catalogue."),
                )));
            }
            _ => return Ok(None),
        }
    }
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
    .footer("↑↓ Select Action · G Change Game · Enter Confirm · Esc Back");

    #[cfg(windows)]
    {
        spec = spec
            .item(
                MenuItem::new("Change game / server")
                    .hotkey('g')
                    .badge("GAME", Tone::Green)
                    .detail("Pick a saved game, search Roblox, or set a Place ID / Private Server link"),
            )
            .item(
                MenuItem::new("Assign MuMuPlayer VM")
                    .hotkey('m')
                    .badge("MUMU", Tone::Cyan)
                    .detail("Bind this account to a MuMu VM with auto-start support"),
            )
            .item(
                MenuItem::new("Assign LDPlayer VM")
                    .hotkey('l')
                    .badge("LDPLAYER", Tone::Cyan)
                    .detail("Bind this account to an LDPlayer VM with auto-start support"),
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
                MenuItem::new("Change game / server")
                    .hotkey('g')
                    .badge("GAME", Tone::Green)
                    .detail("Pick a saved game, search Roblox, or set a Place ID / Private Server link"),
            )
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
        0 => Ok((false, change_account_game_hud(paths, idx)?)),
        1 => Ok((false, assign_mumu_to_account(paths, Some(idx))?)),
        2 => Ok((false, assign_ldplayer_to_account(paths, Some(idx))?)),
        3 => Ok((false, assign_adb_serial_to_account(paths, Some(idx), None)?)),
        4 => Ok((false, Some(toggle_account(paths, idx)?))),
        5 => {
            let (removed_last, msg) = delete_account(paths, idx)?;
            Ok((removed_last, Some(msg)))
        }
        _ => Ok((false, None)),
    }

    #[cfg(not(windows))]
    match choice {
        0 => Ok((false, change_account_game_hud(paths, idx)?)),
        1 => Ok((false, assign_adb_serial_to_account(paths, Some(idx), None)?)),
        2 => Ok((false, Some(toggle_account(paths, idx)?))),
        3 => {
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
            .subtitle("Select an account to edit its game or VM/device, or use bulk actions below")
            .chip(
                format!("{enabled_count}/{} ON", config.targets.len()),
                if enabled_count > 0 {
                    Tone::Green
                } else {
                    Tone::Amber
                },
            )
            .banner(banner.take())
            .footer(
                "↑↓ Navigate · Enter Edit · A Add · G Apply Game to ALL · M/W Assign · Esc Back",
            );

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
        spec = spec
            .item(
                MenuItem::new("+ Add new account")
                    .hotkey('a')
                    .badge("NEW", Tone::Cyan)
                    .detail(
                        "Add another Roblox profile with game search or custom Place ID / link",
                    ),
            )
            .item(
                MenuItem::new(if cfg!(windows) {
                    "Apply one game to ALL VMs & accounts"
                } else {
                    "Apply one game to ALL accounts"
                })
                .hotkey('g')
                .badge("BULK GAME", Tone::Green)
                .detail(if cfg!(windows) {
                    "Set one game or Private Server link across every account and MuMu VM at once"
                } else {
                    "Set one game or Private Server link across every saved account at once"
                }),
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
                    MenuItem::new("Assign LDPlayer instance")
                        .hotkey('l')
                        .badge("LDPLAYER", Tone::Cyan)
                        .detail("Bind an account to an LDPlayer VM (auto-tracks ADB + auto-start)"),
                )
                .item(
                    MenuItem::new("Assign ADB device")
                        .hotkey('w')
                        .badge("ADB", Tone::Muted)
                        .detail("Bind an account to a USB phone, Wireless Debugging IP:PORT, or other emulator"),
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
                banner = add_target_interactive(paths)?;
            }
            1 => {
                banner = bulk_pick_and_apply_game_hud(paths)?;
            }
            2 => {
                banner = assign_mumu_to_account(paths, None)?;
            }
            3 => {
                banner = assign_ldplayer_to_account(paths, None)?;
            }
            4 => {
                banner = assign_adb_serial_to_account(paths, None, None)?;
            }
            5 => {
                if let Some(idx) = pick_account_index(
                    &config,
                    "TOGGLE ACCOUNT",
                    "Choose which account to enable or disable",
                )? {
                    banner = Some(toggle_account(paths, idx)?);
                }
            }
            6 => {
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
                banner = add_target_interactive(paths)?;
            }
            1 => {
                banner = bulk_pick_and_apply_game_hud(paths)?;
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
            .subtitle(if cfg!(windows) {
                "Select a saved game to assign to a specific VM or ALL VMs, or add a new game"
            } else {
                "Select a saved game to assign to a specific account or ALL accounts, or add a new game"
            })
            .chip(format!("{} SAVED", entries.len()), Tone::Violet)
            .banner(banner.take())
            .footer("↑↓ Pick Game · Enter Assign / Manage · S Search Roblox · A Add · Esc Back");

        if entries.is_empty() {
            spec = spec.summary("No saved games yet. Search Roblox or add a Place ID below.");
        }

        for (idx, (name, place_id)) in entries.iter().enumerate() {
            let assigned: Vec<String> = config
                .targets
                .iter()
                .filter(|t| target_uses_catalog_game(t, name, place_id))
                .map(target_short_label)
                .collect();
            let (badge_text, badge_tone) = if assigned.is_empty() {
                (format!("ID {place_id}"), Tone::Violet)
            } else {
                (format!("{} ASSIGNED", assigned.len()), Tone::Green)
            };
            let detail = if assigned.is_empty() {
                format!(
                    "Place ID {place_id} · Select to assign to specific {} or ALL",
                    if cfg!(windows) {
                        "VM / account"
                    } else {
                        "account"
                    }
                )
            } else {
                format!("Place ID {place_id} · Assigned to: {}", assigned.join(", "))
            };
            let mut item = MenuItem::new(name)
                .badge(badge_text, badge_tone)
                .detail(detail);
            if idx < 9 {
                if let Some(digit) = char::from_digit((idx + 1) as u32, 10) {
                    item = item.hotkey(digit);
                }
            }
            spec = spec.item(item);
        }

        let game_count = entries.len();
        spec = spec
            .item(
                MenuItem::new("Search Roblox games by name")
                    .hotkey('s')
                    .badge("LIVE API", Tone::Cyan)
                    .detail(
                        "Search Roblox experiences online, save to catalogue, and assign to VMs / accounts",
                    ),
            )
            .item(
                MenuItem::new("Add game manually")
                    .hotkey('a')
                    .badge("PLACE ID", Tone::Green)
                    .detail(
                        "Enter a numeric Place ID or public URL, save to catalogue, and assign to VMs / accounts",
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

        if choice < game_count {
            let (name, place_id) = &entries[choice];
            if let Some(msg) = game_action_menu(paths, name, place_id, None)? {
                banner = Some(msg);
            }
            continue;
        }

        match choice - game_count {
            0 => {
                if let Some(found) = prompt_roblox_game_search()? {
                    let saved_name = found.name.clone();
                    let saved_id = found.place_id.clone();
                    config.games.insert(found.name, found.place_id);
                    config.save(&paths.config_file)?;
                    let prompt_msg = Some((
                        Tone::Green,
                        format!(
                            "Saved '{saved_name}' to catalogue — assign it below or press Esc to skip."
                        ),
                    ));
                    if let Some(msg) = game_action_menu(paths, &saved_name, &saved_id, prompt_msg)?
                    {
                        banner = Some(msg);
                    } else {
                        banner = Some((Tone::Green, format!("Saved '{saved_name}' to catalogue.")));
                    }
                }
            }
            1 => {
                let Some((place_id, verified_name)) =
                    prompt_verified_place_id("Place ID or public game URL", "")?
                else {
                    continue;
                };
                let default_name = verified_name.as_deref().unwrap_or("");
                let name_spec = InputSpec::new("ADD GAME TO CATALOGUE", env!("CARGO_PKG_VERSION"))
                    .subtitle(format!("Place ID {place_id}"))
                    .label("Game name")
                    .initial(default_name)
                    .placeholder("e.g. Blox Fruits");
                let Some(raw_name) = tui::prompt_input(&name_spec)? else {
                    continue;
                };
                let trimmed = raw_name.trim();
                if trimmed.is_empty() {
                    banner = Some((Tone::Amber, "Game name cannot be empty.".into()));
                    continue;
                }
                let saved_name = trimmed.to_owned();
                config.games.insert(saved_name.clone(), place_id.clone());
                config.save(&paths.config_file)?;
                let prompt_msg = Some((
                    Tone::Green,
                    format!(
                        "Saved '{saved_name}' to catalogue — assign it below or press Esc to skip."
                    ),
                ));
                if let Some(msg) = game_action_menu(paths, &saved_name, &place_id, prompt_msg)? {
                    banner = Some(msg);
                } else {
                    banner = Some((Tone::Green, format!("Saved '{saved_name}' to catalogue.")));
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
                "OCR: {} · region: {} · every {}s ({} confirm) · Cooldown: {}s · Stagger: {}s",
                config.global.ocr_engine,
                config.global.ocr_region,
                config.global.ocr_probe_interval_seconds,
                config.global.disconnect_confirmations,
                config.global.recovery_cooldown_seconds,
                config.global.launch_stagger_seconds,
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
                MenuItem::new("OCR engine & scan region")
                    .hotkey('3')
                    .badge(
                        format!(
                            "{} · {}",
                            config.global.ocr_engine.to_uppercase(),
                            config.global.ocr_region.to_uppercase()
                        ),
                        if config.global.ocr_engine == "off" {
                            Tone::Amber
                        } else {
                            Tone::Green
                        },
                    )
                    .detail("Choose OCR engine (Auto / Windows / Tesseract / Off), modal center-crop, or install fallback"),
            )
            .item(
                MenuItem::new("Detection strictness")
                    .hotkey('4')
                    .badge(config.global.strictness.to_uppercase(), Tone::Violet)
                    .detail("Choose how many consecutive missing-process checks trigger a relaunch"),
            )
            .item(
                MenuItem::new("Configure Discord webhook")
                    .hotkey('5')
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
                    .hotkey('6')
                    .disabled(!webhook_configured)
                    .detail("Remove the stored Discord webhook URL from config.json"),
            )
            .item(
                MenuItem::new("Uninstall Hoho Rejoiner")
                    .hotkey('7')
                    .badge("DANGER", Tone::Red)
                    .detail("Remove binary, saved configuration, logs, and PATH / alias entries"),
            )
            .item(
                MenuItem::new("Back")
                    .hotkey('b')
                    .detail("Return to Main Menu"),
            )
            .footer("↑↓ Select · Enter Confirm · 1-7 Hotkeys · Esc Back");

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
                let Some(healthy) = prompt_f64_hud(
                    "CUSTOM SPEED & TIMING",
                    "Step 1 of 7 · Process poll interval",
                    "Normal process-check interval in seconds (0.2-3600)",
                    config.global.healthy_poll_seconds,
                )?
                else {
                    continue;
                };
                let Some(suspect) = prompt_f64_hud(
                    "CUSTOM SPEED & TIMING",
                    "Step 2 of 7 · Suspect re-check interval",
                    "Suspect re-check interval in seconds (0.2-3600)",
                    config.global.suspect_poll_seconds,
                )?
                else {
                    continue;
                };
                let Some(ocr_interval) = prompt_u64_hud(
                    "CUSTOM SPEED & TIMING",
                    "Step 3 of 7 · Visual OCR scan cadence",
                    "Error-screen OCR scan interval in seconds (3-300)",
                    config.global.ocr_probe_interval_seconds,
                )?
                else {
                    continue;
                };
                let Some(confirmations) = prompt_u64_hud(
                    "CUSTOM SPEED & TIMING",
                    "Step 4 of 7 · Disconnect confirmation threshold",
                    "Disconnect OCR confirmations before rejoin (1-5)",
                    u64::from(config.global.disconnect_confirmations),
                )?
                else {
                    continue;
                };
                let Some(cooldown) = prompt_u64_hud(
                    "CUSTOM SPEED & TIMING",
                    "Step 5 of 7 · Cooldown between relaunches",
                    "Recovery cooldown in seconds (1-86400)",
                    config.global.recovery_cooldown_seconds,
                )?
                else {
                    continue;
                };
                let Some(loading) = prompt_u64_hud(
                    "CUSTOM SPEED & TIMING",
                    "Step 6 of 7 · Launch verification timeout",
                    "Launch verification timeout in seconds (5-3600)",
                    config.global.loading_timeout_seconds,
                )?
                else {
                    continue;
                };
                let Some(stagger) = prompt_u64_hud(
                    "CUSTOM SPEED & TIMING",
                    "Step 7 of 7 · Multi-VM launch stagger",
                    "Seconds between simultaneous VM cold launches (0-300; releases early once in-game)",
                    config.global.launch_stagger_seconds,
                )?
                else {
                    continue;
                };
                let mut candidate = config.clone();
                candidate.global.healthy_poll_seconds = healthy;
                candidate.global.suspect_poll_seconds = suspect;
                candidate.global.ocr_probe_interval_seconds = ocr_interval;
                candidate.global.disconnect_confirmations =
                    confirmations.min(u64::from(u32::MAX)) as u32;
                candidate.global.recovery_cooldown_seconds = cooldown;
                candidate.global.loading_timeout_seconds = loading;
                candidate.global.launch_stagger_seconds = stagger;
                if let Err(error) = candidate.validate() {
                    banner = Some((Tone::Amber, format!("{error:#}")));
                    continue;
                }
                config = candidate;
                config.save(&paths.config_file)?;
                banner = Some((Tone::Green, "Custom speed & timing settings saved.".into()));
            }
            2 => {
                #[derive(Clone, Copy)]
                enum OcrMenuAction {
                    Auto,
                    #[cfg(windows)]
                    WindowsOnly,
                    TesseractOnly,
                    Off,
                    ToggleRegion,
                    #[cfg(windows)]
                    InstallTesseract,
                    Back,
                }
                let mut actions: Vec<OcrMenuAction> = Vec::new();
                let mut next_hotkey = 1u32;
                let mut push_hk = || -> char {
                    let c = char::from_digit(next_hotkey, 10).unwrap_or('0');
                    next_hotkey += 1;
                    c
                };
                let mut ocr_spec = MenuSpec::new("OCR ENGINE & SCAN REGION", env!("CARGO_PKG_VERSION"))
                    .subtitle("Choose how disconnect/kick/ban modals are read from screen")
                    .summary(format!(
                        "Engine: {} · Region: {} · Tesseract found: {}",
                        config.global.ocr_engine,
                        config.global.ocr_region,
                        if crate::ocr::has_tesseract() { "yes" } else { "no" }
                    ))
                    .item(
                        MenuItem::new("Engine: Auto (Recommended)")
                            .hotkey(push_hk())
                            .badge(
                                if config.global.ocr_engine == "auto" { "ACTIVE" } else { "AUTO" },
                                if config.global.ocr_engine == "auto" { Tone::Green } else { Tone::Cyan },
                            )
                            .detail(if cfg!(windows) {
                                "Uses Windows OCR first (with automatic Tesseract fallback on Windows N/LTSC/custom ISOs)"
                            } else {
                                "Uses local Tesseract OCR automatically when installed"
                            }),
                    );
                actions.push(OcrMenuAction::Auto);
                #[cfg(windows)]
                {
                    ocr_spec = ocr_spec.item(
                        MenuItem::new("Engine: Windows OCR only")
                            .hotkey(push_hk())
                            .badge(
                                if config.global.ocr_engine == "windows" {
                                    "ACTIVE"
                                } else {
                                    "WINRT"
                                },
                                if config.global.ocr_engine == "windows" {
                                    Tone::Green
                                } else {
                                    Tone::Muted
                                },
                            )
                            .detail(
                                "Use built-in Windows.Media.Ocr without falling back to Tesseract",
                            ),
                    );
                    actions.push(OcrMenuAction::WindowsOnly);
                }
                ocr_spec = ocr_spec
                    .item(
                        MenuItem::new("Engine: Tesseract only")
                            .hotkey(push_hk())
                            .badge(
                                if config.global.ocr_engine == "tesseract" { "ACTIVE" } else { "TESS" },
                                if config.global.ocr_engine == "tesseract" { Tone::Green } else { Tone::Muted },
                            )
                            .detail("Use local tesseract OCR directly"),
                    )
                    .item(
                        MenuItem::new("Engine: Off (Engine/Crash-only mode)")
                            .hotkey(push_hk())
                            .badge(
                                if config.global.ocr_engine == "off" { "ACTIVE" } else { "OFF" },
                                if config.global.ocr_engine == "off" { Tone::Amber } else { Tone::Muted },
                            )
                            .detail("Disable screen OCR; rely on engine logcat and process checks only (lowest RAM/CPU)"),
                    )
                    .item(
                        MenuItem::new("Toggle scan region (Full vs. Center modal-only)")
                            .hotkey(push_hk())
                            .badge(config.global.ocr_region.to_uppercase(), Tone::Violet)
                            .detail("Center mode crops to the middle 70%x60% modal area, ignoring corner chat and side HUDs"),
                    );
                actions.push(OcrMenuAction::TesseractOnly);
                actions.push(OcrMenuAction::Off);
                actions.push(OcrMenuAction::ToggleRegion);
                #[cfg(windows)]
                {
                    ocr_spec = ocr_spec.item(
                        MenuItem::new("Install Windows Tesseract OCR fallback (winget)")
                            .hotkey(push_hk())
                            .badge(
                                if crate::ocr::has_tesseract() { "READY" } else { "INSTALL" },
                                if crate::ocr::has_tesseract() { Tone::Green } else { Tone::Amber },
                            )
                            .detail("One-click UB-Mannheim.TesseractOCR install for stripped Windows ISOs / Windows N / LTSC"),
                    );
                    actions.push(OcrMenuAction::InstallTesseract);
                }
                ocr_spec = ocr_spec
                    .item(MenuItem::new("Back").hotkey('b'))
                    .footer("↑↓ Select · Enter Apply · Esc Back");
                actions.push(OcrMenuAction::Back);
                if let Some(action) =
                    tui::select(&ocr_spec)?.and_then(|idx| actions.get(idx).copied())
                {
                    match action {
                        OcrMenuAction::Auto => {
                            config.global.ocr_engine = "auto".into();
                            config.save(&paths.config_file)?;
                            banner = Some((Tone::Green, "OCR engine set to 'auto'.".into()));
                        }
                        #[cfg(windows)]
                        OcrMenuAction::WindowsOnly => {
                            config.global.ocr_engine = "windows".into();
                            config.save(&paths.config_file)?;
                            banner = Some((Tone::Green, "OCR engine set to 'windows'.".into()));
                        }
                        OcrMenuAction::TesseractOnly => {
                            config.global.ocr_engine = "tesseract".into();
                            config.save(&paths.config_file)?;
                            banner = Some((Tone::Green, "OCR engine set to 'tesseract'.".into()));
                        }
                        OcrMenuAction::Off => {
                            config.global.ocr_engine = "off".into();
                            config.save(&paths.config_file)?;
                            banner = Some((
                                Tone::Amber,
                                "Screen OCR disabled (engine/crash-only monitoring).".into(),
                            ));
                        }
                        OcrMenuAction::ToggleRegion => {
                            let next_region = if config.global.ocr_region == "center" {
                                "full"
                            } else {
                                "center"
                            };
                            config.global.ocr_region = next_region.into();
                            config.save(&paths.config_file)?;
                            banner = Some((
                                Tone::Green,
                                format!("OCR scan region set to '{next_region}'."),
                            ));
                        }
                        #[cfg(windows)]
                        OcrMenuAction::InstallTesseract => {
                            match crate::ocr::install_windows_tesseract_fallback() {
                                Ok(path) => {
                                    banner = Some((
                                        Tone::Green,
                                        format!(
                                            "Tesseract OCR fallback ready ({}).",
                                            path.display()
                                        ),
                                    ));
                                }
                                Err(err) => {
                                    banner = Some((Tone::Amber, format!("{err:#}")));
                                }
                            }
                        }
                        OcrMenuAction::Back => {}
                    }
                }
            }
            3 => {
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
            4 => {
                let wh_spec =
                    InputSpec::new("CONFIGURE DISCORD WEBHOOK", env!("CARGO_PKG_VERSION"))
                        .subtitle("Async alerts for crashes, disconnects, kicks, and bans")
                        .label("Discord webhook URL (masked)")
                        .placeholder("discord.com/api/webhooks/...")
                        .hint("Paste a valid Discord webhook URL (discord.com / canary / ptb).")
                        .masked(true);
                let Some(value) = tui::prompt_input(&wh_spec)? else {
                    continue;
                };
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
            5 => {
                config.global.webhook_url.clear();
                config.save(&paths.config_file)?;
                banner = Some((Tone::Green, "Discord webhook cleared.".into()));
            }
            6 => {
                if crate::uninstall::run(paths, false)? {
                    return Ok(true);
                }
            }
            _ => return Ok(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_target(name: &str, enabled: bool) -> TargetConfig {
        TargetConfig {
            name: name.into(),
            package: "com.roblox.client".into(),
            game: "Blox Fruits".into(),
            enabled,
            place_id: "2753915549".into(),
            ..TargetConfig::default()
        }
    }

    #[test]
    fn assigning_public_and_private_destinations_clears_conflicting_fields() {
        let mut config = AppConfig {
            targets: vec![sample_target("Main", true)],
            ..AppConfig::default()
        };

        let private_link = GameDestination {
            game: "Adopt Me!".into(),
            place_id: String::new(),
            private_link: "https://www.roblox.com/share?code=abc123&type=Server".into(),
            access_code: String::new(),
            job_id: String::new(),
        };
        let (name, enabled) = apply_destination_to_account(&mut config, 0, &private_link).unwrap();
        assert_eq!(name, "Main");
        assert!(enabled);
        assert!(config.targets[0].place_id.is_empty());
        assert_eq!(config.targets[0].private_link, private_link.private_link);
        assert!(private_link.matches_target(&config.targets[0]));

        let public_game = GameDestination::public_place("Brookhaven RP", "4924922222");
        apply_destination_to_account(&mut config, 0, &public_game).unwrap();
        assert_eq!(config.targets[0].place_id, "4924922222");
        assert!(config.targets[0].private_link.is_empty());
        assert!(config.targets[0].access_code.is_empty());
        assert!(public_game.matches_target(&config.targets[0]));
        assert_eq!(
            config.games.get("Brookhaven RP").map(String::as_str),
            Some("4924922222")
        );
    }

    #[test]
    fn bulk_apply_respects_enabled_only_flag() {
        let mut config = AppConfig {
            targets: vec![
                sample_target("Main", true),
                sample_target("Paused Alt", false),
            ],
            ..AppConfig::default()
        };
        let dest = GameDestination::public_place("Grow a Garden", "126884695634066");

        let enabled_updated = apply_destination_to_accounts(&mut config, &dest, true).unwrap();
        assert_eq!(enabled_updated, 1);
        assert_eq!(config.targets[0].place_id, "126884695634066");
        assert_eq!(config.targets[1].place_id, "2753915549");

        let all_updated = apply_destination_to_accounts(&mut config, &dest, false).unwrap();
        assert_eq!(all_updated, 2);
        assert_eq!(config.targets[1].place_id, "126884695634066");
    }

    #[cfg(windows)]
    fn test_vm(vm_index: u32, name: &str) -> crate::mumu::MumuInstance {
        crate::mumu::MumuInstance {
            vm_index,
            name: name.into(),
            player_started: false,
            android_started: false,
            player_state: None,
            adb_host: None,
            adb_port: None,
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_upsert_updates_existing_vm_and_creates_unbound_vm_cleanly() {
        let mut main = sample_target("Main", true);
        main.mumu_vm_index = Some(0);
        let mut config = AppConfig {
            targets: vec![main],
            ..AppConfig::default()
        };
        let dest = GameDestination::public_place("Adopt Me!", "920587237");

        let (name0, created0, enabled0) =
            upsert_mumu_vm_with_destination(&mut config, 0, "MuMu-0", &dest).unwrap();
        assert_eq!(name0, "Main");
        assert!(!created0);
        assert!(enabled0);
        assert_eq!(config.targets.len(), 1);
        assert_eq!(config.targets[0].place_id, "920587237");

        let (name2, created2, enabled2) =
            upsert_mumu_vm_with_destination(&mut config, 2, "Farm 2", &dest).unwrap();
        assert!(created2);
        assert!(enabled2);
        assert_eq!(name2, "VM 2 · Farm 2");
        assert_eq!(config.targets.len(), 2);
        assert_eq!(config.targets[1].mumu_vm_index, Some(2));
        assert!(config.targets[1].mumu_auto_start);
        assert_eq!(config.targets[1].place_id, "920587237");
    }

    #[cfg(windows)]
    #[test]
    fn windows_bulk_apply_binds_unbound_accounts_preserves_adb_and_disabled_vms() {
        let unbound = sample_target("Unbound Main", true);
        let mut adb_phone = sample_target("USB Phone", true);
        adb_phone.adb_serial = Some("192.168.1.50:5555".into());
        let mut disabled_vm1 = sample_target("Archived VM1", false);
        disabled_vm1.mumu_vm_index = Some(1);

        let mut config = AppConfig {
            targets: vec![unbound, adb_phone, disabled_vm1],
            ..AppConfig::default()
        };
        let instances = vec![
            test_vm(2, "MuMu-2"),
            test_vm(0, "MuMu-0"),
            test_vm(1, "MuMu-1"),
        ];
        let dest = GameDestination::public_place("Pet Simulator 99!", "8737899170");

        let res = apply_destination_to_all_accounts_and_vms(&mut config, &instances, &dest, false)
            .unwrap();
        assert_eq!(res.updated_accounts, 3);
        assert_eq!(res.bound_existing_accounts, 1);
        assert_eq!(res.created_vms, 1);
        assert_eq!(config.targets.len(), 4);

        // Unbound account claimed VM 0 (lowest free VM, skipping reserved VM 1).
        assert_eq!(config.targets[0].mumu_vm_index, Some(0));
        assert!(config.targets[0].mumu_auto_start);
        // ADB phone kept adb_serial and stayed clear of mumu_vm_index.
        assert_eq!(
            config.targets[1].adb_serial.as_deref(),
            Some("192.168.1.50:5555")
        );
        assert_eq!(config.targets[1].mumu_vm_index, None);
        // Disabled VM 1 stayed bound to VM 1 without duplicate conflicts.
        assert_eq!(config.targets[2].mumu_vm_index, Some(1));
        assert!(!config.targets[2].enabled);
        // Remaining VM 2 was auto-created and bound.
        assert_eq!(config.targets[3].mumu_vm_index, Some(2));
        assert!(config.targets[3].enabled);
        assert!(config
            .targets
            .iter()
            .all(|t| t.place_id == "8737899170" && t.game == "Pet Simulator 99!"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_bulk_apply_works_from_empty_account_list() {
        let mut config = AppConfig::default();
        let instances = vec![test_vm(0, "Main"), test_vm(1, "Alt")];
        let dest = GameDestination::public_place("Blox Fruits", "2753915549");

        let res = apply_destination_to_all_accounts_and_vms(&mut config, &instances, &dest, false)
            .unwrap();
        assert_eq!(res.updated_accounts, 0);
        assert_eq!(res.bound_existing_accounts, 0);
        assert_eq!(res.created_vms, 2);
        assert_eq!(config.targets.len(), 2);
        assert_eq!(config.targets[0].mumu_vm_index, Some(0));
        assert_eq!(config.targets[1].mumu_vm_index, Some(1));
    }
}
