#[cfg(unix)]
mod unix_impl {
    use anyhow::{bail, Context, Result};
    use std::{
        fs::{self, File, OpenOptions},
        io::{Read, Write},
        os::unix::{
            fs::{FileTypeExt, PermissionsExt},
            net::{UnixListener, UnixStream},
        },
        path::PathBuf,
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
        thread,
        time::Duration,
    };

    use crate::paths::AppPaths;
    use zeroize::Zeroizing;

    pub struct ControlServer {
        socket_path: PathBuf,
        token_path: PathBuf,
        running: Arc<AtomicBool>,
    }
    impl ControlServer {
        pub fn start(paths: &AppPaths, running: Arc<AtomicBool>) -> Result<Self> {
            paths.ensure_directories()?;
            let socket_path = paths.runtime_dir.join("control.sock");
            let token_path = paths.runtime_dir.join("control.token");
            #[cfg(unix)]
            fs::set_permissions(&paths.runtime_dir, fs::Permissions::from_mode(0o700))?;

            prepare_socket_path(&socket_path)?;
            if token_path.exists() {
                fs::remove_file(&token_path)?;
            }

            let token = create_token()?;
            // Binding the socket first makes concurrent starts mutually exclusive.
            let listener = UnixListener::bind(&socket_path).context(
                "Could not create the local control socket; another instance may be starting",
            )?;
            let token_result = (|| -> Result<()> {
                let mut token_file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&token_path)?;
                token_file.write_all(token.as_bytes())?;
                token_file.sync_all()?;
                fs::set_permissions(&token_path, fs::Permissions::from_mode(0o600))?;
                fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600))?;
                Ok(())
            })();
            if let Err(error) = token_result {
                let _ = fs::remove_file(&socket_path);
                let _ = fs::remove_file(&token_path);
                return Err(error).context("Could not secure the local monitor control channel");
            }

            let expected = Zeroizing::new(token.as_bytes().to_vec());
            let thread_running = Arc::clone(&running);
            let monitor_thread = thread::current();
            // Blocking accept eliminates 100ms battery busy-polling in Termux;
            // Drop wakes the blocked accept via a local connect after setting running=false.
            thread::spawn(move || {
                while thread_running.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            if !thread_running.load(Ordering::SeqCst) {
                                break;
                            }
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                            let mut supplied = Zeroizing::new([0_u8; 64]);
                            let authenticated = stream.read_exact(supplied.as_mut()).is_ok()
                                && constant_time_equal(&expected, supplied.as_ref());
                            if authenticated {
                                thread_running.store(false, Ordering::SeqCst);
                                let _ = stream.write_all(b"OK");
                                monitor_thread.unpark();
                                break;
                            } else {
                                let _ = stream.write_all(b"NO");
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
            });

            Ok(Self {
                socket_path,
                token_path,
                running,
            })
        }
    }
    impl Drop for ControlServer {
        fn drop(&mut self) {
            self.running.store(false, Ordering::SeqCst);
            let _ = UnixStream::connect(&self.socket_path);
            let _ = fs::remove_file(&self.socket_path);
            let _ = fs::remove_file(&self.token_path);
        }
    }

    fn prepare_socket_path(path: &std::path::Path) -> Result<()> {
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error).context("Could not inspect the existing control path"),
        };
        if !metadata.file_type().is_socket() {
            bail!(
                "Control path exists but is not a socket; refusing to replace it: {}",
                path.display()
            );
        }
        match UnixStream::connect(path) {
            Ok(_) => bail!("Another Rejoiner monitor is already active. Use rejoiner stop or rejoiner restart."),
            Err(error) if matches!(error.kind(), std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::NotFound) => {
                fs::remove_file(path).context("Could not remove stale control socket")?;
                Ok(())
            }
            Err(error) => Err(error).context("Could not verify the existing monitor socket; refusing to remove it"),
        }
    }

    pub fn is_monitor_active(paths: &AppPaths) -> bool {
        UnixStream::connect(paths.runtime_dir.join("control.sock")).is_ok()
    }

    pub fn request_stop(paths: &AppPaths) -> Result<()> {
        let socket_path = paths.runtime_dir.join("control.sock");
        let token_path = paths.runtime_dir.join("control.token");
        let token = fs::read(&token_path)
            .context("No active monitor control token was found. Is Rejoiner running?")?;
        if token.len() != 64 {
            bail!("The monitor control token is invalid; refusing to send a stop request.");
        }
        let mut stream = UnixStream::connect(&socket_path).context(
            "Could not connect to the monitor. It may have already stopped; check rejoiner status.",
        )?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        stream.set_write_timeout(Some(Duration::from_secs(3)))?;
        stream.write_all(&token)?;
        let mut response = [0_u8; 2];
        stream
            .read_exact(&mut response)
            .context("The monitor did not acknowledge the stop request")?;
        if &response != b"OK" {
            bail!("The monitor rejected the stop request.");
        }
        Ok(())
    }

    fn create_token() -> Result<String> {
        let mut bytes = [0_u8; 32];
        File::open("/dev/urandom")?
            .read_exact(&mut bytes)
            .context("Could not generate a secure local control token")?;
        Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
    }
    fn constant_time_equal(expected: &[u8], supplied: &[u8]) -> bool {
        if expected.len() != supplied.len() {
            return false;
        }
        expected
            .iter()
            .zip(supplied)
            .fold(0_u8, |difference, (left, right)| {
                difference | (left ^ right)
            })
            == 0
    }

    #[cfg(test)]
    mod tests {
        use super::{constant_time_equal, prepare_socket_path};
        use std::{fs, os::unix::net::UnixListener, path::PathBuf};
        #[test]
        fn token_comparison_accepts_identical_values() {
            assert!(constant_time_equal(b"secure-token", b"secure-token"));
        }
        #[test]
        fn token_comparison_rejects_different_values() {
            assert!(!constant_time_equal(b"secure-token", b"other-token"));
        }

        fn socket_path(label: &str) -> PathBuf {
            std::env::temp_dir().join(format!("hoho-rejoiner-{label}-{}.sock", std::process::id()))
        }

        #[test]
        fn active_socket_is_never_removed() {
            let path = socket_path("active");
            let _ = fs::remove_file(&path);
            let listener = UnixListener::bind(&path).unwrap();
            assert!(prepare_socket_path(&path).is_err());
            assert!(path.exists());
            drop(listener);
            fs::remove_file(path).unwrap();
        }

        #[test]
        fn stale_socket_is_removed() {
            let path = socket_path("stale");
            let _ = fs::remove_file(&path);
            let listener = UnixListener::bind(&path).unwrap();
            drop(listener);
            assert!(path.exists());
            prepare_socket_path(&path).unwrap();
            assert!(!path.exists());
        }

        #[test]
        fn unexpected_regular_file_is_preserved() {
            let path = socket_path("regular");
            let _ = fs::remove_file(&path);
            fs::write(&path, b"do not remove").unwrap();
            assert!(prepare_socket_path(&path).is_err());
            assert_eq!(fs::read(&path).unwrap(), b"do not remove");
            fs::remove_file(path).unwrap();
        }
    }
}

