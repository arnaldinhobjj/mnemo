//! Which projects Mnemo knows: every one in its own `Projects` folder, and folders elsewhere
//! on the computer that the learner chose. Also remembers the project that was open, so the
//! app starts in it. Kept as `projects.json` in the settings folder.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::project::Project;

const FILE: &str = "projects.json";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectList {
    /// Project folders outside Mnemo's own `Projects` folder.
    #[serde(default)]
    pub folders: Vec<PathBuf>,
    /// The project open when the app was last used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<PathBuf>,
}

impl ProjectList {
    pub fn load(dir: &Path) -> ProjectList {
        crate::store::load_json(&dir.join(FILE))
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let tmp = dir.join(format!(".{FILE}.tmp"));
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, dir.join(FILE))
    }

    /// Remembers a project folder; one in `projects_dir` is found without this. Returns
    /// whether anything changed.
    pub fn add(&mut self, projects_dir: &Path, root: &Path) -> bool {
        let known = root.parent() == Some(projects_dir) || self.folders.iter().any(|f| f == root);
        if !known {
            self.folders.push(root.to_path_buf());
        }
        !known
    }

    /// Takes a folder off the list; nothing on disk is touched.
    pub fn forget(&mut self, root: &Path) {
        self.folders.retain(|f| f != root);
        if self.last.as_deref() == Some(root) {
            self.last = None;
        }
    }

    /// Every project that can be opened, by name, archived ones included.
    pub fn all(&self, projects_dir: &Path) -> Vec<Project> {
        let mut out = Project::list(projects_dir);
        for f in &self.folders {
            if !out.iter().any(|p| p.root == *f) {
                out.extend(Project::open(f).ok());
            }
        }
        out.sort_by_key(|p| p.meta.name.to_lowercase());
        out
    }

    /// Chosen folders that aren't there now: moved, renamed, or on a disk not plugged in.
    pub fn missing(&self) -> Vec<&PathBuf> {
        self.folders.iter().filter(|f| !f.is_dir()).collect()
    }
}

/// Why `root` can't be a project, if it can't: a whole disk, the home folder and the folder
/// Mnemo keeps its own things in are too much to be one.
pub fn unsuitable(root: &Path, home: Option<&Path>, projects_dir: &Path) -> Option<&'static str> {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let root = real(root);
    if root.parent().is_none() || home.is_some_and(|h| real(h).starts_with(&root)) {
        return Some("That folder holds everything on this computer. Choose a folder inside it.");
    }
    if real(projects_dir).starts_with(&root) {
        return Some("Mnemo keeps its own files there. Choose another folder.");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_mnemos_projects_and_chosen_folders() {
        let base = std::env::temp_dir().join(format!("mnemo-project-list-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let projects = base.join("Mnemo").join("Projects");
        let own = Project::create(&projects, "Zebra").unwrap();
        let other = base.join("Documents").join("Biology");
        std::fs::create_dir_all(&other).unwrap();
        Project::link(&other, "").unwrap();

        let mut list = ProjectList::default();
        assert!(
            !list.add(&projects, &own.root),
            "found without being listed"
        );
        assert!(list.add(&projects, &other));
        assert!(!list.add(&projects, &other), "once");
        list.last = Some(other.clone());
        let settings = base.join("Settings");
        list.save(&settings).unwrap();
        let mut list = ProjectList::load(&settings);
        let names = |l: &ProjectList| -> Vec<String> {
            l.all(&projects).into_iter().map(|p| p.meta.name).collect()
        };
        assert_eq!(names(&list), ["Biology", "Zebra"]);
        assert!(list.missing().is_empty());

        std::fs::rename(&other, base.join("Moved")).unwrap();
        assert_eq!(names(&list), ["Zebra"]);
        assert_eq!(list.missing(), [&other]);
        list.forget(&other);
        assert_eq!(list, ProjectList::default());

        let home = base.join("home");
        std::fs::create_dir_all(home.join("Study")).unwrap();
        let bad = |p: &Path| unsuitable(p, Some(&home), &projects).is_some();
        assert!(bad(Path::new("/")) && bad(&home) && bad(&base.join("Mnemo")));
        assert!(!bad(&home.join("Study")) && !bad(&own.root));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
