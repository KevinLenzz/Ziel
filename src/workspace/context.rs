use std::path::Path;

/// A bounded local preview. Both fields are untrusted workspace data, not instructions.
#[derive(Debug)]
pub(crate) struct WorkspaceContext {
    pub rules: String,
    pub paths: Vec<String>,
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub(crate) use native::scan;

#[cfg(target_arch = "wasm32")]
pub(crate) fn scan(_root: &Path) -> Result<WorkspaceContext, String> {
    Err("The browser cannot scan local workspace paths. Use the desktop app instead.".into())
}

#[cfg(not(any(
    target_arch = "wasm32",
    all(target_os = "linux", target_arch = "x86_64")
)))]
pub(crate) fn scan(_root: &Path) -> Result<WorkspaceContext, String> {
    Err("Local workspace scanning is only supported on the Linux x86-64 desktop app.".into())
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod native {
    use super::{Path, WorkspaceContext};
    use std::{
        fmt::Display,
        fs::{self, File},
        io::{self, Read},
        os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
        path::PathBuf,
    };

    const MAX_RULE_BYTES: usize = 16 * 1024;
    const MAX_INDEX_BYTES: usize = 32 * 1024;
    const MAX_PATHS: usize = 256;
    const MAX_ENTRIES: usize = 4096;
    const MAX_DEPTH: usize = 8;
    const RULES_FILE: &str = "AGENTS.md";
    const EXCLUDED_DIRS: &[&str] = &[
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
    ];

    // Linux x86-64 open(2) flags. O_PATH lets us check a candidate's type without opening it for I/O.
    const O_DIRECTORY: i32 = 0o200000;
    const O_NOFOLLOW: i32 = 0o400000;
    const O_PATH: i32 = 0o10000000;

    /// Reads only the root rules file and collects sorted, workspace-relative file names.
    /// The explicitly chosen root may be a symlink; descendants are never followed through one.
    pub(crate) fn scan(root: &Path) -> Result<WorkspaceContext, String> {
        if !root.is_absolute() {
            return Err(format!(
                "Workspace root must be absolute: {}",
                root.display()
            ));
        }
        let directory = open_handle(root, O_DIRECTORY)
            .map_err(|error| failure("open workspace directory", root, error))?;
        let rules = load_rules(root, &directory)?;
        let mut index = Index {
            root,
            paths: Vec::new(),
            remaining_entries: MAX_ENTRIES,
            remaining_bytes: MAX_INDEX_BYTES,
        };
        index.visit(&directory, "", 0)?;
        index.paths.sort_unstable();
        Ok(WorkspaceContext {
            rules,
            paths: index.paths,
        })
    }

    fn open_handle(path: &Path, flags: i32) -> io::Result<File> {
        File::options()
            .read(true)
            .custom_flags(O_PATH | flags)
            .open(path)
    }

    // Callers keep the handle alive while using its procfs path. This pins each parent directory
    // and, with O_NOFOLLOW on the child, prevents symlink swaps from redirecting traversal.
    fn handle_path(handle: &File) -> PathBuf {
        Path::new("/proc/self/fd").join(handle.as_raw_fd().to_string())
    }

    fn failure(action: &str, path: &Path, error: impl Display) -> String {
        format!("Could not {action} at {}: {error}", path.display())
    }

    fn load_rules(root: &Path, directory: &File) -> Result<String, String> {
        let path = root.join(RULES_FILE);
        let candidate = match open_handle(&handle_path(directory).join(RULES_FILE), O_NOFOLLOW) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
            Err(error) => return Err(failure("inspect workspace rules", &path, error)),
        };
        let metadata = candidate
            .metadata()
            .map_err(|error| failure("inspect workspace rules", &path, error))?;
        if !metadata.is_file() {
            return Ok(String::new());
        }

        let mut bytes = Vec::new();
        // One extra byte distinguishes a truncated multibyte character from malformed UTF-8 at EOF.
        File::open(handle_path(&candidate))
            .and_then(|file| {
                file.take((MAX_RULE_BYTES + 1) as u64)
                    .read_to_end(&mut bytes)
            })
            .map_err(|error| failure("read workspace rules", &path, error))?;
        let text = match str::from_utf8(&bytes[..bytes.len().min(MAX_RULE_BYTES)]) {
            Err(error) if bytes.len() > MAX_RULE_BYTES && error.error_len().is_none() => {
                str::from_utf8(&bytes[..error.valid_up_to()])
            }
            result => result,
        };
        text.map(str::to_owned)
            .map_err(|error| failure("decode workspace rules as UTF-8", &path, error))
    }

    struct Index<'a> {
        root: &'a Path,
        paths: Vec<String>,
        remaining_entries: usize,
        remaining_bytes: usize,
    }

    impl Index<'_> {
        fn visit(&mut self, directory: &File, parent: &str, depth: usize) -> Result<(), String> {
            let mut entries = fs::read_dir(handle_path(directory)).map_err(|error| {
                failure("list workspace directory", &self.root.join(parent), error)
            })?;
            while self.remaining_entries > 0
                && self.paths.len() < MAX_PATHS
                && self.remaining_bytes > 0
            {
                let Some(entry) = entries.next() else {
                    break;
                };
                // Even ignored entries consume the shared budget.
                self.remaining_entries -= 1;
                let entry = entry.map_err(|error| {
                    failure("list workspace directory", &self.root.join(parent), error)
                })?;
                // Skip names the string index cannot represent faithfully, or which can break a line-based preview.
                let Ok(name) = entry.file_name().into_string() else {
                    continue;
                };
                if name.starts_with('.')
                    || name.chars().any(char::is_control)
                    || name.split('.').any(|part| part.eq_ignore_ascii_case("env"))
                {
                    continue;
                }

                let kind = entry.file_type().map_err(|error| {
                    failure(
                        "inspect workspace entry",
                        &self.root.join(parent).join(&name),
                        error,
                    )
                })?;
                let descend = kind.is_dir()
                    && depth < MAX_DEPTH
                    && self.remaining_entries > 0
                    && !EXCLUDED_DIRS
                        .iter()
                        .any(|dir| name.eq_ignore_ascii_case(dir));
                if !kind.is_file() && !descend {
                    continue;
                }
                let relative = if parent.is_empty() {
                    name
                } else {
                    format!("{parent}/{name}")
                };
                if descend {
                    let child =
                        open_handle(&entry.path(), O_DIRECTORY | O_NOFOLLOW).map_err(|error| {
                            failure(
                                "open workspace directory",
                                &self.root.join(&relative),
                                error,
                            )
                        })?;
                    self.visit(&child, &relative, depth + 1)?;
                } else {
                    let cost = relative.len() + 1; // Include a separator for a line-based index.
                    if cost <= self.remaining_bytes {
                        self.remaining_bytes -= cost;
                        self.paths.push(relative);
                    }
                }
            }
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::{
            os::unix::fs::symlink,
            sync::atomic::{AtomicU64, Ordering},
        };

        struct Sandbox(PathBuf);

        impl Sandbox {
            fn new() -> Self {
                static NEXT: AtomicU64 = AtomicU64::new(0);
                let tmp = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp");
                fs::create_dir_all(&tmp).unwrap();
                loop {
                    let pid = std::process::id();
                    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
                    let path = tmp.join(format!("workspace-context-test-{pid}-{serial}"));
                    match fs::create_dir(&path) {
                        Ok(()) => return Self(path),
                        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                        Err(error) => panic!("Cannot create {}: {error}", path.display()),
                    }
                }
            }

            fn write(&self, name: impl AsRef<Path>, contents: impl AsRef<[u8]>) {
                let path = self.0.join(name);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, contents).unwrap();
            }
        }

        impl Drop for Sandbox {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        #[test]
        fn reads_only_root_rules_and_indexes_visible_relative_files() {
            let workspace = Sandbox::new();
            workspace.write(RULES_FILE, "root rules");
            workspace.write("src/AGENTS.md", "nested rules");
            workspace.write("src/模块.rs", "not read");
            workspace.write("build.rs", "not executed");
            for ignored in [
                ".git/config",
                "src/.private/file.txt",
                ".hidden",
                ".env.production",
                "config.env.local",
                "ENV",
                "bad\nname.txt",
                "src/target/generated.rs",
                "build/generated.js",
                "dist/bundle.js",
                "node_modules/library/index.js",
                "nested/Vendor/library.rs",
            ] {
                workspace.write(ignored, "ignored");
            }

            let context = scan(&workspace.0).unwrap();
            assert_eq!(context.rules, "root rules");
            assert_eq!(
                context.paths,
                ["AGENTS.md", "build.rs", "src/AGENTS.md", "src/模块.rs"]
            );
        }

        #[test]
        fn refuses_to_follow_descendant_symlinks() {
            let workspace = Sandbox::new();
            let outside = Sandbox::new();
            outside.write("secret.txt", "never read");
            workspace.write("visible.txt", "visible");
            symlink(outside.0.join("secret.txt"), workspace.0.join(RULES_FILE)).unwrap();
            symlink(outside.0.join("secret.txt"), workspace.0.join("linked.txt")).unwrap();
            symlink(&outside.0, workspace.0.join("linked-dir")).unwrap();
            symlink(&workspace.0, workspace.0.join("cycle")).unwrap();

            let context = scan(&workspace.0).unwrap();
            assert!(context.rules.is_empty());
            assert_eq!(context.paths, ["visible.txt"]);
        }

        #[test]
        fn reads_from_the_open_directory_even_if_its_path_is_replaced() {
            let workspace = Sandbox::new();
            let outside = Sandbox::new();
            workspace.write("chosen/AGENTS.md", "original rules");
            outside.write(RULES_FILE, "outside rules");
            let chosen = workspace.0.join("chosen");
            let directory = open_handle(&chosen, O_DIRECTORY).unwrap();
            fs::rename(&chosen, workspace.0.join("renamed")).unwrap();
            symlink(&outside.0, &chosen).unwrap();

            assert_eq!(load_rules(&chosen, &directory).unwrap(), "original rules");
            assert!(open_handle(&chosen, O_DIRECTORY | O_NOFOLLOW).is_err());
        }

        #[test]
        fn truncates_rules_without_splitting_a_utf8_character() {
            let workspace = Sandbox::new();
            let prefix = "a".repeat(MAX_RULE_BYTES - 1);
            workspace.write(RULES_FILE, format!("{prefix}界more"));
            assert_eq!(scan(&workspace.0).unwrap().rules, prefix);
        }

        #[test]
        fn reports_bad_roots_and_invalid_utf8() {
            let workspace = Sandbox::new();
            assert!(
                scan(Path::new("relative"))
                    .unwrap_err()
                    .contains("absolute")
            );
            assert!(
                scan(&workspace.0.join("missing"))
                    .unwrap_err()
                    .contains("missing")
            );
            workspace.write(RULES_FILE, [0xf0]);
            let error = scan(&workspace.0).unwrap_err();
            assert!(error.contains(RULES_FILE) && error.contains("UTF-8"));
            assert!(
                scan(&workspace.0.join(RULES_FILE))
                    .unwrap_err()
                    .contains("directory")
            );
        }

        #[test]
        fn limits_depth_and_counts_ignored_entries_across_directories() {
            let workspace = Sandbox::new();
            let nested = "dir/".repeat(MAX_DEPTH);
            let visible = format!("{nested}visible.txt");
            workspace.write(&visible, "");
            workspace.write(format!("{nested}dir/too-deep.txt"), "");
            assert_eq!(scan(&workspace.0).unwrap().paths, [visible]);

            let workspace = Sandbox::new();
            for number in 0..4 {
                workspace.write(format!("src/.ignored-{number}"), "");
            }
            let mut index = Index {
                root: &workspace.0,
                paths: Vec::new(),
                remaining_entries: 3,
                remaining_bytes: MAX_INDEX_BYTES,
            };
            let directory = open_handle(&workspace.0, O_DIRECTORY).unwrap();
            index.visit(&directory, "", 0).unwrap();
            assert_eq!(index.remaining_entries, 0);
            assert!(index.paths.is_empty());
        }

        #[test]
        fn bounds_the_number_and_total_size_of_paths() {
            let workspace = Sandbox::new();
            for number in 0..=MAX_PATHS {
                workspace.write(format!("file-{number}.txt"), "");
            }
            assert_eq!(scan(&workspace.0).unwrap().paths.len(), MAX_PATHS);

            let workspace = Sandbox::new();
            let padding = "a".repeat(180);
            for number in 0..MAX_PATHS {
                workspace.write(format!("{padding}-{number:03}.txt"), "");
            }
            let context = scan(&workspace.0).unwrap();
            assert_eq!(context.paths.len(), MAX_INDEX_BYTES / (padding.len() + 9));
        }
    }
}

#[cfg(all(test, target_arch = "wasm32"))]
mod web_tests {
    use super::*;

    #[wasm_bindgen_test::wasm_bindgen_test]
    fn browser_cannot_scan_a_local_workspace() {
        let error = scan(Path::new("/workspace")).unwrap_err();
        assert!(error.contains("browser") && error.contains("desktop"));
    }
}
