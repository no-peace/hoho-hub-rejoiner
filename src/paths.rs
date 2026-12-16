use anyhow::{Context, Result};
use std::{env, path::PathBuf};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub config_file: PathBuf,
    pub data_dir: PathBuf,
    pub log_dir: PathBuf,
    pub report_dir: PathBuf,
    pub runtime_dir: PathBuf,
}
impl AppPaths {
    pub fn discover() -> Result<Self> {
        #[cfg(windows)]
        let home = env::var_os("USERPROFILE")
            .or_else(|| env::var_os("HOME"))
            .map(PathBuf::from)
            .or_else(|| {
                env::var_os("LOCALAPPDATA")
                    .or_else(|| env::var_os("APPDATA"))
                    .map(PathBuf::from)
                    .and_then(|path| path.parent()?.parent().map(PathBuf::from))
            })
            .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        #[cfg(not(windows))]
        let home = env::var_os("HOME")
            .or_else(|| env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .context("HOME is not set; cannot determine the user directory")?;

        #[cfg(windows)]
        let (default_config, default_data, default_state, default_runtime) = {
            let roaming = env::var_os("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join("AppData").join("Roaming"));
            let local = env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join("AppData").join("Local"));
            (
                roaming,
                local.join("HohoRejoiner"),
                local.join("HohoRejoiner").join("State"),
                env::var_os("TEMP")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| local.join("Temp")),
            )
        };
        #[cfg(not(windows))]
        let (default_config, default_data, default_state, default_runtime) = (
            home.join(".config"),
            home.join(".local/share"),
            home.join(".local/state"),
            home.join(".cache"),
        );

        let config_home = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or(default_config);
        let data_home = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or(default_data);
        let state_home = env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or(default_state);
        let runtime_home = env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or(default_runtime);
        let config_dir = config_home.join("hoho-rejoiner");
        Ok(Self {
            config_file: config_dir.join("config.json"),
            config_dir,
            data_dir: data_home.join("hoho-rejoiner"),
            log_dir: state_home.join("hoho-rejoiner").join("logs"),
            report_dir: state_home.join("hoho-rejoiner").join("reports"),
            runtime_dir: runtime_home.join("hoho-rejoiner"),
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
            std::fs::create_dir_all(directory)
                .with_context(|| format!("Could not create {}", directory.display()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(directory, std::fs::Permissions::from_mode(0o700))
                    .with_context(|| format!("Could not secure {}", directory.display()))?;
            }
        }
        Ok(())
    }
}
