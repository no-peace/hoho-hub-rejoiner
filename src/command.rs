use anyhow::{Context, Result};
use std::{
    fs::File,
    io::{BufReader, Read, Write},
    path::Path,
    process::{Command, ExitStatus, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};

const MAX_FILE_OUTPUT_BYTES: u64 = 8 * 1024 * 1024 + 1;
const READER_DRAIN_TIMEOUT: Duration = Duration::from_secs(2);

pub struct CommandOutput {
    pub status: ExitStatus,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}
impl CommandOutput {
    pub fn success(&self) -> bool {
        self.status.success() && !self.timed_out
    }
}

/// Output from a command whose two captured streams have independent byte
/// limits. Readers continue draining after reaching their limit so the child
/// cannot block forever on a full pipe.
pub struct BoundedCommandOutput {
    pub output: CommandOutput,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}

/// Result of a command whose binary stdout is streamed directly to a file.
pub struct FileCommandOutput {
    pub status: ExitStatus,
    pub timed_out: bool,
    pub stdout_bytes: u64,
}

impl FileCommandOutput {
    pub fn success(&self) -> bool {
        self.status.success() && !self.timed_out
    }
}

fn read_limited<R: Read>(reader: R, limit: usize) -> (Vec<u8>, bool) {
    let mut reader = BufReader::new(reader);
    let mut captured = Vec::with_capacity(limit.min(8192));
    let mut truncated = false;
    let mut chunk = [0_u8; 8192];

    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
            Ok(count) => {
                let remaining = limit.saturating_sub(captured.len());
                let keep = remaining.min(count);
                captured.extend_from_slice(&chunk[..keep]);
                truncated |= keep < count;
            }
        }
    }

    (captured, truncated)
}

fn copy_limited<R: Read, W: Write>(
    reader: R,
    mut writer: W,
    limit: u64,
    exceeded: &AtomicBool,
) -> u64 {
    let mut reader = BufReader::new(reader);
    let mut written = 0_u64;
    let mut chunk = [0_u8; 8192];

    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
            Ok(count) => {
                let remaining = limit.saturating_sub(written);
                let keep = remaining.min(count as u64) as usize;
                if keep > 0 {
                    if writer.write_all(&chunk[..keep]).is_err() {
                        break;
                    }
                    written += keep as u64;
                }
                if keep < count {
                    exceeded.store(true, Ordering::Release);
                    break;
                }
            }
        }
    }

    let _ = writer.flush();
    written
}

fn recv_reader_output<T: Default>(receiver: mpsc::Receiver<T>, wait_bounded: bool) -> T {
    if wait_bounded {
        receiver
            .recv_timeout(READER_DRAIN_TIMEOUT)
            .unwrap_or_default()
    } else {
        receiver.recv().unwrap_or_default()
    }
}

pub fn run(program: &str, args: &[&str], timeout: Duration) -> Result<CommandOutput> {
    run_inner(program, args, timeout, None).map(|result| result.output)
}

/// Execute a command while bounding stdout and stderr independently.
/// Truncation is explicit; callers must not treat partial output as complete.
pub fn run_bounded(
    program: &str,
    args: &[&str],
    timeout: Duration,
    stdout_limit: usize,
    stderr_limit: usize,
) -> Result<BoundedCommandOutput> {
    run_inner(program, args, timeout, Some((stdout_limit, stderr_limit)))
}

