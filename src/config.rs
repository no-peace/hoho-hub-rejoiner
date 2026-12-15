use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

use crate::{fsutil, paths::AppPaths, platform, ui};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub schema_version: u32,
    pub global: GlobalConfig,
    #[serde(default, rename = "accounts", alias = "targets")]
    pub targets: Vec<TargetConfig>,
    #[serde(default = "default_game_catalogue")]
    pub games: std::collections::BTreeMap<String, String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GlobalConfig {
    pub strictness: String,
    pub healthy_poll_seconds: f64,
    pub suspect_poll_seconds: f64,
    pub loading_timeout_seconds: u64,
    pub recovery_cooldown_seconds: u64,
    pub max_backoff_seconds: u64,
    pub max_consecutive_failures: u32,
    pub backoff_multiplier: f64,
    pub webhook_url: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TargetConfig {
    pub name: String,
    pub package: String,
    pub game: String,
    pub enabled: bool,
    pub place_id: String,
    pub access_code: String,
    pub job_id: String,
    pub private_link: String,
    /// Optional ADB serial for host/emulator/phone monitoring. None means local Termux.
    pub adb_serial: Option<String>,
    /// MuMu VM index assigned to this account on the Windows host.
    pub mumu_vm_index: Option<u32>,
    /// Start the assigned MuMu VM automatically when this account is selected.
    pub mumu_auto_start: bool,
}
fn default_game_catalogue() -> std::collections::BTreeMap<String, String> {
    [
        ("Blox Fruits", "2753915549"),
        ("Pet Simulator X", "6284583030"),
        ("Adopt Me", "920587237"),
        ("Murder Mystery 2", "142823291"),
        ("Jailbreak", "606849621"),
        ("Brookhaven", "4924922222"),
        ("Tower of Hell", "1962086868"),
    ]
    .into_iter()
    .map(|(name, place_id)| (name.to_owned(), place_id.to_owned()))
    .collect()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            global: GlobalConfig::default(),
            targets: Vec::new(),
            games: default_game_catalogue(),
        }
    }
}
impl Default for GlobalConfig {
    fn default() -> Self {
        Self {
            strictness: "balanced".into(),
            healthy_poll_seconds: 1.5,
            suspect_poll_seconds: 0.6,
            loading_timeout_seconds: 90,
            recovery_cooldown_seconds: 12,
            max_backoff_seconds: 3600,
            max_consecutive_failures: 5,
            backoff_multiplier: 1.6,
            webhook_url: String::new(),
        }
    }
}
impl Default for TargetConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            package: String::new(),
            game: String::new(),
            enabled: true,
            place_id: String::new(),
            access_code: String::new(),
            job_id: String::new(),
            private_link: String::new(),
            adb_serial: None,
            mumu_vm_index: None,
            mumu_auto_start: true,
        }
    }
}
impl AppConfig {
    pub fn load(path: &Path) -> Result<Self> {
        let raw = match fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if let Some(source) = find_legacy_config() {
                    let legacy_raw = fs::read_to_string(&source).with_context(|| {
                        format!(
                            "Could not read existing configuration at {}",
                            source.display()
                        )
                    })?;
                    let migrated = migrate_legacy_config(&legacy_raw).with_context(|| {
                        format!(
                            "Could not import existing configuration from {}",
                            source.display()
                        )
                    })?;
                    migrated.save(path)?;
                    return Ok(migrated);
                }
                return Err(error).with_context(|| {
                    format!(
                        "Could not read {}. Run rejoiner setup first.",
                        path.display()
                    )
                });
            }
            Err(error) => {
                return Err(error).with_context(|| format!("Could not read {}", path.display()))
            }
        };
        let config: Self = serde_json::from_str(&raw)
            .with_context(|| format!("Invalid JSON in {}", path.display()))?;
        config.validate()?;
        Ok(config)
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        self.validate()?;
        let parent = path
            .parent()
            .context("Configuration path has no parent directory")?;
        fs::create_dir_all(parent)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
        }
        let temporary = parent.join(format!(".config.{}.tmp", std::process::id()));
        let result = (|| -> Result<()> {
            let mut file = fs::File::create(&temporary)?;
            serde_json::to_writer_pretty(&mut file, self)?;
            file.write_all(b"\n")?;
            file.sync_all()?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))?;
            }
            fsutil::atomic_replace(&temporary, path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result.with_context(|| format!("Could not save configuration to {}", path.display()))
    }
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != 1 {
            bail!(
                "Unsupported configuration schema version: {}",
                self.schema_version
            );
        }
        if !self.targets.is_empty() && !self.targets.iter().any(|target| target.enabled) {
            bail!("Enable at least one target before starting.");
        }
        if !["aggressive", "balanced", "conservative"].contains(&self.global.strictness.as_str()) {
            bail!("global.strictness must be aggressive, balanced, or conservative");
        }
        bounded(
            "healthy_poll_seconds",
            self.global.healthy_poll_seconds,
            0.2,
            3600.0,
        )?;
        bounded(
            "suspect_poll_seconds",
            self.global.suspect_poll_seconds,
            0.2,
            3600.0,
        )?;
        if !(5..=3600).contains(&self.global.loading_timeout_seconds) {
            bail!("loading_timeout_seconds must be between 5 and 3600");
        }
        if !(1..=86400).contains(&self.global.recovery_cooldown_seconds) {
            bail!("recovery_cooldown_seconds must be between 1 and 86400");
        }
        if !(30..=86400).contains(&self.global.max_backoff_seconds) {
            bail!("max_backoff_seconds must be between 30 and 86400");
        }
        if !(1..=100).contains(&self.global.max_consecutive_failures) {
            bail!("max_consecutive_failures must be between 1 and 100");
        }
        bounded(
            "backoff_multiplier",
            self.global.backoff_multiplier,
            1.0,
            10.0,
        )?;
        let mut names = std::collections::HashSet::new();
        let mut assigned_vm_indexes = std::collections::HashSet::new();
        for (index, target) in self.targets.iter().enumerate() {
            let label = format!("targets[{index}]");
            if target.name.trim().is_empty()
                || target.name.trim() != target.name
                || target.name.len() > 80
                || target.name.chars().any(char::is_control)
            {
                bail!("{label}.name must contain 1-80 printable characters without surrounding whitespace");
            }
            if !valid_package(&target.package) {
                bail!("{label}.package is not a valid Android package identifier");
            }
            if !names.insert(target.name.to_lowercase()) {
                bail!("Duplicate profile name: {}", target.name);
            }
            if !target.place_id.is_empty() && !target.place_id.bytes().all(|b| b.is_ascii_digit()) {
                bail!("{label}.place_id must contain digits only");
            }
            if target.place_id.len() > 20 {
                bail!("{label}.place_id is too long");
            }
            if target.access_code.len() > 256 || target.access_code.chars().any(char::is_control) {
                bail!("{label}.access_code is invalid");
            }
            if !target.access_code.is_empty() && target.place_id.is_empty() {
                bail!("{label}.access_code requires a Place ID");
            }
            if !target.private_link.is_empty() && !target.place_id.is_empty() {
                bail!("{label} must use either a Place ID or a private/share link, not both");
            }
            if !target.private_link.is_empty()
                && (!target.access_code.is_empty() || !target.job_id.is_empty())
            {
                bail!("{label} must use either a private/share link or Place ID plus access code/Job ID, not both");
            }
            if !target.job_id.is_empty()
                && (target.job_id.len() > 128
                    || target.place_id.is_empty()
                    || !target
                        .job_id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            {
                bail!("{label}.job_id requires a Place ID and may contain only letters, digits, '-' or '_'");
            }
            if target.private_link.len() > 4096 {
                bail!("{label}.private_link is too long");
            }
            if !target.private_link.is_empty() && !valid_roblox_link(&target.private_link) {
                bail!(
                    "{label}.private_link must be an HTTPS Roblox URL or supported roblox:// URL"
                );
            }
            if let Some(vm_index) = target.mumu_vm_index {
                if !assigned_vm_indexes.insert(vm_index) {
                    bail!("MuMu VM index {vm_index} is assigned to more than one account");
                }
                if target.adb_serial.is_some() {
                    bail!("{label} cannot use both a fixed ADB serial and a MuMu VM assignment");
                }
            }
            if let Some(serial) = &target.adb_serial {
                if serial.is_empty()
                    || serial.len() > 256
                    || serial.starts_with('-')
                    || serial.chars().any(|c| c.is_whitespace() || c.is_control())
                {
                    bail!("{label}.adb_serial is invalid");
                }
            }
            if target.enabled && target.place_id.is_empty() && target.private_link.is_empty() {
                bail!("{label} needs a Place ID or private/share link");
            }
        }
        if !self.global.webhook_url.is_empty() && !valid_discord_webhook(&self.global.webhook_url) {
            bail!("global.webhook_url must be a valid HTTPS Discord webhook URL");
        }
        Ok(())
    }
}

