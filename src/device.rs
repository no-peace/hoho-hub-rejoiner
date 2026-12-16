use crate::{config::TargetConfig, platform};
use anyhow::Result;

/// Device operations consumed by the shared recovery state machine.
pub trait DeviceBackend: Send + Sync {
    fn name(&self) -> &'static str;
    fn is_package_installed(&self, package: &str) -> Result<bool>;
    fn is_process_running(&self, package: &str) -> Result<bool>;
    fn launch(&self, target: &TargetConfig) -> Result<()>;

    /// Read-only Roblox login UI inspection on Windows-hosted ADB devices.
    #[cfg(windows)]
    fn login_state(&self) -> Result<crate::login_state::LoginState>;

    /// True only when force-stop was issued with verified root; false means skipped.
    /// Reserved as an optional capability; normal recovery does not require it.
    #[allow(dead_code)]
    fn force_stop(&self, _package: &str) -> Result<bool> {
        Ok(false)
    }
}

/// Android-local backend. Existing Termux command behavior remains in platform.rs.
pub struct LocalBackend;

impl DeviceBackend for LocalBackend {
    fn name(&self) -> &'static str {
        "local Android"
    }

    fn is_package_installed(&self, package: &str) -> Result<bool> {
        Ok(platform::is_package_installed(package))
    }

    fn is_process_running(&self, package: &str) -> Result<bool> {
        Ok(platform::is_process_running(package))
    }

    fn launch(&self, target: &TargetConfig) -> Result<()> {
        platform::launch_target(target)
    }

    #[cfg(windows)]
    fn login_state(&self) -> Result<crate::login_state::LoginState> {
        anyhow::bail!("Login UI inspection requires a Windows ADB or MuMu device assignment.")
    }
}

[executed on device: LAPTOP-IMF92QBC (efda119c-91a6-4721-8982-4dac3bec9988)]