/// Execute a command while streaming binary stdout to a file instead of
/// buffering it in memory or converting it to UTF-8. Output stops at a safe
/// byte ceiling so a misbehaving child cannot exhaust disk space.
pub fn run_stdout_to_file(
    program: &str,
    args: &[&str],
    timeout: Duration,
    output_path: &Path,
) -> Result<FileCommandOutput> {
    let output_file = File::create(output_path).with_context(|| {
        format!(
            "Could not create command output file: {}",
            output_path.display()
        )
    })?;
    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("Could not start command: {program}"))?;

    let stdout = child
        .stdout
        .take()
        .context("Could not capture command stdout")?;
    let stderr = child
        .stderr
        .take()
        .context("Could not capture command stderr")?;

    let limit_exceeded = Arc::new(AtomicBool::new(false));
    let reader_exceeded = Arc::clone(&limit_exceeded);
    let (stdout_tx, stdout_rx) = mpsc::channel();
    let (stderr_tx, stderr_rx) = mpsc::channel();

    thread::spawn(move || {
        let written = copy_limited(stdout, output_file, MAX_FILE_OUTPUT_BYTES, &reader_exceeded);
        let _ = stdout_tx.send(written);
    });
    thread::spawn(move || {
        let result = read_limited(stderr, 4_096);
        let _ = stderr_tx.send(result);
    });

    let started = Instant::now();
    let (status, timed_out) = loop {
        match child.try_wait() {
            Ok(Some(status)) => break (status, false),
            Ok(None) if limit_exceeded.load(Ordering::Acquire) => {
                let _ = child.kill();
                break (
                    child
                        .wait()
                        .context("Could not collect oversized command status")?,
                    false,
                );
            }
            Ok(None) if started.elapsed() < timeout => thread::sleep(Duration::from_millis(25)),
            Ok(None) => {
                let _ = child.kill();
                break (
                    child
                        .wait()
                        .context("Could not collect timed-out command status")?,
                    true,
                );
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error).context("Could not inspect command process");
            }
        }
    };

    let wait_bounded = timed_out || limit_exceeded.load(Ordering::Acquire);
    let stdout_bytes = recv_reader_output(stdout_rx, wait_bounded);
    let _ = recv_reader_output(stderr_rx, wait_bounded);

    Ok(FileCommandOutput {
        status,
        timed_out,
        stdout_bytes,
    })
}