fn find_legacy_config() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)?;
    let mut candidates = Vec::new();
    if let Some(explicit) = std::env::var_os("HOHO_REJOINER_IMPORT_CONFIG") {
        candidates.push(std::path::PathBuf::from(explicit));
    }
    candidates.push(home.join("roblox_rejoin_noroot_config.json"));
    candidates.push(home.join("hoho-hub-rejoiner/config.json"));
    candidates.push(home.join(".hoho-hub-rejoiner/config.json"));
    candidates.into_iter().find(|path| path.is_file())
}

fn migrate_legacy_config(raw: &str) -> Result<AppConfig> {
    let value: serde_json::Value =
        serde_json::from_str(raw).context("Existing configuration is not valid JSON")?;

    // Import the original Python account/game configuration without carrying
    // over its anti-idle or forced-restart behavior.
    if let Some(accounts) = value.get("accounts").and_then(serde_json::Value::as_array) {
        let mut games = std::collections::BTreeMap::new();
        if let Some(catalogue) = value.get("games").and_then(serde_json::Value::as_object) {
            for (name, place_id) in catalogue {
                if let Some(place_id) = place_id.as_str() {
                    if !name.trim().is_empty()
                        && !place_id.is_empty()
                        && place_id.bytes().all(|byte| byte.is_ascii_digit())
                    {
                        games.insert(name.clone(), place_id.to_owned());
                    }
                }
            }
        }
        let mut targets = Vec::new();
        for (index, account) in accounts.iter().enumerate() {
            let object = account
                .as_object()
                .with_context(|| format!("Existing accounts[{index}] is not an object"))?;
            let name = object
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .trim();
            let package = object
                .get("package")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .trim();
            let game = object
                .get("game")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .trim();
            let place_id = object
                .get("place_id")
                .and_then(serde_json::Value::as_str)
                .filter(|value| !value.is_empty())
                .or_else(|| games.get(game).map(String::as_str))
                .unwrap_or("");
            targets.push(TargetConfig {
                name: if name.is_empty() {
                    format!("Account {}", index + 1)
                } else {
                    name.to_owned()
                },
                package: package.to_owned(),
                game: game.to_owned(),
                enabled: object
                    .get("enabled")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true),
                place_id: place_id.to_owned(),
                access_code: object
                    .get("access_code")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                job_id: object
                    .get("job_id")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                private_link: object
                    .get("private_link")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                adb_serial: None,
            });
        }
        let check_interval = value
            .get("check_interval")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(GlobalConfig::default().healthy_poll_seconds)
            .clamp(0.2, 3600.0);
        let webhook_enabled = value
            .get("discord_enabled")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let webhook_url = if webhook_enabled {
            value
                .get("discord_webhook")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_owned()
        } else {
            String::new()
        };
        let config = AppConfig {
            global: GlobalConfig {
                healthy_poll_seconds: check_interval,
                webhook_url,
                ..GlobalConfig::default()
            },
            targets,
            games,
            ..AppConfig::default()
        };
        config.validate()?;
        return Ok(config);
    }

    let global = value
        .get("global")
        .and_then(serde_json::Value::as_object)
        .context("Existing configuration has no valid global settings object")?;
    let packages = value
        .get("packages")
        .and_then(serde_json::Value::as_array)
        .context("Existing configuration has no packages array")?;
    let string = |object: &serde_json::Map<String, serde_json::Value>, key: &str| {
        object
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let number = |key: &str, fallback: f64| {
        global
            .get(key)
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(fallback)
    };
    let integer = |key: &str, fallback: u64| {
        global
            .get(key)
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(fallback)
    };

    let mut targets = Vec::new();
    for (index, package) in packages.iter().enumerate() {
        let object = package
            .as_object()
            .with_context(|| format!("Existing packages[{index}] is not an object"))?;
        let package_id = string(object, "package");
        let name = match string(object, "name").trim() {
            "" => package_id.clone(),
            value => value.to_owned(),
        };
        let private_link = string(object, "private_link");
        let has_link = !private_link.trim().is_empty();
        targets.push(TargetConfig {
            name,
            package: package_id,
            enabled: object
                .get("enabled")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true),
            place_id: if has_link {
                String::new()
            } else {
                string(object, "place_id")
            },
            access_code: if has_link {
                String::new()
            } else {
                string(object, "access_code")
            },
            job_id: if has_link {
                String::new()
            } else {
                string(object, "job_id")
            },
            private_link,
            adb_serial: None,
            game: String::new(),
        });
    }

    let config = AppConfig {
        schema_version: 1,
        global: GlobalConfig {
            strictness: global
                .get("strictness")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("balanced")
                .to_owned(),
            healthy_poll_seconds: number("healthy_poll_sec", 1.5),
            suspect_poll_seconds: number("suspect_poll_sec", 0.6),
            loading_timeout_seconds: integer("loading_timeout_sec", 90),
            recovery_cooldown_seconds: integer("rejoin_cooldown_sec", 12),
            max_backoff_seconds: integer("max_backoff_sec", 3600),
            max_consecutive_failures: u32::try_from(integer("max_consecutive_fails", 5))
                .unwrap_or(5),
            backoff_multiplier: number("fail_backoff_multiplier", 1.6),
            webhook_url: string(global, "webhook_url"),
        },
        targets,
        games: std::collections::BTreeMap::new(),
    };
    config.validate()?;
    Ok(config)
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
                let link = prompt("Private/share link: ")?;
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

