use crate::{
    control,
    paths::AppPaths,
    tui::{self, MenuItem, MenuSpec},
    ui::{self, Tone},
};
use anyhow::{bail, Context, Result};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

#[cfg_attr(windows, allow(dead_code))]
const ALIAS_START: &str = "# >>> hoho-rejoiner aliases >>>";
#[cfg_attr(windows, allow(dead_code))]
const ALIAS_END: &str = "# <<< hoho-rejoiner aliases <<<";

#[derive(Debug, Default)]
struct UninstallPlan {
    directories: Vec<PathBuf>,
    files: Vec<PathBuf>,
    current_exe: Option<PathBuf>,
    #[cfg(windows)]
    windows_install_dir: Option<PathBuf>,
    #[cfg(not(windows))]
    alias_files: Vec<PathBuf>,
}

/// Remove Hoho Rejoiner, its configuration, logs, reports, runtime files,
/// PATH/shell-alias entries, and executable. Returns `Ok(true)` when uninstall
/// completed or `Ok(false)` when cancelled by the user.
pub fn run(paths: &AppPaths, skip_confirm: bool) -> Result<bool> {
    let plan = build_plan(paths);

    if !skip_confirm && tui::is_interactive() {
        let mut spec = MenuSpec::new("UNINSTALL HOHO REJOINER", env!("CARGO_PKG_VERSION"))
            .subtitle("Permanently remove binary, config, logs, and PATH / alias entries")
            .chip("DANGER", Tone::Red)
            .banner(Some((
                Tone::Amber,
                "Roblox, Termux, android-tools, and MuMuPlayer will NOT be touched.".into(),
            )))
            .initial_selection(1)
            .footer("↑↓ Select · Y Confirm Uninstall · N / Esc Cancel");

        for dir in &plan.directories {
            if dir.exists() {
                spec = spec.summary(format!("[dir ] {}", dir.display()));
            }
        }
        for file in &plan.files {
            if file.exists() {
                spec = spec.summary(format!("[file] {}", file.display()));
            }
        }
        if let Some(exe) = &plan.current_exe {
            spec = spec.summary(format!("[bin ] {}", exe.display()));
        }
        #[cfg(windows)]
        if let Some(dir) = &plan.windows_install_dir {
            spec = spec.summary(format!("[path] Remove {} from user PATH", dir.display()));
        }
        #[cfg(not(windows))]
        for rc in &plan.alias_files {
            spec = spec.summary(format!("[rc  ] Remove alias block from {}", rc.display()));
        }

        spec = spec
            .item(
                MenuItem::new("Confirm Uninstall")
                    .hotkey('y')
                    .badge("REMOVE ALL", Tone::Red)
                    .detail("Delete Hoho Rejoiner and all saved configuration and data"),
            )
            .item(
                MenuItem::new("Cancel")
                    .hotkey('n')
                    .badge("KEEP", Tone::Muted)
                    .detail("Return to Settings without making any changes"),
            );

        if !matches!(tui::select(&spec)?, Some(0)) {
            return Ok(false);
        }

        stop_active_monitor(paths)?;
        execute_plan(&plan)?;
        ui::success("Hoho Rejoiner has been uninstalled.");
        return Ok(true);
    }

    println!();
    ui::header("Hoho Rejoiner · Uninstall", env!("CARGO_PKG_VERSION"));
    println!("This will remove Hoho Rejoiner and everything it created:");
    for dir in &plan.directories {
        if dir.exists() {
            println!("  [dir ] {}", dir.display());
        }
    }
    for file in &plan.files {
        if file.exists() {
            println!("  [file] {}", file.display());
        }
    }
    if let Some(exe) = &plan.current_exe {
        println!("  [bin ] {}", exe.display());
    }
    #[cfg(windows)]
    if let Some(dir) = &plan.windows_install_dir {
        println!(
            "  [path] Remove {} from user PATH (if present)",
            dir.display()
        );
    }
    #[cfg(not(windows))]
    for rc in &plan.alias_files {
        println!("  [rc  ] Remove Rejoiner alias block from {}", rc.display());
    }
    println!();
    ui::info("Roblox, Termux, android-tools, and MuMuPlayer will NOT be modified or removed.");
    println!();

    if !skip_confirm {
        print!("Type UNINSTALL to permanently remove Hoho Rejoiner and all its data: ");
        io::stdout().flush()?;
        let mut answer = String::new();
        if io::stdin().read_line(&mut answer)? == 0 || answer.trim() != "UNINSTALL" {
            ui::info("Uninstall cancelled.");
            return Ok(false);
        }
    }

    stop_active_monitor(paths)?;
    execute_plan(&plan)?;
    ui::success("Hoho Rejoiner has been uninstalled.");
    Ok(true)
}

