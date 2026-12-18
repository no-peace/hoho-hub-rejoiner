use anyhow::{bail, Context, Result};
use std::{
    io::{BufReader, Read, Write},
    process::{Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

const DEFAULT_STDOUT_LIMIT: usize = 1024 * 1024;
const DEFAULT_STDERR_LIMIT: usize = 64 * 1024;

#[derive(Debug)]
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
#[cfg_attr(not(windows), allow(dead_code))]
pub struct BoundedCommandOutput {
    pub output: CommandOutput,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}

/// Result of a command whose binary stdout is streamed directly to a file.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct FileCommandOutput {
    pub status: ExitStatus,
    pub timed_out: bool,
    pub stdout_bytes: u64,
    pub stdout_truncated: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl FileCommandOutput {
    pub fn success(&self) -> bool {
        self.status.success() && !self.timed_out && !self.stdout_truncated
    }
}

fn stream_limited_to_file<R: Read>(
    mut reader: R,
    mut output: std::fs::File,
    limit: u64,
) -> std::io::Result<(u64, bool)> {
    let mut written = 0_u64;
    let mut truncated = false;
    let mut chunk = [0_u8; 8192];

    loop {
        let count = match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        let remaining = limit.saturating_sub(written);
        let keep = remaining.min(count as u64) as usize;
        if keep > 0 {
            output.write_all(&chunk[..keep])?;
            written += keep as u64;
        }
        truncated |= keep < count;
    }

    output.flush()?;
    Ok((written, truncated))
}

fn read_limited<R: Read>(reader: R, limit: usize) -> std::io::Result<(Vec<u8>, bool)> {
    let mut reader = BufReader::new(reader);
    let mut captured = Vec::with_capacity(limit.min(8192));
    let mut truncated = false;
    let mut chunk = [0_u8; 8192];

    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
            Ok(count) => {
                let remaining = limit.saturating_sub(captured.len());
                let keep = remaining.min(count);
                captured.extend_from_slice(&chunk[..keep]);
                truncated |= keep < count;
            }
        }
    }

    Ok((captured, truncated))
}

pub fn run(program: &str, args: &[&str], timeout: Duration) -> Result<CommandOutput> {
    let result = run_inner(
        program,
        args,
        timeout,
        (DEFAULT_STDOUT_LIMIT, DEFAULT_STDERR_LIMIT),
    )?;
    if result.stdout_truncated {
        bail!(
            "Command output from '{program}' exceeded the {}-byte stdout limit; refusing to use incomplete output.",
            DEFAULT_STDOUT_LIMIT
        );
    }
    if result.stderr_truncated {
        bail!(
            "Command error output from '{program}' exceeded the {}-byte stderr limit; refusing to use incomplete output.",
            DEFAULT_STDERR_LIMIT
        );
    }
    Ok(result.output)
}

/// Execute a command while bounding stdout and stderr independently.
/// Truncation is explicit; callers must not treat partial output as complete.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn run_bounded(
    program: &str,
    args: &[&str],
    timeout: Duration,
    stdout_limit: usize,
    stderr_limit: usize,
) -> Result<BoundedCommandOutput> {
    run_inner(program, args, timeout, (stdout_limit, stderr_limit))
}

/// Execute a command while streaming binary stdout to a file instead of
/// buffering it in memory or converting it to UTF-8.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn run_stdout_to_file(
    program: &str,
    args: &[&str],
    timeout: Duration,
    output_path: &std::path::Path,
    stdout_limit: u64,
) -> Result<FileCommandOutput> {
    let output_file = std::fs::File::create(output_path).with_context(|| {
        format!(
            "Could not create command output file: {}",
            output_path.display()
        )
    })?;
    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("Could not start command: {program}"))?;

    let stdout = child
        .stdout
        .take()
        .context("Could not capture command stdout")?;
    let stdout_reader =
        thread::spawn(move || stream_limited_to_file(stdout, output_file, stdout_limit));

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

    let (stdout_bytes, stdout_truncated) = stdout_reader
        .join()
        .map_err(|_| anyhow::anyhow!("Command stdout writer thread panicked"))?
        .with_context(|| {
            format!(
                "Could not write command output to {}",
                output_path.display()
            )
        })?;

    Ok(FileCommandOutput {
        status,
        timed_out,
        stdout_bytes,
        stdout_truncated,
    })
}

fn run_inner(
    program: &str,
    args: &[&str],
    timeout: Duration,
    limits: (usize, usize),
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

    let (stdout_limit, stderr_limit) = limits;
    let stdout_reader = thread::spawn(move || read_limited(stdout, stdout_limit));
    let stderr_reader = thread::spawn(move || read_limited(stderr, stderr_limit));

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

    let (stdout, stdout_truncated) = stdout_reader
        .join()
        .map_err(|_| anyhow::anyhow!("Command stdout reader thread panicked"))?
        .context("Could not read command stdout")?;
    let (stderr, stderr_truncated) = stderr_reader
        .join()
        .map_err(|_| anyhow::anyhow!("Command stderr reader thread panicked"))?
        .context("Could not read command stderr")?;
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
    use super::{run, run_bounded};
    use std::time::Duration;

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
    fn default_runner_rejects_output_that_exceeds_its_capture_limit() {
        let (program, args) = command_args(if cfg!(windows) {
            "powershell.exe -NoProfile -NonInteractive -Command [Console]::Out.Write(('o' * 1100000))"
        } else {
            "head -c 1100000 /dev/zero | tr '\\0' o"
        });
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let error = run(&program, &args, Duration::from_secs(5)).unwrap_err();
        assert!(error.to_string().contains("stdout limit"));
    }

    #[test]
    fn default_runner_rejects_excessive_stderr_without_exposing_partial_output() {
        let (program, args) = command_args(if cfg!(windows) {
            "powershell.exe -NoProfile -NonInteractive -Command [Console]::Error.Write(('e' * 70000))"
        } else {
            "head -c 70000 /dev/zero | tr '\\0' e >&2"
        });
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let error = run(&program, &args, Duration::from_secs(5)).unwrap_err();
        assert!(error.to_string().contains("stderr limit"));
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
            super::run_stdout_to_file(&program, &args, Duration::from_secs(2), &path, 1024)
                .unwrap();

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
    fn file_output_runner_caps_disk_writes_and_reports_truncation() {
        let path =
            std::env::temp_dir().join(format!("hoho-command-bounded-{}.bin", std::process::id()));
        let (program, args) = command_args(if cfg!(windows) {
            "powershell.exe -NoProfile -NonInteractive -Command [Console]::Out.Write(('x' * 100000))"
        } else {
            "head -c 100000 /dev/zero | tr '\\0' x"
        });
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let result =
            super::run_stdout_to_file(&program, &args, Duration::from_secs(5), &path, 128).unwrap();
        assert!(!result.success());
        assert_eq!(result.stdout_bytes, 128);
        assert!(result.stdout_truncated);
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 128);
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
            super::run_stdout_to_file(&program, &args, Duration::from_millis(50), &path, 1024)
                .unwrap();

        assert!(result.timed_out);
        assert!(!result.success());
        let _ = std::fs::remove_file(path);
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
