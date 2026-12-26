use crate::{config::TargetConfig, platform};
use anyhow::Result;

/// Device operations consumed by the shared recovery state machine.
pub trait DeviceBackend: Send + Sync {
    fn name(&self) -> &'static str;
    fn is_package_installed(&self, package: &str) -> Result<bool>;
    fn is_process_running(&self, package: &str) -> Result<bool>;
    fn launch(&self, target: &TargetConfig) -> Result<()>;

    /// Read-only foreground package probe; None means the device did not expose a reliable result.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn foreground_package(&self) -> Result<Option<String>> {
        Ok(None)
    }

    /// Read-only Roblox UI/error inspection on the device.
    fn login_state(&self, package: &str) -> Result<crate::login_state::LoginState>;

    /// True when the backend successfully issued a package-scoped force-stop; false means unsupported or skipped.
    /// Reserved as an optional capability; normal recovery does not require it.
    fn force_stop(&self, _package: &str) -> Result<bool> {
        Ok(false)
    }

    /// Optional non-blocking VM restart hook (implemented by `MumuBackend`).
    /// Returns `Ok(true)` if an asynchronous restart was started, or `Ok(false)` if unsupported
    /// or a restart/connection is already in progress.
    fn request_vm_restart(&self) -> Result<bool> {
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
        platform::is_package_installed(package)
    }

    fn is_process_running(&self, package: &str) -> Result<bool> {
        platform::is_process_running(package)
    }

    fn launch(&self, target: &TargetConfig) -> Result<()> {
        platform::launch_target(target)
    }

    fn login_state(&self, package: &str) -> Result<crate::login_state::LoginState> {
        #[cfg(windows)]
        {
            let _ = package;
            anyhow::bail!("Login UI inspection requires a Windows ADB or MuMu device assignment.")
        }
        #[cfg(not(windows))]
        {
            platform::probe_local_login_state(package)
        }
    }

    fn force_stop(&self, package: &str) -> Result<bool> {
        #[cfg(windows)]
        {
            let _ = package;
            Ok(false)
        }
        #[cfg(not(windows))]
        {
            platform::local_force_stop(package)
        }
    }
}