fn stop_active_monitor(paths: &AppPaths) -> Result<()> {
    if !control::is_monitor_active(paths) {
        return Ok(());
    }
    ui::info("Stopping active Rejoiner monitor before uninstalling...");
    control::request_stop(paths).context(
        "Could not stop the active monitor automatically. Stop it with Ctrl+C and run 'rejoiner uninstall' again.",
    )?;
    for _ in 0..30 {
        if !control::is_monitor_active(paths) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(500));
    }
    bail!("The active monitor did not exit in time. Stop it with Ctrl+C and retry 'rejoiner uninstall'.");
}

fn push_unique(list: &mut Vec<PathBuf>, candidate: PathBuf) {
    if !list.iter().any(|existing| existing == &candidate) {
        list.push(candidate);
    }
}

fn build_plan(paths: &AppPaths) -> UninstallPlan {
    let mut plan = UninstallPlan::default();

    push_unique(&mut plan.directories, paths.config_dir.clone());
    push_unique(&mut plan.directories, paths.data_dir.clone());
    if let Some(state_root) = paths.log_dir.parent() {
        if state_root
            .file_name()
            .is_some_and(|name| name == "hoho-rejoiner")
        {
            push_unique(&mut plan.directories, state_root.to_path_buf());
        } else {
            push_unique(&mut plan.directories, paths.log_dir.clone());
            push_unique(&mut plan.directories, paths.report_dir.clone());
        }
    } else {
        push_unique(&mut plan.directories, paths.log_dir.clone());
        push_unique(&mut plan.directories, paths.report_dir.clone());
    }
    push_unique(&mut plan.directories, paths.runtime_dir.clone());

    #[cfg(windows)]
    {
        if let Some(app_root) = paths.data_dir.parent() {
            if app_root
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("HohoRejoiner"))
            {
                push_unique(&mut plan.directories, app_root.to_path_buf());
            }
        }
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            let install_dir = PathBuf::from(local).join("Programs").join("HohoRejoiner");
            plan.windows_install_dir = Some(install_dir.clone());
            push_unique(&mut plan.files, install_dir.join("rejoiner.exe"));
            push_unique(&mut plan.files, install_dir.join("rejoiner.rollback.exe"));
            push_unique(&mut plan.files, install_dir.join("rejoiner.exe.rollback"));
        }
    }

    #[cfg(not(windows))]
    {
        if let Some(prefix) = env::var_os("PREFIX") {
            let prefix = PathBuf::from(prefix);
            push_unique(
                &mut plan.directories,
                prefix.join("share").join("hoho-rejoiner"),
            );
            let bin_dir = prefix.join("bin");
            push_unique(&mut plan.files, bin_dir.join("rejoiner"));
            if let Ok(entries) = fs::read_dir(&bin_dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    if name.starts_with(".rejoiner.rollback.") || name.starts_with(".rejoiner.new.")
                    {
                        push_unique(&mut plan.files, entry.path());
                    }
                }
            }
        }
        if let Some(home) = env::var_os("HOME") {
            let home = PathBuf::from(home);
            for legacy in [
                ".hoho-rejoiner-status.json",
                ".hoho-rejoiner.lock",
                ".hoho-rejoiner.pid",
            ] {
                push_unique(&mut plan.files, home.join(legacy));
            }
            for rc in [
                home.join(".bashrc"),
                home.join(".zshrc"),
                home.join(".config").join("fish").join("config.fish"),
            ] {
                if rc.is_file()
                    && fs::read_to_string(&rc)
                        .map(|text| text.contains(ALIAS_START))
                        .unwrap_or(false)
                {
                    push_unique(&mut plan.alias_files, rc);
                }
            }
        }
    }

    if let Ok(exe) = env::current_exe() {
        plan.files.retain(|file| file != &exe);
        plan.current_exe = Some(exe);
    }

    plan
}

