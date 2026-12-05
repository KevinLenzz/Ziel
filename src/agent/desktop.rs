//! Native `agent-desktop` CLI bridge.
//!
//! `agent-desktop` (https://github.com/vercel-labs/agent-desktop) is an external
//! CLI that reads and operates desktop apps through the OS accessibility tree.
//! It is **not** published on crates.io, so Ziel integrates it as an opt-in
//! external process instead of a compile-time dependency. The browser build has
//! no local process capability and never registers the tool.
//!
//! Security model: the model may only run commands from `ALLOWED_COMMANDS`,
//! with bounded arguments, and every call is a direct `execve` of the configured
//! binary (no shell, no command interpolation). `sandbox`, `batch`, `session`,
//! `trace`, `mcp`, `skills`, `open-system-surface` and the held-key daemon
//! commands are deliberately excluded. Enabling the tool is a user decision in
//! 「更多 → 桌面」; snapshots and output can contain private desktop content.

#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

/// Configuration persisted in `[desktop]` (TOML) and `metadata.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct DesktopConfig {
    /// Opt-in: when false the model never receives the `desktop` tool.
    #[serde(default)]
    pub enabled: bool,
    /// Path to the executable. Empty resolves `agent-desktop` from `PATH`.
    #[serde(default)]
    pub executable: String,
}

/// Commands the model may invoke. Read-only observation plus normal interaction;
/// see the module docs for the exclusions.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const ALLOWED_COMMANDS: &[&str] = &[
    "status",
    "permissions",
    "version",
    "list-surfaces",
    "list-apps",
    "list-windows",
    "list-displays",
    "snapshot",
    "find",
    "get",
    "is",
    "screenshot",
    "click",
    "double-click",
    "triple-click",
    "right-click",
    "type",
    "set-value",
    "clear",
    "focus",
    "select",
    "toggle",
    "check",
    "uncheck",
    "expand",
    "collapse",
    "scroll",
    "scroll-to",
    "press",
    "hover",
    "drag",
    "mouse-move",
    "mouse-click",
    "mouse-wheel",
    "launch",
    "close-app",
    "focus-window",
    "resize-window",
    "move-window",
    "minimize",
    "maximize",
    "restore",
    "clipboard-get",
    "clipboard-set",
    "clipboard-clear",
    "wait",
    "list-notifications",
    "dismiss-notification",
    "dismiss-all-notifications",
    "notification-action",
];

#[cfg(not(target_arch = "wasm32"))]
const MAX_ARGS: usize = 32;
#[cfg(not(target_arch = "wasm32"))]
const MAX_ARG_LEN: usize = 512;
#[cfg(not(target_arch = "wasm32"))]
const MAX_STDOUT: usize = 256 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const MAX_STDERR: usize = 32 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Structural validation for the TOML/metadata value. A missing binary is not
/// an error here (the user may enable the tool before installing it); the
/// settings page reports availability separately.
pub(crate) fn validate(config: &DesktopConfig) -> Result<(), String> {
    if config.executable.contains('\0') {
        return Err("[desktop].executable: expected a path without NUL".into());
    }
    if config.executable.len() > 4096 {
        return Err("[desktop].executable: path is too long".into());
    }
    Ok(())
}

/// Resolves the configured executable, or `agent-desktop` on `PATH`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn resolve(executable: &str) -> Option<PathBuf> {
    let trimmed = executable.trim();
    if trimmed.is_empty() {
        return search_path("agent-desktop");
    }
    let path = PathBuf::from(trimmed);
    if path.is_absolute() || path.components().count() > 1 {
        return path.is_file().then_some(path);
    }
    search_path(trimmed)
}

#[cfg(not(target_arch = "wasm32"))]
fn search_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Snapshot of a resolved desktop bridge, captured when a send is authorized so
/// later settings changes do not change a queued run.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug)]
pub(crate) struct DesktopAccess {
    executable: PathBuf,
    timeout: Duration,
}

