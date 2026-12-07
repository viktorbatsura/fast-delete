//! Small explorer operations: rename and create folders.
//!
//! Renaming goes through the safety rules, so system folders and the user profile cannot be renamed.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::engine::safety::SafetyRules;

const DEFAULT_FOLDER_NAME: &str = "New folder";
/// Upper bound for "New folder (N)" attempts, so a broken folder can never loop forever.
const MAX_NAME_ATTEMPTS: u32 = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsOpError {
    InvalidName(&'static str),
    AlreadyExists(String),
    Protected(String),
    Io(String),
}

impl fmt::Display for FsOpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName(reason) => write!(f, "invalid name: {reason}"),
            Self::AlreadyExists(name) => write!(f, "an item named \"{name}\" already exists"),
            Self::Protected(reason) => write!(f, "{reason}"),
            Self::Io(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for FsOpError {}

impl From<io::Error> for FsOpError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

/// Windows file-name rules: https://learn.microsoft.com/windows/win32/fileio/naming-a-file
pub fn validate_name(name: &str) -> Result<(), FsOpError> {
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
        "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];

    if name.trim().is_empty() {
        return Err(FsOpError::InvalidName("the name is empty"));
    }
    if name == "." || name == ".." {
        return Err(FsOpError::InvalidName("\".\" and \"..\" are reserved"));
    }
    if name.chars().any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c)) {
        return Err(FsOpError::InvalidName(r#"it cannot contain < > : " / \ | ? *"#));
    }
    // Windows silently strips these, which would create a different name than the one typed.
    if name.ends_with(' ') || name.ends_with('.') {
        return Err(FsOpError::InvalidName("it cannot end with a space or a dot"));
    }
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_ascii_uppercase();
    if RESERVED.contains(&stem.as_str()) {
        return Err(FsOpError::InvalidName("this name is reserved by Windows"));
    }
    Ok(())
}

/// Renames a file or folder inside its own folder and returns the new path.
pub fn rename(rules: &SafetyRules, path: &Path, new_name: &str) -> Result<PathBuf, FsOpError> {
    validate_name(new_name)?;
    let source = rules
        .check_rules(path)
        .map_err(|e| FsOpError::Protected(e.to_string()))?;
    let parent = source
        .parent()
        .ok_or(FsOpError::Protected("a drive cannot be renamed".into()))?;
    let target = parent.join(new_name);

    // A case-only change ("readme" → "README") points at the same item and is allowed.
    let same_item = source.to_string_lossy().eq_ignore_ascii_case(&target.to_string_lossy());
    if !same_item && fs::symlink_metadata(&target).is_ok() {
        return Err(FsOpError::AlreadyExists(new_name.to_string()));
    }

    fs::rename(&source, &target)?;
    Ok(target)
}

/// Creates "New folder", or "New folder (2)", "(3)"… if the name is taken. Returns the new path.
pub fn create_folder(parent: &Path) -> Result<PathBuf, FsOpError> {
    for attempt in 1..=MAX_NAME_ATTEMPTS {
        let name = if attempt == 1 {
            DEFAULT_FOLDER_NAME.to_string()
        } else {
            format!("{DEFAULT_FOLDER_NAME} ({attempt})")
        };
        let path = parent.join(&name);
        // create_dir fails atomically if the name exists, so there is no check-then-create race.
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(FsOpError::Io("too many folders named \"New folder\"".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;

    fn no_rules() -> SafetyRules {
        SafetyRules::new(Vec::new(), Vec::new())
    }

    #[test]
    fn rejects_names_windows_does_not_allow() {
        for bad in ["", "  ", ".", "..", "a/b", r"a\b", "a:b", "a?", "name.", "name ", "CON", "con.txt", "LPT1.log"] {
            assert!(validate_name(bad).is_err(), "{bad:?} should be rejected");
        }
        for good in ["report.pdf", ".gitignore", "node_modules", "Конспект", "a b c", "CONTENT.md"] {
            assert!(validate_name(good).is_ok(), "{good:?} should be accepted");
        }
    }

    #[test]
    fn renames_and_refuses_to_overwrite() {
        let tmp = TestDir::new("fsops-rename");
        let a = tmp.0.join("a.txt");
        fs::write(&a, b"a").unwrap();
        fs::write(tmp.0.join("b.txt"), b"b").unwrap();

        assert_eq!(
            rename(&no_rules(), &a, "b.txt"),
            Err(FsOpError::AlreadyExists("b.txt".into()))
        );

        let renamed = rename(&no_rules(), &a, "c.txt").unwrap();
        assert!(renamed.ends_with("c.txt"));
        assert!(renamed.exists());
        assert!(!a.exists());
    }

    #[test]
    fn case_only_rename_is_allowed() {
        let tmp = TestDir::new("fsops-case");
        let file = tmp.0.join("readme.md");
        fs::write(&file, b"x").unwrap();

        let renamed = rename(&no_rules(), &file, "README.md").unwrap();
        let names: Vec<_> = fs::read_dir(&tmp.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(renamed.ends_with("README.md"));
        assert_eq!(names, ["README.md"]);
    }

    #[test]
    fn protected_locations_cannot_be_renamed() {
        let tmp = TestDir::new("fsops-protected");
        let folder = tmp.0.join("profile");
        fs::create_dir(&folder).unwrap();
        let rules = SafetyRules::new(Vec::new(), vec![folder.clone()]);

        assert!(matches!(rename(&rules, &folder, "other"), Err(FsOpError::Protected(_))));
        assert!(folder.exists());
    }

    #[test]
    fn creates_numbered_folders() {
        let tmp = TestDir::new("fsops-new-folder");
        let first = create_folder(&tmp.0).unwrap();
        let second = create_folder(&tmp.0).unwrap();
        assert!(first.ends_with("New folder"));
        assert!(second.ends_with("New folder (2)"));
        assert!(first.is_dir() && second.is_dir());
    }
}