fn execute_plan(plan: &UninstallPlan) -> Result<()> {
    for file in &plan.files {
        remove_file_if_exists(file)?;
    }
    for dir in &plan.directories {
        remove_dir_if_exists(dir)?;
    }

    #[cfg(not(windows))]
    {
        for rc in &plan.alias_files {
            clean_alias_file(rc)?;
        }
        if let Some(exe) = &plan.current_exe {
            remove_file_if_exists(exe)?;
        }
    }

    #[cfg(windows)]
    {
        if let Some(install_dir) = &plan.windows_install_dir {
            if let Err(error) = remove_windows_user_path_entry(install_dir) {
                ui::warning(&format!(
                    "Could not clean user PATH entry for {}: {error:#}",
                    install_dir.display()
                ));
            }
        }
        if let Some(exe) = &plan.current_exe {
            schedule_windows_self_delete(exe, plan.windows_install_dir.as_deref())?;
            ui::info(&format!(
                "Scheduled removal of {} right after this process exits.",
                exe.display()
            ));
        } else if let Some(install_dir) = &plan.windows_install_dir {
            let _ = fs::remove_dir(install_dir);
        }
    }

    Ok(())
}

fn remove_file_if_exists(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| format!("Could not remove {}", path.display())),
    }
}

fn remove_dir_if_exists(path: &Path) -> Result<()> {
    match fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| format!("Could not remove {}", path.display())),
    }
}

#[cfg(not(windows))]
fn clean_alias_file(path: &Path) -> Result<()> {
    let original = fs::read_to_string(path)
        .with_context(|| format!("Could not read shell profile {}", path.display()))?;
    let Some(updated) = strip_managed_alias_block(&original)? else {
        return Ok(());
    };
    fs::write(path, updated)
        .with_context(|| format!("Could not update shell profile {}", path.display()))?;
    Ok(())
}

#[cfg_attr(windows, allow(dead_code))]
fn strip_managed_alias_block(content: &str) -> Result<Option<String>> {
    let starts = content
        .lines()
        .filter(|line| line.trim_end_matches('\r') == ALIAS_START)
        .count();
    let ends = content
        .lines()
        .filter(|line| line.trim_end_matches('\r') == ALIAS_END)
        .count();
    if starts == 0 && ends == 0 {
        return Ok(None);
    }
    if starts != 1 || ends != 1 {
        bail!("Malformed Rejoiner alias block; refusing to edit shell profile automatically.");
    }

    let mut out = String::with_capacity(content.len());
    let mut skipping = false;
    let mut saw_end = false;
    for segment in content.split_inclusive('\n') {
        let bare = segment.trim_end_matches(['\r', '\n']);
        if bare == ALIAS_START {
            skipping = true;
            continue;
        }
        if bare == ALIAS_END {
            if !skipping {
                bail!("Malformed Rejoiner alias block order; refusing to edit shell profile.");
            }
            skipping = false;
            saw_end = true;
            continue;
        }
        if !skipping {
            out.push_str(segment);
        }
    }
    if skipping || !saw_end {
        bail!("Incomplete Rejoiner alias block; refusing to edit shell profile.");
    }
    Ok(Some(out))
}

#[cfg_attr(not(windows), allow(dead_code))]
fn filter_windows_path_entries(current_path: &str, remove_dir: &str) -> Option<String> {
    let target = remove_dir.trim().trim_end_matches(['\\', '/']);
    let mut changed = false;
    let kept: Vec<&str> = current_path
        .split(';')
        .filter(|entry| !entry.trim().is_empty())
        .filter(|entry| {
            let normalized = entry.trim().trim_end_matches(['\\', '/']);
            if normalized.eq_ignore_ascii_case(target) {
                changed = true;
                false
            } else {
                true
            }
        })
        .collect();
    changed.then(|| kept.join(";"))
}

#[cfg(windows)]
fn remove_windows_user_path_entry(install_dir: &Path) -> Result<()> {
    let output = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[Environment]::GetEnvironmentVariable('Path', 'User')",
        ])
        .output()
        .context("Could not query user PATH")?;
    if !output.status.success() {
        bail!("PowerShell could not read user PATH.");
    }
    let current = String::from_utf8_lossy(&output.stdout)
        .trim_end_matches(['\r', '\n'])
        .to_owned();
    let Some(updated) = filter_windows_path_entries(&current, &install_dir.to_string_lossy())
    else {
        return Ok(());
    };
    let status = std::process::Command::new("powershell.exe")
        .env("HOHO_UPDATED_USER_PATH", updated)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[Environment]::SetEnvironmentVariable('Path', $env:HOHO_UPDATED_USER_PATH, 'User')",
        ])
        .status()
        .context("Could not update user PATH")?;
    if !status.success() {
        bail!("PowerShell could not update user PATH.");
    }
    Ok(())
}

