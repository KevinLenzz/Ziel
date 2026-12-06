//! Native background process registry.
//!
//! The browser has no process API and never registers the background tools.
//! The shared handle still exists so the UI and tool layer can be written once;
//! every browser method fails with an explicit message.

use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) struct JobInfo {
    pub id: u64,
    pub command: String,
    pub running: bool,
    pub exit_code: Option<i32>,
    pub output_bytes: usize,
}

#[derive(Clone, Default)]
pub(crate) struct Background {
    inner: Arc<Mutex<Inner>>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct Inner {
    next: u64,
    jobs: std::collections::HashMap<u64, Job>,
}

#[cfg(target_arch = "wasm32")]
#[derive(Default)]
struct Inner;

#[cfg(not(target_arch = "wasm32"))]
struct Job {
    scope: std::path::PathBuf,
    command: String,
    child: std::process::Child,
    output: Arc<Mutex<String>>,
    truncated: Arc<std::sync::atomic::AtomicBool>,
    exit_code: Option<i32>,
}

impl Background {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn start(
        &self,
        mut command: std::process::Command,
        cwd: &std::path::Path,
        label: &str,
        scope: std::path::PathBuf,
    ) -> Result<u64, String> {
        use std::{process::Stdio, sync::atomic::AtomicBool};

        command
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|error| format!("无法启动后台命令：{error}"))?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let output = Arc::new(Mutex::new(String::new()));
        let truncated = Arc::new(AtomicBool::new(false));
        if let Some(pipe) = stdout {
            spawn_reader(pipe, "", Arc::clone(&output), Arc::clone(&truncated));
        }
        if let Some(pipe) = stderr {
            spawn_reader(
                pipe,
                "[stderr] ",
                Arc::clone(&output),
                Arc::clone(&truncated),
            );
        }
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        inner.next = inner.next.saturating_add(1);
        let id = inner.next;
        inner.jobs.insert(
            id,
            Job {
                scope,
                command: label.to_owned(),
                child,
                output,
                truncated,
                exit_code: None,
            },
        );
        Ok(id)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn refresh(job: &mut Job) {
        if job.exit_code.is_none()
            && let Ok(Some(status)) = job.child.try_wait()
        {
            job.exit_code = status.code();
        }
    }

    /// Jobs are scoped to the session workspace root. A model in one session
    /// cannot list, read, or stop another session's process by guessing ids.
    pub(crate) fn list_for(&self, scope: &std::path::Path) -> Vec<JobInfo> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut inner = self
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let mut rows = Vec::new();
            for (&id, job) in &mut inner.jobs {
                if job.scope != scope {
                    continue;
                }
                Self::refresh(job);
                rows.push(JobInfo {
                    id,
                    command: job.command.clone(),
                    running: job.exit_code.is_none(),
                    exit_code: job.exit_code,
                    output_bytes: job
                        .output
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .len(),
                });
            }
            rows.sort_by_key(|row| row.id);
            rows
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (&self.inner, scope);
            Vec::new()
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn output_for(
        &self,
        id: u64,
        after: usize,
        scope: &std::path::Path,
    ) -> Result<String, String> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let job = inner
            .jobs
            .get_mut(&id)
            .filter(|job| job.scope == scope)
            .ok_or("没有这个后台任务")?;
        Self::refresh(job);
        let output = job
            .output
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let start = output.floor_char_boundary(after.min(output.len()));
        let mut text = output[start..].to_owned();
        if job.truncated.load(std::sync::atomic::Ordering::Relaxed) {
            text.push_str("\n[output truncated]");
        }
        Ok(text)
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn output_for(
        &self,
        _id: u64,
        _after: usize,
        _scope: &std::path::Path,
    ) -> Result<String, String> {
        let _ = &self.inner;
        Err("浏览器没有后台进程输出。".into())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn stop_for(&self, id: u64, scope: &std::path::Path) -> Result<(), String> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let job = inner
            .jobs
            .get_mut(&id)
            .filter(|job| job.scope == scope)
            .ok_or("没有这个后台任务")?;
        if job.exit_code.is_none() {
            #[cfg(unix)]
            unsafe {
                // The caller starts the child in its own process group.
                libc::kill(-(job.child.id() as i32), libc::SIGKILL);
            }
            let _ = job.child.kill();
            let _ = job.child.wait();
            job.exit_code = Some(-1);
        }
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn stop_for(&self, _id: u64, _scope: &std::path::Path) -> Result<(), String> {
        let _ = &self.inner;
        Err("浏览器没有后台进程。".into())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_reader(
    mut pipe: impl std::io::Read + Send + 'static,
    prefix: &'static str,
    output: Arc<Mutex<String>>,
    truncated: Arc<std::sync::atomic::AtomicBool>,
) {
    use std::sync::atomic::Ordering;
    std::thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        loop {
            match pipe.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    let mut text = output
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if text.len() >= 64 * 1024 {
                        truncated.store(true, Ordering::Relaxed);
                        continue;
                    }
                    let remaining = 64 * 1024 - text.len();
                    let take = count.min(remaining);
                    if take < count {
                        truncated.store(true, Ordering::Relaxed);
                    }
                    text.push_str(prefix);
                    text.push_str(&String::from_utf8_lossy(&buffer[..take]));
                }
            }
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Inner {
    fn drop(&mut self) {
        for job in self.jobs.values_mut() {
            if job.exit_code.is_none() {
                unsafe {
                    libc::kill(-(job.child.id() as i32), libc::SIGKILL);
                }
                let _ = job.child.kill();
                let _ = job.child.wait();
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::{
        process::Command,
        time::{Duration, Instant},
    };

    #[test]
    fn captures_incremental_output_and_stops_the_job() {
        let jobs = Background::new();
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "printf hello; sleep 0.2; printf ' world'"]);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let scope = std::path::PathBuf::from("/tmp");
        let id = jobs
            .start(command, std::path::Path::new("/tmp"), "test", scope.clone())
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut text = String::new();
        while Instant::now() < deadline {
            text.push_str(&jobs.output_for(id, text.len(), &scope).unwrap_or_default());
            if text.contains("hello") && text.contains("world") {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(text.contains("hello"));
        assert!(text.contains("world"));
        assert!(jobs.list_for(&scope).iter().any(|job| job.id == id));
        assert!(jobs.list_for(std::path::Path::new("/other")).is_empty());
        jobs.stop_for(id, &scope).unwrap();
    }
}