/// The browser build cannot run local processes; the tool is never offered.
#[cfg(target_arch = "wasm32")]
#[derive(Clone, Debug)]
pub(crate) struct DesktopAccess;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn access(config: &DesktopConfig) -> Option<DesktopAccess> {
    if !config.enabled {
        return None;
    }
    Some(DesktopAccess {
        executable: resolve(&config.executable)?,
        timeout: DEFAULT_TIMEOUT,
    })
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn access(_: &DesktopConfig) -> Option<DesktopAccess> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
impl DesktopAccess {
    /// Runs one allowlisted command and returns its stdout. Arguments are passed
    /// as-is to `agent-desktop` (never through a shell), but are bounded so a
    /// model cannot build an unbounded argv.
    pub(crate) fn run(&self, command: &str, args: &[String]) -> Result<String, String> {
        if !ALLOWED_COMMANDS.contains(&command) {
            return Err(format!(
                "不允许的 agent-desktop 命令：{command}。可用命令：{}",
                ALLOWED_COMMANDS.join(", ")
            ));
        }
        if args.len() > MAX_ARGS {
            return Err(format!("agent-desktop 参数过多（最多 {MAX_ARGS} 个）"));
        }
        for arg in args {
            if arg.len() > MAX_ARG_LEN {
                return Err(format!(
                    "agent-desktop 单个参数过长（最多 {MAX_ARG_LEN} 字节）"
                ));
            }
            if arg.contains('\0') {
                return Err("agent-desktop 参数不能包含 NUL".into());
            }
        }
        let mut child = std::process::Command::new(&self.executable)
            .arg(command)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|error| format!("无法启动 agent-desktop：{error}"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "无法读取 agent-desktop 输出".to_owned())?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| "无法读取 agent-desktop 错误输出".to_owned())?;
        // Drain both pipes on their own threads; polling `try_wait` while a pipe
        // fills would otherwise deadlock the child.
        let out_reader = std::thread::spawn(move || read_capped(stdout, MAX_STDOUT));
        let err_reader = std::thread::spawn(move || read_capped(stderr, MAX_STDERR));
        let deadline = std::time::Instant::now() + self.timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("等待 agent-desktop 失败：{error}"));
                }
            }
            if std::time::Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "agent-desktop {command} 超时（{} 秒）",
                    self.timeout.as_secs().max(1)
                ));
            }
            std::thread::sleep(Duration::from_millis(25));
        };
        let out = out_reader.join().unwrap_or_default();
        let err = err_reader.join().unwrap_or_default();
        if status.success() {
            let mut text = String::from_utf8_lossy(&out).into_owned();
            if out.len() >= MAX_STDOUT {
                text.push_str("\n…（输出已截断）");
            }
            Ok(text)
        } else {
            let code = status
                .code()
                .map_or_else(|| "signal".to_owned(), |code| code.to_string());
            Err(format!(
                "agent-desktop {command} 失败（退出码 {code}）：{}",
                String::from_utf8_lossy(&err)
            ))
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn read_capped(mut reader: impl std::io::Read, cap: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                if out.len() < cap {
                    let take = read.min(cap - out.len());
                    out.extend_from_slice(&buf[..take]);
                }
                // Keep reading even past the cap so the child never blocks.
            }
        }
    }
    out
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn script(body: &str) -> PathBuf {
        // Every call gets a fresh path opened with `create_new`, so a test never
        // rewrites a script another thread (or a stale process) may be executing.
        // Reusing paths is what produced transient ETXTBSY failures.
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut serial = NEXT.fetch_add(1, Ordering::Relaxed);
        loop {
            let path = std::env::temp_dir().join(format!(
                "ziel-agent-desktop-{}-{serial}.sh",
                std::process::id()
            ));
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut file) => {
                    file.write_all(format!("#!/bin/sh\n{body}\n").as_bytes())
                        .expect("write test script");
                    file.set_permissions(std::fs::Permissions::from_mode(0o755))
                        .expect("make test script executable");
                    return path;
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    serial = NEXT.fetch_add(1, Ordering::Relaxed);
                }
                Err(error) => panic!("create test script: {error}"),
            }
        }
    }

    fn run_retrying_text_busy(access: &DesktopAccess, command: &str) -> Result<String, String> {
        for attempt in 0..3 {
            match access.run(command, &[]) {
                Err(error)
                    if attempt < 2
                        && (error.contains("Text file busy") || error.contains("os error 26")) =>
                {
                    // Some filesystems report ETXTBSY briefly after the script is
                    // closed; retrying avoids a spurious release-CI failure.
                    std::thread::sleep(Duration::from_millis(20));
                }
                result => return result,
            }
        }
        unreachable!("the third attempt always returns")
    }

    fn access_to(path: PathBuf) -> DesktopAccess {
        DesktopAccess {
            executable: path,
            timeout: Duration::from_secs(5),
        }
    }

    #[test]
    fn allowlist_rejects_unknown_and_shell_like_commands() {
        let access = access_to(script("echo unreachable"));
        for command in ["sandbox", "batch", "session", "mcp", "skills", "bash", ""] {
            assert!(
                access.run(command, &[]).is_err(),
                "{command:?} must be rejected"
            );
        }
        for command in ["snapshot", "click", "type"] {
            assert!(ALLOWED_COMMANDS.contains(&command));
        }
    }

    #[test]
    fn temp_script_paths_are_unique() {
        let first = script("exit 0");
        let second = script("exit 0");
        assert_ne!(first, second);
        let _ = std::fs::remove_file(first);
        let _ = std::fs::remove_file(second);
    }

    #[test]
    fn runs_an_allowlisted_command_without_a_shell() {
        let path = script("printf '{\"ok\":true,\"command\":\"%s\"}' \"$1\"");
        let access = access_to(path.clone());
        let out = run_retrying_text_busy(&access, "status").expect("status runs");
        assert!(out.contains("\"command\":\"status\""), "{out}");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn non_zero_exit_surfaces_stderr() {
        let path = script("echo 'boom' >&2; exit 3");
        let access = access_to(path.clone());
        let error = run_retrying_text_busy(&access, "snapshot").expect_err("failure surfaces");
        assert!(error.contains("boom"), "{error}");
        assert!(error.contains('3'), "{error}");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn oversized_arguments_are_rejected_before_spawning() {
        let access = access_to(script("echo unreachable"));
        assert!(
            access
                .run("snapshot", &["x".repeat(MAX_ARG_LEN + 1)])
                .is_err()
        );
        assert!(
            access
                .run("snapshot", &vec!["a".to_owned(); MAX_ARGS + 1])
                .is_err()
        );
    }

    #[test]
    fn a_hung_command_times_out_and_is_killed() {
        let path = script("sleep 5");
        let mut access = access_to(path.clone());
        access.timeout = Duration::from_millis(120);
        // Concurrent tests can fork while this fresh script is still settling,
        // which surfaces as a transient ETXTBSY at spawn time; retry that here
        // just like the other tests that execute a generated script.
        let error = run_retrying_text_busy(&access, "snapshot").expect_err("timeout");
        assert!(error.contains("超时"), "{error}");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn access_requires_the_toggle_and_a_resolvable_binary() {
        let path = script("exit 0");
        let configured = path.display().to_string();
        assert!(
            access(&DesktopConfig {
                enabled: false,
                executable: configured.clone(),
            })
            .is_none(),
            "disabled config never exposes the tool"
        );
        assert!(
            access(&DesktopConfig {
                enabled: true,
                executable: configured,
            })
            .is_some()
        );
        assert!(
            access(&DesktopConfig {
                enabled: true,
                executable: "/definitely/missing/agent-desktop".into(),
            })
            .is_none(),
            "a missing binary is not offered"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn validate_rejects_nul_and_long_paths() {
        assert!(validate(&DesktopConfig::default()).is_ok());
        assert!(
            validate(&DesktopConfig {
                enabled: true,
                executable: "a\0b".into(),
            })
            .is_err()
        );
        assert!(
            validate(&DesktopConfig {
                enabled: true,
                executable: "p".repeat(5000),
            })
            .is_err()
        );
    }
}

#[cfg(all(test, target_arch = "wasm32"))]
mod wasm_tests {
    use super::*;
    use wasm_bindgen_test::wasm_bindgen_test;

    #[wasm_bindgen_test]
    fn the_browser_never_exposes_a_desktop_bridge() {
        let config = DesktopConfig {
            enabled: true,
            executable: "/bin/true".into(),
        };
        assert!(
            access(&config).is_none(),
            "wasm must never offer the desktop tool"
        );
        assert!(validate(&config).is_ok());
    }
}
