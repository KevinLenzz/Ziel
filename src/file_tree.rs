//! On-demand file tree for the Files view.
//!
//! This is deliberately separate from [`crate::workspace_context`]: the latter
//! is a small, bounded AI prompt preview (rules + first N paths), while the
//! tree must show every sibling at each visited level. Reusing the bounded
//! index made a single large first directory exhaust the path budget and hide
//! all alphabetically later folders.
//!
//! The native scan lists all entries at a level before descending, so deep
//! recursion cannot starve the root's later siblings. Heavy tool/build
//! directories are skipped; symlinks are not followed.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// How a freshly opened Files tree starts. Only the two explicit states are
/// offered; the legacy `RootExpanded` value deserializes as fully collapsed so
/// old books keep loading after the option was removed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum FileTreeDefault {
    /// Every folder open.
    Expanded,
    /// Every folder closed, including the root folders.
    #[default]
    #[serde(alias = "RootExpanded")]
    Collapsed,
}

impl FileTreeDefault {
    /// Whether folders start open on a tree without explicit state.
    pub(crate) fn opens(self) -> bool {
        matches!(self, Self::Expanded)
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FileNode {
    pub(crate) name: String,
    /// Workspace-relative path using `/` separators; empty for the root.
    pub(crate) path: String,
    pub(crate) is_dir: bool,
    pub(crate) children: Vec<FileNode>,
}

/// Heavy tool, build and VCS directories that neither the Files tree nor the
/// native workspace tools should traverse. Keeping one list prevents glob/grep
/// from disagreeing with what the tree shows.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const EXCLUDED_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "__pycache__",
    "_build",
    "bower_components",
    "build",
    "coverage",
    "dist",
    "node_modules",
    "obj",
    "out",
    "target",
    "third_party",
    "third-party",
    "vendor",
    "venv",
    ".venv",
];

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub(crate) use native::scan;

#[cfg(target_arch = "wasm32")]
pub(crate) fn scan(_root: &Path) -> Result<FileNode, String> {
    Err("The browser cannot scan local workspace paths. Use the desktop app instead.".into())
}

#[cfg(not(any(
    target_arch = "wasm32",
    all(target_os = "linux", target_arch = "x86_64")
)))]
pub(crate) fn scan(_root: &Path) -> Result<FileNode, String> {
    Err("Local workspace scanning is only supported on the Linux x86-64 desktop app.".into())
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod native {
    use super::{EXCLUDED_DIRS, FileNode, Path};
    use std::fs;

    /// Generous cap for a UI tree. Entries at one level are all collected
    /// before recursion, so the root's folders remain visible even if a child
    /// subtree reaches the cap.
    const MAX_ENTRIES: usize = 50_000;
    const MAX_LEVEL_ENTRIES: usize = 20_000;
    const MAX_DEPTH: usize = 64;

    pub(crate) fn scan(root: &Path) -> Result<FileNode, String> {
        scan_with_budget(root, MAX_ENTRIES)
    }

    fn scan_with_budget(root: &Path, max_entries: usize) -> Result<FileNode, String> {
        let mut budget = max_entries;
        let mut tree = FileNode {
            is_dir: true,
            ..Default::default()
        };
        fill(root, "", 0, &mut budget, &mut tree)?;
        Ok(tree)
    }

    fn fill(
        directory: &Path,
        prefix: &str,
        depth: usize,
        budget: &mut usize,
        node: &mut FileNode,
    ) -> Result<(), String> {
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            // A child that cannot be read stays as an empty directory instead
            // of failing or hiding its siblings.
            Err(_) if depth > 0 => return Ok(()),
            Err(error) => {
                return Err(format!("无法读取 {}：{error}", directory.display()));
            }
        };
        let mut items = Vec::new();
        for entry in entries {
            if items.len() >= MAX_LEVEL_ENTRIES {
                break;
            }
            let Ok(entry) = entry else {
                continue;
            };
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            // Never follow descendant symlinks: they can escape the workspace
            // or form cycles.
            if kind.is_symlink() {
                continue;
            }
            let is_dir = kind.is_dir();
            if is_dir
                && EXCLUDED_DIRS
                    .iter()
                    .any(|dir| name.eq_ignore_ascii_case(dir))
            {
                continue;
            }
            if !is_dir && !kind.is_file() {
                continue;
            }
            // The global budget limits recursion, not sibling visibility: a
            // huge first directory must not hide the next root folder.
            *budget = budget.saturating_sub(1);
            items.push((name, entry.path(), is_dir));
        }
        // All siblings are known before descending. Directories first, then
        // files, each alphabetically and case-insensitively.
        items.sort_by(|a, b| {
            b.2.cmp(&a.2)
                .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
                .then_with(|| a.0.cmp(&b.0))
        });
        for (name, absolute, is_dir) in items {
            let relative = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            let mut child = FileNode {
                name,
                path: relative.clone(),
                is_dir,
                children: Vec::new(),
            };
            if is_dir && depth + 1 < MAX_DEPTH && *budget > 0 {
                let _ = fill(&absolute, &relative, depth + 1, budget, &mut child);
            }
            node.children.push(child);
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::file_tree::FileTreeDefault;
        use std::{
            fs,
            sync::atomic::{AtomicU64, Ordering},
        };

        struct Sandbox(std::path::PathBuf);

        impl Sandbox {
            fn new() -> Self {
                static NEXT: AtomicU64 = AtomicU64::new(0);
                let tmp = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp");
                fs::create_dir_all(&tmp).unwrap();
                loop {
                    let pid = std::process::id();
                    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
                    let path = tmp.join(format!("file-tree-test-{pid}-{serial}"));
                    match fs::create_dir(&path) {
                        Ok(()) => return Self(path),
                        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                        Err(error) => panic!("create sandbox: {error}"),
                    }
                }
            }
        }

        impl Drop for Sandbox {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        fn names(node: &FileNode) -> Vec<(String, bool)> {
            node.children
                .iter()
                .map(|child| (child.name.clone(), child.is_dir))
                .collect()
        }

        #[test]
        fn default_openness_covers_all_and_collapsed() {
            assert!(FileTreeDefault::Expanded.opens());
            assert!(!FileTreeDefault::Collapsed.opens());
            // Books written before the root-level option was removed still load
            // and fall back to the safe fully-collapsed default.
            assert_eq!(
                serde_json::from_str::<FileTreeDefault>("\"RootExpanded\"").unwrap(),
                FileTreeDefault::Collapsed
            );
            assert_eq!(
                serde_json::from_str::<FileTreeDefault>("\"Expanded\"").unwrap(),
                FileTreeDefault::Expanded
            );
        }

        #[test]
        fn lists_all_root_siblings_before_descending() {
            let sandbox = Sandbox::new();
            fs::create_dir(sandbox.0.join("a")).unwrap();
            fs::create_dir(sandbox.0.join("b")).unwrap();
            fs::create_dir(sandbox.0.join("empty")).unwrap();
            fs::write(sandbox.0.join("a/one.rs"), "1").unwrap();
            fs::write(sandbox.0.join("a/two.rs"), "2").unwrap();
            fs::write(sandbox.0.join("b/three.rs"), "3").unwrap();
            fs::write(sandbox.0.join("z.txt"), "z").unwrap();
            fs::write(sandbox.0.join(".hidden"), "h").unwrap();

            // The old bounded depth-first scan could spend its whole budget in
            // `a` and never list `b`; all root siblings must survive a tiny cap.
            let tree = scan_with_budget(&sandbox.0, 4).expect("scan");
            let root = names(&tree);
            assert!(root.contains(&("a".into(), true)));
            assert!(root.contains(&("b".into(), true)));
            assert!(root.contains(&("empty".into(), true)));
            assert!(root.contains(&(".hidden".into(), false)));
            assert_eq!(
                root.iter()
                    .take(3)
                    .map(|(name, _)| name.as_str())
                    .collect::<Vec<_>>(),
                ["a", "b", "empty"],
                "directories sort before files"
            );
            assert!(
                tree.children
                    .iter()
                    .find(|child| child.name == "empty")
                    .is_some_and(|child| child.children.is_empty())
            );
        }

        #[test]
        fn keeps_nested_files_and_skips_heavy_directories() {
            let sandbox = Sandbox::new();
            fs::create_dir_all(sandbox.0.join("src/deep")).unwrap();
            fs::create_dir_all(sandbox.0.join("target/debug")).unwrap();
            fs::write(sandbox.0.join("src/main.rs"), "fn main() {}").unwrap();
            fs::write(sandbox.0.join("src/deep/mod.rs"), "").unwrap();
            fs::write(sandbox.0.join("target/debug/out"), "").unwrap();

            let tree = scan(&sandbox.0).expect("scan");
            let root = names(&tree);
            assert!(root.iter().any(|(name, is_dir)| name == "src" && *is_dir));
            assert!(!root.iter().any(|(name, _)| name == "target"));
            let src = tree
                .children
                .iter()
                .find(|child| child.name == "src")
                .expect("src is listed");
            assert!(
                src.children
                    .iter()
                    .any(|child| child.name == "main.rs" && !child.is_dir)
            );
            assert!(
                src.children
                    .iter()
                    .any(|child| child.name == "deep" && child.is_dir)
            );
        }
    }
}
