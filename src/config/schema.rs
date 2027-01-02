use serde::{Deserialize, Serialize};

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
    pub launch_stagger_seconds: u64,
    pub ocr_probe_interval_seconds: u64,
    pub disconnect_confirmations: u32,
    pub ocr_engine: String,
    pub ocr_region: String,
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
    /// LDPlayer VM index assigned to this account on the Windows host.
    #[serde(default, alias = "ldplayer_vm_index")]
    pub ldplayer_instance: Option<u32>,
    /// Start the assigned LDPlayer VM automatically when this account is selected.
    pub ldplayer_auto_start: bool,
}
fn default_game_catalogue() -> std::collections::BTreeMap<String, String> {
    [("Blox Fruits", "2753915549")]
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
            launch_stagger_seconds: 15,
            ocr_probe_interval_seconds: 12,
            disconnect_confirmations: 2,
            ocr_engine: "auto".into(),
            ocr_region: "full".into(),
            max_backoff_seconds: 3600,
            max_consecutive_failures: 5,
            backoff_multiplier: 1.6,
            webhook_url: String::new(),
        }
    }
}

impl GlobalConfig {
    /// Apply a built-in speed / resource preset while preserving webhook and failure limits.
    pub fn apply_speed_preset(&mut self, preset: &str) -> Result<(), String> {
        match preset.trim().to_ascii_lowercase().as_str() {
            "fast" => {
                self.strictness = "fast".into();
                self.healthy_poll_seconds = 0.8;
                self.suspect_poll_seconds = 0.3;
                self.loading_timeout_seconds = 45;
                self.recovery_cooldown_seconds = 5;
                self.ocr_probe_interval_seconds = 6;
                self.disconnect_confirmations = 1;
                Ok(())
            }
            "balanced" | "default" => {
                self.strictness = "balanced".into();
                self.healthy_poll_seconds = 1.5;
                self.suspect_poll_seconds = 0.6;
                self.loading_timeout_seconds = 90;
                self.recovery_cooldown_seconds = 12;
                self.ocr_probe_interval_seconds = 12;
                self.disconnect_confirmations = 2;
                Ok(())
            }
            "conservative" | "low-ram" | "low_ram" => {
                self.strictness = "conservative".into();
                self.healthy_poll_seconds = 3.0;
                self.suspect_poll_seconds = 1.0;
                self.loading_timeout_seconds = 120;
                self.recovery_cooldown_seconds = 20;
                self.ocr_probe_interval_seconds = 20;
                self.disconnect_confirmations = 2;
                Ok(())
            }
            other => Err(format!(
                "Unknown speed preset '{other}'. Choose fast, balanced, or conservative."
            )),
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
            ldplayer_instance: None,
            ldplayer_auto_start: true,
        }
    }
}
