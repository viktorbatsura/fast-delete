//! Lazy folder listing for the explorer: one level at a time, without calculating folder sizes.
//!
//! On Windows the size, dates and attributes of every entry come with the directory listing itself,
//! so showing them costs no extra system calls.

use std::fs;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::engine::fs_ext::is_dir_link;

/// The legacy folder list stops here; the rest is reported as a count.
pub const MAX_DIRS: usize = 5000;
/// The UI virtualizes the list, but sending millions of entries over IPC is still too slow.
pub const MAX_ENTRIES: usize = 50_000;
pub const MAX_SUGGESTIONS: usize = 20;

/// One file or folder of a listing.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryInfo {
    pub name: String,
    pub path: String,
    /// Folders and links to folders (junctions, directory symlinks).
    pub is_dir: bool,
    pub is_link: bool,
    pub is_hidden: bool,
    /// Bytes for files; folders are not measured while listing.
    pub size: u64,
    /// Milliseconds since the Unix epoch.
    pub modified_ms: Option<u64>,
    pub created_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirEntryInfo {
    pub name: String,
    pub path: String,
    /// Junction or directory symbolic link.
    pub is_link: bool,
    pub is_hidden: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirListing {
    pub path: String,
    pub parent: Option<String>,
    /// Files and folders, folders first, then by name. The UI may re-sort.
    pub entries: Vec<EntryInfo>,
    /// Entries beyond `MAX_ENTRIES` that were not returned.
    pub more_entries: usize,
    /// Legacy folder-only view used by the current navigator.
    pub dirs: Vec<DirEntryInfo>,
    /// Folders beyond `MAX_DIRS` that were not returned.
    pub more_dirs: usize,
    /// Files directly in this folder (not recursive). Free to count while listing.
    pub file_count: u64,
    pub file_bytes: u64,
}

pub fn list_dir(path: &Path) -> io::Result<DirListing> {
    let path = std::path::absolute(path)?;

    let mut entries = Vec::new();
    let mut file_count = 0;
    let mut file_bytes = 0;

    // Unreadable entries are skipped: the explorer shows what it can.
    for entry in fs::read_dir(&path)?.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let metadata = entry.metadata().ok();
        let is_dir = file_type.is_dir() || is_dir_link(&file_type);
        let size = if is_dir { 0 } else { metadata.as_ref().map_or(0, |m| m.len()) };

        if !is_dir {
            file_count += 1;
            file_bytes += size;
        }

        entries.push(EntryInfo {
            name: entry.file_name().to_string_lossy().into_owned(),
            path: entry.path().to_string_lossy().into_owned(),
            is_dir,
            is_link: file_type.is_symlink(),
            is_hidden: metadata.as_ref().is_some_and(is_hidden),
            size,
            modified_ms: metadata.as_ref().and_then(|m| unix_ms(m.modified())),
            created_ms: metadata.as_ref().and_then(|m| unix_ms(m.created())),
        });
    }

    entries.sort_by_cached_key(|e| (!e.is_dir, e.name.to_lowercase()));
    let more_entries = entries.len().saturating_sub(MAX_ENTRIES);
    entries.truncate(MAX_ENTRIES);

    let mut dirs: Vec<DirEntryInfo> = entries
        .iter()
        .filter(|e| e.is_dir)
        .map(|e| DirEntryInfo {
            name: e.name.clone(),
            path: e.path.clone(),
            is_link: e.is_link,
            is_hidden: e.is_hidden,
        })
        .collect();
    let more_dirs = dirs.len().saturating_sub(MAX_DIRS);
    dirs.truncate(MAX_DIRS);

    Ok(DirListing {
        parent: path.parent().map(|p| p.to_string_lossy().into_owned()),
        path: path.to_string_lossy().into_owned(),
        entries,
        more_entries,
        dirs,
        more_dirs,
        file_count,
        file_bytes,
    })
}

fn unix_ms(time: io::Result<SystemTime>) -> Option<u64> {
    let elapsed = time.ok()?.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(elapsed.as_millis()).ok()
}

/// Folder suggestions for the path input: `C:\Us` → `C:\Users`, `C:\Users\` → its subfolders.
pub fn suggest(input: &str) -> Vec<String> {
    let input = input.replace('/', "\\");
    let (folder, prefix) = match input.rfind('\\') {
        Some(index) => (&input[..=index], &input[index + 1..]),
        None => return Vec::new(),
    };

    let Ok(listing) = list_dir(Path::new(folder)) else {
        return Vec::new();
    };

    let prefix = prefix.to_lowercase();
    listing
        .dirs
        .into_iter()
        .filter(|dir| dir.name.to_lowercase().starts_with(&prefix))
        .take(MAX_SUGGESTIONS)
        .map(|dir| dir.path)
        .collect()
}

#[cfg(windows)]
fn is_hidden(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;

    metadata.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0
}

#[cfg(not(windows))]
fn is_hidden(_metadata: &fs::Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;

    fn sample(tmp: &TestDir) {
        for name in ["beta", "Alpha", "gamma"] {
            fs::create_dir(tmp.0.join(name)).unwrap();
        }
        fs::write(tmp.0.join("a.txt"), b"12345").unwrap();
        fs::write(tmp.0.join("b.txt"), b"123").unwrap();
    }

    #[test]
    fn lists_folders_sorted_and_counts_files() {
        let tmp = TestDir::new("nav-list");
        sample(&tmp);

        let listing = list_dir(&tmp.0).unwrap();
        let names: Vec<_> = listing.dirs.iter().map(|d| d.name.as_str()).collect();

        assert_eq!(names, ["Alpha", "beta", "gamma"]);
        assert_eq!(listing.file_count, 2);
        assert_eq!(listing.file_bytes, 8);
        assert_eq!(listing.more_dirs, 0);
        assert!(listing.parent.is_some());
    }

    #[test]
    fn lists_files_with_sizes_and_dates_after_folders() {
        let tmp = TestDir::new("nav-entries");
        sample(&tmp);

        let listing = list_dir(&tmp.0).unwrap();
        let names: Vec<_> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "beta", "gamma", "a.txt", "b.txt"]);

        let file = &listing.entries[3];
        assert!(!file.is_dir);
        assert_eq!(file.size, 5);
        assert!(file.modified_ms.is_some());
        assert!(listing.entries[0].is_dir);
        assert_eq!(listing.entries[0].size, 0);
        assert_eq!(listing.more_entries, 0);
    }

    #[test]
    fn missing_folder_is_an_error() {
        let tmp = TestDir::new("nav-missing");
        assert!(list_dir(&tmp.0.join("nope")).is_err());
    }

    #[test]
    fn suggests_matching_subfolders() {
        let tmp = TestDir::new("nav-suggest");
        sample(&tmp);
        let base = tmp.0.to_string_lossy().into_owned();

        let by_prefix = suggest(&format!("{base}\\g"));
        assert_eq!(by_prefix.len(), 1);
        assert!(by_prefix[0].ends_with("gamma"));

        let all = suggest(&format!("{base}\\"));
        assert_eq!(all.len(), 3);

        assert!(suggest("no-separator").is_empty());
    }
}
