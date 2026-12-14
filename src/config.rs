use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{fs, io::{self, Write}, path::Path};

use crate::{paths::AppPaths, ui};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig { pub schema_version: u32, pub global: GlobalConfig, pub targets: Vec<TargetConfig> }
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GlobalConfig {
    pub strictness: String, pub healthy_poll_seconds: f64, pub suspect_poll_seconds: f64,
    pub loading_timeout_seconds: u64, pub recovery_cooldown_seconds: u64,
    pub max_backoff_seconds: u64, pub max_consecutive_failures: u32,
    pub backoff_multiplier: f64, pub webhook_url: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TargetConfig {
    pub name: String, pub package: String, pub enabled: bool, pub place_id: String,
    pub access_code: String, pub job_id: String, pub private_link: String,
}
impl Default for AppConfig {
    fn default() -> Self { Self { schema_version: 1, global: GlobalConfig::default(), targets: Vec::new() } }
}
impl Default for GlobalConfig {
    fn default() -> Self {
        Self { strictness: "balanced".into(), healthy_poll_seconds: 1.5, suspect_poll_seconds: 0.6,
            loading_timeout_seconds: 90, recovery_cooldown_seconds: 12, max_backoff_seconds: 3600,
            max_consecutive_failures: 5, backoff_multiplier: 1.6, webhook_url: String::new() }
    }
}
impl Default for TargetConfig {
    fn default() -> Self {
        Self { name: String::new(), package: String::new(), enabled: true, place_id: String::new(),
            access_code: String::new(), job_id: String::new(), private_link: String::new() }
    }
}
impl AppConfig {
    pub fn load(path: &Path) -> Result<Self> {
        let raw = fs::read_to_string(path).with_context(|| format!("Could not read {}. Run rejoiner setup first.", path.display()))?;
        let config: Self = serde_json::from_str(&raw).with_context(|| format!("Invalid JSON in {}", path.display()))?;
        config.validate()?; Ok(config)
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        self.validate()?;
        let parent = path.parent().context("Configuration path has no parent directory")?;
        fs::create_dir_all(parent)?;
        let temporary = parent.join(format!(".config.{}.tmp", std::process::id()));
        let result = (|| -> Result<()> {
            let mut file = fs::File::create(&temporary)?;
            serde_json::to_writer_pretty(&mut file, self)?;
            file.write_all(b"\n")?; file.sync_all()?;
            #[cfg(unix)] {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))?;
            }
            fs::rename(&temporary, path)?;
            Ok(())
        })();
        if result.is_err() { let _ = fs::remove_file(&temporary); }
        result.with_context(|| format!("Could not save configuration to {}", path.display()))
    }
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != 1 { bail!("Unsupported configuration schema version: {}", self.schema_version); }
        if self.targets.is_empty() { bail!("Add at least one target with rejoiner setup."); }
        if !self.targets.iter().any(|target| target.enabled) { bail!("Enable at least one target before starting."); }
        if !["aggressive", "balanced", "conservative"].contains(&self.global.strictness.as_str()) {
            bail!("global.strictness must be aggressive, balanced, or conservative");
        }
        bounded("healthy_poll_seconds", self.global.healthy_poll_seconds, 0.2, 3600.0)?;
        bounded("suspect_poll_seconds", self.global.suspect_poll_seconds, 0.2, 3600.0)?;
        if !(5..=3600).contains(&self.global.loading_timeout_seconds) { bail!("loading_timeout_seconds must be between 5 and 3600"); }
        if !(1..=86400).contains(&self.global.recovery_cooldown_seconds) { bail!("recovery_cooldown_seconds must be between 1 and 86400"); }
        if !(30..=86400).contains(&self.global.max_backoff_seconds) { bail!("max_backoff_seconds must be between 30 and 86400"); }
        if !(1..=100).contains(&self.global.max_consecutive_failures) { bail!("max_consecutive_failures must be between 1 and 100"); }
        bounded("backoff_multiplier", self.global.backoff_multiplier, 1.0, 10.0)?;
        let mut packages = std::collections::HashSet::new();
        let mut names = std::collections::HashSet::new();
        for (index, target) in self.targets.iter().enumerate() {
            let label = format!("targets[{index}]");
            if target.name.trim().is_empty() || target.name.len() > 80 { bail!("{label}.name must contain 1-80 characters"); }
            if !valid_package(&target.package) { bail!("{label}.package is not a valid Android package identifier"); }
            if !packages.insert(target.package.to_ascii_lowercase()) { bail!("Duplicate Android package: {}", target.package); }
            if !names.insert(target.name.to_ascii_lowercase()) { bail!("Duplicate target name: {}", target.name); }
            if !target.place_id.is_empty() && !target.place_id.bytes().all(|b| b.is_ascii_digit()) { bail!("{label}.place_id must contain digits only"); }
            if target.place_id.len() > 20 { bail!("{label}.place_id is too long"); }
            if target.access_code.len() > 256 || target.access_code.chars().any(char::is_control) { bail!("{label}.access_code is invalid"); }
            if !target.private_link.is_empty() && !target.place_id.is_empty() {
                bail!("{label} must use either a Place ID or a private/share link, not both");
            }
            if !target.private_link.is_empty() && (!target.access_code.is_empty() || !target.job_id.is_empty()) {
                bail!("{label} must use either a private/share link or Place ID plus access code/Job ID, not both");
            }
            if !target.job_id.is_empty() && (target.job_id.len() > 128 || target.place_id.is_empty() || !target.job_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')) {
                bail!("{label}.job_id requires a Place ID and may contain only letters, digits, '-' or '_'");
            }
            if target.private_link.len() > 4096 { bail!("{label}.private_link is too long"); }
            if !target.private_link.is_empty() && !valid_roblox_link(&target.private_link) { bail!("{label}.private_link must be an HTTPS Roblox URL or supported roblox:// URL"); }
            if target.enabled && target.place_id.is_empty() && target.private_link.is_empty() { bail!("{label} needs a Place ID or private/share link"); }
        }
        if !self.global.webhook_url.is_empty() && !valid_discord_webhook(&self.global.webhook_url) {
            bail!("global.webhook_url must be a valid HTTPS Discord webhook URL");
        }
        Ok(())
    }
}
fn bounded(name: &str, value: f64, min: f64, max: f64) -> Result<()> {
    if !value.is_finite() || value < min || value > max { bail!("{name} must be between {min} and {max}"); } Ok(())
}
fn valid_package(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();
    parts.len() >= 2 && parts.iter().all(|part| !part.is_empty()
        && part.as_bytes()[0].is_ascii_alphanumeric()
        && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
}
fn valid_discord_webhook(value: &str) -> bool {
    value.starts_with("https://") && ["discord.com/api/webhooks/", "discordapp.com/api/webhooks/",
        "canary.discord.com/api/webhooks/", "ptb.discord.com/api/webhooks/"].iter()
        .any(|prefix| value.strip_prefix("https://").is_some_and(|rest| rest.starts_with(prefix)))
        && !value.contains('@') && !value.chars().any(char::is_whitespace)
}
fn valid_roblox_link(value: &str) -> bool {
    if value.len() > 4096 || value.chars().any(|character| character.is_whitespace() || character.is_control()) {
        return false;
    }
    if let Some(payload) = value.strip_prefix("roblox://") {
        let query = payload.strip_prefix("experiences/start?").unwrap_or(payload);
        let allowed = ["placeId", "accessCode", "gameInstanceId", "linkCode", "userId", "launchData"];
        let mut place_id = None;
        for part in query.split('&') {
            let Some((key, value)) = part.split_once('=') else { return false; };
            if !allowed.contains(&key) { return false; }
            if key == "placeId" {
                if place_id.is_some() || value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
                    return false;
                }
                place_id = Some(value);
            }
        }
        return place_id.is_some();
    }
    let Some(rest) = value.strip_prefix("https://") else { return false; };
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') { return false; }
    let host = if let Some((host, port)) = authority.rsplit_once(':') {
        if port != "443" || host.contains(':') { return false; }
        host
    } else { authority };
    let host = host.to_ascii_lowercase();
    host == "roblox.com" || host.ends_with(".roblox.com")
}
fn prompt(label: &str) -> Result<String> {
    print!("{label}"); io::stdout().flush()?;
    let mut value = String::new(); io::stdin().read_line(&mut value)?;
    Ok(value.trim().to_owned())
}
fn prompt_default(label: &str, default: &str) -> Result<String> {
    let value = prompt(&format!("{label} [{default}]: "))?;
    Ok(if value.is_empty() { default.to_owned() } else { value })
}
fn prompt_u64(label: &str, default: u64) -> Result<u64> {
    let value = prompt_default(label, &default.to_string())?;
    value.parse().with_context(|| format!("{label} must be a whole number"))
}
fn prompt_f64(label: &str, default: f64) -> Result<f64> {
    let value = prompt_default(label, &default.to_string())?;
    value.parse().with_context(|| format!("{label} must be a number"))
}
pub fn run_setup(paths: &AppPaths) -> Result<()> {
    paths.ensure_directories()?;
    ui::header("Hoho Rejoiner · Setup", env!("CARGO_PKG_VERSION"));
    if paths.config_file.exists() {
        ui::warning("An existing configuration was found. It will not be overwritten automatically.");
        if prompt("Replace it? Type REPLACE to confirm: ")? != "REPLACE" {
            ui::info("Existing configuration preserved."); return Ok(());
        }
    }

    println!("Configure one or more Roblox Android app targets. Private values are entered without terminal echo.");
    let mut targets = Vec::new();
    loop {
        let index = targets.len() + 1;
        println!();
        ui::info(&format!("Target {index}"));
        let default_name = if index == 1 { "Roblox".to_owned() } else { format!("Roblox {index}") };
        let name = prompt_default("Friendly target name", &default_name)?;
        let package = if index == 1 {
            prompt_default("Android package identifier", "com.roblox.client")?
        } else {
            prompt("Android package identifier (use a different installed Roblox app): ")?
        };
        let place_id = prompt("Experience Place ID (leave blank when using a link): ")?;
        let private_link = rpassword::prompt_password("Private server/share link (hidden, optional): ")?;
        let (access_code, job_id) = if private_link.is_empty() {
            (
                rpassword::prompt_password("Private server access code (hidden, optional): ")?,
                prompt("Specific Job ID (optional): ")?,
            )
        } else { (String::new(), String::new()) };
        targets.push(TargetConfig {
            name, package, place_id, private_link, access_code, job_id,
            ..TargetConfig::default()
        });
        if prompt("Add another target? [y/N]: ")?.to_ascii_lowercase() != "y" { break; }
    }

    println!();
    ui::info("Global monitoring settings");
    let strictness = prompt_default("Detection strictness (aggressive/balanced/conservative)", "balanced")?;
    let healthy_poll_seconds = prompt_f64("Normal polling interval in seconds", 1.5)?;
    let suspect_poll_seconds = prompt_f64("Suspect polling interval in seconds", 0.6)?;
    let loading_timeout_seconds = prompt_u64("Launch verification timeout in seconds", 90)?;
    let recovery_cooldown_seconds = prompt_u64("Initial recovery cooldown in seconds", 12)?;
    let max_backoff_seconds = prompt_u64("Maximum retry backoff in seconds", 3600)?;
    let max_consecutive_failures = prompt_u64("Maximum consecutive failures before pausing", 5)?;
    let backoff_multiplier = prompt_f64("Exponential backoff multiplier", 1.6)?;
    let webhook_url = rpassword::prompt_password("Discord webhook URL (hidden, optional): ")?;
    let config = AppConfig {
        global: GlobalConfig {
            strictness, healthy_poll_seconds, suspect_poll_seconds, loading_timeout_seconds,
            recovery_cooldown_seconds, max_backoff_seconds,
            max_consecutive_failures: u32::try_from(max_consecutive_failures)
                .context("Maximum consecutive failures is too large")?,
            backoff_multiplier, webhook_url, ..GlobalConfig::default()
        },
        targets, ..AppConfig::default()
    };
    config.validate()?;
    config.save(&paths.config_file)?;
    ui::success(&format!("Configuration saved to {}", paths.config_file.display()));
    ui::info(&format!("{} target(s) configured. Run rejoiner validate before starting.", config.targets.len()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> AppConfig {
        AppConfig { targets: vec![TargetConfig { name: "Main".into(), package: "com.roblox.client".into(),
            place_id: "123456".into(), ..TargetConfig::default() }], ..AppConfig::default() }
    }
    #[test] fn accepts_generic_roblox_target() { assert!(sample().validate().is_ok()); }
    #[test] fn rejects_duplicate_packages() {
        let mut value = sample(); value.targets.push(value.targets[0].clone());
        assert!(value.validate().unwrap_err().to_string().contains("Duplicate Android package"));
    }
    #[test] fn rejects_missing_target_destination() {
        let mut value = sample(); value.targets[0].place_id.clear();
        assert!(value.validate().is_err());
    }
    #[test] fn rejects_invalid_package() {
        let mut value = sample(); value.targets[0].package = "com.bad;touch".into();
        assert!(value.validate().is_err());
    }
    #[test]
    fn accepts_supported_roblox_share_and_app_links() {
        assert!(valid_roblox_link("https://www.roblox.com/share?code=abc"));
        assert!(valid_roblox_link("roblox://placeId=123456&accessCode=abc"));
        assert!(valid_roblox_link("roblox://experiences/start?placeId=123456"));
    }
    #[test]
    fn rejects_non_roblox_and_unknown_app_link_parameters() {
        assert!(!valid_roblox_link("https://roblox.com.example.net/share?code=abc"));
        assert!(!valid_roblox_link("roblox://placeId=123&unexpected=value"));
        assert!(!valid_roblox_link("roblox://placeId=123&placeId=456"));
    }
    #[test]
    fn rejects_all_disabled_targets() {
        let mut value = sample();
        value.targets[0].enabled = false;
        assert!(value.validate().unwrap_err().to_string().contains("Enable at least one target"));
    }
    #[test]
    fn rejects_non_discord_webhook_host() {
        let mut value = sample();
        value.global.webhook_url = "https://discord.com.attacker.example/api/webhooks/1/token".into();
        assert!(value.validate().is_err());
    }

}
