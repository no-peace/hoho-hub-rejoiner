use anyhow::{Context, Result};
use std::{fs, io::Write, path::Path};

use crate::fsutil;

mod migrate;
mod schema;
mod validate;
mod wizard;
use migrate::{find_legacy_config, migrate_legacy_config};
pub use schema::{AppConfig, GlobalConfig, TargetConfig};
#[cfg(test)]
use validate::{parse_public_place_id, valid_roblox_link};
pub(crate) use wizard::prompt_live_game_change;
pub use wizard::{
    print_setup_guides, run_add_target, run_menu, run_setup, show_error_screen,
    show_monitor_stopped_screen, show_startup_update_check, MenuOutcome,
};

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
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> AppConfig {
        AppConfig {
            targets: vec![TargetConfig {
                name: "Main".into(),
                package: "com.roblox.client".into(),
                place_id: "123456".into(),
                ..TargetConfig::default()
            }],
            ..AppConfig::default()
        }
    }

    #[test]
    fn serializes_accounts_key_and_accepts_legacy_targets_alias() {
        let config = sample();
        let serialized = serde_json::to_value(&config).unwrap();
        assert!(serialized.get("accounts").is_some());
        assert!(serialized.get("targets").is_none());

        let legacy = r#"{
            "schema_version": 1,
            "global": {},
            "targets": [{
                "name": "Main",
                "package": "com.roblox.client",
                "place_id": "123456"
            }]
        }"#;
        let parsed: AppConfig = serde_json::from_str(legacy).unwrap();
        assert_eq!(parsed.targets.len(), 1);
    }

    #[test]
    fn old_profiles_without_adb_serial_default_to_local_mode() {
        let raw = r#"{
            "schema_version": 1,
            "global": {},
            "targets": [{
                "name": "Main",
                "package": "com.roblox.client",
                "place_id": "123456"
            }]
        }"#;
        let config: AppConfig = serde_json::from_str(raw).unwrap();
        assert_eq!(config.targets[0].adb_serial, None);
        assert!(config.games.contains_key("Blox Fruits"));
        assert!(config.validate().is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn rejects_adb_serials_that_look_like_options() {
        let mut config = sample();
        config.targets[0].adb_serial = Some("-s".into());
        assert!(config.validate().is_err());
        config.targets[0].adb_serial = Some("127.0.0.1:5555".into());
        assert!(config.validate().is_ok());
    }

    #[test]
    fn accepts_generic_roblox_target() {
        assert!(sample().validate().is_ok());
    }
    #[test]
    fn allows_multiple_profiles_for_the_same_roblox_app() {
        let mut value = sample();
        value.targets.push(TargetConfig {
            name: "Private server".into(),
            package: "com.roblox.client".into(),
            private_link: "https://www.roblox.com/share?code=abc".into(),
            ..TargetConfig::default()
        });
        assert!(value.validate().is_ok());
    }
    #[test]
    fn rejects_duplicate_profile_names() {
        let mut value = sample();
        let mut duplicate = value.targets[0].clone();
        duplicate.place_id = "654321".into();
        value.targets.push(duplicate);
        assert!(value
            .validate()
            .unwrap_err()
            .to_string()
            .contains("Duplicate profile name"));
    }
    #[test]
    fn rejects_missing_target_destination() {
        let mut value = sample();
        value.targets[0].place_id.clear();
        assert!(value.validate().is_err());
    }
    #[test]
    fn rejects_invalid_package() {
        let mut value = sample();
        value.targets[0].package = "com.bad;touch".into();
        assert!(value.validate().is_err());
    }
    #[test]
    fn accepts_numeric_place_ids_and_public_game_urls() {
        assert_eq!(parse_public_place_id("123456789").unwrap(), "123456789");
        assert_eq!(
            parse_public_place_id("https://www.roblox.com/games/987654321/Example-Game").unwrap(),
            "987654321"
        );
    }
    #[test]
    fn rejects_private_share_urls_as_public_game_urls() {
        assert!(parse_public_place_id("https://www.roblox.com/share?code=abc").is_err());
        assert!(parse_public_place_id(
            "https://www.roblox.com/games/123/Game?privateServerLinkCode=secret"
        )
        .is_err());
        assert!(parse_public_place_id("https://example.com/games/123/Bad").is_err());
    }
    #[test]
    fn accepts_supported_roblox_share_and_app_links() {
        assert!(valid_roblox_link("https://www.roblox.com/share?code=abc"));
        assert!(valid_roblox_link("roblox://placeId=123456&accessCode=abc"));
        assert!(valid_roblox_link(
            "roblox://experiences/start?placeId=123456"
        ));
    }
    #[test]
    fn rejects_non_roblox_and_unknown_app_link_parameters() {
        assert!(!valid_roblox_link(
            "https://roblox.com.example.net/share?code=abc"
        ));
        assert!(!valid_roblox_link("https://www.roblox.com"));
        assert!(!valid_roblox_link("roblox://placeId=123&unexpected=value"));
        assert!(!valid_roblox_link("roblox://unexpected/path?placeId=123"));
        assert!(!valid_roblox_link("roblox://placeId=123&placeId=456"));
    }
    #[test]
    fn rejects_all_disabled_targets() {
        let mut value = sample();
        value.targets[0].enabled = false;
        assert!(value
            .validate()
            .unwrap_err()
            .to_string()
            .contains("Enable at least one target"));
    }
    #[test]
    fn migrates_existing_target_and_global_settings() {
        let raw = r#"{
            "global": {"strictness":"conservative","healthy_poll_sec":2.0,"webhook_url":""},
            "packages":[{"name":"Main","package":"com.roblox.client","enabled":true,"place_id":"12345"}]
        }"#;
        let migrated = migrate_legacy_config(raw).unwrap();
        assert_eq!(migrated.global.strictness, "conservative");
        assert_eq!(migrated.global.healthy_poll_seconds, 2.0);
        assert_eq!(migrated.targets[0].name, "Main");
        assert_eq!(migrated.targets[0].place_id, "12345");
    }
    #[test]
    fn migrates_original_python_accounts_games_and_discord_settings() {
        let raw = r#"{
            "accounts": [
                {"name":"Alt 1","package":"com.roblox.client.clone","game":"Blox Fruits","place_id":"2753915549","enabled":true},
                {"name":"Alt 2","package":"com.roblox.client","game":"Custom Game","place_id":"999999","enabled":false}
            ],
            "games": {"Blox Fruits":"2753915549","Brookhaven":"4924922222"},
            "anti_idle_minutes":30,
            "check_interval":10.0,
            "crash_detection":true,
            "discord_enabled":true,
            "discord_webhook":"https://discord.com/api/webhooks/123/token"
        }"#;
        let migrated = migrate_legacy_config(raw).unwrap();
        assert_eq!(migrated.targets.len(), 2);
        assert_eq!(migrated.targets[0].name, "Alt 1");
        assert_eq!(migrated.targets[0].game, "Blox Fruits");
        assert_eq!(migrated.targets[1].place_id, "999999");
        assert!(!migrated.targets[1].enabled);
        assert_eq!(migrated.games.get("Brookhaven").unwrap(), "4924922222");
        assert!(migrated
            .global
            .webhook_url
            .contains("discord.com/api/webhooks"));
        assert_eq!(migrated.global.healthy_poll_seconds, 10.0);
    }

    #[test]
    fn original_account_migration_prefers_private_link_over_place_and_access_fields() {
        let raw = r#"{
            "accounts": [{
                "name":"Private",
                "package":"com.roblox.client",
                "game":"Blox Fruits",
                "place_id":"2753915549",
                "access_code":"legacy-access-code",
                "job_id":"legacy-job-id",
                "private_link":"https://www.roblox.com/share?code=abc",
                "enabled":true
            }],
            "games":{"Blox Fruits":"2753915549"}
        }"#;
        let migrated = migrate_legacy_config(raw).unwrap();
        let target = &migrated.targets[0];
        assert_eq!(target.private_link, "https://www.roblox.com/share?code=abc");
        assert!(target.place_id.is_empty());
        assert!(target.access_code.is_empty());
        assert!(target.job_id.is_empty());
        assert!(migrated.validate().is_ok());
    }

    #[test]
    fn migration_prefers_a_private_link_without_mixing_place_parameters() {
        let raw = r#"{
            "global": {},
            "packages":[{"name":"Private","package":"com.roblox.client","enabled":true,
                "place_id":"12345","access_code":"secret","private_link":"https://www.roblox.com/share?code=abc"}]
        }"#;
        let migrated = migrate_legacy_config(raw).unwrap();
        assert_eq!(
            migrated.targets[0].private_link,
            "https://www.roblox.com/share?code=abc"
        );
        assert!(migrated.targets[0].place_id.is_empty());
        assert!(migrated.targets[0].access_code.is_empty());
    }

    #[test]
    fn rejects_non_discord_webhook_host() {
        let mut value = sample();
        value.global.webhook_url =
            "https://discord.com.attacker.example/api/webhooks/1/token".into();
        assert!(value.validate().is_err());
    }
    #[cfg(windows)]
    #[test]
    fn rejects_duplicate_mumu_vm_assignments() {
        let mut value = sample();
        value.targets[0].mumu_vm_index = Some(0);
        let mut second = value.targets[0].clone();
        second.name = "Alt".into();
        second.place_id = "654321".into();
        value.targets.push(second);
        assert!(value
            .validate()
            .unwrap_err()
            .to_string()
            .contains("MuMu VM index 0 already has an account using package"));
    }

    #[cfg(windows)]
    #[test]
    fn allows_cloned_packages_on_same_mumu_vm() {
        let mut value = sample();
        value.targets[0].mumu_vm_index = Some(0);
        let mut clone = value.targets[0].clone();
        clone.name = "Clone 1".into();
        clone.package = "com.roblox.clien1".into();
        clone.place_id = "654321".into();
        value.targets.push(clone);
        assert!(value.validate().is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn rejects_mixed_fixed_adb_and_mumu_assignment() {
        let mut value = sample();
        value.targets[0].mumu_vm_index = Some(0);
        value.targets[0].adb_serial = Some("127.0.0.1:16384".into());
        assert!(value
            .validate()
            .unwrap_err()
            .to_string()
            .contains("cannot use both a fixed ADB serial and a MuMu VM assignment"));
    }

    #[cfg(windows)]
    #[test]
    fn rejects_duplicate_ldplayer_vm_assignments() {
        let mut value = sample();
        value.targets[0].ldplayer_instance = Some(0);
        let mut second = value.targets[0].clone();
        second.name = "Alt".into();
        second.place_id = "654321".into();
        value.targets.push(second);
        assert!(value
            .validate()
            .unwrap_err()
            .to_string()
            .contains("LDPlayer VM index 0 already has an account using package"));
    }

    #[cfg(windows)]
    #[test]
    fn allows_cloned_packages_on_same_ldplayer_vm() {
        let mut value = sample();
        value.targets[0].ldplayer_instance = Some(0);
        let mut clone = value.targets[0].clone();
        clone.name = "Clone 1".into();
        clone.package = "com.roblox.clien1".into();
        clone.place_id = "654321".into();
        value.targets.push(clone);
        assert!(value.validate().is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn rejects_mixed_ldplayer_with_mumu_or_adb_assignment() {
        let mut mixed_adb = sample();
        mixed_adb.targets[0].ldplayer_instance = Some(0);
        mixed_adb.targets[0].adb_serial = Some("emulator-5554".into());
        assert!(mixed_adb.validate().is_err());

        let mut mixed_mumu = sample();
        mixed_mumu.targets[0].ldplayer_instance = Some(0);
        mixed_mumu.targets[0].mumu_vm_index = Some(0);
        assert!(mixed_mumu.validate().is_err());
    }

    #[test]
    fn speed_presets_produce_valid_configurations_and_reject_out_of_range_values() {
        let mut value = sample();
        for preset in ["fast", "balanced", "conservative"] {
            value.global.apply_speed_preset(preset).unwrap();
            value.validate().unwrap();
        }
        assert!(value.global.apply_speed_preset("turbo").is_err());

        value.global.ocr_probe_interval_seconds = 2;
        assert!(value.validate().is_err());
        value.global.ocr_probe_interval_seconds = 12;

        value.global.disconnect_confirmations = 0;
        assert!(value.validate().is_err());
        value.global.disconnect_confirmations = 6;
        assert!(value.validate().is_err());
        value.global.disconnect_confirmations = 1;
        assert!(value.validate().is_ok());
    }
}
