use anyhow::{Context, Result};
use std::{
    io::Read,
    process::{Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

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

pub fn run(program: &str, args: &[&str], timeout: Duration) -> Result<CommandOutput> {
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
    let stdout_reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = std::io::BufReader::new(stdout).read_to_end(&mut bytes);
        bytes
    });
    let stderr_reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = std::io::BufReader::new(stderr).read_to_end(&mut bytes);
        bytes
    });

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

    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();
    Ok(CommandOutput {
        status,
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        timed_out,
    })
}

#[cfg(test)]
mod tests {
    use super::run;
    use std::time::Duration;

    #[test]
    fn captures_command_output() {
        #[cfg(windows)]
        let result = {
            let command = std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into());
            run(
                &command,
                &["/C", "echo rejoiner-test"],
                Duration::from_secs(2),
            )
            .unwrap()
        };

        #[cfg(not(windows))]
        let result = run("echo", &["rejoiner-test"], Duration::from_secs(2)).unwrap();

        assert!(result.success());
        assert_eq!(result.stdout.trim(), "rejoiner-test");
    }

    #[test]
    fn terminates_commands_that_exceed_the_timeout() {
        #[cfg(windows)]
        let result = run(
            "powershell.exe",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Start-Sleep -Seconds 1",
            ],
            Duration::from_millis(50),
        )
        .unwrap();

        #[cfg(not(windows))]
        let result = run("sleep", &["1"], Duration::from_millis(50)).unwrap();

        assert!(result.timed_out);
        assert!(!result.success());
    }
}
