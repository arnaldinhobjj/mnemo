//! Loading the learner's JSON files safely. A file that exists but can't be read (cut
//! short, edited by hand, written by a newer version) is kept as a backup next to it
//! before the empty default is used, because the next save would otherwise replace it
//! and lose everything the learner had built up.

use serde::de::DeserializeOwned;
use std::cell::RefCell;
use std::path::{Path, PathBuf};

thread_local! {
    static UNREADABLE: RefCell<Vec<Unreadable>> = const { RefCell::new(Vec::new()) };
}

/// A file that couldn't be read, so what it held starts empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable {
    pub path: PathBuf,
    /// Where the unreadable file is kept, when that worked.
    pub kept: Option<PathBuf>,
}

/// The files [`load_json`] couldn't read on this thread since the last call, for the app to
/// tell the learner about: otherwise their work just looks gone.
pub fn take_unreadable() -> Vec<Unreadable> {
    UNREADABLE.with(|u| u.take())
}

/// Reads `path` as JSON. Missing: the default. Unreadable: the default, after copying the
/// file to a backup (see [`backup_path`]).
pub fn load_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(text) = std::fs::read_to_string(path) else {
        if path.exists() {
            keep_backup(path);
        }
        return T::default();
    };
    match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(e) => {
            eprintln!("mnemo: could not read {}: {e}", path.display());
            keep_backup(path);
            T::default()
        }
    }
}

/// Where an unreadable file is kept: `name.unreadable-<seconds>.json` beside it.
pub fn backup_path(path: &Path, now: u64) -> PathBuf {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    path.with_file_name(format!("{stem}.unreadable-{now}.json"))
}

fn keep_backup(path: &Path) {
    let to = backup_path(path, crate::chat_store::now_secs());
    // Moved aside when it can't be copied (no permission to read it).
    let kept = std::fs::copy(path, &to)
        .map(|_| ())
        .or_else(|_| std::fs::rename(path, &to));
    match &kept {
        Ok(()) => eprintln!("mnemo: kept the unreadable file as {}", to.display()),
        Err(e) => eprintln!("mnemo: could not back up {}: {e}", path.display()),
    }
    UNREADABLE.with(|u| {
        u.borrow_mut().push(Unreadable {
            path: path.to_path_buf(),
            kept: kept.is_ok().then_some(to),
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize, Default, Debug, PartialEq)]
    struct Thing {
        n: u32,
    }

    #[test]
    fn keeps_an_unreadable_file() {
        let dir = std::env::temp_dir().join(format!("mnemo-store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("thing.json");
        assert_eq!(load_json::<Thing>(&path), Thing::default(), "missing");
        std::fs::write(&path, r#"{"n": 4}"#).unwrap();
        assert_eq!(load_json::<Thing>(&path), Thing { n: 4 });
        std::fs::write(&path, r#"{"n": "#).unwrap();
        assert_eq!(load_json::<Thing>(&path), Thing::default());
        let backups: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".unreadable-"))
            .collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(
            std::fs::read_to_string(backups[0].path()).unwrap(),
            r#"{"n": "#
        );
        assert_eq!(
            take_unreadable(),
            [Unreadable {
                path: path.clone(),
                kept: Some(backups[0].path())
            }]
        );
        assert!(take_unreadable().is_empty(), "told once");
        assert!(backup_path(&path, 7).ends_with("thing.unreadable-7.json"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
