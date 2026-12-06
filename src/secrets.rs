//! API-key references and platform storage.
//!
//! Config files and session metadata never contain secret values. Native builds
//! store values in the system keyring and serialize a `keyring:...` reference;
//! Web stores values in process memory and serializes a `memory:...` reference,
//! so a refresh requires re-entering the key. References include the endpoint
//! hash, which prevents an old key from being sent to a changed endpoint.

use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

#[cfg(not(target_arch = "wasm32"))]
const SERVICE: &str = "dev.ziel.api-keys";
const KEYRING_PREFIX: &str = "keyring:";
const MEMORY_PREFIX: &str = "memory:";

static MEMORY: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
/// Values already known to be stored, avoiding a keyring round-trip on every
/// settings keystroke. The bool records whether the persistent backend won.
static STORED: OnceLock<Mutex<HashMap<String, (bool, String)>>> = OnceLock::new();
#[cfg(not(target_arch = "wasm32"))]
static MEMORY_FALLBACK: AtomicBool = AtomicBool::new(false);

fn memory() -> &'static Mutex<HashMap<String, String>> {
    MEMORY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn stored() -> &'static Mutex<HashMap<String, (bool, String)>> {
    STORED.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn is_reference(value: &str) -> bool {
    value.starts_with(KEYRING_PREFIX) || value.starts_with(MEMORY_PREFIX)
}

fn endpoint_hash(endpoint: &str) -> String {
    // FNV-1a is used only as a stable, non-secret endpoint identifier. It is
    // not relied on for cryptographic integrity.
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in endpoint.trim().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub(crate) fn stable_id(endpoint: &str) -> String {
    endpoint_hash(endpoint)
}

#[cfg(test)]
thread_local! {
    /// Stable within one test thread, unique across tests running in parallel.
    static TEST_SALT: String = {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        format!("test-{}", NEXT.fetch_add(1, Ordering::Relaxed))
    };
}

fn store_key(kind: &str, id: &str, endpoint: &str) -> String {
    let hash = endpoint_hash(endpoint);
    #[cfg(test)]
    {
        let salt = TEST_SALT.with(Clone::clone);
        format!("{kind}:{id}:{salt}:{hash}")
    }
    #[cfg(not(test))]
    {
        format!("{kind}:{id}:{hash}")
    }
}

/// Turns a legacy inline value into a reference, storing the value first.
/// Existing references are returned unchanged. A keyring failure falls back to
/// process memory rather than writing plaintext back to config.
pub(crate) fn reference_for(kind: &str, id: &str, endpoint: &str, value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        return String::new();
    }
    if is_reference(value) {
        return value.to_owned();
    }
    let key = store_key(kind, id, endpoint);
    if let Some((true, stored_value)) = stored()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&key)
        .cloned()
        && stored_value == value
    {
        return format!("{KEYRING_PREFIX}{key}");
    }
    #[cfg(not(target_arch = "wasm32"))]
    if !cfg!(test) && keyring_set(&key, value).is_ok() {
        stored()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key.clone(), (true, value.to_owned()));
        return format!("{KEYRING_PREFIX}{key}");
    }
    #[cfg(not(target_arch = "wasm32"))]
    if !cfg!(test) {
        MEMORY_FALLBACK.store(true, Ordering::Relaxed);
    }
    memory()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key.clone(), value.to_owned());
    stored()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key.clone(), (false, value.to_owned()));
    format!("{MEMORY_PREFIX}{key}")
}

/// Resolves a stored reference for an endpoint. Inline legacy values are
/// accepted only by [`resolve_or_inline`]; `resolve` never returns a plaintext
/// value that was not explicitly stored.
pub(crate) fn resolve(value: &str, endpoint: &str) -> Option<String> {
    let (backend, key) = if let Some(key) = value.strip_prefix(KEYRING_PREFIX) {
        ("keyring", key)
    } else {
        ("memory", value.strip_prefix(MEMORY_PREFIX)?)
    };
    let (_, hash) = key.rsplit_once(':')?;
    if hash != endpoint_hash(endpoint) {
        return None;
    }
    match backend {
        "memory" => memory()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(key)
            .cloned(),
        #[cfg(not(target_arch = "wasm32"))]
        "keyring" => keyring_get(key),
        _ => None,
    }
}