fn parse_public_place_id(input: &str) -> Result<String> {
    let value = input.trim();
    if !value.is_empty() && value.len() <= 20 && value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(value.to_owned());
    }
    if !valid_roblox_link(value) {
        bail!("Enter a numeric Place ID or a valid public Roblox game URL such as https://www.roblox.com/games/123456789/Game-Name.");
    }
    let rest = value
        .strip_prefix("https://")
        .context("Expected an HTTPS Roblox game URL")?;
    let (_, path_and_query) = rest
        .split_once('/')
        .context("The Roblox game URL is missing its path")?;
    let mut url_parts = path_and_query.splitn(2, '?');
    let path = url_parts.next().unwrap_or("");
    if url_parts.next().is_some_and(|query| {
        query.split('&').any(|part| {
            part.split_once('=')
                .is_some_and(|(key, _)| key.eq_ignore_ascii_case("privateServerLinkCode"))
        })
    }) {
        bail!("That URL contains a private-server link code. Choose the private server/share-link option instead.");
    }
    let mut segments = path.split('/');
    if segments.next() != Some("games") {
        bail!("That Roblox URL is not a public game URL. Choose the private/share-link option for invite links.");
    }
    let place_id = segments.next().unwrap_or("");
    if place_id.is_empty()
        || place_id.len() > 20
        || !place_id.bytes().all(|byte| byte.is_ascii_digit())
    {
        bail!("Could not read a numeric Place ID from that Roblox game URL.");
    }
    Ok(place_id.to_owned())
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