fn run_inner(
    program: &str,
    args: &[&str],
    timeout: Duration,
    limits: Option<(usize, usize)>,
) -> Result<BoundedCommandOutput> {
    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("Could not start command: {program}"))?;

    let stdout = child
        .stdout
        .take()
        .context("Could not capture command stdout")?;
    let stderr = child
        .stderr
        .take()
        .context("Could not capture command stderr")?;

    let (stdout_tx, stdout_rx) = mpsc::channel();
    let (stderr_tx, stderr_rx) = mpsc::channel();

    match limits {
        Some((stdout_limit, stderr_limit)) => {
            thread::spawn(move || {
                let _ = stdout_tx.send(read_limited(stdout, stdout_limit));
            });
            thread::spawn(move || {
                let _ = stderr_tx.send(read_limited(stderr, stderr_limit));
            });
        }
        None => {
            thread::spawn(move || {
                let mut bytes = Vec::new();
                let _ = BufReader::new(stdout).read_to_end(&mut bytes);
                let _ = stdout_tx.send((bytes, false));
            });
            thread::spawn(move || {
                let mut bytes = Vec::new();
                let _ = BufReader::new(stderr).read_to_end(&mut bytes);
                let _ = stderr_tx.send((bytes, false));
            });
        }
    }

    let started = Instant::now();
    let (status, timed_out) = loop {
        match child.try_wait() {
            Ok(Some(status)) => break (status, false),
            Ok(None) if started.elapsed() < timeout => thread::sleep(Duration::from_millis(25)),
            Ok(None) => {
                let _ = child.kill();
                break (
                    child
                        .wait()
                        .context("Could not collect timed-out command status")?,
                    true,
                );
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error).context("Could not inspect command process");
            }
        }
    };

    let (stdout, stdout_truncated) = recv_reader_output(stdout_rx, timed_out);
    let (stderr, stderr_truncated) = recv_reader_output(stderr_rx, timed_out);
    Ok(BoundedCommandOutput {
        output: CommandOutput {
            status,
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
            timed_out,
        },
        stdout_truncated,
        stderr_truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::{copy_limited, run, run_bounded};
    use std::{
        io::Cursor,
        sync::atomic::{AtomicBool, Ordering},
        time::Duration,
    };

    #[cfg(windows)]
    fn command_args(script: &str) -> (String, Vec<String>) {
        (
            std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into()),
            vec!["/C".into(), script.into()],
        )
    }

    #[cfg(not(windows))]
    fn command_args(script: &str) -> (String, Vec<String>) {
        ("sh".into(), vec!["-c".into(), script.into()])
    }

    fn run_script(script: &str, timeout: Duration) -> super::CommandOutput {
        let (program, args) = command_args(script);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        run(&program, &args, timeout).unwrap()
    }

    #[test]
    fn captures_command_output() {
        let result = run_script(
            if cfg!(windows) {
                "echo rejoiner-test"
            } else {
                "printf rejoiner-test"
            },
            Duration::from_secs(2),
        );
        assert!(result.success());
        assert_eq!(result.stdout.trim(), "rejoiner-test");
    }

    #[test]
    fn bounded_runner_truncates_stdout_and_stderr_independently_and_drains_both() {
        #[cfg(windows)]
        let (program, args) = (
            "powershell.exe".to_owned(),
            vec![
                "-NoProfile".to_owned(),
                "-NonInteractive".to_owned(),
                "-Command".to_owned(),
                "[Console]::Out.Write(('o' * 100000)); [Console]::Error.Write(('e' * 100000))"
                    .to_owned(),
            ],
        );
        #[cfg(not(windows))]
        let (program, args) = command_args(
            "head -c 100000 /dev/zero | tr '\\0' o; head -c 100000 /dev/zero | tr '\\0' e >&2",
        );
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let result = run_bounded(&program, &args, Duration::from_secs(5), 128, 64).unwrap();

        assert!(result.output.success());
        assert_eq!(result.output.stdout.len(), 128);
        assert_eq!(result.output.stderr.len(), 64);
        assert!(result.stdout_truncated);
        assert!(result.stderr_truncated);
    }

    #[test]
    fn streams_command_stdout_to_a_file_without_text_conversion() {
        let path =
            std::env::temp_dir().join(format!("hoho-command-output-{}.bin", std::process::id()));
        let (program, args) = command_args(if cfg!(windows) {
            "echo binary-output"
        } else {
            "printf 'binary-output'"
        });
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let result =
            super::run_stdout_to_file(&program, &args, Duration::from_secs(2), &path).unwrap();

        assert!(result.success());
        assert!(result.stdout_bytes > 0);
        assert_eq!(
            std::fs::read(&path).unwrap(),
            if cfg!(windows) {
                b"binary-output\r\n".to_vec()
            } else {
                b"binary-output".to_vec()
            }
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn file_output_runner_terminates_commands_that_exceed_the_timeout() {
        let path =
            std::env::temp_dir().join(format!("hoho-command-timeout-{}.bin", std::process::id()));
        let (program, args) = command_args(if cfg!(windows) {
            "powershell.exe -NoProfile -NonInteractive -Command Start-Sleep -Seconds 1"
        } else {
            "sleep 1"
        });
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let result =
            super::run_stdout_to_file(&program, &args, Duration::from_millis(50), &path).unwrap();

        assert!(result.timed_out);
        assert!(!result.success());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn copy_limited_stops_at_ceiling_and_signals_overflow() {
        let source = vec![b'x'; 20_000];
        let mut destination = Vec::new();
        let exceeded = AtomicBool::new(false);
        let written = copy_limited(Cursor::new(source), &mut destination, 128, &exceeded);
        assert_eq!(written, 128);
        assert_eq!(destination.len(), 128);
        assert!(exceeded.load(Ordering::Acquire));

        let small = vec![b'y'; 64];
        let mut small_destination = Vec::new();
        let small_exceeded = AtomicBool::new(false);
        let small_written = copy_limited(
            Cursor::new(small),
            &mut small_destination,
            128,
            &small_exceeded,
        );
        assert_eq!(small_written, 64);
        assert_eq!(small_destination.len(), 64);
        assert!(!small_exceeded.load(Ordering::Acquire));
    }

    #[test]
    fn bounded_runner_reports_untruncated_streams() {
        let (program, args) = command_args(if cfg!(windows) {
            "echo small"
        } else {
            "printf small"
        });
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let result = run_bounded(&program, &args, Duration::from_secs(2), 128, 128).unwrap();
        assert!(result.output.success());
        assert!(!result.stdout_truncated);
        assert!(!result.stderr_truncated);
    }

    #[test]
    fn terminates_commands_that_exceed_the_timeout() {
        let result = run_script(
            if cfg!(windows) {
                "powershell.exe -NoProfile -NonInteractive -Command Start-Sleep -Seconds 1"
            } else {
                "sleep 1"
            },
            Duration::from_millis(50),
        );
        assert!(result.timed_out);
        assert!(!result.success());
    }

    #[test]
    fn bounded_runner_preserves_timeout_metadata() {
        let (program, args) = command_args(if cfg!(windows) {
            "powershell.exe -NoProfile -NonInteractive -Command Start-Sleep -Seconds 1"
        } else {
            "sleep 1"
        });
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let result = run_bounded(&program, &args, Duration::from_millis(50), 32, 32).unwrap();
        assert!(result.output.timed_out);
        assert!(!result.output.success());
    }
}