pub(crate) fn resolve_or_inline(value: &str, endpoint: &str) -> Option<String> {
    if value.trim().is_empty() || value.trim() == "<redacted>" {
        Some(String::new())
    } else if is_reference(value) {
        resolve(value, endpoint)
    } else {
        Some(value.to_owned())
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod keyring_worker {
    use std::{
        sync::{OnceLock, mpsc},
        thread,
        time::Duration,
    };

    use super::{MEMORY_FALLBACK, Ordering, SERVICE};

    const TIMEOUT: Duration = Duration::from_secs(4);

    enum Job {
        Get(String, mpsc::Sender<Option<String>>),
        Set(String, String, mpsc::Sender<Result<(), String>>),
        Delete(String),
    }

    static SENDER: OnceLock<Option<mpsc::Sender<Job>>> = OnceLock::new();

    fn sender() -> Option<&'static mpsc::Sender<Job>> {
        SENDER
            .get_or_init(|| {
                let (send, receive) = mpsc::channel();
                thread::Builder::new()
                    .name("ziel-keyring".into())
                    .spawn(move || {
                        for job in receive {
                            match job {
                                Job::Get(key, reply) => {
                                    let value = read(&key);
                                    let _ = reply.send(value);
                                }
                                Job::Set(key, value, reply) => {
                                    let _ = reply.send(write(&key, &value));
                                }
                                Job::Delete(key) => {
                                    if let Ok(entry) = keyring::Entry::new(SERVICE, &key) {
                                        let _ = entry.delete_credential();
                                    }
                                }
                            }
                        }
                    })
                    .ok()
                    .map(|_| send)
            })
            .as_ref()
    }

    fn read(key: &str) -> Option<String> {
        let entry = keyring::Entry::new(SERVICE, key).ok()?;
        match entry.get_password() {
            Ok(value) => Some(value),
            Err(keyring::Error::NoEntry) => None,
            Err(_) => {
                MEMORY_FALLBACK.store(true, Ordering::Relaxed);
                None
            }
        }
    }

    fn write(key: &str, value: &str) -> Result<(), String> {
        keyring::Entry::new(SERVICE, key)
            .and_then(|entry| entry.set_password(value))
            .map_err(|error| error.to_string())
    }

    pub(super) fn get(key: &str) -> Option<String> {
        let (send, receive) = mpsc::channel();
        if sender()?.send(Job::Get(key.into(), send)).is_err() {
            return None;
        }
        match receive.recv_timeout(TIMEOUT) {
            Ok(value) => value,
            Err(_) => {
                MEMORY_FALLBACK.store(true, Ordering::Relaxed);
                None
            }
        }
    }

    pub(super) fn set(key: &str, value: &str) -> Result<(), String> {
        let (send, receive) = mpsc::channel();
        sender()
            .ok_or_else(|| "keyring worker unavailable".to_owned())?
            .send(Job::Set(key.into(), value.into(), send))
            .map_err(|_| "keyring worker stopped".to_owned())?;
        receive
            .recv_timeout(TIMEOUT)
            .map_err(|_| "keyring request timed out".to_owned())?
    }

    pub(super) fn delete(key: &str) {
        if let Some(sender) = sender() {
            let _ = sender.send(Job::Delete(key.into()));
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn keyring_set(key: &str, value: &str) -> Result<(), String> {
    keyring_worker::set(key, value)
}

#[cfg(not(target_arch = "wasm32"))]
fn keyring_get(key: &str) -> Option<String> {
    keyring_worker::get(key)
}

/// True when a native keyring operation failed and values are only being kept
/// in process memory. The UI uses this to warn instead of claiming persistence.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn using_memory_fallback() -> bool {
    MEMORY_FALLBACK.load(Ordering::Relaxed)
}

/// Removes a stable provider key from the platform store. References are not
/// needed: the id/endpoint pair reconstructs the same entry.
pub(crate) fn forget(kind: &str, id: &str, endpoint: &str) {
    let hash = endpoint_hash(endpoint);
    let key = format!("{kind}:{id}:{hash}");
    memory()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&key);
    stored()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&key);
    #[cfg(not(target_arch = "wasm32"))]
    if !cfg!(test) {
        keyring_worker::delete(&key);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn contains_memory_reference(text: &str) -> bool {
    text.lines().any(|line| {
        let trimmed = line.trim_start();
        if !(trimmed.starts_with("api_key") || trimmed.starts_with("bearer")) {
            return false;
        }
        trimmed
            .split_once('=')
            .is_some_and(|(_, value)| value.trim().trim_matches('"').starts_with(MEMORY_PREFIX))
    })
}

pub(crate) fn contains_inline_secret(text: &str) -> bool {
    text.lines().any(|line| {
        let trimmed = line.trim_start();
        if !(trimmed.starts_with("api_key") || trimmed.starts_with("bearer")) {
            return false;
        }
        let Some((_, value)) = trimmed.split_once('=') else {
            return false;
        };
        let value = value.trim().trim_matches('"');
        !value.is_empty() && !is_reference(value)
    })
}

/// Redacts legacy inline `api_key` / `bearer` values before a prompt or log
/// display. References are left visible because they are not secrets.
pub(crate) fn redact_toml(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        let is_secret = trimmed.starts_with("api_key") || trimmed.starts_with("bearer");
        if is_secret && let Some((key, value)) = line.split_once('=') {
            let value = value.trim().trim_matches('"');
            if !is_reference(value) {
                out.push_str(key.trim_end());
                out.push_str(" = \"<redacted>\"\n");
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_are_endpoint_bound_and_never_expose_values() {
        let reference = reference_for("web", "1", "https://example.test", "secret");
        assert!(is_reference(&reference));
        assert!(!reference.contains("secret"));
        assert_eq!(
            resolve(&reference, "https://example.test").as_deref(),
            Some("secret")
        );
        assert_eq!(resolve(&reference, "https://other.test"), None);
        let redacted = redact_toml("[web]\napi_key = \"secret\"\nbearer = \"token\"\n");
        assert!(!redacted.contains("secret"));
        assert!(!redacted.contains("token"));
        assert!(redacted.contains("<redacted>"));
    }
}
