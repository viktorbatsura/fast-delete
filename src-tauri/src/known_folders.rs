//! "Quick access" locations: Desktop, Downloads, Documents and Pictures.
//!
//! They are resolved through Windows, because users often move them (for example into OneDrive),
//! so `%USERPROFILE%\Documents` is not reliable.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownFolder {
    pub name: &'static str,
    pub path: String,
}

#[cfg(windows)]
pub fn known_folders() -> Vec<KnownFolder> {
    use windows_sys::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Pictures,
    };

    [
        ("Desktop", &FOLDERID_Desktop),
        ("Downloads", &FOLDERID_Downloads),
        ("Documents", &FOLDERID_Documents),
        ("Pictures", &FOLDERID_Pictures),
    ]
    .into_iter()
    .filter_map(|(name, id)| win::known_folder_path(id).map(|path| KnownFolder { name, path }))
    .collect()
}

#[cfg(not(windows))]
pub fn known_folders() -> Vec<KnownFolder> {
    Vec::new()
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::SHGetKnownFolderPath;
    use windows_sys::core::GUID;

    pub fn known_folder_path(id: &GUID) -> Option<String> {
        let mut raw: *mut u16 = std::ptr::null_mut();
        // SAFETY: `id` points to a valid GUID; on return `raw` holds a NUL-terminated string
        // allocated by Windows, which must be freed with CoTaskMemFree even if the call failed.
        let result = unsafe { SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut raw) };

        let path = if result >= 0 && !raw.is_null() {
            // SAFETY: `raw` is a valid NUL-terminated UTF-16 string from Windows.
            let len = unsafe { (0..).take_while(|&i| *raw.add(i) != 0).count() };
            // SAFETY: the first `len` code units were just read successfully.
            let units = unsafe { std::slice::from_raw_parts(raw, len) };
            Some(String::from_utf16_lossy(units))
        } else {
            None
        };

        // SAFETY: `raw` was allocated by SHGetKnownFolderPath (or is null, which is allowed).
        unsafe { CoTaskMemFree(raw.cast()) };
        path
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn resolves_existing_user_folders() {
        let folders = known_folders();
        let names: Vec<_> = folders.iter().map(|f| f.name).collect();
        assert_eq!(names, ["Desktop", "Downloads", "Documents", "Pictures"]);
        assert!(folders.iter().all(|f| std::path::Path::new(&f.path).is_absolute()));
    }
}
