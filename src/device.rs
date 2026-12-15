use crate::{config::TargetConfig, platform};
use anyhow::Result;
use std::collections::HashSet;

/// Device operations consumed by the shared recovery state machine.
pub trait DeviceBackend: Send + Sync {
    fn name(&self) -> &'static str;
    fn is_package_installed(&self, package: &str) -> Result<bool>;
    fn is_process_running(&self, package: &str) -> Result<bool>;
    fn launch(&self, target: &TargetConfig) -> Result<()>;

    /// True only when force-stop was issued with verified root; false means skipped.
    /// Reserved as an optional capability; normal recovery does not require it.
    #[allow(dead_code)]
    fn force_stop(&self, _package: &str) -> Result<bool> {
        Ok(false)
    }

    fn running_packages(&self, packages: &[String]) -> Result<HashSet<String>> {
        let mut running = HashSet::new();
        for package in packages {
            if self.is_process_running(package)? {
                running.insert(package.clone());
            }
        }
        Ok(running)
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

    fn running_packages(&self, packages: &[String]) -> Result<HashSet<String>> {
        Ok(platform::running_packages(packages))
    }
}