#[cfg(windows)]
fn schedule_windows_self_delete(exe_path: &Path, install_dir: Option<&Path>) -> Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let temp_dir = env::temp_dir();
    let batch_path = temp_dir.join(format!("hoho-rejoiner-cleanup-{}.cmd", std::process::id()));
    let batch = concat!(
        "@echo off\r\n",
        "setlocal\r\n",
        "for /L %%i in (1,1,30) do (\r\n",
        "  del /F /Q \"%HOHO_UNINSTALL_EXE%\" >nul 2>&1\r\n",
        "  if not exist \"%HOHO_UNINSTALL_EXE%\" goto :rmdir_check\r\n",
        "  ping -n 2 127.0.0.1 >nul\r\n",
        ")\r\n",
        ":rmdir_check\r\n",
        "if not \"%HOHO_UNINSTALL_DIR%\"==\"\" rmdir \"%HOHO_UNINSTALL_DIR%\" >nul 2>&1\r\n",
        "(goto) 2>nul & del /F /Q \"%~f0\" >nul 2>&1\r\n"
    );
    fs::write(&batch_path, batch)
        .with_context(|| format!("Could not write cleanup helper {}", batch_path.display()))?;

    let mut command = std::process::Command::new("cmd.exe");
    command
        .current_dir(&temp_dir)
        .env("HOHO_UNINSTALL_EXE", exe_path)
        .env(
            "HOHO_UNINSTALL_DIR",
            install_dir.map(Path::as_os_str).unwrap_or_default(),
        )
        .arg("/C")
        .arg(&batch_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    if let Err(error) = command.spawn() {
        let _ = fs::remove_file(&batch_path);
        return Err(error).context("Could not schedule removal of the running Windows executable");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_managed_alias_block_removes_only_rejoiner_block() {
        let rc = format!(
            "export FOO=bar\n{ALIAS_START}\nalias rj=rejoiner\n{ALIAS_END}\nexport BAZ=1\n"
        );
        let cleaned = strip_managed_alias_block(&rc)
            .unwrap()
            .expect("should clean");
        assert_eq!(cleaned, "export FOO=bar\nexport BAZ=1\n");
    }

    #[test]
    fn strip_managed_alias_block_rejects_malformed_markers() {
        let broken = format!("export FOO=bar\n{ALIAS_START}\nalias rj=rejoiner\n");
        assert!(strip_managed_alias_block(&broken).is_err());
        let absent = "export FOO=bar\n";
        assert_eq!(strip_managed_alias_block(absent).unwrap(), None);
    }

    #[test]
    fn windows_path_filter_removes_only_install_dir_case_insensitively() {
        let current = r"C:\Tools;C:\Users\Test\AppData\Local\Programs\HohoRejoiner\;C:\Bin";
        let updated = filter_windows_path_entries(
            current,
            r"c:\users\test\appdata\local\programs\hohorejoiner",
        )
        .expect("should detect and remove install dir");
        assert_eq!(updated, r"C:\Tools;C:\Bin");
        assert_eq!(
            filter_windows_path_entries(r"C:\Tools;C:\Bin", r"C:\Other"),
            None
        );
    }

    #[test]
    fn execute_plan_cleans_sandbox_directories_and_files() {
        let root = std::env::temp_dir().join(format!(
            "hoho-rejoiner-uninstall-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let config_dir = root.join("config");
        let data_dir = root.join("data");
        let bin_file = root.join("rejoiner.bin");
        fs::create_dir_all(&config_dir).unwrap();
        fs::create_dir_all(&data_dir).unwrap();
        fs::write(config_dir.join("config.json"), "{}").unwrap();
        fs::write(data_dir.join("status.json"), "{}").unwrap();
        fs::write(&bin_file, "bin").unwrap();

        let plan = UninstallPlan {
            directories: vec![config_dir.clone(), data_dir.clone()],
            files: vec![bin_file.clone()],
            current_exe: None,
            #[cfg(windows)]
            windows_install_dir: None,
            #[cfg(not(windows))]
            alias_files: Vec::new(),
        };
        execute_plan(&plan).unwrap();

        assert!(!config_dir.exists());
        assert!(!data_dir.exists());
        assert!(!bin_file.exists());
        let _ = fs::remove_dir_all(&root);
    }
}
