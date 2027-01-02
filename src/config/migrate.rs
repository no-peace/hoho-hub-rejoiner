use super::{AppConfig, GlobalConfig, TargetConfig};
use anyhow::{Context, Result};

pub(super) fn find_legacy_config() -> Option<std::path::PathBuf> {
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

pub(super) fn migrate_legacy_config(raw: &str) -> Result<AppConfig> {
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
            let private_link = object
                .get("private_link")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_owned();
            let has_private_link = !private_link.trim().is_empty();
            let place_id = if has_private_link {
                ""
            } else {
                object
                    .get("place_id")
                    .and_then(serde_json::Value::as_str)
                    .filter(|value| !value.is_empty())
                    .or_else(|| games.get(game).map(String::as_str))
                    .unwrap_or("")
            };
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
                access_code: if has_private_link {
                    String::new()
                } else {
                    object
                        .get("access_code")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .to_owned()
                },
                job_id: if has_private_link {
                    String::new()
                } else {
                    object
                        .get("job_id")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .to_owned()
                },
                private_link,
                adb_serial: None,
                mumu_vm_index: None,
                mumu_auto_start: true,
                ldplayer_instance: None,
                ldplayer_auto_start: true,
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
            mumu_vm_index: None,
            mumu_auto_start: true,
            ldplayer_instance: None,
            ldplayer_auto_start: true,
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
            ..GlobalConfig::default()
        },
        targets,
        games: std::collections::BTreeMap::new(),
    };
    config.validate()?;
    Ok(config)
}
