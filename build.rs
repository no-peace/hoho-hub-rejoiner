fn main() {
    println!("cargo:rerun-if-changed=assets/hoho_logo.ico");
    println!("cargo:rerun-if-changed=assets/windows/hoho_rejoiner.rc");

    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_icon();
    }
}

#[cfg(windows)]
fn embed_windows_icon() {
    use std::{
        env, fs,
        path::{Path, PathBuf},
        process::Command,
    };

    let manifest_dir = match env::var("CARGO_MANIFEST_DIR") {
        Ok(dir) => PathBuf::from(dir),
        Err(_) => return,
    };
    let rc_dir = manifest_dir.join("assets").join("windows");
    let rc_file = rc_dir.join("hoho_rejoiner.rc");
    let ico_file = manifest_dir.join("assets").join("hoho_logo.ico");
    if !rc_file.is_file() || !ico_file.is_file() {
        println!("cargo:warning=Skipping Windows icon embedding (missing assets/hoho_logo.ico)");
        return;
    }

    let out_dir = match env::var("OUT_DIR") {
        Ok(dir) => PathBuf::from(dir),
        Err(_) => return,
    };
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();

    if target_env == "gnu" {
        let Some(windres) = find_windres(&target_arch) else {
            println!(
                "cargo:warning=MinGW windres not found; building rejoiner.exe without embedded icon"
            );
            return;
        };
        let obj_file = out_dir.join("hoho_rejoiner.o");
        let target_flag = if target_arch == "x86" {
            "pe-i386"
        } else {
            "pe-x86-64"
        };
        let status = Command::new(&windres)
            .current_dir(&rc_dir)
            .args(["-O", "coff", "-F", target_flag, "-i"])
            .arg(&rc_file)
            .arg("-o")
            .arg(&obj_file)
            .status();

        match status {
            Ok(s) if s.success() && obj_file.is_file() => {
                println!("cargo:rustc-link-arg-bins={}", obj_file.display());
            }
            Ok(s) => {
                println!(
                    "cargo:warning=windres exited with {:?}; building rejoiner.exe without embedded icon",
                    s.code()
                );
            }
            Err(err) => {
                println!(
                    "cargo:warning=Could not invoke windres ({err}); building rejoiner.exe without embedded icon"
                );
            }
        }
        return;
    }

    let Some(rc_exe) = find_windows_rc(&target_arch) else {
        println!(
            "cargo:warning=Windows SDK rc.exe not found; building rejoiner.exe without embedded icon"
        );
        return;
    };
    let res_file = out_dir.join("hoho_rejoiner.res");
    let status = Command::new(&rc_exe)
        .current_dir(&rc_dir)
        .args(["/nologo", "/fo"])
        .arg(&res_file)
        .arg(&rc_file)
        .status();

    match status {
        Ok(s) if s.success() && res_file.is_file() => {
            println!("cargo:rustc-link-arg-bins={}", res_file.display());
        }
        Ok(s) => {
            println!(
                "cargo:warning=rc.exe exited with {:?}; building rejoiner.exe without embedded icon",
                s.code()
            );
        }
        Err(err) => {
            println!(
                "cargo:warning=Could not invoke rc.exe ({err}); building rejoiner.exe without embedded icon"
            );
        }
    }

    fn find_in_path(names: &[&str]) -> Option<PathBuf> {
        let path = env::var_os("PATH")?;
        for dir in env::split_paths(&path) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        None
    }

    fn find_windres(target_arch: &str) -> Option<PathBuf> {
        let candidates: &[&str] = if target_arch == "x86" {
            &["i686-w64-mingw32-windres.exe", "windres.exe", "windres"]
        } else {
            &["x86_64-w64-mingw32-windres.exe", "windres.exe", "windres"]
        };
        find_in_path(candidates)
    }

    fn find_windows_rc(target_arch: &str) -> Option<PathBuf> {
        if let Some(found) = find_in_path(&["rc.exe"]) {
            return Some(found);
        }
        let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
        let entries = fs::read_dir(kits_bin).ok()?;
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        versions.reverse();
        let arch = if target_arch == "x86" { "x86" } else { "x64" };
        for ver_dir in versions {
            let candidate = ver_dir.join(arch).join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }
}
