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
                listener.set_nonblocking(true)?;
                Ok(())
            })();
            if let Err(error) = token_result {
                let _ = fs::remove_file(&socket_path);
                let _ = fs::remove_file(&token_path);
                return Err(error).context("Could not secure the local monitor control channel");
            }

            let expected = token.into_bytes();
            let thread_running = Arc::clone(&running);
            let monitor_thread = thread::current();
            thread::spawn(move || {
                while thread_running.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                            let mut supplied = [0_u8; 64];
                            let authenticated = stream.read_exact(&mut supplied).is_ok()
                                && constant_time_equal(&expected, &supplied);
                            if authenticated {
                                let _ = stream.write_all(b"OK");
                                thread_running.store(false, Ordering::SeqCst);
                                monitor_thread.unpark();
                                break;
                            } else {
                                let _ = stream.write_all(b"NO");
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(100));
                        }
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

#[cfg(not(unix))]
pub struct ControlServer;

#[cfg(not(unix))]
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

#[cfg(not(unix))]
pub fn is_monitor_active(_paths: &crate::paths::AppPaths) -> bool {
    false
}

#[cfg(not(unix))]
pub fn request_stop(_paths: &crate::paths::AppPaths) -> anyhow::Result<()> {
    anyhow::bail!(
        "Remote monitor control is supported only on Unix-like systems. Run this command inside Termux on Android."
    )
}
