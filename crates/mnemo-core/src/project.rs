//! Projects (PLAN.md §5.6): a folder on disk that holds everything made while learning one
//! topic — notes, 3D models, media, sources. The app lists its files in the right-hand
//! Files sidebar and opens them on click.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Name of the metadata file at the root of every project folder.
pub const PROJECT_FILE: &str = "mnemo-project.json";
/// Folders created in every new project.
pub const DEFAULT_FOLDERS: [&str; 4] = ["notes", "models", "media", "sources"];
/// Mnemo's own 3D model format: an assembly spec saved as JSON (PLAN.md §8.1).
pub const ASSEMBLY_SUFFIX: &str = ".assembly.json";
/// Deepest folder level shown in the sidebar; deeper content is not listed.
const MAX_DEPTH: usize = 8;
/// Upper bound on listed entries, so a huge folder cannot stall the UI.
const MAX_ENTRIES: usize = 5_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub name: String,
    /// Seconds since the Unix epoch.
    pub created: u64,
    /// The tone Mnemo takes in this project (`character.rs`).
    #[serde(default, skip_serializing_if = "is_warm")]
    pub character: crate::character::Character,
    /// The speaking voice for this project, as the voice settings store it (such as
    /// `"male2"`); `None` uses the one chosen under Voice input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    /// Ties saved lessons to the project whatever it is called and wherever its folder
    /// moves. Empty in projects from before ids, until they are next opened.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// What the learner is working towards, in their words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    /// The learner's own instructions to Mnemo, for every lesson in this project.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub instructions: String,
    /// A folder of the learner's that they chose as a project: Mnemo reads only the files
    /// they pick in it. In a folder Mnemo made, everything in `sources/` is read.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub linked: bool,
    /// Files picked to be read, and files in `sources/` not to read: paths inside the
    /// project, with "/" between folders.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reads: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skips: Vec<String>,
    /// Put away: off the list of projects, with nothing deleted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
}

impl ProjectMeta {
    /// A new project of this name, made now.
    pub fn new(name: &str) -> ProjectMeta {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        ProjectMeta {
            name: name.trim().to_string(),
            created: now.as_secs(),
            id: format!("p{}", now.as_nanos()),
            ..ProjectMeta::unnamed()
        }
    }

    fn unnamed() -> ProjectMeta {
        ProjectMeta {
            name: String::new(),
            created: 0,
            character: Default::default(),
            voice: None,
            id: String::new(),
            about: String::new(),
            instructions: String::new(),
            linked: false,
            reads: Vec::new(),
            skips: Vec::new(),
            archived: false,
        }
    }

    /// What the tutor is told about the project: what the learner is working towards and
    /// their instructions. Empty when they wrote neither.
    pub fn context(&self) -> String {
        let mut out = String::new();
        if !self.about.trim().is_empty() {
            out.push_str(&format!(
                "What the learner is working towards in this project: {}\n",
                self.about.trim()
            ));
        }
        if !self.instructions.trim().is_empty() {
            out.push_str(&format!(
                "The learner's own instructions for every lesson in this project. Follow them \
for what to teach, the level, the examples, the language and the style. Your teaching rules \
still hold: keep checking understanding and keep the fenced blocks as they are, even when an \
instruction points the other way.\n<project_instructions>\n{}\n</project_instructions>\n",
                self.instructions.trim()
            ));
        }
        out
    }
}

/// Most characters of a project's instructions kept (they go with every question).
pub const MAX_INSTRUCTIONS: usize = 8_000;

fn is_warm(c: &crate::character::Character) -> bool {
    *c == crate::character::Character::Warm
}

#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub meta: ProjectMeta,
    pub root: PathBuf,
}

/// What the app can do with a file when it is opened from the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Model3d,
    Text,
    Image,
    Video,
    Audio,
    Pdf,
    Other,
}

