//! Physical storage for the editable TOML configuration.
//!
//! Native builds use `$XDG_DATA_HOME/ziel/config.toml` with private (0600)
//! atomic writes and poll it for external edits. Browser builds use a dedicated
//! `sessionStorage` key in the current tab; no server, `localStorage` or
//! IndexedDB is involved. A memory backend serves in-memory/test stores and the
//! storage-unavailable fallback.

/// Upper bound for the editable configuration document. It is far above any
/// realistic provider list/script set but small enough that reading or hot
/// reloading it cannot stall or exhaust the UI process.
pub(crate) const MAX_CONFIG_BYTES: usize = 2 * 1024 * 1024;

#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

pub(crate) struct ConfigIo {
    backend: Backend,
    memory: String,
    /// Set when the real platform store is unavailable and settings fall back
    /// to process memory. The UI shows this instead of pretending to persist.
    warning: Option<String>,
}

enum Backend {
    #[cfg(not(target_arch = "wasm32"))]
    NativeFile(PathBuf),
    #[cfg(target_arch = "wasm32")]
    SessionStorage,
    Memory {
        watch: bool,
    },
}

impl ConfigIo {
    /// The real backend for the current platform. A missing platform store falls
    /// back to process memory and exposes a warning instead of pretending to
    /// persist or making settings unusable.
    pub fn platform() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            match native_path() {
                Some(path) => Self {
                    backend: Backend::NativeFile(path),
                    memory: String::new(),
                    warning: None,
                },
                None => Self::memory_with_warning(
                    "无法确定本机配置目录（XDG_DATA_HOME / HOME），本次配置仅保存在进程内存中",
                ),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            // Browsers can deny `sessionStorage` (privacy settings, opaque
            // origins). Keep the settings usable in memory while the label and
            // error notice state that they will not survive the tab.
            match web_sys::window().and_then(|window| window.session_storage().ok().flatten()) {
                Some(_) => Self {
                    backend: Backend::SessionStorage,
                    memory: String::new(),
                    warning: None,
                },
                None => Self::memory_with_warning(
                    "浏览器拒绝 sessionStorage，本次配置仅保存在进程内存中",
                ),
            }
        }
    }

    /// In-memory configuration used by `cargo test` and by in-memory stores.
    /// It never touches the developer's real configuration file.
    pub fn memory() -> Self {
        Self {
            backend: Backend::Memory { watch: false },
            memory: String::new(),
            warning: None,
        }
    }

    /// A watchable in-memory backend for hot-reload tests on both targets.
    #[cfg(test)]
    pub fn memory_watchable() -> Self {
        Self {
            backend: Backend::Memory { watch: true },
            memory: String::new(),
            warning: None,
        }
    }

    /// Process-memory fallback for a missing platform store. Reads behave as an
    /// empty file, writes succeed for this run, and `warning` tells the UI that
    /// nothing reaches disk or `sessionStorage`.
    fn memory_with_warning(reason: &str) -> Self {
        Self {
            backend: Backend::Memory { watch: false },
            memory: String::new(),
            warning: Some(reason.into()),
        }
    }

    pub fn warning(&self) -> Option<&str> {
        self.warning.as_deref()
    }

    /// Whether the backing store can change outside the in-app editor, so the
    /// UI should poll it for hot reload.
    pub fn watches(&self) -> bool {
        match self.backend {
            #[cfg(not(target_arch = "wasm32"))]
            Backend::NativeFile(_) => true,
            #[cfg(target_arch = "wasm32")]
            Backend::SessionStorage => true,
            Backend::Memory { watch } => watch,
        }
    }

    pub fn label(&self) -> String {
        match &self.backend {
            #[cfg(not(target_arch = "wasm32"))]
            Backend::NativeFile(path) => path.display().to_string(),
            #[cfg(target_arch = "wasm32")]
            Backend::SessionStorage => "sessionStorage · ziel:sessions-v1:config.toml".into(),
            Backend::Memory { .. } => match &self.warning {
                Some(reason) => format!("内存配置（不会持久化）：{reason}"),
                None => "内存配置（不会持久化）".into(),
            },
        }
    }

    pub fn read(&self) -> Result<Option<String>, String> {
        let text = match &self.backend {
            #[cfg(not(target_arch = "wasm32"))]
            Backend::NativeFile(path) => match std::fs::read_to_string(path) {
                Ok(text) => Some(text),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(error) => return Err(format!("无法读取 {}：{error}", path.display())),
            },
            #[cfg(target_arch = "wasm32")]
            Backend::SessionStorage => {
                let storage = session_storage()?;
                storage
                    .get_item(SESSION_KEY)
                    .map_err(|error| format!("无法读取 sessionStorage：{error:?}"))?
            }
            Backend::Memory { .. } => (!self.memory.is_empty()).then(|| self.memory.clone()),
        };
        if let Some(text) = &text {
            check_size(text)?;
        }
        Ok(text)
    }

    pub fn write(&mut self, text: &str) -> Result<(), String> {
        check_size(text)?;
        match &self.backend {
            #[cfg(not(target_arch = "wasm32"))]
            Backend::NativeFile(path) => write_native(path, text),
            #[cfg(target_arch = "wasm32")]
            Backend::SessionStorage => {
                let storage = session_storage()?;
                storage
                    .set_item(SESSION_KEY, text)
                    .map_err(|error| format!("无法写入 sessionStorage（可能超出配额）：{error:?}"))
            }
            Backend::Memory { .. } => {
                self.memory = text.to_owned();
                Ok(())
            }
        }
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub fn at(path: PathBuf) -> Self {
        Self {
            backend: Backend::NativeFile(path),
            memory: String::new(),
            warning: None,
        }
    }
}

