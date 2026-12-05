use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub(crate) struct Worktree {
    pub(crate) path: PathBuf,
    pub(crate) branch: String,
    id: u64,
    root: PathBuf,
    destination_ref: String,
    registration: String,
}

/// Whether this platform can use local Git. This does not check the workspace or Git installation.
pub(crate) const fn available() -> bool {
    !cfg!(target_arch = "wasm32")
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native::{create, merge};

#[cfg(target_arch = "wasm32")]
const UNSUPPORTED: &str = "浏览器不支持本地 Git worktree，请使用桌面版。";

#[cfg(target_arch = "wasm32")]
pub(crate) fn create(_root: &Path, _id: u64) -> Result<Worktree, String> {
    Err(UNSUPPORTED.into())
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn merge(_root: &Path, _tree: &Worktree) -> Result<(), String> {
    Err(UNSUPPORTED.into())
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::{Path, PathBuf, Worktree};
    use std::{
        env, fs,
        io::{ErrorKind, Write},
        process::{Command, Output, Stdio},
        sync::atomic::{AtomicU64, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };

    const MARKER: &str = "ziel-session-registration";

    /// Creates a separate branch and checkout from the committed HEAD of an explicit Git root.
    pub(crate) fn create(root: &Path, id: u64) -> Result<Worktree, String> {
        let root = repository_root(root)?;
        let (destination_ref, base) = head(&root)?;
        let (area, path, branch) = session_location(&root, id)?;
        let branch_ref = format!("refs/heads/{branch}");
        let registration = registration_id()?;
        let existing =
            output(git(&root).args(["show-ref", "--verify", "--quiet", "--", &branch_ref]))?;
        match existing.status.code() {
            Some(1) => {}
            Some(0) => return Err(format!("会话分支已存在，不会复用：{branch}")),
            _ => return Err(git_error("检查会话分支", &existing)),
        }
        let admin_area = root.join(".git/worktrees");
        if exists(&admin_area)? {
            require_dir(&admin_area)?;
        }
        match fs::create_dir(&area) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => require_dir(&area)?,
            Err(error) => return Err(format!("无法创建 {}：{error}", area.display())),
        }
        // Git accepts an existing empty directory; claim it ourselves so we never reuse one.
        match fs::create_dir(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                return Err(format!("会话目录已存在，不会复用：{}", path.display()));
            }
            Err(error) => return Err(format!("无法新建 {}：{error}", path.display())),
        }
        checked(
            git(&root)
                .args(["worktree", "add", "--no-track", "-b", &branch, "--"])
                .arg(&path)
                .arg(&base),
            "创建会话 worktree",
        )?;
        let git_dir = linked_git_dir(&root, &path, &branch_ref)?;
        let marker = git_dir.join(MARKER);
        let record = format!("{registration}\n{destination_ref}");
        fs::File::create_new(&marker)
            .and_then(|mut file| file.write_all(record.as_bytes()))
            .map_err(|error| format!("无法登记会话 worktree {}：{error}", marker.display()))?;
        Ok(Worktree {
            path,
            branch,
            id,
            root,
            destination_ref,
            registration,
        })
    }

    /// Fast-forwards the original branch only. The worktree and its branch are retained.
    pub(crate) fn merge(root: &Path, tree: &Worktree) -> Result<(), String> {
        let root = repository_root(root)?;
        if root != tree.root {
            return Err("当前工作区不是创建此会话 worktree 的仓库。".into());
        }
        let (_, path, branch) = session_location(&root, tree.id)?;
        let branch_ref = format!("refs/heads/{branch}");
        if path != tree.path || branch != tree.branch || branch_ref == tree.destination_ref {
            return Err("会话 worktree 的路径或分支记录无效。".into());
        }
        let source_git_dir = linked_git_dir(&root, &path, &branch_ref)?;
        let marker = source_git_dir.join(MARKER);
        let expected_record = format!("{}\n{}", tree.registration, tree.destination_ref);
        if tree.registration.is_empty()
            || !fs::symlink_metadata(&marker).is_ok_and(|metadata| metadata.is_file())
            || fs::read(&marker).ok().as_deref() != Some(expected_record.as_bytes())
        {
            return Err("会话 worktree 的登记已失效，可能已被移除或重建。".into());
        }
        let source = head(&path)?;
        if source.0 != branch_ref {
            return Err(format!("会话 worktree 必须检出原分支 {branch}。"));
        }
        let destination = head(&root)?;
        if destination.0 != tree.destination_ref {
            return Err(format!(
                "请先在主工作区检出原目标分支 {}。",
                tree.destination_ref
            ));
        }
        require_clean(&path, &source_git_dir, "会话 worktree")?;
        require_clean(&root, &root.join(".git"), "主工作区")?;

        if is_ancestor(&root, &source.1, &destination.1)? {
            return Ok(());
        }
        if !is_ancestor(&root, &destination.1, &source.1)? {
            return Err("分支已分叉，不能快进；请在 Git 中手动处理。".into());
        }
        // Recheck HEADs and give Git the exact commit we inspected, not a moving ref name.
        if head(&path)? != source || head(&root)? != destination {
            return Err("检查期间有分支发生变化，请重试。".into());
        }
        checked(
            git(&root).args([
                "merge",
                "--ff-only",
                "--no-commit",
                "--no-squash",
                "--no-autostash",
                "--no-overwrite-ignore",
                "--no-edit",
                "--",
                &source.1,
            ]),
            "快进合并会话 worktree",
        )?;
        Ok(())
    }

    fn git(cwd: &Path) -> Command {
        let mut command = Command::new("git");
        command.current_dir(cwd).stdin(Stdio::null()).args([
            "--no-pager",
            "--no-optional-locks",
            "--no-replace-objects",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "submodule.recurse=false",
        ]);
        // Ignore inherited Git overrides that could redirect the checkout, index or configuration.
        for (key, _) in env::vars_os() {
            if key.as_encoded_bytes().starts_with(b"GIT_") {
                command.env_remove(key);
            }
        }
        command
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_NO_LAZY_FETCH", "1");
        command
    }

    fn output(command: &mut Command) -> Result<Output, String> {
        command
            .output()
            .map_err(|error| format!("无法运行 Git：{error}"))
    }

    fn git_error(operation: &str, output: &Output) -> String {
        let stderr = String::from_utf8_lossy(&output.stderr);
        format!("{operation}失败（{}）：{}", output.status, stderr.trim())
    }

    fn checked(command: &mut Command, operation: &str) -> Result<Vec<u8>, String> {
        let output = output(command)?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(git_error(operation, &output))
        }
    }

    fn line(cwd: &Path, args: &[&str], operation: &str) -> Result<String, String> {
        let bytes = checked(git(cwd).args(args), operation)?;
        let Some(value) = bytes.strip_suffix(b"\n") else {
            return Err(format!("{operation}返回了无效的 Git 输出。"));
        };
        String::from_utf8(value.to_vec()).map_err(|_| format!("{operation}返回了非 UTF-8 值。"))
    }

    fn exists(path: &Path) -> Result<bool, String> {
        match fs::symlink_metadata(path) {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
            Err(error) => Err(format!("无法检查 {}：{error}", path.display())),
        }
    }

    fn require_dir(path: &Path) -> Result<(), String> {
        let metadata = fs::symlink_metadata(path)
            .map_err(|error| format!("无法检查目录 {}：{error}", path.display()))?;
        if !metadata.is_dir() {
            return Err(format!(
                "{} 必须是实际目录，不能是符号链接。",
                path.display()
            ));
        }
        Ok(())
    }

    fn repository_root(root: &Path) -> Result<PathBuf, String> {
        let root = fs::canonicalize(root)
            .map_err(|error| format!("无法解析工作区 {}：{error}", root.display()))?;
        if root.to_str().is_none() {
            return Err("工作区路径必须是 UTF-8，才能保存 worktree 记录。".into());
        }
        let git_dir = root.join(".git");
        require_dir(&git_dir)?;
        if Path::new(&line(
            &root,
            &["rev-parse", "--show-toplevel"],
            "检查仓库根目录",
        )?) != root
            || Path::new(&line(
                &root,
                &["rev-parse", "--absolute-git-dir"],
                "检查 Git 目录",
            )?) != git_dir
            || common_dir(&root)? != git_dir
        {
            return Err("请选择含实际 .git 目录的主仓库根目录。".into());
        }
        Ok(root)
    }

    fn common_dir(cwd: &Path) -> Result<PathBuf, String> {
        line(
            cwd,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            "检查 Git 公共目录",
        )
        .map(PathBuf::from)
    }

    fn session_location(root: &Path, id: u64) -> Result<(PathBuf, PathBuf, String), String> {
        let Some(parent) = root.parent() else {
            return Err("仓库没有父目录，无法在其旁边创建会话 worktree。".into());
        };
        let Some(name) = root.file_name().and_then(|name| name.to_str()) else {
            return Err("仓库目录名称无效。".into());
        };
        let area = parent.join(format!(".{name}.ziel-worktrees"));
        let session = format!("session-{id}");
        let path = area.join(&session);
        Ok((area, path, format!("ziel/{session}")))
    }

    fn head(cwd: &Path) -> Result<(String, String), String> {
        let branch = line(
            cwd,
            &["symbolic-ref", "--quiet", "HEAD"],
            "读取已检出的分支",
        )?;
        if !branch.starts_with("refs/heads/") {
            return Err("工作区必须检出本地分支。".into());
        }
        checked(git(cwd).args(["check-ref-format", &branch]), "校验本地分支")?;
        let commit = line(
            cwd,
            &["rev-parse", "--verify", "--end-of-options", "HEAD^{commit}"],
            "读取 HEAD 提交（分支必须已有提交）",
        )?;
        if !matches!(commit.len(), 40 | 64)
            || !commit
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err("Git 返回了无效的提交 ID。".into());
        }
        Ok((branch, commit))
    }

    fn linked_git_dir(root: &Path, path: &Path, branch_ref: &str) -> Result<PathBuf, String> {
        let Some(area) = path.parent() else {
            return Err("会话 worktree 路径无效。".into());
        };
        require_dir(area)?;
        require_dir(path)?;
        let git_file = path.join(".git");
        let metadata = fs::symlink_metadata(&git_file)
            .map_err(|error| format!("无法检查 {}：{error}", git_file.display()))?;
        if !metadata.is_file() {
            return Err("会话 worktree 缺少有效的 .git 文件。".into());
        }
        let admin_area = root.join(".git/worktrees");
        require_dir(&admin_area)?;
        let git_dir = PathBuf::from(line(
            path,
            &["rev-parse", "--absolute-git-dir"],
            "检查会话 Git 目录",
        )?);
        if git_dir.parent() != Some(admin_area.as_path())
            || common_dir(path)? != root.join(".git")
            || Path::new(&line(
                path,
                &["rev-parse", "--show-toplevel"],
                "检查会话根目录",
            )?) != path
        {
            return Err("会话 worktree 不属于预期的仓库或检出目录。".into());
        }
        require_dir(&git_dir)?;
        let listing = checked(
            git(root).args(["worktree", "list", "--porcelain", "-z"]),
            "检查 Git worktree 登记",
        )?;
        let location = [b"worktree ".as_slice(), path.as_os_str().as_encoded_bytes()].concat();
        let branch = format!("branch {branch_ref}");
        let fields: Vec<_> = listing.split(|&byte| byte == 0).collect();
        if !fields.split(|field| field.is_empty()).any(|entry| {
            entry.first() == Some(&location.as_slice())
                && entry.contains(&branch.as_bytes())
                && !entry.iter().any(|field| {
                    *field == b"prunable"
                        || field.starts_with(b"prunable ")
                        || *field == b"detached"
                })
        }) {
            return Err("会话 worktree 的 Git 登记路径或分支已变化。".into());
        }
        Ok(git_dir)
    }

    fn registration_id() -> Result<String, String> {
        // This is an identity marker, not a secret. Git removes it with the checkout's admin dir.
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| format!("无法读取系统时间：{error}"))?
            .as_nanos();
        let serial = NEXT.fetch_add(1, Ordering::Relaxed);
        let process = std::process::id();
        Ok(format!("v1:{process}:{time}:{serial}"))
    }

    fn require_clean(cwd: &Path, git_dir: &Path, label: &str) -> Result<(), String> {
        for marker in [
            "MERGE_HEAD",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "rebase-merge",
            "rebase-apply",
            "sequencer",
            "BISECT_START",
        ] {
            if exists(&git_dir.join(marker))? {
                return Err(format!("{label}有尚未完成的 Git 操作，请先处理。"));
            }
        }
        let status = checked(
            git(cwd).args([
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
                "--ignore-submodules=none",
            ]),
            "检查工作区状态",
        )?;
        if !status.is_empty() {
            return Err(format!("{label}不干净，请先处理暂存、修改和未跟踪文件。"));
        }
        // A clean status is not sufficient when index flags tell Git to hide modifications.
        let index = checked(git(cwd).args(["ls-files", "-v", "-z"]), "检查索引标记")?;
        if index.split(|&byte| byte == 0).any(|entry| {
            entry
                .first()
                .is_some_and(|tag| *tag == b'S' || tag.is_ascii_lowercase())
        }) {
            return Err(format!(
                "{label}包含 Git 跳过检查的文件，无法确认工作区干净。"
            ));
        }
        Ok(())
    }

    fn is_ancestor(cwd: &Path, before: &str, after: &str) -> Result<bool, String> {
        let result = output(git(cwd).args(["merge-base", "--is-ancestor", before, after]))?;
        match result.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(git_error("检查快进关系", &result)),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        struct TestRepo(PathBuf);

        impl TestRepo {
            fn new() -> Self {
                static NEXT: AtomicU64 = AtomicU64::new(0);
                let area = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp");
                fs::create_dir_all(&area).unwrap();
                let sandbox = loop {
                    let process = std::process::id();
                    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
                    let candidate = area.join(format!("session-worktree-test-{process}-{serial}"));
                    match fs::create_dir(&candidate) {
                        Ok(()) => break candidate,
                        Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                        Err(error) => panic!("cannot create {}: {error}", candidate.display()),
                    }
                };
                let repo = Self(sandbox);
                let root = repo.root();
                fs::create_dir(&root).unwrap();
                test_git(&root, &["init", "--initial-branch=main", "--template="]);
                commit_file(&root, "base.txt", "base");
                repo
            }

            fn root(&self) -> PathBuf {
                self.0.join("repo with spaces")
            }
        }

        impl Drop for TestRepo {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        fn test_git(cwd: &Path, args: &[&str]) {
            checked(
                git(cwd)
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .env("GIT_CONFIG_GLOBAL", "/dev/null")
                    .args([
                        "-c",
                        "user.name=Ziel Test",
                        "-c",
                        "user.email=ziel-test@example.invalid",
                        "-c",
                        "commit.gpgSign=false",
                    ])
                    .args(args),
                "test Git command",
            )
            .unwrap();
        }

        fn commit_file(cwd: &Path, file: &str, text: &str) {
            fs::write(cwd.join(file), text).unwrap();
            test_git(cwd, &["add", "--", file]);
            test_git(cwd, &["commit", "-m", "test change"]);
        }

        #[test]
        fn each_session_has_an_independent_checkout_and_merges_only_on_request() {
            let repo = TestRepo::new();
            let root = repo.root();
            let base = head(&root).unwrap();
            let first = create(&root, 1).unwrap();
            let second = create(&root, 2).unwrap();
            assert_ne!(first.branch, second.branch);
            assert_ne!(first.path, second.path);
            commit_file(&first.path, "feature.txt", "feature");
            assert_eq!(head(&root).unwrap(), base);
            assert_eq!(head(&second.path).unwrap().1, base.1);
            assert!(!root.join("feature.txt").exists());

            merge(&root, &first).unwrap();
            assert_eq!(head(&root).unwrap().0, base.0);
            assert_eq!(head(&root).unwrap().1, head(&first.path).unwrap().1);
            assert_eq!(
                fs::read_to_string(root.join("feature.txt")).unwrap(),
                "feature"
            );
            merge(&root, &first).unwrap();
        }

        #[test]
        fn refuses_untracked_source_and_staged_destination() {
            let repo = TestRepo::new();
            let root = repo.root();
            let base = head(&root).unwrap();
            let tree = create(&root, 1).unwrap();
            commit_file(&tree.path, "feature.txt", "feature");
            let untracked = tree.path.join("draft.txt");
            fs::write(&untracked, "draft").unwrap();
            assert!(
                merge(&root, &tree)
                    .unwrap_err()
                    .contains("会话 worktree不干净")
            );
            assert_eq!(fs::read_to_string(&untracked).unwrap(), "draft");
            fs::remove_file(untracked).unwrap();

            let staged = root.join("base.txt");
            fs::write(&staged, "staged").unwrap();
            test_git(&root, &["add", "--", "base.txt"]);
            assert!(merge(&root, &tree).unwrap_err().contains("主工作区不干净"));
            assert_eq!(head(&root).unwrap(), base);
            assert_eq!(fs::read_to_string(staged).unwrap(), "staged");
        }

        #[test]
        fn refuses_divergence_and_a_different_destination_branch() {
            let repo = TestRepo::new();
            let root = repo.root();
            let tree = create(&root, 1).unwrap();
            commit_file(&tree.path, "feature.txt", "feature");
            test_git(&root, &["switch", "-c", "other"]);
            assert!(merge(&root, &tree).unwrap_err().contains("原目标分支"));
            let mut tampered = tree.clone();
            tampered.destination_ref = "refs/heads/other".into();
            assert!(merge(&root, &tampered).unwrap_err().contains("登记已失效"));
            assert!(!root.join("feature.txt").exists());
            test_git(&root, &["switch", "main"]);
            commit_file(&root, "main.txt", "main advances");
            let before = head(&root).unwrap();
            assert!(merge(&root, &tree).unwrap_err().contains("已分叉"));
            assert_eq!(head(&root).unwrap(), before);
            assert!(!root.join(".git/ORIG_HEAD").exists());
        }

        #[test]
        fn refuses_path_and_branch_collisions_and_stale_registrations() {
            let repo = TestRepo::new();
            let root = repo.root();
            let tree = create(&root, 1).unwrap();
            assert!(create(&root, 1).is_err());
            assert!(create(&tree.path, 2).is_err());
            let occupied = tree.path.with_file_name("session-2");
            fs::create_dir(&occupied).unwrap();
            assert!(create(&root, 2).is_err());
            assert!(occupied.is_dir());
            assert!(create(&root.join(".git"), 3).is_err());
            test_git(&root, &["switch", "--detach"]);
            assert!(create(&root, 3).is_err());
            test_git(&root, &["switch", "main"]);

            let mut tampered = tree.clone();
            tampered.branch = "--abort".into();
            assert!(merge(&root, &tampered).is_err());
            tampered = tree.clone();
            tampered.path = occupied;
            assert!(merge(&root, &tampered).is_err());

            let path = tree.path.to_str().unwrap();
            test_git(&root, &["worktree", "remove", "--", path]);
            assert!(merge(&root, &tree).is_err());
            test_git(&root, &["worktree", "add", "--", path, &tree.branch]);
            assert!(merge(&root, &tree).unwrap_err().contains("登记已失效"));
        }

        #[test]
        fn does_not_overwrite_ignored_destination_files() {
            let repo = TestRepo::new();
            let root = repo.root();
            commit_file(&root, ".gitignore", "notes.txt\n");
            let base = head(&root).unwrap();
            let tree = create(&root, 1).unwrap();
            fs::write(tree.path.join("notes.txt"), "tracked in session").unwrap();
            test_git(&tree.path, &["add", "-f", "--", "notes.txt"]);
            test_git(&tree.path, &["commit", "-m", "track notes"]);
            fs::write(root.join("notes.txt"), "local notes").unwrap();
            assert!(merge(&root, &tree).is_err());
            assert_eq!(head(&root).unwrap(), base);
            assert_eq!(
                fs::read_to_string(root.join("notes.txt")).unwrap(),
                "local notes"
            );
        }
    }
}

#[cfg(all(test, target_arch = "wasm32"))]
mod web_tests {
    use super::*;

    #[wasm_bindgen_test::wasm_bindgen_test]
    fn local_git_is_unavailable_in_the_browser() {
        let root = Path::new("/workspace");
        let tree = Worktree {
            path: root.join("session-1"),
            branch: "ziel/session-1".into(),
            id: 1,
            root: root.to_owned(),
            destination_ref: "refs/heads/main".into(),
            registration: "test".into(),
        };
        assert!(!available());
        assert_eq!(create(root, 1).unwrap_err(), UNSUPPORTED);
        assert_eq!(merge(root, &tree).unwrap_err(), UNSUPPORTED);
    }
}