impl FileKind {
    pub fn from_path(path: &Path) -> FileKind {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if name.ends_with(ASSEMBLY_SUFFIX) {
            return FileKind::Model3d;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        match ext.as_str() {
            "glb" | "gltf" => FileKind::Model3d,
            "md" | "txt" | "json" | "toml" | "yaml" | "yml" | "csv" | "rs" | "py" | "js" | "ts"
            | "html" | "css" | "wgsl" | "srt" | "vtt" => FileKind::Text,
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => FileKind::Image,
            "mp4" | "mov" | "webm" | "m4v" => FileKind::Video,
            "mp3" | "wav" | "m4a" | "ogg" | "flac" => FileKind::Audio,
            "pdf" => FileKind::Pdf,
            _ => FileKind::Other,
        }
    }

    /// Short glyph shown before the file name in the sidebar.
    pub fn icon(self) -> &'static str {
        match self {
            FileKind::Model3d => "◆",
            FileKind::Text => "≡",
            FileKind::Image => "▣",
            FileKind::Video => "▶",
            FileKind::Audio => "♪",
            FileKind::Pdf => "▤",
            FileKind::Other => "·",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Dir { children: Vec<FileNode> },
    File { kind: FileKind, size: u64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileNode {
    pub name: String,
    pub path: PathBuf,
    pub node: Node,
}

impl FileNode {
    pub fn is_dir(&self) -> bool {
        matches!(self.node, Node::Dir { .. })
    }
}

/// Turns a user-typed project name into a safe folder name.
pub fn folder_name(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches(|c: char| c == '-' || c == ' ' || c == '.');
    if cleaned.is_empty() {
        "Untitled project".into()
    } else {
        cleaned.chars().take(80).collect()
    }
}

impl Project {
    /// Creates a new project folder under `parent`. If the name is taken, " 2", " 3"… is
    /// appended rather than touching the existing project.
    pub fn create(parent: &Path, name: &str) -> io::Result<Project> {
        let base = folder_name(name);
        std::fs::create_dir_all(parent)?;
        let mut root = parent.join(&base);
        let mut n = 2;
        while root.exists() {
            root = parent.join(format!("{base} {n}"));
            n += 1;
        }
        std::fs::create_dir(&root)?;
        for folder in DEFAULT_FOLDERS {
            std::fs::create_dir(root.join(folder))?;
        }
        let meta = ProjectMeta::new(name);
        std::fs::write(
            root.join(PROJECT_FILE),
            serde_json::to_vec_pretty(&meta).map_err(io::Error::other)?,
        )?;
        std::fs::write(
            root.join("notes").join("README.md"),
            format!(
                "# {}\n\nThis is your project folder. Mnemo saves lesson notes, 3D models, \
                 videos and sources here. Anything you drop into this folder shows up in the \
                 Files sidebar.\n",
                meta.name
            ),
        )?;
        Ok(Project { meta, root })
    }

    /// Opens an existing folder. A folder without a project file still opens; it is named
    /// after the folder, so any directory can be browsed as a project.
    pub fn open(root: &Path) -> io::Result<Project> {
        if !root.is_dir() {
            return Err(io::Error::new(io::ErrorKind::NotFound, "not a folder"));
        }
        let meta = std::fs::read(root.join(PROJECT_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_else(|| ProjectMeta {
                name: folder_label(root),
                linked: true,
                ..ProjectMeta::unnamed()
            });
        Ok(Project {
            meta,
            root: root.to_path_buf(),
        })
    }

    /// Makes a project of a folder the learner already has. Only the project file is added
    /// to it; a folder that is a project already opens as it is.
    pub fn link(root: &Path, name: &str) -> io::Result<Project> {
        let mut project = Project::open(root)?;
        if root.join(PROJECT_FILE).is_file() {
            return Ok(project);
        }
        let label = folder_label(root);
        project.meta = ProjectMeta {
            linked: true,
            ..ProjectMeta::new(if name.trim().is_empty() { &label } else { name })
        };
        project.save()?;
        Ok(project)
    }

    /// `path` as it is written in `reads` and `skips`: inside the project, "/" between
    /// folders. `None` for a file somewhere else.
    pub fn inside(&self, path: &Path) -> Option<String> {
        let rel = path.strip_prefix(&self.root).ok()?;
        Some(rel.to_string_lossy().replace('\\', "/"))
    }

    /// Where `path` is in this project, when it is in it (links resolved, so a file chosen
    /// under another spelling of the same folder counts).
    pub fn local(&self, path: &Path) -> Option<PathBuf> {
        let root = self.root.canonicalize().ok()?;
        let real = path.canonicalize().ok()?;
        Some(self.root.join(real.strip_prefix(root).ok()?))
    }

    /// Whether Mnemo teaches from this file.
    pub fn reads(&self, path: &Path) -> bool {
        let Some(rel) = self.inside(path) else {
            return false;
        };
        let source = !self.meta.linked && rel.starts_with(&format!("{}/", crate::sources::FOLDER));
        self.meta.reads.contains(&rel) || (source && !self.meta.skips.contains(&rel))
    }

    /// Has Mnemo teach from a file in the project, or not. Only the project's settings
    /// change ([`Project::save`] keeps them), never the file.
    pub fn set_reads(&mut self, path: &Path, on: bool) {
        let Some(rel) = self.inside(path) else {
            return;
        };
        self.meta.reads.retain(|r| *r != rel);
        self.meta.skips.retain(|r| *r != rel);
        if self.reads(path) != on {
            if on {
                self.meta.reads.push(rel);
            } else {
                self.meta.skips.push(rel);
            }
        }
    }

    /// The files Mnemo teaches from, sorted: those in `sources/` and those picked elsewhere
    /// in the folder. One that is gone, or leads out of the folder, is left out.
    pub fn sources(&self) -> Vec<PathBuf> {
        let mut out = crate::sources::files(&self.root);
        for rel in &self.meta.reads {
            let path = self.root.join(rel);
            if path.is_file() && self.contains(&path) && !out.contains(&path) {
                out.push(path);
            }
        }
        out.retain(|p| self.reads(p));
        out.sort();
        out
    }

    /// Writes the project file again, after its settings changed.
    pub fn save(&self) -> io::Result<()> {
        std::fs::write(
            self.root.join(PROJECT_FILE),
            serde_json::to_vec_pretty(&self.meta).map_err(io::Error::other)?,
        )
    }

    /// Every project directly inside `dir` (folders holding a project file), sorted by
    /// name. A missing or unreadable `dir` gives an empty list.
    pub fn list(dir: &Path) -> Vec<Project> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut projects: Vec<Project> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join(PROJECT_FILE).is_file())
            .filter_map(|p| Project::open(&p).ok())
            .collect();
        projects.sort_by_key(|p| p.meta.name.to_lowercase());
        projects
    }

    /// The project's files: folders first, then files, each sorted by name. Hidden files
    /// and the project metadata file are left out.
    pub fn tree(&self) -> Vec<FileNode> {
        let mut budget = MAX_ENTRIES;
        list_dir(&self.root, 0, &mut budget)
    }

    /// True if `path` is inside this project (after resolving `..` and links), so files
    /// opened from the sidebar can never escape the project folder.
    pub fn contains(&self, path: &Path) -> bool {
        match (self.root.canonicalize(), path.canonicalize()) {
            (Ok(root), Ok(p)) => p.starts_with(root),
            _ => false,
        }
    }
}

fn list_dir(dir: &Path, depth: usize, budget: &mut usize) -> Vec<FileNode> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut nodes = Vec::new();
    for entry in entries.flatten() {
        if *budget == 0 {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || (depth == 0 && name == PROJECT_FILE) {
            continue;
        }
        // Do not follow symlinks: a link to `/` must not turn into a full-disk scan.
        let Ok(ft) = entry.file_type() else { continue };
        let path = entry.path();
        *budget -= 1;
        let node = if ft.is_dir() {
            Node::Dir {
                children: if depth + 1 < MAX_DEPTH {
                    list_dir(&path, depth + 1, budget)
                } else {
                    Vec::new()
                },
            }
        } else if ft.is_file() {
            Node::File {
                kind: FileKind::from_path(&path),
                size: entry.metadata().map(|m| m.len()).unwrap_or(0),
            }
        } else {
            continue;
        };
        nodes.push(FileNode { name, path, node });
    }
    nodes.sort_by(|a, b| {
        b.is_dir()
            .cmp(&a.is_dir())
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    nodes
}

/// Every file in `tree` Mnemo can read as a source, folders walked in order.
pub fn readable(tree: &[FileNode]) -> Vec<&FileNode> {
    let mut out = Vec::new();
    for node in tree {
        match &node.node {
            Node::Dir { children } => out.extend(readable(children)),
            Node::File { .. } if crate::sources::readable(&node.path) => out.push(node),
            Node::File { .. } => {}
        }
    }
    out
}

/// What a folder without a project file is called.
fn folder_label(root: &Path) -> String {
    root.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Project")
        .to_string()
}

/// Human-readable file size for the sidebar.
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mnemo-test-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn create_makes_folders_and_never_overwrites() {
        let parent = scratch("create");
        let a = Project::create(&parent, "How engines work").unwrap();
        let b = Project::create(&parent, "How engines work").unwrap();
        assert_ne!(a.root, b.root);
        assert!(b.root.ends_with("How engines work 2"));
        for f in DEFAULT_FOLDERS {
            assert!(a.root.join(f).is_dir());
        }
        let reopened = Project::open(&a.root).unwrap();
        assert_eq!(reopened.meta, a.meta);
        std::fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn tree_sorts_dirs_first_and_hides_internal_files() {
        let parent = scratch("tree");
        let p = Project::create(&parent, "Tree").unwrap();
        std::fs::write(p.root.join("models").join("engine.glb"), b"x").unwrap();
        std::fs::write(p.root.join(".hidden"), b"x").unwrap();
        std::fs::write(p.root.join("a.txt"), b"hello").unwrap();
        let tree = p.tree();
        let names: Vec<_> = tree.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["media", "models", "notes", "sources", "a.txt"]);
        let models = tree.iter().find(|n| n.name == "models").unwrap();
        let Node::Dir { children } = &models.node else {
            panic!("models is a dir")
        };
        assert_eq!(
            children[0].node,
            Node::File {
                kind: FileKind::Model3d,
                size: 1
            }
        );
        std::fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn names_are_sanitised_and_paths_contained() {
        assert_eq!(folder_name("../../etc/passwd"), "etc-passwd");
        assert_eq!(folder_name("   "), "Untitled project");
        let parent = scratch("contain");
        let p = Project::create(&parent, "C").unwrap();
        assert!(p.contains(&p.root.join("notes").join("README.md")));
        assert!(!p.contains(&p.root.join("..").join("..")));
        std::fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn lists_only_project_folders() {
        let parent = scratch("list");
        Project::create(&parent, "Zebra stripes").unwrap();
        Project::create(&parent, "atoms").unwrap();
        std::fs::create_dir(parent.join("not a project")).unwrap();
        let names: Vec<String> = Project::list(&parent)
            .into_iter()
            .map(|p| p.meta.name)
            .collect();
        assert_eq!(names, ["atoms", "Zebra stripes"]);
        assert!(Project::list(&parent.join("missing")).is_empty());
    }

    #[test]
    fn a_chosen_folder_becomes_a_project_and_only_picked_files_are_read() {
        let parent = scratch("link");
        let dir = parent.join("Biology A level");
        std::fs::create_dir_all(dir.join("sources")).unwrap();
        std::fs::write(dir.join("cells.md"), "Cells divide.").unwrap();
        std::fs::write(dir.join("sources").join("diary.txt"), "private").unwrap();
        let mut p = Project::link(&dir, " ").unwrap();
        assert_eq!(p.meta.name, "Biology A level");
        assert!(p.meta.linked && !p.meta.id.is_empty());
        assert!(!dir.join("notes").exists(), "nothing else is added");
        assert!(p.sources().is_empty(), "nothing is read until it is picked");
        p.set_reads(&dir.join("cells.md"), true);
        p.set_reads(&parent.join("elsewhere.md"), true);
        assert_eq!(p.sources(), [dir.join("cells.md")]);
        p.save().unwrap();
        let again = Project::link(&dir, "Another name").unwrap();
        assert_eq!(again, p, "a project already: opened as it is");
        p.set_reads(&dir.join("cells.md"), false);
        assert!(p.sources().is_empty());
        assert!(p.meta.reads.is_empty() && p.meta.skips.is_empty());
        // A path written into the project file by hand can't lead out of the folder.
        std::fs::write(parent.join("secret.md"), "x").unwrap();
        p.meta.reads.push("../secret.md".into());
        assert!(p.sources().is_empty());
        std::fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn a_project_of_mnemos_reads_its_sources_until_told_not_to() {
        let parent = scratch("reads");
        let mut p = Project::create(&parent, "Cams").unwrap();
        let file = p.root.join("sources").join("cams.md");
        std::fs::write(&file, "Half speed").unwrap();
        assert_eq!(p.sources(), std::slice::from_ref(&file));
        p.set_reads(&file, false);
        assert!(p.sources().is_empty() && file.exists());
        p.set_reads(&file, true);
        assert_eq!(p.sources(), std::slice::from_ref(&file));
        let tree = p.tree();
        let names: Vec<_> = readable(&tree).iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["README.md", "cams.md"]);
        std::fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn the_tutor_gets_the_aim_and_the_instructions() {
        let mut m = ProjectMeta::new("Spanish");
        assert_eq!(m.context(), "");
        m.about = "Pass the B1 exam in June".into();
        m.instructions = "Use football examples.".into();
        let c = m.context();
        assert!(c.contains("working towards in this project: Pass the B1 exam in June"));
        assert!(c.contains("<project_instructions>\nUse football examples.\n"));
        assert!(c.contains("Your teaching rules still hold"));
        // Projects from before these settings still open.
        let old: ProjectMeta = serde_json::from_str(r#"{"name":"Old","created":5}"#).unwrap();
        assert_eq!((old.name.as_str(), old.id.as_str()), ("Old", ""));
        assert!(!old.linked && !old.archived);
    }

    #[test]
    fn sizes_format() {
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(2048), "2.0 KB");
        assert_eq!(format_size(5 * 1024 * 1024), "5.0 MB");
    }
}
