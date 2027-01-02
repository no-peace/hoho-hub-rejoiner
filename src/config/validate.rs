use super::AppConfig;
use anyhow::{bail, Context, Result};

impl AppConfig {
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
        if !["fast", "aggressive", "balanced", "conservative"]
            .contains(&self.global.strictness.as_str())
        {
            bail!("global.strictness must be fast, aggressive, balanced, or conservative");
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
        if self.global.launch_stagger_seconds > 300 {
            bail!("launch_stagger_seconds must be between 0 and 300");
        }
        if !(3..=300).contains(&self.global.ocr_probe_interval_seconds) {
            bail!("ocr_probe_interval_seconds must be between 3 and 300");
        }
        if !(1..=5).contains(&self.global.disconnect_confirmations) {
            bail!("disconnect_confirmations must be between 1 and 5");
        }
        if !["auto", "windows", "tesseract", "off"].contains(&self.global.ocr_engine.as_str()) {
            bail!("global.ocr_engine must be auto, windows, tesseract, or off");
        }
        if !["full", "center"].contains(&self.global.ocr_region.as_str()) {
            bail!("global.ocr_region must be full or center");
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
        let mut assigned_ldplayer_indexes = std::collections::HashSet::new();
        for (index, target) in self.targets.iter().enumerate() {
            let label = format!("targets[{index}]");
            if target.name.trim().is_empty()
                || target.name.trim() != target.name
                || target.name.len() > 80
                || target.name.chars().any(char::is_control)
            {
                bail!("{label}.name must contain 1-80 printable characters without surrounding whitespace");
            }
            #[cfg(not(windows))]
            if target.mumu_vm_index.is_some() {
                bail!("MuMu instance assignments are supported only by the Windows build.");
            }
            #[cfg(not(windows))]
            if target.ldplayer_instance.is_some() {
                bail!("LDPlayer instance assignments are supported only by the Windows build.");
            }
            if !valid_package(&target.package) {
                bail!("{label}.package is not a valid Android package identifier");
            }
            if !names.insert(target.name.to_lowercase()) {
                bail!("Duplicate profile name: {}", target.name);
            }
            if !target.place_id.is_empty()
                && (!target.place_id.bytes().all(|b| b.is_ascii_digit())
                    || target.place_id.bytes().all(|b| b == b'0'))
            {
                bail!("{label}.place_id must be a positive numeric Place ID");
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
                if !assigned_vm_indexes.insert((vm_index, target.package.to_ascii_lowercase())) {
                    bail!(
                        "MuMu VM index {vm_index} already has an account using package '{}'. Use a cloned package name or a different MuMu VM.",
                        target.package
                    );
                }
                if target.adb_serial.is_some() {
                    bail!("{label} cannot use both a fixed ADB serial and a MuMu VM assignment");
                }
                if target.ldplayer_instance.is_some() {
                    bail!("{label} cannot use both a MuMu VM assignment and an LDPlayer VM assignment");
                }
            }
            if let Some(vm_index) = target.ldplayer_instance {
                if !assigned_ldplayer_indexes
                    .insert((vm_index, target.package.to_ascii_lowercase()))
                {
                    bail!(
                        "LDPlayer VM index {vm_index} already has an account using package '{}'. Use a cloned package name or a different LDPlayer VM.",
                        target.package
                    );
                }
                if target.adb_serial.is_some() {
                    bail!(
                        "{label} cannot use both a fixed ADB serial and an LDPlayer VM assignment"
                    );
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

pub(super) fn parse_public_place_id(input: &str) -> Result<String> {
    let value = input.trim();
    if !value.is_empty() && value.len() <= 20 && value.bytes().all(|byte| byte.is_ascii_digit()) {
        if value.bytes().all(|byte| byte == b'0') {
            bail!("Place ID must be a positive number.");
        }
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
    let path = url_parts
        .next()
        .unwrap_or("")
        .split('#')
        .next()
        .unwrap_or("");
    if url_parts.next().is_some_and(|query| {
        query
            .split('#')
            .next()
            .unwrap_or("")
            .split('&')
            .any(|part| {
                part.split_once('=').is_some_and(|(key, _)| {
                    key.eq_ignore_ascii_case("privateServerLinkCode")
                        || key.eq_ignore_ascii_case("linkCode")
                        || key.eq_ignore_ascii_case("code")
                })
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
        || place_id.bytes().all(|byte| byte == b'0')
    {
        bail!("Could not read a positive numeric Place ID from that Roblox game URL.");
    }
    Ok(place_id.to_owned())
}

fn bounded(name: &str, value: f64, min: f64, max: f64) -> Result<()> {
    if !value.is_finite() || value < min || value > max {
        bail!("{name} must be between {min} and {max}");
    }
    Ok(())
}
fn valid_package(value: &str) -> bool {
    crate::platform::valid_package(value)
}
pub(super) fn valid_discord_webhook(value: &str) -> bool {
    crate::webhook::valid_webhook_url(value)
}
pub(super) fn valid_roblox_link(value: &str) -> bool {
    if value.len() > 4096
        || value.chars().any(|character| {
            character.is_whitespace()
                || character.is_control()
                || matches!(
                    character,
                    ';' | '|'
                        | '`'
                        | '$'
                        | '('
                        | ')'
                        | '<'
                        | '>'
                        | '\\'
                        | '"'
                        | '\''
                        | '{'
                        | '}'
                        | '!'
                )
        })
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
                    || value.len() > 20
                    || !value.bytes().all(|byte| byte.is_ascii_digit())
                    || value.bytes().all(|byte| byte == b'0')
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
