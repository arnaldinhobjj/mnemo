//! Where the Anthropic API key lives.
//!
//! Looked up in this order: the `ANTHROPIC_API_KEY` environment variable, then the key saved
//! from the app. On macOS a saved key goes in the login Keychain (service `Mnemo`, account
//! `anthropic`); on other systems in `<dir>/anthropic.key`, readable only by the user.

use std::path::{Path, PathBuf};

/// Where a key came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Environment,
    Saved,
}

pub struct KeyStore {
    /// Folder for the key file on systems without the macOS Keychain.
    dir: PathBuf,
}

impl KeyStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        KeyStore { dir: dir.into() }
    }

    /// The key to use, if there is one.
    pub fn get(&self) -> Option<(String, Source)> {
        if let Some(k) = std::env::var("ANTHROPIC_API_KEY")
            .ok()
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
        {
            return Some((k, Source::Environment));
        }
        self.load().map(|k| (k, Source::Saved))
    }

    pub fn save(&self, key: &str) -> Result<(), String> {
        let key = clean(key).ok_or("That doesn't look like an API key.")?;
        imp::save(&self.dir, &key)
    }

    pub fn forget(&self) -> Result<(), String> {
        imp::forget(&self.dir)
    }

    fn load(&self) -> Option<String> {
        imp::load(&self.dir).and_then(|k| clean(&k))
    }
}

/// Trims a pasted key; rejects empty text and anything with spaces or line breaks inside.
pub fn clean(key: &str) -> Option<String> {
    let k = key.trim();
    (!k.is_empty() && k.len() <= 512 && !k.chars().any(char::is_whitespace)).then(|| k.into())
}

/// "sk-ant-…a1b2": enough to recognise a key without showing it.
pub fn masked(key: &str) -> String {
    let tail: String = key
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let head: String = key.chars().take(7).collect();
    format!("{head}…{tail}")
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;

    fn entry() -> Result<keyring::Entry, String> {
        keyring::Entry::new("Mnemo", "anthropic").map_err(|e| e.to_string())
    }

    pub fn save(_: &Path, key: &str) -> Result<(), String> {
        entry()?.set_password(key).map_err(|e| e.to_string())
    }

    pub fn load(_: &Path) -> Option<String> {
        entry().ok()?.get_password().ok()
    }

    pub fn forget(_: &Path) -> Result<(), String> {
        match entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::*;

    fn file(dir: &Path) -> PathBuf {
        dir.join("anthropic.key")
    }

    pub fn save(dir: &Path, key: &str) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let path = file(dir);
        let tmp = path.with_extension("tmp");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        {
            use std::io::Write;
            let mut f = options.open(&tmp).map_err(|e| e.to_string())?;
            f.write_all(key.as_bytes()).map_err(|e| e.to_string())?;
        }
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
    }

    pub fn load(dir: &Path) -> Option<String> {
        std::fs::read_to_string(file(dir)).ok()
    }

    pub fn forget(dir: &Path) -> Result<(), String> {
        match std::fs::remove_file(file(dir)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_and_masks_keys() {
        assert_eq!(clean("  sk-ant-abc123\n").as_deref(), Some("sk-ant-abc123"));
        assert_eq!(clean("   "), None);
        assert_eq!(clean("two words"), None);
        assert_eq!(masked("sk-ant-api03-secretpart-a1b2"), "sk-ant-…a1b2");
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn saves_privately_and_forgets() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("mnemo-keys-{}", std::process::id()));
        let store = KeyStore::new(&dir);
        assert!(store.save("bad key").is_err());
        store.save(" sk-ant-test-1234 ").unwrap();
        assert_eq!(store.load().as_deref(), Some("sk-ant-test-1234"));
        let mode = std::fs::metadata(dir.join("anthropic.key"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        store.forget().unwrap();
        store.forget().unwrap();
        assert_eq!(store.load(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