#[cfg(unix)]
pub use unix_impl::{is_monitor_active, request_stop, ControlServer};

#[cfg(windows)]
mod windows_impl {
    use anyhow::{bail, Context, Result};
    use serde::{Deserialize, Serialize};
    use std::{
        fs::{self, OpenOptions},
        io::{Read, Write},
        net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream},
        path::{Path, PathBuf},
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
        thread,
        time::Duration,
    };

    use crate::paths::AppPaths;
    use zeroize::Zeroizing;

    #[derive(Serialize, Deserialize)]
    struct ControlInfo {
        port: u16,
        token: String,
        #[serde(default)]
        pid: u32,
    }

    pub struct ControlServer {
        info_path: PathBuf,
        port: u16,
        running: Arc<AtomicBool>,
    }

    impl ControlServer {
        pub fn start(paths: &AppPaths, running: Arc<AtomicBool>) -> Result<Self> {
            paths.ensure_directories()?;
            let info_path = paths.runtime_dir.join("control.json");
            prepare_control_path(&info_path)?;

            let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
                .context("Could not bind the local Windows monitor control endpoint")?;
            let port = listener.local_addr()?.port();
            let token = Zeroizing::new(create_token()?);
            let info = ControlInfo {
                port,
                token: token.to_string(),
                pid: std::process::id(),
            };
            let bytes = Zeroizing::new(serde_json::to_vec(&info)?);
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&info_path)
                .context("Another monitor may be starting; control state already exists")?;
            file.write_all(&bytes)?;
            file.sync_all()?;

            let expected = Zeroizing::new(token.as_bytes().to_vec());
            let thread_running = Arc::clone(&running);
            let monitor_thread = thread::current();
            thread::spawn(move || {
                while thread_running.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            if !thread_running.load(Ordering::SeqCst) {
                                break;
                            }
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                            let mut supplied = Zeroizing::new([0_u8; 64]);
                            let authenticated = stream.read_exact(supplied.as_mut()).is_ok()
                                && constant_time_equal(&expected, supplied.as_ref());
                            if authenticated {
                                thread_running.store(false, Ordering::SeqCst);
                                let _ = stream.write_all(b"OK");
                                monitor_thread.unpark();
                                break;
                            } else {
                                let _ = stream.write_all(b"NO");
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
            });

            Ok(Self {
                info_path,
                port,
                running,
            })
        }
    }

    impl Drop for ControlServer {
        fn drop(&mut self) {
            self.running.store(false, Ordering::SeqCst);
            let _ = TcpStream::connect_timeout(
                &SocketAddrV4::new(Ipv4Addr::LOCALHOST, self.port).into(),
                Duration::from_millis(100),
            );
            let _ = fs::remove_file(&self.info_path);
        }
    }

    fn read_info(path: &Path) -> Result<ControlInfo> {
        let raw = fs::read(path).context("No active monitor control information was found")?;
        let info: ControlInfo =
            serde_json::from_slice(&raw).context("Monitor control information is invalid")?;
        if info.port == 0 || info.token.len() != 64 {
            bail!("Monitor control information is malformed.");
        }
        Ok(info)
    }

    /// Check whether a Windows PID is still running so an ephemeral TCP port
    /// reused by an unrelated service after a crash never locks out the monitor
    /// or receives our 64-byte control token.
    fn is_process_alive(pid: u32) -> bool {
        if pid == 0 {
            return true;
        }
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        const STILL_ACTIVE: u32 = 259;
        #[link(name = "Kernel32")]
        extern "system" {
            fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> isize;
            fn GetExitCodeProcess(process: isize, exit_code: *mut u32) -> i32;
            fn CloseHandle(object: isize) -> i32;
        }
        // SAFETY: OpenProcess returns a valid handle or 0; handle is always closed before return.
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle == 0 {
                return false;
            }
            let mut exit_code: u32 = 0;
            let ok = GetExitCodeProcess(handle, &mut exit_code);
            let _ = CloseHandle(handle);
            ok != 0 && exit_code == STILL_ACTIVE
        }
    }

    fn prepare_control_path(path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        if !path.is_file() {
            bail!(
                "Monitor control path exists but is not a regular file; refusing to replace it: {}",
                path.display()
            );
        }
        let Ok(info) = read_info(path) else {
            fs::remove_file(path)
                .context("Could not remove corrupt monitor control information")?;
            return Ok(());
        };
        if info.pid != 0 && !is_process_alive(info.pid) {
            fs::remove_file(path).context("Could not remove stale monitor control information")?;
            return Ok(());
        }
        match TcpStream::connect_timeout(
            &SocketAddrV4::new(Ipv4Addr::LOCALHOST, info.port).into(),
            Duration::from_millis(500),
        ) {
            Ok(_) => bail!("Another Rejoiner monitor is already active. Use rejoiner stop or rejoiner restart."),
            Err(error) if matches!(error.kind(), std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::TimedOut | std::io::ErrorKind::AddrNotAvailable) => {
                fs::remove_file(path).context("Could not remove stale monitor control information")?;
                Ok(())
            }
            Err(error) => Err(error).context("Could not verify the existing monitor; refusing to remove its control state"),
        }
    }

    pub fn is_monitor_active(paths: &AppPaths) -> bool {
        read_info(&paths.runtime_dir.join("control.json"))
            .ok()
            .filter(|info| is_process_alive(info.pid))
            .and_then(|info| {
                TcpStream::connect_timeout(
                    &SocketAddrV4::new(Ipv4Addr::LOCALHOST, info.port).into(),
                    Duration::from_millis(300),
                )
                .ok()
            })
            .is_some()
    }

    pub fn request_stop(paths: &AppPaths) -> Result<()> {
        let info = read_info(&paths.runtime_dir.join("control.json"))?;
        if info.pid != 0 && !is_process_alive(info.pid) {
            bail!("The recorded monitor process is no longer running.");
        }
        let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, info.port);
        let mut stream = TcpStream::connect_timeout(&address.into(), Duration::from_secs(3))
            .context("Could not connect to the monitor. It may already have stopped.")?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        stream.set_write_timeout(Some(Duration::from_secs(3)))?;
        stream.write_all(info.token.as_bytes())?;
        let mut response = [0_u8; 2];
        stream
            .read_exact(&mut response)
            .context("The monitor did not acknowledge the stop request")?;
        if &response != b"OK" {
            bail!("The monitor rejected the stop request.");
        }
        Ok(())
    }

    fn create_token() -> Result<String> {
        let mut bytes = [0_u8; 32];
        #[link(name = "advapi32")]
        extern "system" {
            fn SystemFunction036(buffer: *mut u8, length: u32) -> u8;
        }
        let generated = unsafe { SystemFunction036(bytes.as_mut_ptr(), bytes.len() as u32) };
        if generated == 0 {
            bail!("Windows could not generate a secure monitor control token.");
        }
        Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    pub(super) fn constant_time_equal(expected: &[u8], supplied: &[u8]) -> bool {
        if expected.len() != supplied.len() {
            return false;
        }
        expected
            .iter()
            .zip(supplied)
            .fold(0_u8, |difference, (left, right)| {
                difference | (left ^ right)
            })
            == 0
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::windows_impl::constant_time_equal;

    #[test]
    fn windows_control_token_comparison_accepts_matching_tokens() {
        assert!(constant_time_equal(b"secure-token", b"secure-token"));
    }

    #[test]
    fn windows_control_token_comparison_rejects_mismatches() {
        assert!(!constant_time_equal(b"secure-token", b"other-token"));
    }
}

#[cfg(all(test, windows))]
mod windows_integration_tests {
    use super::{is_monitor_active, request_stop, ControlServer};
    use crate::paths::AppPaths;
    use std::{
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn windows_monitor_control_channel_stops_and_cleans_up() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("hoho-control-test-{}-{unique}", std::process::id()));
        let paths = AppPaths {
            config_dir: root.join("config"),
            config_file: root.join("config/config.json"),
            data_dir: root.join("data"),
            log_dir: root.join("logs"),
            report_dir: root.join("reports"),
            runtime_dir: root.join("runtime"),
        };
        let running = Arc::new(AtomicBool::new(true));
        let server = ControlServer::start(&paths, Arc::clone(&running)).unwrap();

        assert!(is_monitor_active(&paths));
        request_stop(&paths).unwrap();
        assert!(!running.load(Ordering::SeqCst));

        drop(server);
        assert!(!is_monitor_active(&paths));
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(windows)]
pub use windows_impl::{is_monitor_active, request_stop, ControlServer};

#[cfg(not(any(unix, windows)))]
pub struct ControlServer;

#[cfg(not(any(unix, windows)))]
impl ControlServer {
    pub fn start(
        _paths: &crate::paths::AppPaths,
        _running: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> anyhow::Result<Self> {
        anyhow::bail!(
            "The monitor control channel is supported only on Unix-like systems. Run Hoho Rejoiner inside Termux on Android."
        )
    }
}

#[cfg(not(any(unix, windows)))]
pub fn is_monitor_active(_paths: &crate::paths::AppPaths) -> bool {
    false
}

#[cfg(not(any(unix, windows)))]
pub fn request_stop(_paths: &crate::paths::AppPaths) -> anyhow::Result<()> {
    anyhow::bail!(
        "Remote monitor control is supported only on Unix-like systems. Run this command inside Termux on Android."
    )
}
