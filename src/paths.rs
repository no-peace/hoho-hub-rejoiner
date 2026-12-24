use anyhow::{Context, Result};
use std::{
    env, fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub config_file: PathBuf,
    pub data_dir: PathBuf,
    pub log_dir: PathBuf,
    pub report_dir: PathBuf,
    pub runtime_dir: PathBuf,
}
fn non_empty_env(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

impl AppPaths {
    pub fn discover() -> Result<Self> {
        #[cfg(windows)]
        let home = non_empty_env("USERPROFILE")
            .or_else(|| non_empty_env("HOME"))
            .or_else(|| {
                non_empty_env("LOCALAPPDATA")
                    .or_else(|| non_empty_env("APPDATA"))
                    .and_then(|path| path.parent()?.parent().map(PathBuf::from))
            })
            .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        #[cfg(not(windows))]
        let home = non_empty_env("HOME")
            .or_else(|| non_empty_env("USERPROFILE"))
            .context("HOME is not set; cannot determine the user directory")?;

        #[cfg(windows)]
        let (default_config, default_data, default_state, default_runtime) = {
            let roaming =
                non_empty_env("APPDATA").unwrap_or_else(|| home.join("AppData").join("Roaming"));
            let local =
                non_empty_env("LOCALAPPDATA").unwrap_or_else(|| home.join("AppData").join("Local"));
            (
                roaming,
                local.join("HohoRejoiner"),
                local.join("HohoRejoiner").join("State"),
                non_empty_env("TEMP").unwrap_or_else(|| local.join("Temp")),
            )
        };
        #[cfg(not(windows))]
        let (default_config, default_data, default_state, default_runtime) = (
            home.join(".config"),
            home.join(".local/share"),
            home.join(".local/state"),
            home.join(".cache"),
        );

        let config_home = non_empty_env("XDG_CONFIG_HOME").unwrap_or(default_config);
        let data_home = non_empty_env("XDG_DATA_HOME").unwrap_or(default_data);
        let state_home = non_empty_env("XDG_STATE_HOME").unwrap_or(default_state);
        let runtime_home = non_empty_env("XDG_RUNTIME_DIR").unwrap_or(default_runtime);
        let config_dir = config_home.join("hoho-rejoiner");
        let runtime_dir = runtime_home.join("hoho-rejoiner");
        Ok(Self {
            config_file: config_dir.join("config.json"),
            config_dir,
            data_dir: data_home.join("hoho-rejoiner"),
            log_dir: state_home.join("hoho-rejoiner").join("logs"),
            report_dir: runtime_dir.join("reports"),
            runtime_dir,
        })
    }
    pub fn ensure_directories(&self) -> Result<()> {
        for directory in [
            &self.config_dir,
            &self.data_dir,
            &self.log_dir,
            &self.report_dir,
            &self.runtime_dir,
        ] {
            fs::create_dir_all(directory)
                .with_context(|| format!("Could not create {}", directory.display()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(directory, fs::Permissions::from_mode(0o700))
                    .with_context(|| format!("Could not secure {}", directory.display()))?;
            }
        }
        Ok(())
    }

    /// Removes legacy persistent diagnostic reports and stale temporary files that are no longer needed.
    pub fn cleanup_unused_data(&self) {
        // 1. Delete legacy persistent reports folder (previously stored under State/hoho-rejoiner/reports).
        if let Some(state_root) = self.log_dir.parent() {
            let legacy_reports = state_root.join("reports");
            if legacy_reports != self.report_dir && legacy_reports.exists() {
                let _ = fs::remove_dir_all(&legacy_reports);
            }
        }

        // 2. Keep only the latest temporary diagnostic report in report_dir.
        prune_temp_reports(&self.report_dir, 1);

        // 3. Remove abandoned update-* staging dirs and stale *.tmp files in runtime/data dirs.
        let own_update_dir = format!("update-{}", std::process::id());
        if let Ok(entries) = fs::read_dir(&self.runtime_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if path.is_dir()
                    && name_str.starts_with("update-")
                    && name_str != own_update_dir
                    && is_older_than(&path, Duration::from_secs(60))
                {
                    let _ = fs::remove_dir_all(&path);
                } else if path.is_file()
                    && name_str.ends_with(".tmp")
                    && is_older_than(&path, Duration::from_secs(60))
                {
                    let _ = fs::remove_file(&path);
                }
            }
        }
        if let Ok(entries) = fs::read_dir(&self.data_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name();
                if path.is_file()
                    && name.to_string_lossy().ends_with(".tmp")
                    && is_older_than(&path, Duration::from_secs(60))
                {
                    let _ = fs::remove_file(&path);
                }
            }
        }

        // 4. Sweep orphaned OCR temp screenshots from previous runs in the system temp dir.
        let own_screen_prefix = format!("hoho-rejoiner-screen-{}-", std::process::id());
        if let Ok(entries) = fs::read_dir(env::temp_dir()) {
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if path.is_file()
                    && name_str.starts_with("hoho-rejoiner-screen-")
                    && !name_str.starts_with(&own_screen_prefix)
                    && is_older_than(&path, Duration::from_secs(60))
                {
                    let _ = fs::remove_file(&path);
                }
            }
        }
    }
}

pub fn prune_temp_reports(report_dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(report_dir) else {
        return;
    };
    let mut reports: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        name.starts_with("device-report-") && name.ends_with(".json")
                    })
        })
        .collect();
    if reports.len() <= keep {
        return;
    }
    reports.sort_by_key(|path| {
        fs::metadata(path)
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH)
    });
    for old in reports.iter().take(reports.len().saturating_sub(keep)) {
        let _ = fs::remove_file(old);
    }
}

fn is_older_than(path: &Path, age: Duration) -> bool {
    let Ok(modified) = fs::metadata(path).and_then(|m| m.modified()) else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|elapsed| elapsed >= age)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_empty_env_ignores_blank_values() {
        assert_eq!(non_empty_env("HOHO_REJOINER_NONEXISTENT_TEST_VAR"), None);
    }

    #[test]
    fn cleanup_unused_data_removes_legacy_reports_and_prunes_temp_reports() {
        let root = env::temp_dir().join(format!("hoho-rejoiner-paths-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let state_root = root.join("state").join("hoho-rejoiner");
        let legacy_reports = state_root.join("reports");
        let runtime_dir = root.join("runtime").join("hoho-rejoiner");
        let report_dir = runtime_dir.join("reports");
        let paths = AppPaths {
            config_dir: root.join("config"),
            config_file: root.join("config").join("config.json"),
            data_dir: root.join("data"),
            log_dir: state_root.join("logs"),
            report_dir: report_dir.clone(),
            runtime_dir: runtime_dir.clone(),
        };
        paths.ensure_directories().unwrap();
        fs::create_dir_all(&legacy_reports).unwrap();
        fs::write(legacy_reports.join("device-report-100.json"), "{}").unwrap();
        fs::write(&paths.config_file, "{}").unwrap();
        fs::write(paths.log_dir.join("rejoiner.log"), "ok\n").unwrap();
        fs::write(report_dir.join("device-report-1.json"), "{}").unwrap();
        fs::write(report_dir.join("device-report-2.json"), "{}").unwrap();

        paths.cleanup_unused_data();

        assert!(!legacy_reports.exists());
        assert!(paths.config_file.exists());
        assert!(paths.log_dir.join("rejoiner.log").exists());
        let remaining_reports: Vec<_> = fs::read_dir(&report_dir).unwrap().flatten().collect();
        assert_eq!(remaining_reports.len(), 1);

        let _ = fs::remove_dir_all(&root);
    }
}
