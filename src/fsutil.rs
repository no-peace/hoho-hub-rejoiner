use std::{io, path::Path};

#[cfg(not(windows))]
use std::fs;

/// Atomically replace a file using a temporary file created in the same directory.
#[cfg(not(windows))]
pub(crate) fn atomic_replace(source: &Path, destination: &Path) -> io::Result<()> {
    fs::rename(source, destination)
}

#[cfg(windows)]
pub(crate) fn atomic_replace(source: &Path, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
    let source_wide: Vec<u16> = source
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let destination_wide: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();

    // SAFETY: both paths are valid, NUL-terminated UTF-16 strings for the
    // duration of the call; MoveFileExW does not retain either pointer.
    let replaced = unsafe {
        move_file_ex_w(
            source_wide.as_ptr(),
            destination_wide.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if replaced == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(windows)]
#[link(name = "Kernel32")]
extern "system" {
    #[link_name = "MoveFileExW"]
    fn move_file_ex_w(existing: *const u16, new: *const u16, flags: u32) -> i32;
}

#[cfg(test)]
mod tests {
    use super::atomic_replace;
    use std::{fs, path::PathBuf};

    #[test]
    fn atomically_replaces_an_existing_file() {
        let directory: PathBuf = std::env::temp_dir().join(format!(
            "hoho-rejoiner-atomic-replace-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).unwrap();
        let source = directory.join("new.tmp");
        let destination = directory.join("current.json");
        fs::write(&source, b"new contents").unwrap();
        fs::write(&destination, b"old contents").unwrap();

        atomic_replace(&source, &destination).unwrap();

        assert_eq!(fs::read(&destination).unwrap(), b"new contents");
        assert!(!source.exists());
        fs::remove_dir_all(directory).unwrap();
    }
}
