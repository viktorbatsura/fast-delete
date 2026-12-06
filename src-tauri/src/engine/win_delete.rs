//! Native Windows deletion: one open and one "delete" call per entry.
//!
//! `FILE_DISPOSITION_INFO_EX` with POSIX semantics removes the name from its directory immediately
//! (so the parent can be removed right after) and ignores the read-only attribute, which saves the
//! extra attribute calls `std::fs` needs for read-only files.

use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;

use windows_sys::Win32::Foundation::{ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, DELETE, FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
    FILE_DISPOSITION_FLAG_POSIX_SEMANTICS, FILE_DISPOSITION_INFO_EX, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FileDispositionInfoEx,
    OPEN_EXISTING, SetFileInformationByHandle,
};

/// Deletes a file, an empty directory or a link itself (never its target).
///
/// Returns `ErrorKind::Unsupported` where POSIX delete does not exist (FAT32, exFAT, old Windows),
/// so the caller can fall back to `std::fs`.
pub fn delete(path: &Path) -> io::Result<()> {
    let wide = to_wide_verbatim(path);

    // BACKUP_SEMANTICS is required to open directories; OPEN_REPARSE_POINT opens a link, not its target.
    // SAFETY: `wide` is a NUL-terminated UTF-16 string that outlives the call; no security attributes
    // and no template handle are passed.
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            DELETE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: `raw` is a valid handle we own; `OwnedHandle` closes it exactly once when dropped.
    let handle = unsafe { OwnedHandle::from_raw_handle(raw) };

    let info = FILE_DISPOSITION_INFO_EX {
        Flags: FILE_DISPOSITION_FLAG_DELETE
            | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS
            | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
    };

    // SAFETY: the handle was opened with DELETE access, `info` lives for the duration of the call
    // and the size passed matches its type.
    let ok = unsafe {
        SetFileInformationByHandle(
            handle.as_raw_handle(),
            FileDispositionInfoEx,
            (&info as *const FILE_DISPOSITION_INFO_EX).cast(),
            size_of::<FILE_DISPOSITION_INFO_EX>() as u32,
        )
    };

    if ok != 0 {
        return Ok(());
    }

    let error = io::Error::last_os_error();
    match error.raw_os_error() {
        Some(code) if code == ERROR_INVALID_PARAMETER as i32 || code == ERROR_NOT_SUPPORTED as i32 => {
            Err(io::Error::new(io::ErrorKind::Unsupported, error))
        }
        _ => Err(error),
    }
}

/// Absolute paths get the `\\?\` prefix so paths longer than 260 characters work.
fn to_wide_verbatim(path: &Path) -> Vec<u16> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    let starts_with = |prefix: &str| wide.starts_with(&prefix.encode_utf16().collect::<Vec<_>>());

    let mut out: Vec<u16> = if !path.is_absolute() || starts_with(r"\\?\") || starts_with(r"\\.\") {
        wide
    } else if starts_with(r"\\") {
        r"\\?\UNC\".encode_utf16().chain(wide[2..].iter().copied()).collect()
    } else {
        r"\\?\".encode_utf16().chain(wide.iter().copied()).collect()
    };

    // Verbatim paths are passed to the file system as is, so separators must be backslashes.
    for unit in &mut out {
        if *unit == u16::from(b'/') {
            *unit = u16::from(b'\\');
        }
    }
    out.push(0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;
    use std::fs;

    #[test]
    fn deletes_files_read_only_files_and_empty_directories() {
        let tmp = TestDir::new("win-delete");
        let file = tmp.0.join("plain.txt");
        let locked = tmp.0.join("read-only.txt");
        let dir = tmp.0.join("empty");
        fs::write(&file, b"x").unwrap();
        fs::write(&locked, b"x").unwrap();
        fs::create_dir(&dir).unwrap();
        let mut permissions = fs::metadata(&locked).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&locked, permissions).unwrap();

        delete(&file).unwrap();
        delete(&locked).unwrap();
        delete(&dir).unwrap();

        assert!(!file.exists());
        assert!(!locked.exists());
        assert!(!dir.exists());
    }

    #[test]
    fn missing_path_is_not_found() {
        let tmp = TestDir::new("win-delete-missing");
        let error = delete(&tmp.0.join("nope")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn non_empty_directory_is_refused() {
        let tmp = TestDir::new("win-delete-non-empty");
        let dir = tmp.0.join("full");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("a.txt"), b"x").unwrap();

        assert!(delete(&dir).is_err());
        assert!(dir.exists());
    }

    #[test]
    fn prefixes_absolute_paths_for_long_path_support() {
        let wide = to_wide_verbatim(Path::new(r"C:\Temp/a"));
        let text = String::from_utf16_lossy(&wide[..wide.len() - 1]);
        assert_eq!(text, r"\\?\C:\Temp\a");

        let unc = to_wide_verbatim(Path::new(r"\\server\share\x"));
        assert_eq!(String::from_utf16_lossy(&unc[..unc.len() - 1]), r"\\?\UNC\server\share\x");
    }
}
