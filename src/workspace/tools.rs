//! Native-only workspace execution tools.
//!
//! The browser build has no local shell or filesystem, so [`web`] exposes only
//! an [`Access`] constructor that always returns `None`; the tools are never
//! registered there. On native, an [`Access`] is captured when the user sends a
//! message and is scoped to the session's workspace root (worktree + node
//! folder when applicable).
//!
//! Permission mapping (also surfaced in the permission submenu):
//! - `ChatOnly`: no workspace tools.
//! - `Plan`: `read_file`, `glob`, `grep`.
//! - `AcceptEdits`: read tools plus `write_file` and `apply_patch`.
//! - `Auto` / `FullControl`: all of the above plus `shell`.
//!
//! File tools canonicalize the workspace root and reject absolute paths, `..`,
//! symlinked parents and symlinked write targets. `shell` runs with the
//! workspace as its working directory, applies the configured longest-prefix
//! rules, optionally asks the UI for approval, and can be wrapped in bubblewrap.
//! If a sandbox is requested but `bwrap` is unavailable, the command fails
//! instead of silently falling back to unconfined execution. Its output is
//! capped and the whole process group is killed after the timeout.

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::{
        ffi::OsStr,
        fs,
        io::{self, Read, Write},
        path::{Component, Path, PathBuf},
        process::{Command, Stdio},
        sync::{Arc, mpsc},
        time::{Duration, Instant},
    };

    use serde::Deserialize;
    use ziel_agent_core::{Tool, ToolError, ToolErrorKind, ToolOutput};

    use crate::{
        ai_config::Permission,
        capabilities::policy::{
            self, ApprovalPolicy, ApprovalRequest, Decision, ExecRule, SandboxMode,
        },
    };

    const MAX_READ_BYTES: u64 = 512 * 1024;
    const MAX_WRITE_BYTES: usize = 512 * 1024;
    const MAX_PATH_BYTES: usize = 4096;
    const MAX_PATTERN_BYTES: usize = 512;
    const MAX_SHELL_COMMAND_BYTES: usize = 16 * 1024;
    const MAX_SHELL_OUTPUT_BYTES: usize = 64 * 1024;
    const MIN_SHELL_TIMEOUT_MS: u64 = 100;
    const DEFAULT_SHELL_TIMEOUT_MS: u64 = 30_000;
    const MAX_SHELL_TIMEOUT_MS: u64 = 120_000;
    const DEFAULT_GLOB_RESULTS: usize = 200;
    const MAX_GLOB_RESULTS: usize = 1000;
    const DEFAULT_GREP_RESULTS: usize = 100;
    const MAX_GREP_RESULTS: usize = 500;
    const MAX_GREP_FILES: usize = 2000;
    const MAX_GREP_FILE_BYTES: u64 = 512 * 1024;
    const MAX_GREP_LINE_CHARS: usize = 400;

    const READ_FILE_DESCRIPTION: &str = "Read a UTF-8 text file inside the workspace. The path is workspace-relative; absolute paths, `..`, and symlink escapes are rejected. Files are limited to 512 KiB.";
    const GLOB_DESCRIPTION: &str = "Find files inside the workspace by glob pattern relative to the workspace root, for example `src/**/*.rs` or `*.md`. Heavy directories such as .git, target and node_modules are skipped. Read-only.";
    const GREP_DESCRIPTION: &str = "Search UTF-8 text files inside the workspace with a Rust regular expression. `path` defaults to the workspace root and may be a file or directory. Returns `path:line:text` rows. Read-only.";
    const WRITE_FILE_DESCRIPTION: &str = "Create or replace a UTF-8 text file inside the workspace. Requires Accept edits, Auto or Full control permission. Paths are workspace-relative and symlinks are refused.";
    const APPLY_PATCH_DESCRIPTION: &str = "Replace an exact block of text in a workspace file. `old_text` must occur once unless `replace_all` is true; include enough context to make the match unique. Requires Accept edits, Auto or Full control permission.";
    const SHELL_DESCRIPTION: &str = "Run a shell command on the native app with `/bin/sh -c`, using the workspace (or a workspace-relative `cwd`) as the working directory. Longest-prefix exec rules may allow, ask or deny the command. If a sandbox mode is configured, the process runs through bubblewrap; a missing `bwrap` fails closed. Output is capped at 64 KiB per stream and the process group is killed after `timeout_ms`. Requires Auto or Full control permission.";

    /// Snapshot of one session's native workspace capability. The root is
    /// canonicalized once so later tool calls cannot be redirected through a
    /// replaced workspace symlink.
    #[derive(Clone)]
    pub(crate) struct Access {
        root: PathBuf,
        permission: Permission,
        sandbox: SandboxMode,
        approval: ApprovalPolicy,
        rules: Arc<[ExecRule]>,
        approval_tx: Option<mpsc::Sender<ApprovalRequest>>,
        background: Option<crate::workspace::background::Background>,
    }

    impl Access {
        /// Test/legacy constructor: unconfined and rule-free. Production sends
        /// use [`Access::with_policy`] with the session's captured settings.
        #[cfg(test)]
        pub(crate) fn new(root: PathBuf, permission: Permission) -> Option<Self> {
            Self::with_policy(
                root,
                permission,
                SandboxMode::Off,
                ApprovalPolicy::Never,
                Vec::new(),
                None,
                None,
            )
        }

        pub(crate) fn with_policy(
            root: PathBuf,
            permission: Permission,
            sandbox: SandboxMode,
            approval: ApprovalPolicy,
            rules: Vec<ExecRule>,
            approval_tx: Option<mpsc::Sender<ApprovalRequest>>,
            background: Option<crate::workspace::background::Background>,
        ) -> Option<Self> {
            if permission == Permission::ChatOnly {
                return None;
            }
            let root = root.canonicalize().ok()?;
            root.is_dir().then_some(Self {
                root,
                permission,
                sandbox,
                approval,
                rules: rules.into(),
                approval_tx,
                background,
            })
        }

        /// Applies longest-prefix rules and, when configured, blocks on the UI
        /// approval channel. The worker may wait, but the egui thread never does.
        fn authorize(&self, command: &str, cwd: &Path) -> Result<(), String> {
            match policy::evaluate(&self.rules, command) {
                Decision::Allow => Ok(()),
                Decision::Deny => Err("命令被当前会话的 execpolicy 规则禁止。".into()),
                Decision::Ask if self.approval == ApprovalPolicy::Never => Ok(()),
                Decision::Ask => {
                    let Some(sender) = &self.approval_tx else {
                        return Err("命令需要审批，但当前构建没有可用的审批界面。".into());
                    };
                    let (reply, receiver) = mpsc::sync_channel(1);
                    sender
                        .send(ApprovalRequest {
                            command: command.to_owned(),
                            cwd: cwd.display().to_string(),
                            reply,
                        })
                        .map_err(|_| "审批请求未能送达界面。".to_owned())?;
                    match receiver.recv_timeout(Duration::from_secs(300)) {
                        Ok(true) => Ok(()),
                        Ok(false) => Err("用户拒绝了该命令。".into()),
                        Err(_) => Err("等待命令审批超时。".into()),
                    }
                }
            }
        }

        /// Builds the process without a shell around bubblewrap itself.
        fn command(&self, command: &str, cwd: &Path) -> Result<Command, String> {
            if self.sandbox == SandboxMode::Off {
                let mut process = Command::new("/bin/sh");
                process.arg("-c").arg(command);
                return Ok(process);
            }
            if !policy::native_sandbox_supported() {
                return Err("当前目标不能运行本地沙箱。".into());
            }
            let bwrap = find_bwrap().ok_or_else(|| {
                "已启用命令沙箱，但找不到 bwrap；请安装 bubblewrap 或关闭沙箱。".to_owned()
            })?;
            let mut process = Command::new(bwrap);
            process
                .arg("--die-with-parent")
                .arg("--unshare-pid")
                .args(["--ro-bind", "/", "/"])
                .args(["--dev", "/dev"])
                .args(["--proc", "/proc"])
                .args(["--tmpfs", "/tmp"]);
            match self.sandbox {
                SandboxMode::WorkspaceWrite => {
                    process.arg("--bind").arg(&self.root).arg(&self.root);
                }
                SandboxMode::ReadOnly => {
                    process.arg("--unshare-net");
                }
                SandboxMode::Off => unreachable!(),
            }
            process
                .arg("--chdir")
                .arg(cwd)
                .arg("--")
                .arg("/bin/sh")
                .arg("-c")
                .arg(command);
            Ok(process)
        }

        /// Start a command that outlives the tool call. The same policy and
        /// approval checks as the foreground shell apply; stdout/stderr are
        /// drained by reader threads so the child cannot block on a full pipe.
        fn start_background(&self, command: &str, cwd: Option<&str>) -> Result<u64, String> {
            let command = command.trim();
            if command.is_empty() || command.len() > MAX_SHELL_COMMAND_BYTES {
                return Err("命令为空或超过 16 KiB".into());
            }
            let cwd = match cwd.map(str::trim) {
                None | Some("") | Some(".") => self.root.clone(),
                Some(relative) => self.existing_path(relative, Some(true))?,
            };
            self.authorize(command, &cwd)?;
            let mut process = self.command(command, &cwd)?;
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                process.process_group(0);
            }
            let background = self
                .background
                .as_ref()
                .ok_or_else(|| "后台任务管理器不可用。".to_owned())?;
            background.start(process, &cwd, command, self.root.clone())
        }

        fn read_text(&self, relative: &str) -> Result<String, String> {
            let path = self.existing_path(relative, Some(false))?;
            read_path(&path)
        }

        fn write_text(
            &self,
            relative: &str,
            content: &str,
            create_parents: bool,
        ) -> Result<PathBuf, String> {
            if content.len() > MAX_WRITE_BYTES {
                return Err(format!("内容超过 {} KiB 上限", MAX_WRITE_BYTES / 1024));
            }
            let path = self.writable_path(relative, create_parents)?;
            let mut options = fs::OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(target_os = "linux")]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.custom_flags(libc::O_NOFOLLOW);
            }
            let mut file = options
                .open(&path)
                .map_err(|error| format!("无法写入 {}：{error}", relative.trim()))?;
            file.write_all(content.as_bytes())
                .map_err(|error| format!("写入失败：{error}"))?;
            file.sync_all()
                .map_err(|error| format!("同步文件失败：{error}"))?;
            Ok(path)
        }

        fn apply_patch(
            &self,
            relative: &str,
            old_text: &str,
            new_text: &str,
            replace_all: bool,
        ) -> Result<(usize, usize), String> {
            if old_text.is_empty() {
                return Err("old_text 不能为空".into());
            }
            if old_text.len().saturating_add(new_text.len()) > MAX_WRITE_BYTES * 2 {
                return Err("补丁文本过大".into());
            }
            let text = self.read_text(relative)?;
            let count = text.matches(old_text).count();
            if count == 0 {
                return Err("未找到 old_text；请重新读取文件并放入更精确的上下文".into());
            }
            if count > 1 && !replace_all {
                return Err(format!(
                    "old_text 匹配了 {count} 处；请增加上下文，或显式设置 replace_all"
                ));
            }
            let updated = if replace_all {
                text.replace(old_text, new_text)
            } else {
                text.replacen(old_text, new_text, 1)
            };
            if updated.len() > MAX_WRITE_BYTES {
                return Err(format!(
                    "修改后的文件超过 {} KiB 上限",
                    MAX_WRITE_BYTES / 1024
                ));
            }
            self.write_text(relative, &updated, false)?;
            Ok((if replace_all { count } else { 1 }, updated.len()))
        }

        fn glob(&self, pattern: &str, max_results: usize) -> Result<GlobResult, String> {
            let pattern = pattern.trim();
            if pattern.is_empty() || pattern.len() > MAX_PATTERN_BYTES {
                return Err("glob 模式为空或过长".into());
            }
            if pattern.starts_with('/') || pattern.split('/').any(|component| component == "..") {
                return Err("glob 模式只能在工作区内匹配".into());
            }
            let matcher =
                glob::Pattern::new(pattern).map_err(|error| format!("glob 模式无效：{error}"))?;
            let mut matches = Vec::new();
            let mut truncated = false;
            for entry in walk(&self.root) {
                let Ok(entry) = entry else {
                    continue;
                };
                if !entry.file_type().is_file() {
                    continue;
                }
                let Some(relative) = relative_display(&self.root, entry.path()) else {
                    continue;
                };
                if matcher.matches(&relative) {
                    if matches.len() >= max_results {
                        truncated = true;
                        break;
                    }
                    matches.push(relative);
                }
            }
            matches.sort();
            Ok(GlobResult { matches, truncated })
        }

        fn grep(
            &self,
            pattern: &str,
            scope: &str,
            max_results: usize,
        ) -> Result<GrepResult, String> {
            if pattern.len() > MAX_PATTERN_BYTES {
                return Err("grep 正则过长".into());
            }
            let regex =
                regex::Regex::new(pattern).map_err(|error| format!("grep 正则无效：{error}"))?;
            let scope = self.existing_scope(scope)?;
            let mut matches = Vec::new();
            let mut truncated = false;
            let mut files_scanned = 0usize;
            if scope.is_dir() {
                for entry in walk(&scope) {
                    let Ok(entry) = entry else {
                        continue;
                    };
                    if !entry.file_type().is_file() {
                        continue;
                    }
                    if files_scanned >= MAX_GREP_FILES {
                        truncated = true;
                        break;
                    }
                    files_scanned += 1;
                    let Some(relative) = relative_display(&self.root, entry.path()) else {
                        continue;
                    };
                    if grep_file(entry.path(), &relative, &regex, max_results, &mut matches) {
                        truncated = true;
                        break;
                    }
                }
            } else {
                files_scanned = 1;
                let relative = relative_display(&self.root, &scope).unwrap_or_else(|| ".".into());
                truncated = grep_file(&scope, &relative, &regex, max_results, &mut matches);
            }
            matches.sort_by(|left, right| {
                left.path
                    .cmp(&right.path)
                    .then_with(|| left.line.cmp(&right.line))
            });
            Ok(GrepResult {
                matches,
                truncated,
                files_scanned,
            })
        }

        fn shell(
            &self,
            command: &str,
            cwd: Option<&str>,
            timeout: Duration,
        ) -> Result<ShellResult, String> {
            let command = command.trim();
            if command.is_empty() || command.len() > MAX_SHELL_COMMAND_BYTES {
                return Err("命令为空或超过 16 KiB".into());
            }
            let cwd = match cwd.map(str::trim) {
                None | Some("") | Some(".") => self.root.clone(),
                Some(relative) => self.existing_path(relative, Some(true))?,
            };
            self.authorize(command, &cwd)?;
            let mut process = self.command(command, &cwd)?;
            process
                .current_dir(&cwd)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                process.process_group(0);
            }
            let mut child = process
                .spawn()
                .map_err(|error| format!("无法启动 shell：{error}"))?;
            let stdout = child
                .stdout
                .take()
                .ok_or_else(|| "无法捕获 stdout".to_owned())?;
            let stderr = child
                .stderr
                .take()
                .ok_or_else(|| "无法捕获 stderr".to_owned())?;
            let (stdout_sender, stdout_receiver) = mpsc::channel();
            let (stderr_sender, stderr_receiver) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = stdout_sender.send(read_bounded(stdout, MAX_SHELL_OUTPUT_BYTES));
            });
            std::thread::spawn(move || {
                let _ = stderr_sender.send(read_bounded(stderr, MAX_SHELL_OUTPUT_BYTES));
            });
            let started = Instant::now();
            let mut timed_out = false;
            let status = loop {
                match child.try_wait() {
                    Ok(Some(status)) => break Some(status),
                    Ok(None) => {}
                    Err(error) => {
                        kill_process_group(child.id());
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(format!("等待命令失败：{error}"));
                    }
                }
                if started.elapsed() >= timeout {
                    timed_out = true;
                    kill_process_group(child.id());
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(20));
            };
            // A background child may keep the output pipes open after the shell
            // exits. Do not kill it on a normal exit (standard shell semantics);
            // the bounded receive below only prevents the tool call from hanging.
            // The timeout path above already killed the whole process group.
            let (stdout, stdout_truncated) = stdout_receiver
                .recv_timeout(Duration::from_secs(2))
                .unwrap_or_else(|_| ("…（读取输出超时）".into(), true));
            let (stderr, stderr_truncated) = stderr_receiver
                .recv_timeout(Duration::from_secs(2))
                .unwrap_or_else(|_| ("…（读取输出超时）".into(), true));
            Ok(ShellResult {
                exit_code: status.and_then(|status| status.code()),
                timed_out,
                stdout,
                stderr,
                stdout_truncated,
                stderr_truncated,
            })
        }

        fn existing_path(&self, raw: &str, want_dir: Option<bool>) -> Result<PathBuf, String> {
            let relative = relative_path(raw)?;
            let path = self.root.join(relative);
            let canonical = path
                .canonicalize()
                .map_err(|error| format!("无法访问 {}：{error}", raw.trim()))?;
            if !canonical.starts_with(&self.root) {
                return Err("路径超出工作区".into());
            }
            let metadata = fs::metadata(&canonical)
                .map_err(|error| format!("无法读取 {}：{error}", raw.trim()))?;
            match want_dir {
                Some(true) if !metadata.is_dir() => Err("不是目录".into()),
                Some(false) if !metadata.is_file() => Err("不是普通文件".into()),
                _ => Ok(canonical),
            }
        }

        fn existing_scope(&self, raw: &str) -> Result<PathBuf, String> {
            let relative = relative_scope(raw)?;
            let path = if relative.as_os_str().is_empty() {
                self.root.clone()
            } else {
                self.root.join(relative)
            };
            let canonical = path
                .canonicalize()
                .map_err(|error| format!("无法访问 {}：{error}", raw.trim()))?;
            if !canonical.starts_with(&self.root) {
                return Err("路径超出工作区".into());
            }
            Ok(canonical)
        }

        fn writable_path(&self, raw: &str, create_parents: bool) -> Result<PathBuf, String> {
            let relative = relative_path(raw)?;
            let parent = relative.parent().unwrap_or_else(|| Path::new(""));
            let parent = self.prepare_parent(parent, create_parents)?;
            let name = relative
                .file_name()
                .ok_or_else(|| "路径没有文件名".to_owned())?;
            let path = parent.join(name);
            if let Ok(metadata) = fs::symlink_metadata(&path) {
                if metadata.file_type().is_symlink() {
                    return Err("拒绝写入符号链接".into());
                }
                if !metadata.is_file() {
                    return Err("目标不是普通文件".into());
                }
            }
            Ok(path)
        }

        fn prepare_parent(&self, relative: &Path, create: bool) -> Result<PathBuf, String> {
            let mut current = self.root.clone();
            for component in relative.components() {
                let Component::Normal(name) = component else {
                    return Err("父路径必须是工作区内的相对目录".into());
                };
                current.push(name);
                match fs::symlink_metadata(&current) {
                    Ok(metadata) if metadata.file_type().is_symlink() => {
                        return Err("拒绝穿过符号链接".into());
                    }
                    Ok(metadata) if !metadata.is_dir() => {
                        return Err("父路径不是目录".into());
                    }
                    Ok(_) => {}
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                        if !create {
                            return Err("父目录不存在；可设置 create_parents".into());
                        }
                        fs::create_dir(&current)
                            .map_err(|error| format!("无法创建目录：{error}"))?;
                    }
                    Err(error) => return Err(format!("无法检查父目录：{error}")),
                }
            }
            let canonical = current
                .canonicalize()
                .map_err(|error| format!("无法解析父目录：{error}"))?;
            if !canonical.starts_with(&self.root) {
                return Err("父目录超出工作区".into());
            }
            Ok(current)
        }
    }

    pub(crate) fn tools(access: Access) -> Vec<Tool> {
        let mut tools = vec![
            read_file_tool(access.clone()),
            glob_tool(access.clone()),
            grep_tool(access.clone()),
        ];
        if matches!(
            access.permission,
            Permission::AcceptEdits | Permission::Auto | Permission::FullControl
        ) {
            tools.push(write_file_tool(access.clone()));
            tools.push(apply_patch_tool(access.clone()));
        }
        if matches!(
            access.permission,
            Permission::Auto | Permission::FullControl
        ) {
            if access.background.is_some() {
                tools.push(background_shell_tool(access.clone()));
                tools.push(background_output_tool(access.clone()));
                tools.push(background_stop_tool(access.clone()));
                tools.push(background_list_tool(access.clone()));
            }
            tools.push(shell_tool(access));
        }
        tools
    }

    #[derive(Deserialize)]
    struct ReadFileArgs {
        path: String,
    }

    #[derive(Deserialize)]
    struct GlobArgs {
        pattern: String,
        #[serde(default)]
        max_results: Option<usize>,
    }

    #[derive(Deserialize)]
    struct GrepArgs {
        pattern: String,
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        max_results: Option<usize>,
    }

    #[derive(Deserialize)]
    struct WriteFileArgs {
        path: String,
        content: String,
        #[serde(default)]
        create_parents: bool,
    }

    #[derive(Deserialize)]
    struct ApplyPatchArgs {
        path: String,
        old_text: String,
        new_text: String,
        #[serde(default)]
        replace_all: bool,
    }

    #[derive(Deserialize)]
    struct ShellArgs {
        command: String,
        #[serde(default)]
        cwd: Option<String>,
        #[serde(default)]
        timeout_ms: Option<u64>,
    }

    fn read_file_tool(access: Access) -> Tool {
        Tool::new(
            "read_file",
            READ_FILE_DESCRIPTION,
            serde_json::json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Workspace-relative file path."
                    }
                },
                "required": ["path"]
            }),
            move |args| {
                let access = access.clone();
                Box::pin(async move {
                    let args: ReadFileArgs = crate::agent_runtime::decode_tool_args(args)?;
                    access
                        .read_text(&args.path)
                        .map(ToolOutput::UntrustedData)
                        .map_err(tool_error)
                })
            },
        )
    }

    fn glob_tool(access: Access) -> Tool {
        Tool::new(
            "glob",
            GLOB_DESCRIPTION,
            serde_json::json!({
                "type": "object",
                "properties": {
                    "pattern": {
                        "type": "string",
                        "description": "Glob pattern relative to the workspace root, e.g. `src/**/*.rs`."
                    },
                    "max_results": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": MAX_GLOB_RESULTS,
                        "description": "Maximum paths to return (default 200)."
                    }
                },
                "required": ["pattern"]
            }),
            move |args| {
                let access = access.clone();
                Box::pin(async move {
                    let args: GlobArgs = crate::agent_runtime::decode_tool_args(args)?;
                    let max = args
                        .max_results
                        .unwrap_or(DEFAULT_GLOB_RESULTS)
                        .clamp(1, MAX_GLOB_RESULTS);
                    let result = access.glob(&args.pattern, max).map_err(tool_error)?;
                    let mut out = format!(
                        "工作区 glob 匹配（{} 条{}）：",
                        result.matches.len(),
                        if result.truncated { "，已截断" } else { "" }
                    );
                    if result.matches.is_empty() {
                        out.push_str("\n（没有匹配）");
                    }
                    for path in result.matches {
                        out.push('\n');
                        out.push_str(&path);
                    }
                    Ok(ToolOutput::UntrustedData(out))
                })
            },
        )
    }

    fn grep_tool(access: Access) -> Tool {
        Tool::new(
            "grep",
            GREP_DESCRIPTION,
            serde_json::json!({
                "type": "object",
                "properties": {
                    "pattern": {
                        "type": "string",
                        "description": "Rust regular expression matched against each line."
                    },
                    "path": {
                        "type": "string",
                        "description": "Optional workspace-relative file or directory (default the workspace root)."
                    },
                    "max_results": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": MAX_GREP_RESULTS,
                        "description": "Maximum matching lines to return (default 100)."
                    }
                },
                "required": ["pattern"]
            }),
            move |args| {
                let access = access.clone();
                Box::pin(async move {
                    let args: GrepArgs = crate::agent_runtime::decode_tool_args(args)?;
                    let max = args
                        .max_results
                        .unwrap_or(DEFAULT_GREP_RESULTS)
                        .clamp(1, MAX_GREP_RESULTS);
                    let result = access
                        .grep(&args.pattern, args.path.as_deref().unwrap_or("."), max)
                        .map_err(tool_error)?;
                    let mut out = format!(
                        "工作区 grep 结果（{} 条，扫描 {} 个文件{}）：",
                        result.matches.len(),
                        result.files_scanned,
                        if result.truncated { "，已截断" } else { "" }
                    );
                    if result.matches.is_empty() {
                        out.push_str("\n（没有匹配）");
                    }
                    for item in result.matches {
                        out.push('\n');
                        out.push_str(&item.path);
                        out.push(':');
                        out.push_str(&item.line.to_string());
                        out.push(':');
                        out.push_str(&item.text);
                    }
                    Ok(ToolOutput::UntrustedData(out))
                })
            },
        )
    }

    fn write_file_tool(access: Access) -> Tool {
        Tool::new(
            "write_file",
            WRITE_FILE_DESCRIPTION,
            serde_json::json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Workspace-relative file path."
                    },
                    "content": {
                        "type": "string",
                        "description": "Complete UTF-8 file content (maximum 512 KiB)."
                    },
                    "create_parents": {
                        "type": "boolean",
                        "description": "Create missing parent directories inside the workspace."
                    }
                },
                "required": ["path", "content"]
            }),
            move |args| {
                let access = access.clone();
                Box::pin(async move {
                    let args: WriteFileArgs = crate::agent_runtime::decode_tool_args(args)?;
                    let path = access
                        .write_text(&args.path, &args.content, args.create_parents)
                        .map_err(tool_error)?;
                    let name = relative_display(&access.root, &path)
                        .unwrap_or_else(|| args.path.trim().to_owned());
                    Ok(ToolOutput::UntrustedData(format!(
                        "已写入 {name}（{} 字节）",
                        args.content.len()
                    )))
                })
            },
        )
    }

    fn apply_patch_tool(access: Access) -> Tool {
        Tool::new(
            "apply_patch",
            APPLY_PATCH_DESCRIPTION,
            serde_json::json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Workspace-relative file path."
                    },
                    "old_text": {
                        "type": "string",
                        "description": "Exact existing text to replace. Include enough surrounding context to be unique."
                    },
                    "new_text": {
                        "type": "string",
                        "description": "Replacement text; may be empty to delete the block."
                    },
                    "replace_all": {
                        "type": "boolean",
                        "description": "Replace every occurrence instead of requiring exactly one."
                    }
                },
                "required": ["path", "old_text", "new_text"]
            }),
            move |args| {
                let access = access.clone();
                Box::pin(async move {
                    let args: ApplyPatchArgs = crate::agent_runtime::decode_tool_args(args)?;
                    let (count, bytes) = access
                        .apply_patch(&args.path, &args.old_text, &args.new_text, args.replace_all)
                        .map_err(tool_error)?;
                    Ok(ToolOutput::UntrustedData(format!(
                        "已更新 {}：替换 {count} 处，文件 {bytes} 字节",
                        args.path.trim()
                    )))
                })
            },
        )
    }

    fn shell_tool(access: Access) -> Tool {
        Tool::new(
            "shell",
            SHELL_DESCRIPTION,
            serde_json::json!({
                "type": "object",
                "properties": {
                    "command": {
                        "type": "string",
                        "description": "Command passed to `/bin/sh -c` (maximum 16 KiB)."
                    },
                    "cwd": {
                        "type": "string",
                        "description": "Optional workspace-relative working directory."
                    },
                    "timeout_ms": {
                        "type": "integer",
                        "minimum": MIN_SHELL_TIMEOUT_MS,
                        "maximum": MAX_SHELL_TIMEOUT_MS,
                        "description": "Timeout in milliseconds (default 30000)."
                    }
                },
                "required": ["command"]
            }),
            move |args| {
                let access = access.clone();
                Box::pin(async move {
                    let args: ShellArgs = crate::agent_runtime::decode_tool_args(args)?;
                    let timeout = Duration::from_millis(
                        args.timeout_ms
                            .unwrap_or(DEFAULT_SHELL_TIMEOUT_MS)
                            .clamp(MIN_SHELL_TIMEOUT_MS, MAX_SHELL_TIMEOUT_MS),
                    );
                    let result = access
                        .shell(&args.command, args.cwd.as_deref(), timeout)
                        .map_err(tool_error)?;
                    let value = serde_json::json!({
                        "exit_code": result.exit_code,
                        "timed_out": result.timed_out,
                        "stdout": result.stdout,
                        "stderr": result.stderr,
                        "stdout_truncated": result.stdout_truncated,
                        "stderr_truncated": result.stderr_truncated,
                    });
                    Ok(ToolOutput::UntrustedData(value.to_string()))
                })
            },
        )
    }

    #[derive(Deserialize)]
    struct BackgroundShellArgs {
        command: String,
        #[serde(default)]
        cwd: Option<String>,
    }

    #[derive(Deserialize)]
    struct BackgroundOutputArgs {
        id: u64,
        #[serde(default)]
        after: Option<usize>,
    }

    #[derive(Deserialize)]
    struct BackgroundStopArgs {
        id: u64,
    }

    fn background_shell_tool(access: Access) -> Tool {
        Tool::new(
            "background_shell",
            "Start a long-running shell command in the background on the native app. Returns a job id. Use background_output to read incremental output and background_stop to terminate it. The same execpolicy, approval and sandbox settings as `shell` apply.",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string", "description": "Command passed to `/bin/sh -c` (maximum 16 KiB)." },
                    "cwd": { "type": "string", "description": "Optional workspace-relative working directory." }
                },
                "required": ["command"]
            }),
            move |args| {
                let access = access.clone();
                Box::pin(async move {
                    let args: BackgroundShellArgs = crate::agent_runtime::decode_tool_args(args)?;
                    let id = access
                        .start_background(&args.command, args.cwd.as_deref())
                        .map_err(tool_error)?;
                    Ok(ToolOutput::UntrustedData(
                        serde_json::json!({ "id": id }).to_string(),
                    ))
                })
            },
        )
    }

    fn background_output_tool(access: Access) -> Tool {
        Tool::new(
            "background_output",
            "Read new output from a background job. Pass the byte offset returned by the previous call as `after`; the default is 0. Output is bounded.",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "id": { "type": "integer", "description": "Job id from background_shell or background_list." },
                    "after": { "type": "integer", "minimum": 0, "description": "Byte offset already read (default 0)." }
                },
                "required": ["id"]
            }),
            move |args| {
                let access = access.clone();
                Box::pin(async move {
                    let args: BackgroundOutputArgs = crate::agent_runtime::decode_tool_args(args)?;
                    let after = args.after.unwrap_or(0);
                    let Some(background) = access.background.as_ref() else {
                        return Err(tool_error("后台任务管理器不可用".into()));
                    };
                    let text = background
                        .output_for(args.id, after, &access.root)
                        .map_err(tool_error)?;
                    let next = after.saturating_add(text.len());
                    let info = background
                        .list_for(&access.root)
                        .into_iter()
                        .find(|job| job.id == args.id);
                    Ok(ToolOutput::UntrustedData(
                        serde_json::json!({
                            "id": args.id,
                            "text": text,
                            "next": next,
                            "running": info.as_ref().is_some_and(|job| job.running),
                            "exit_code": info.and_then(|job| job.exit_code),
                        })
                        .to_string(),
                    ))
                })
            },
        )
    }

    fn background_stop_tool(access: Access) -> Tool {
        Tool::new(
            "background_stop",
            "Stop one background job and its process group.",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "id": { "type": "integer", "description": "Job id from background_shell or background_list." }
                },
                "required": ["id"]
            }),
            move |args| {
                let access = access.clone();
                Box::pin(async move {
                    let args: BackgroundStopArgs = crate::agent_runtime::decode_tool_args(args)?;
                    let Some(background) = access.background.as_ref() else {
                        return Err(tool_error("后台任务管理器不可用".into()));
                    };
                    background
                        .stop_for(args.id, &access.root)
                        .map_err(tool_error)?;
                    Ok(ToolOutput::UntrustedData(
                        serde_json::json!({ "id": args.id, "stopped": true }).to_string(),
                    ))
                })
            },
        )
    }

    fn background_list_tool(access: Access) -> Tool {
        Tool::new(
            "background_list",
            "List background jobs started by this app.",
            serde_json::json!({ "type": "object", "properties": {} }),
            move |_args| {
                let access = access.clone();
                Box::pin(async move {
                    let Some(background) = access.background.as_ref() else {
                        return Err(tool_error("后台任务管理器不可用".into()));
                    };
                    Ok(ToolOutput::UntrustedData(
                        serde_json::to_string(&background.list_for(&access.root))
                            .unwrap_or_else(|_| "[]".into()),
                    ))
                })
            },
        )
    }

    fn tool_error(message: String) -> ToolError {
        ToolError::new(ToolErrorKind::Other, message)
    }

    fn read_path(path: &Path) -> Result<String, String> {
        let metadata = fs::metadata(path).map_err(|error| format!("无法读取文件信息：{error}"))?;
        if metadata.len() > MAX_READ_BYTES {
            return Err(format!(
                "文件超过 {} KiB，请改用 grep 或打开更小的范围",
                MAX_READ_BYTES / 1024
            ));
        }
        let bytes = fs::read(path).map_err(|error| format!("读取文件失败：{error}"))?;
        if bytes.contains(&0) {
            return Err("不支持二进制文件".into());
        }
        String::from_utf8(bytes).map_err(|_| "文件不是 UTF-8 文本".into())
    }

    fn grep_file(
        path: &Path,
        relative: &str,
        pattern: &regex::Regex,
        max_results: usize,
        matches: &mut Vec<GrepMatch>,
    ) -> bool {
        let Ok(metadata) = fs::metadata(path) else {
            return false;
        };
        if !metadata.is_file() || metadata.len() > MAX_GREP_FILE_BYTES {
            return false;
        }
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(_) => return false,
        };
        if bytes.contains(&0) {
            return false;
        }
        let Ok(text) = String::from_utf8(bytes) else {
            return false;
        };
        for (index, line) in text.lines().enumerate() {
            if pattern.is_match(line) {
                if matches.len() >= max_results {
                    return true;
                }
                matches.push(GrepMatch {
                    path: relative.to_owned(),
                    line: index + 1,
                    text: clip_line(line),
                });
            }
        }
        false
    }

    fn walk(root: &Path) -> impl Iterator<Item = Result<walkdir::DirEntry, walkdir::Error>> {
        walkdir::WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                !(entry.file_type().is_dir()
                    && crate::file_tree::EXCLUDED_DIRS
                        .iter()
                        .any(|name| entry.file_name() == OsStr::new(name)))
            })
    }

    fn relative_path(raw: &str) -> Result<PathBuf, String> {
        let raw = raw.trim();
        if raw.is_empty() || raw.len() > MAX_PATH_BYTES || raw.contains('\0') {
            return Err("路径为空、过长或包含 NUL".into());
        }
        let path = Path::new(raw);
        if path.is_absolute() {
            return Err("只接受工作区相对路径".into());
        }
        let mut out = PathBuf::new();
        for component in path.components() {
            match component {
                Component::Normal(name) => out.push(name),
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err("路径不得包含 .. 或绝对前缀".into());
                }
            }
        }
        if out.as_os_str().is_empty() {
            return Err("路径不能指向工作区根目录".into());
        }
        Ok(out)
    }

    fn relative_scope(raw: &str) -> Result<PathBuf, String> {
        let raw = raw.trim();
        if raw.is_empty() || raw == "." {
            Ok(PathBuf::new())
        } else {
            relative_path(raw)
        }
    }

    fn relative_display(root: &Path, path: &Path) -> Option<String> {
        path.strip_prefix(root)
            .ok()
            .map(|relative| relative.to_string_lossy().replace('\\', "/"))
    }

    fn clip_line(line: &str) -> String {
        let mut clipped: String = line.chars().take(MAX_GREP_LINE_CHARS).collect();
        if line.chars().count() > MAX_GREP_LINE_CHARS {
            clipped.push('…');
        }
        clipped
    }

    #[cfg(unix)]
    /// Resolve `bwrap` once for this command. PATH is inherited from the app,
    /// not from the model or workspace, so a repository cannot shadow the
    /// sandbox binary with its own file.
    fn find_bwrap() -> Option<PathBuf> {
        const TRUSTED_PATHS: &[&str] = &["/usr/bin/bwrap", "/bin/bwrap", "/usr/local/bin/bwrap"];
        if let Some(found) = TRUSTED_PATHS
            .iter()
            .map(PathBuf::from)
            .find(|path| path.is_file())
        {
            return Some(found);
        }
        std::env::var_os("PATH").and_then(|paths| {
            std::env::split_paths(&paths)
                .map(|dir| dir.join("bwrap"))
                .find(|path| path.is_file())
        })
    }

    fn kill_process_group(pid: u32) {
        if let Ok(pid) = i32::try_from(pid) {
            // SAFETY: `process_group(0)` made the child's pid the process-group
            // id. SIGKILL is sent only to that group; an already-empty group
            // returns ESRCH, which is ignored.
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
    }

    #[cfg(not(unix))]
    fn kill_process_group(_pid: u32) {}

    fn read_bounded(mut reader: impl Read, limit: usize) -> (String, bool) {
        let mut out = Vec::new();
        let mut buffer = [0u8; 8192];
        let mut truncated = false;
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    let take = (limit - out.len()).min(read);
                    out.extend_from_slice(&buffer[..take]);
                    if take < read {
                        truncated = true;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        (String::from_utf8_lossy(&out).into_owned(), truncated)
    }

    struct GlobResult {
        matches: Vec<String>,
        truncated: bool,
    }

    struct GrepResult {
        matches: Vec<GrepMatch>,
        truncated: bool,
        files_scanned: usize,
    }

    struct GrepMatch {
        path: String,
        line: usize,
        text: String,
    }

    #[derive(Debug)]
    struct ShellResult {
        exit_code: Option<i32>,
        timed_out: bool,
        stdout: String,
        stderr: String,
        stdout_truncated: bool,
        stderr_truncated: bool,
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::time::{SystemTime, UNIX_EPOCH};

        fn temp_root(label: &str) -> PathBuf {
            let serial = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos());
            let root = std::env::temp_dir().join(format!(
                "ziel-workspace-tools-{label}-{}-{serial}",
                std::process::id()
            ));
            fs::create_dir_all(&root).unwrap();
            root
        }

        fn access(label: &str, permission: Permission) -> (PathBuf, Access) {
            let root = temp_root(label);
            let access =
                Access::new(root.clone(), permission).expect("temporary workspace is usable");
            (root, access)
        }

        #[test]
        fn exec_rules_deny_before_a_process_is_spawned() {
            let root = temp_root("policy-deny");
            fs::create_dir_all(&root).unwrap();
            let access = Access::with_policy(
                root,
                Permission::FullControl,
                SandboxMode::Off,
                ApprovalPolicy::Never,
                vec![ExecRule {
                    prefix: "rm -rf /".into(),
                    action: crate::capabilities::policy::RuleAction::Deny,
                }],
                None,
                None,
            )
            .unwrap();
            let error = access
                .shell("rm -rf /tmp/ziel-test", None, Duration::from_secs(1))
                .unwrap_err();
            assert!(error.contains("execpolicy"));
        }

        #[test]
        fn on_request_without_an_approval_channel_fails_closed() {
            let root = temp_root("policy-approval");
            fs::create_dir_all(&root).unwrap();
            let access = Access::with_policy(
                root,
                Permission::FullControl,
                SandboxMode::Off,
                ApprovalPolicy::OnRequest,
                Vec::new(),
                None,
                None,
            )
            .unwrap();
            let error = access
                .shell("true", None, Duration::from_secs(1))
                .unwrap_err();
            assert!(error.contains("审批"));
        }

        #[test]
        fn permission_decides_the_exposed_tool_names() {
            let (_root, plan) = access("plan", Permission::Plan);
            let plan_tools = tools(plan);
            let names: Vec<&str> = plan_tools.iter().map(Tool::name).collect();
            assert_eq!(names, ["read_file", "glob", "grep"]);

            let (_root, edits) = access("edits", Permission::AcceptEdits);
            let edit_tools = tools(edits);
            let names: Vec<&str> = edit_tools.iter().map(Tool::name).collect();
            assert_eq!(
                names,
                ["read_file", "glob", "grep", "write_file", "apply_patch"]
            );

            let (_root, auto) = access("auto", Permission::Auto);
            let auto_tools = tools(auto);
            let names: Vec<&str> = auto_tools.iter().map(Tool::name).collect();
            assert_eq!(
                names,
                [
                    "read_file",
                    "glob",
                    "grep",
                    "write_file",
                    "apply_patch",
                    "shell"
                ]
            );

            let root = temp_root("chat");
            assert!(Access::new(root, Permission::ChatOnly).is_none());
        }

        #[test]
        fn paths_reject_absolute_parent_and_symlink_escapes() {
            let (root, access) = access("paths", Permission::AcceptEdits);
            fs::write(root.join("safe.txt"), "safe").unwrap();
            assert_eq!(access.read_text("safe.txt").unwrap(), "safe");
            assert!(access.read_text("../safe.txt").is_err());
            assert!(
                access
                    .read_text(root.join("safe.txt").to_str().unwrap())
                    .is_err()
            );

            let outside = temp_root("outside");
            fs::write(outside.join("secret.txt"), "secret").unwrap();
            std::os::unix::fs::symlink(outside.join("secret.txt"), root.join("link.txt")).unwrap();
            assert!(access.read_text("link.txt").is_err());
            assert!(access.write_text("link.txt", "changed", false).is_err());
            assert_eq!(
                fs::read_to_string(outside.join("secret.txt")).unwrap(),
                "secret"
            );
        }

        #[test]
        fn read_write_and_patch_stay_inside_the_workspace() {
            let (_root, access) = access("write", Permission::AcceptEdits);
            access
                .write_text("src/main.rs", "fn main() {}\n", true)
                .unwrap();
            assert_eq!(access.read_text("src/main.rs").unwrap(), "fn main() {}\n");

            let (count, bytes) = access
                .apply_patch("src/main.rs", "fn main", "fn run", false)
                .unwrap();
            assert_eq!((count, bytes), (1, "fn run() {}\n".len()));
            assert_eq!(access.read_text("src/main.rs").unwrap(), "fn run() {}\n");

            assert!(
                access
                    .apply_patch("src/main.rs", "missing", "x", false)
                    .is_err()
            );
            assert!(access.write_text("../escape.txt", "no", true).is_err());
        }

        #[test]
        fn glob_and_grep_skip_heavy_directories() {
            let (root, access) = access("search", Permission::Plan);
            fs::create_dir_all(root.join("src")).unwrap();
            fs::create_dir_all(root.join("target")).unwrap();
            fs::write(root.join("src/main.rs"), "fn main() {}\n// needle\n").unwrap();
            fs::write(root.join("src/lib.rs"), "pub fn lib() {}\n").unwrap();
            fs::write(root.join("target/hidden.rs"), "// needle\n").unwrap();

            let glob = access.glob("**/*.rs", 20).unwrap();
            assert_eq!(glob.matches, ["src/lib.rs", "src/main.rs"]);

            let grep = access.grep("needle", ".", 20).unwrap();
            assert_eq!(grep.matches.len(), 1);
            assert_eq!(grep.matches[0].path, "src/main.rs");
            assert_eq!(grep.matches[0].line, 2);
        }

        #[test]
        fn shell_reports_exit_output_and_timeout() {
            let (_root, access) = access("shell", Permission::FullControl);
            let ok = access
                .shell("printf hello; printf err >&2", None, Duration::from_secs(2))
                .unwrap();
            assert_eq!(ok.exit_code, Some(0));
            assert_eq!(ok.stdout, "hello");
            assert_eq!(ok.stderr, "err");
            assert!(!ok.timed_out);

            let failed = access
                .shell("exit 7", None, Duration::from_secs(2))
                .unwrap();
            assert_eq!(failed.exit_code, Some(7));

            let timed_out = access
                .shell("sleep 5", None, Duration::from_millis(100))
                .unwrap();
            assert!(timed_out.timed_out);
            assert_eq!(timed_out.exit_code, None);

            let capped = access
                .shell("yes x | head -c 100000", None, Duration::from_secs(5))
                .unwrap();
            assert!(capped.stdout_truncated);
            assert!(capped.stdout.len() <= MAX_SHELL_OUTPUT_BYTES);
        }

        #[test]
        fn shell_cwd_must_stay_inside_the_workspace() {
            let (root, access) = access("cwd", Permission::FullControl);
            fs::create_dir(root.join("sub")).unwrap();
            let result = access
                .shell("pwd", Some("sub"), Duration::from_secs(2))
                .unwrap();
            assert_eq!(result.exit_code, Some(0));
            assert_eq!(
                result.stdout.trim(),
                root.join("sub").canonicalize().unwrap().to_str().unwrap()
            );
            assert!(
                access
                    .shell("pwd", Some(".."), Duration::from_secs(2))
                    .is_err()
            );
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::{path::PathBuf, sync::mpsc};

    use ziel_agent_core::Tool;

    use crate::{
        ai_config::Permission,
        capabilities::policy::{ApprovalPolicy, ApprovalRequest, ExecRule, SandboxMode},
    };

    /// The browser has no local filesystem or process API. Keeping this type
    /// constructible but always `None` makes the shared send path explicit:
    /// wasm never registers native workspace tools.
    #[derive(Clone, Debug)]
    pub(crate) struct Access;

    impl Access {
        #[cfg(test)]
        pub(crate) fn new(_root: PathBuf, _permission: Permission) -> Option<Self> {
            None
        }

        pub(crate) fn with_policy(
            _root: PathBuf,
            _permission: Permission,
            _sandbox: SandboxMode,
            _approval: ApprovalPolicy,
            _rules: Vec<ExecRule>,
            _approval_tx: Option<mpsc::Sender<ApprovalRequest>>,
            _background: Option<crate::workspace::background::Background>,
        ) -> Option<Self> {
            None
        }
    }

    pub(crate) fn tools(_access: Access) -> Vec<Tool> {
        Vec::new()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
        fn wasm_never_exposes_native_workspace_tools() {
            assert!(Access::new(PathBuf::from("/workspace"), Permission::FullControl).is_none());
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native::{Access, tools};

#[cfg(target_arch = "wasm32")]
pub(crate) use web::{Access, tools};