#[cfg(target_arch = "wasm32")]
const SESSION_KEY: &str = "ziel:sessions-v1:config.toml";

fn check_size(text: &str) -> Result<(), String> {
    if text.len() > MAX_CONFIG_BYTES {
        return Err(format!(
            "配置文件过大（{} KiB）；上限为 {} KiB",
            text.len() / 1024,
            MAX_CONFIG_BYTES / 1024
        ));
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn session_storage() -> Result<web_sys::Storage, String> {
    web_sys::window()
        .ok_or("浏览器窗口不可用")?
        .session_storage()
        .map_err(|error| format!("无法打开 sessionStorage：{error:?}"))?
        .ok_or_else(|| "sessionStorage 不可用".into())
}

#[cfg(not(target_arch = "wasm32"))]
fn native_path() -> Option<PathBuf> {
    use std::env;
    let absolute = |key| {
        env::var_os(key)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    absolute("XDG_DATA_HOME")
        .or_else(|| absolute("HOME").map(|home| home.join(".local/share")))
        .map(|data| data.join("ziel/config.toml"))
}

#[cfg(not(target_arch = "wasm32"))]
fn write_native(path: &PathBuf, text: &str) -> Result<(), String> {
    use std::{
        fs::{self, OpenOptions},
        io::Write,
        os::unix::fs::OpenOptionsExt,
    };
    let parent = path.parent().ok_or("配置文件路径没有父目录")?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("无法创建配置目录 {}：{error}", parent.display()))?;
    let temp = parent.join("config.toml.tmp");
    let _ = fs::remove_file(&temp);
    let write = || -> Result<(), String> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)
            .map_err(|error| format!("无法创建 {}：{error}", temp.display()))?;
        file.write_all(text.as_bytes())
            .map_err(|error| format!("无法写入 {}：{error}", temp.display()))?;
        file.sync_all()
            .map_err(|error| format!("无法同步 {}：{error}", temp.display()))?;
        drop(file);
        fs::rename(&temp, path).map_err(|error| format!("无法替换 {}：{error}", path.display()))
    };
    let result = write();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn memory_backend_round_trips_without_persistence_claims() {
        let mut io = ConfigIo::memory();
        assert!(io.read().unwrap().is_none());
        io.write("version = 1\n").unwrap();
        assert_eq!(io.read().unwrap().as_deref(), Some("version = 1\n"));
        assert!(!io.watches());
        assert!(io.label().contains("内存"));
        assert!(io.warning().is_none());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn unavailable_platform_store_falls_back_to_memory_with_a_warning() {
        let mut io = ConfigIo::memory_with_warning("sessionStorage 不可用");
        assert!(!io.watches());
        assert!(io.warning().is_some());
        assert!(io.label().contains("sessionStorage 不可用"));
        assert!(io.read().unwrap().is_none());
        io.write("version = 1\n").unwrap();
        assert_eq!(io.read().unwrap().as_deref(), Some("version = 1\n"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn oversized_documents_are_rejected_before_touching_the_backend() {
        let mut io = ConfigIo::memory();
        let oversized = "#".repeat(MAX_CONFIG_BYTES + 1);
        assert!(io.write(&oversized).is_err());
        assert!(io.read().unwrap().is_none());
        assert!(io.write("version = 1\n").is_ok());
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    #[test]
    fn native_file_is_private_atomic_and_reloadable() {
        use std::os::unix::fs::PermissionsExt;

        let root = std::env::temp_dir().join(format!(
            "ziel-config-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("config.toml");
        let mut io = ConfigIo::at(path.clone());
        assert!(io.watches());
        assert!(io.read().unwrap().is_none());
        io.write("version = 1\n").unwrap();
        assert_eq!(io.read().unwrap().as_deref(), Some("version = 1\n"));
        io.write("version = 2\n").unwrap();
        assert_eq!(io.read().unwrap().as_deref(), Some("version = 2\n"));
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert!(!root.join("config.toml.tmp").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