fn bounded(name: &str, value: f64, min: f64, max: f64) -> Result<()> {
    if !value.is_finite() || value < min || value > max {
        bail!("{name} must be between {min} and {max}");
    }
    Ok(())
}
fn valid_package(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();
    parts.len() >= 2
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.as_bytes()[0].is_ascii_alphanumeric()
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}
fn valid_discord_webhook(value: &str) -> bool {
    crate::webhook::valid_webhook_url(value)
}
fn valid_roblox_link(value: &str) -> bool {
    if value.len() > 4096
        || value
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
    {
        return false;
    }
    if let Some(payload) = value.strip_prefix("roblox://") {
        let query = if let Some(query) = payload.strip_prefix("experiences/start?") {
            query
        } else if payload.starts_with("placeId=") {
            payload
        } else {
            return false;
        };
        let allowed = [
            "placeId",
            "accessCode",
            "gameInstanceId",
            "linkCode",
            "userId",
            "launchData",
        ];
        let mut place_id = None;
        for part in query.split('&') {
            let Some((key, value)) = part.split_once('=') else {
                return false;
            };
            if !allowed.contains(&key) {
                return false;
            }
            if key == "placeId" {
                if place_id.is_some()
                    || value.is_empty()
                    || !value.bytes().all(|byte| byte.is_ascii_digit())
                {
                    return false;
                }
                place_id = Some(value);
            }
        }
        return place_id.is_some();
    }
    let Some(rest) = value.strip_prefix("https://") else {
        return false;
    };
    let Some((authority, path)) = rest.split_once('/') else {
        return false;
    };
    if authority.is_empty() || authority.contains('@') || path.is_empty() {
        return false;
    }
    let host = if let Some((host, port)) = authority.rsplit_once(':') {
        if port != "443" || host.contains(':') {
            return false;
        }
        host
    } else {
        authority
    };
    let host = host.to_ascii_lowercase();
    host == "roblox.com" || host.ends_with(".roblox.com")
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

[executed on device: LAPTOP-IMF92QBC (efda119c-91a6-4721-8982-4dac3bec9988)]