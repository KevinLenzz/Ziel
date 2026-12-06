use std::{collections::HashMap, ops::Range};

use serde::{Deserialize, Serialize};

use crate::reply_meta::SourceRef;

pub(crate) type ThreadId = u64;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredPair {
    pub question: String,
    pub answer: String,
    /// Bounded, display-only provider reasoning. Never part of inference context.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<crate::reasoning::Reasoning>,
    pub bookmarked: bool,
    pub hidden: bool,
    /// Names of files attached to this turn. Contents are memory-only and are
    /// never written to JSONL; older records deserialize with an empty list.
    #[serde(default)]
    pub attachments: Vec<String>,
    /// Completion time of the assistant reply, in Unix seconds. Older records
    /// have no timestamp and the UI simply omits the line.
    #[serde(default)]
    pub created_at: Option<i64>,
    /// Web results used by a search-enabled answer. Persisted so the source
    /// icons survive reloads; favicon images themselves are fetched/cached.
    #[serde(default)]
    pub sources: Vec<SourceRef>,
    /// Display notices, including attachment fallbacks and whether this turn
    /// failed. Failed attempts are visible in history but not model context.
    #[serde(default)]
    pub notices: Vec<crate::attachment_flow::ReplyNotice>,
    /// Read-only reply versions from regeneration. Only `answer` and its
    /// metadata represent this turn in future context and memory.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<ReplyVersion>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ReplyVersion {
    pub answer: String,
    pub reasoning: Option<crate::reasoning::Reasoning>,
    pub created_at: Option<i64>,
    pub sources: Vec<SourceRef>,
    pub notices: Vec<crate::attachment_flow::ReplyNotice>,
}

impl StoredPair {
    pub(crate) fn add_reply_version(&mut self, mut version: ReplyVersion, make_current: bool) {
        if make_current {
            use std::mem::swap;
            swap(&mut self.answer, &mut version.answer);
            swap(&mut self.reasoning, &mut version.reasoning);
            swap(&mut self.created_at, &mut version.created_at);
            swap(&mut self.sources, &mut version.sources);
            swap(&mut self.notices, &mut version.notices);
        }
        self.alternatives.push(version);
    }
    pub(crate) fn failed(&self) -> bool {
        crate::attachment_flow::ReplyNotice::marks_failed_reply(&self.notices)
    }
}

pub(crate) trait SessionStore {
    fn load_metadata(&self) -> Result<Option<String>, String>;
    fn save_metadata(&mut self, json: &str) -> Result<(), String>;
    fn len(&mut self, thread: ThreadId) -> Result<usize, String>;
    /// Returns up to `limit` pairs immediately before `min(before, len)`, oldest first.
    fn page(
        &mut self,
        thread: ThreadId,
        before: usize,
        limit: usize,
    ) -> Result<Vec<StoredPair>, String>;
    fn append(&mut self, thread: ThreadId, pair: &StoredPair) -> Result<(), String>;
    fn replace(&mut self, thread: ThreadId, index: usize, pair: &StoredPair) -> Result<(), String>;
    /// Deletes every stored pair for `thread`. Missing data is not an error;
    /// permanent deletion must remain retryable after a partial failure.
    fn remove(&mut self, thread: ThreadId) -> Result<(), String>;
    /// Deletes every session record and transcript owned by this store while
    /// keeping the store usable. Used only after the user confirms that invalid
    /// metadata may be destroyed; the lock file and unrelated configuration are
    /// not removed.
    fn reset(&mut self) -> Result<(), String>;
}

pub(crate) fn open() -> Result<Box<dyn SessionStore>, String> {
    platform::open()
}

pub(crate) fn memory() -> Box<dyn SessionStore> {
    Box::<MemoryStore>::default()
}

fn page_range(len: usize, before: usize, limit: usize) -> Range<usize> {
    let end = before.min(len);
    end.saturating_sub(limit)..end
}

fn missing_pair(thread: ThreadId, index: usize) -> String {
    format!("Thread {thread} has no pair at index {index}")
}

#[derive(Default)]
struct MemoryStore {
    metadata: Option<String>,
    threads: HashMap<ThreadId, Vec<StoredPair>>,
}

impl SessionStore for MemoryStore {
    fn load_metadata(&self) -> Result<Option<String>, String> {
        Ok(self.metadata.clone())
    }

    fn save_metadata(&mut self, json: &str) -> Result<(), String> {
        self.metadata = Some(json.to_owned());
        Ok(())
    }

    fn len(&mut self, thread: ThreadId) -> Result<usize, String> {
        Ok(self.threads.get(&thread).map_or(0, Vec::len))
    }

    fn page(
        &mut self,
        thread: ThreadId,
        before: usize,
        limit: usize,
    ) -> Result<Vec<StoredPair>, String> {
        let Some(pairs) = self.threads.get(&thread) else {
            return Ok(Vec::new());
        };
        Ok(pairs[page_range(pairs.len(), before, limit)].to_vec())
    }

    fn append(&mut self, thread: ThreadId, pair: &StoredPair) -> Result<(), String> {
        self.threads.entry(thread).or_default().push(pair.clone());
        Ok(())
    }

    fn replace(&mut self, thread: ThreadId, index: usize, pair: &StoredPair) -> Result<(), String> {
        let existing = self
            .threads
            .get_mut(&thread)
            .and_then(|pairs| pairs.get_mut(index))
            .ok_or_else(|| missing_pair(thread, index))?;
        existing.clone_from(pair);
        Ok(())
    }

    fn remove(&mut self, thread: ThreadId) -> Result<(), String> {
        self.threads.remove(&thread);
        Ok(())
    }

    fn reset(&mut self) -> Result<(), String> {
        self.metadata = None;
        self.threads.clear();
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod platform {
    use std::{
        collections::hash_map::Entry,
        env,
        fs::{self, File, OpenOptions},
        io::{self, BufRead, BufReader, ErrorKind, Seek, SeekFrom, Write},
        path::{Path, PathBuf},
    };

    use super::*;

    pub(crate) fn open() -> Result<Box<dyn SessionStore>, String> {
        let absolute_env_path = |key| {
            env::var_os(key)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let data_home = absolute_env_path("XDG_DATA_HOME")
            .or_else(|| absolute_env_path("HOME").map(|home| home.join(".local/share")))
            .ok_or("Neither XDG_DATA_HOME nor HOME specifies an absolute path")?;
        Ok(Box::new(NativeStore::at(
            data_home.join("ziel/sessions-v1"),
        )?))
    }

    struct NativeStore {
        root: PathBuf,
        lock: File,
        threads: HashMap<ThreadId, ThreadIndex>,
    }

    impl Drop for NativeStore {
        fn drop(&mut self) {
            // A concurrently spawned Git process can briefly inherit the file description
            // before exec closes it. Explicit unlock makes an immediate reopen reliable.
            let _ = self.lock.unlock();
        }
    }

    #[derive(Default)]
    struct ThreadIndex {
        offsets: Vec<u64>,
        end: Option<u64>,
        incomplete_tail: bool,
    }

    #[derive(Serialize, Deserialize)]
    struct Record<P> {
        index: usize,
        pair: P,
    }

    impl NativeStore {
        fn at(root: PathBuf) -> Result<Self, String> {
            let mut dirs = fs::DirBuilder::new();
            dirs.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt as _;
                dirs.mode(0o700);
            }
            on_disk(&root, dirs.create(&root))?;
            let path = root.join("store.lock");
            let lock = on_disk(
                &path,
                private_file()
                    .write(true)
                    .create(true)
                    .truncate(false)
                    .open(&path),
            )?;
            // Cached offsets and append indices require exclusive access by cooperating instances.
            lock.try_lock()
                .map_err(|error| format!("Could not lock {}: {error}", path.display()))?;
            Ok(Self {
                root,
                lock,
                threads: HashMap::new(),
            })
        }

        fn thread_path(&self, thread: ThreadId) -> PathBuf {
            self.root.join(format!("thread-{thread}.jsonl"))
        }

        fn index(&mut self, thread: ThreadId, path: &Path) -> Result<&mut ThreadIndex, String> {
            Ok(match self.threads.entry(thread) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => entry.insert(on_disk(path, scan(path))?),
            })
        }

        fn write_pair(
            &mut self,
            thread: ThreadId,
            replace: Option<usize>,
            pair: &StoredPair,
        ) -> Result<(), String> {
            let path = self.thread_path(thread);
            let cached = self.index(thread, &path)?;
            if cached.incomplete_tail {
                return Err(format!(
                    "{} ends with an incomplete record; refusing to append without repair",
                    path.display()
                ));
            }
            let len = cached.offsets.len();
            let index = replace.unwrap_or(len);
            if replace.is_some() && index >= len {
                return Err(missing_pair(thread, index));
            }
            let end = cached.end;
            let offset = end.unwrap_or(0);
            let mut line = serde_json::to_vec(&Record { index, pair })
                .map_err(|error| format!("Could not serialize pair {index}: {error}"))?;
            line.push(b'\n');
            let new_end = offset
                .checked_add(line.len() as u64)
                .ok_or("Transcript file is too large")?;
            if let Err(error) = on_disk(&path, append_line(&self.root, &path, end, &line)) {
                // Even an error can leave a complete record or a torn tail. Re-scan on next access.
                self.threads.remove(&thread);
                return Err(error);
            }
            let cached = self.index(thread, &path)?;
            if index == len {
                cached.offsets.push(offset);
            } else {
                cached.offsets[index] = offset;
            }
            cached.end = Some(new_end);
            Ok(())
        }
    }

    fn on_disk<T>(path: &Path, result: io::Result<T>) -> Result<T, String> {
        result.map_err(|error| format!("{}: {error}", path.display()))
    }

    fn private_file() -> OpenOptions {
        let mut options = OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        options
    }

    fn absent_as_none<T>(result: io::Result<T>) -> io::Result<Option<T>> {
        match result {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn read_record(line: &[u8], offset: u64) -> io::Result<Record<StoredPair>> {
        serde_json::from_slice(line).map_err(|error| {
            io::Error::new(ErrorKind::InvalidData, format!("byte {offset}: {error}"))
        })
    }

    fn scan(path: &Path) -> io::Result<ThreadIndex> {
        let Some(file) = absent_as_none(File::open(path))? else {
            return Ok(ThreadIndex::default());
        };
        let mut reader = BufReader::new(file);
        let mut index = ThreadIndex::default();
        let mut line = Vec::new();
        let mut offset = 0;
        loop {
            line.clear();
            let bytes = reader.read_until(b'\n', &mut line)?;
            if bytes == 0 || !line.ends_with(b"\n") {
                index.incomplete_tail = bytes != 0;
                index.end = Some(offset + bytes as u64);
                return Ok(index);
            }
            let record = read_record(&line, offset)?;
            if record.index == index.offsets.len() {
                index.offsets.push(offset);
            } else if let Some(previous) = index.offsets.get_mut(record.index) {
                *previous = offset;
            } else {
                return Err(io::Error::new(
                    ErrorKind::InvalidData,
                    format!("byte {offset}: record skips to pair index {}", record.index),
                ));
            }
            offset += bytes as u64;
        }
    }

    fn read_page(path: &Path, offsets: &[u64], first: usize) -> io::Result<Vec<StoredPair>> {
        let mut reader = BufReader::new(File::open(path)?);
        let mut line = Vec::new();
        offsets
            .iter()
            .zip(first..)
            .map(|(&offset, index)| {
                reader.seek(SeekFrom::Start(offset))?;
                line.clear();
                reader.read_until(b'\n', &mut line)?;
                if !line.ends_with(b"\n") {
                    return Err(io::Error::new(
                        ErrorKind::UnexpectedEof,
                        format!("incomplete record at byte {offset}"),
                    ));
                }
                let record = read_record(&line, offset)?;
                if record.index != index {
                    return Err(io::Error::new(
                        ErrorKind::InvalidData,
                        format!("expected pair index {index} at byte {offset}"),
                    ));
                }
                Ok(record.pair)
            })
            .collect()
    }

    fn append_line(root: &Path, path: &Path, end: Option<u64>, line: &[u8]) -> io::Result<()> {
        let mut file = private_file()
            .append(true)
            .create_new(end.is_none())
            .open(path)?;
        if file.metadata()?.len() != end.unwrap_or(0) {
            return Err(io::Error::other("transcript changed since indexing"));
        }
        file.write_all(line)?;
        file.sync_all()?;
        if end.is_none() {
            File::open(root)?.sync_all()?;
        }
        Ok(())
    }

    fn write_metadata(root: &Path, path: &Path, json: &str) -> io::Result<()> {
        let temp = root.join("metadata.json.tmp");
        // A crashed writer may leave this temp file; the live store holds the lock.
        absent_as_none(fs::remove_file(&temp))?;
        let result = (|| {
            let mut file = private_file().write(true).create_new(true).open(&temp)?;
            file.write_all(json.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result?;
        File::open(root)?.sync_all()
    }

    impl SessionStore for NativeStore {
        fn load_metadata(&self) -> Result<Option<String>, String> {
            let path = self.root.join("metadata.json");
            on_disk(&path, absent_as_none(fs::read_to_string(&path)))
        }

        fn save_metadata(&mut self, json: &str) -> Result<(), String> {
            let path = self.root.join("metadata.json");
            on_disk(&path, write_metadata(&self.root, &path, json))
        }

        fn len(&mut self, thread: ThreadId) -> Result<usize, String> {
            let path = self.thread_path(thread);
            Ok(self.index(thread, &path)?.offsets.len())
        }

        fn page(
            &mut self,
            thread: ThreadId,
            before: usize,
            limit: usize,
        ) -> Result<Vec<StoredPair>, String> {
            let path = self.thread_path(thread);
            let offsets = &self.index(thread, &path)?.offsets;
            let range = page_range(offsets.len(), before, limit);
            if range.is_empty() {
                return Ok(Vec::new());
            }
            let first = range.start;
            on_disk(&path, read_page(&path, &offsets[range], first))
        }

        fn append(&mut self, thread: ThreadId, pair: &StoredPair) -> Result<(), String> {
            self.write_pair(thread, None, pair)
        }

        fn replace(
            &mut self,
            thread: ThreadId,
            index: usize,
            pair: &StoredPair,
        ) -> Result<(), String> {
            self.write_pair(thread, Some(index), pair)
        }

        fn remove(&mut self, thread: ThreadId) -> Result<(), String> {
            let path = self.thread_path(thread);
            // Drop the cached offsets before touching the file: a failed removal
            // must not leave an index pointing at a partially deleted transcript.
            self.threads.remove(&thread);
            on_disk(&path, absent_as_none(fs::remove_file(&path))).map(|_| ())
        }

        fn reset(&mut self) -> Result<(), String> {
            // Remove only files this store owns. `store.lock` stays open so the
            // same handle can immediately save a fresh book; any unrelated file
            // a user placed in the directory is left alone. Invalidate cached
            // offsets first so a partial failure can still be retried safely.
            self.threads.clear();
            let entries = on_disk(&self.root, fs::read_dir(&self.root))?;
            for entry in entries {
                let entry = on_disk(&self.root, entry)?;
                let name = entry.file_name();
                let name = name.to_string_lossy();
                let owned = name == "metadata.json"
                    || name == "metadata.json.tmp"
                    || (name.starts_with("thread-") && name.ends_with(".jsonl"));
                if !owned {
                    continue;
                }
                let path = entry.path();
                match entry.file_type() {
                    Ok(kind) if kind.is_dir() => on_disk(&path, fs::remove_dir_all(&path))?,
                    _ => {
                        on_disk(&path, absent_as_none(fs::remove_file(&path)))?;
                    }
                }
            }
            on_disk(
                &self.root,
                File::open(&self.root).and_then(|dir| dir.sync_all()),
            )?;
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use std::time::{SystemTime, UNIX_EPOCH};

        use super::*;
        use crate::session_store::tests::{exercise_store, pair};

        struct TestDir(PathBuf);

        impl TestDir {
            fn new() -> Self {
                let nanos = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos();
                let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp");
                fs::create_dir_all(&root).unwrap();
                let path = root.join(format!("session-store-{}-{nanos}", std::process::id()));
                fs::create_dir(&path).unwrap();
                Self(path)
            }
        }

        impl Drop for TestDir {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        #[test]
        fn provider_keys_share_private_metadata_and_do_not_enter_jsonl() {
            use crate::{
                documents::DocProvider,
                sessions::{Book, ModelProviderSettings},
            };
            #[cfg(unix)]
            use std::os::unix::fs::PermissionsExt as _;

            let dir = TestDir::new();
            let root = dir.0.join("settings");
            let mut store = NativeStore::at(root.clone()).unwrap();
            let mut book = Book::demo(&["general"]);
            book.language = crate::i18n::Lang::En;
            book.model_providers.push(ModelProviderSettings {
                base: "https://model.invalid/v1".into(),
                api_key: "model-test-key".into(),
            });
            book.web_providers[0].api_key = "web-test-key".into();
            book.voice_providers[0].api_key = "voice-test-key".into();
            book.image_providers[0].api_key = "image-test-key".into();
            let mut doc = DocProvider::new(1);
            doc.api_key = "doc-test-key".into();
            book.doc_providers.push(doc);
            book.save(&mut store).unwrap();
            store.append(1, &pair("ordinary message")).unwrap();
            assert!(
                !fs::read_to_string(store.thread_path(1))
                    .unwrap()
                    .contains("-test-key")
            );
            #[cfg(unix)]
            assert_eq!(
                fs::metadata(root.join("metadata.json"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
            drop(store);

            let reopened = NativeStore::at(root.clone()).unwrap();
            let loaded = Book::load(&reopened).unwrap().unwrap();
            assert_eq!(loaded.language, crate::i18n::Lang::En);
            let endpoint = loaded
                .model_provider("https://model.invalid/v1")
                .unwrap()
                .endpoint()
                .unwrap();
            assert!(endpoint.rig_parts().1.is_empty());
            // Keys live in the secret store/TOML reference, never in the
            // metadata snapshot.
            assert!(
                fs::read_to_string(root.join("metadata.json"))
                    .unwrap()
                    .find("test-key")
                    .is_none()
            );
            assert!(loaded.model_providers[0].api_key.is_empty());
            assert!(loaded.web_providers[0].api_key.is_empty());
            assert!(loaded.voice_providers[0].api_key.is_empty());
            assert!(loaded.image_providers[0].api_key.is_empty());
            assert!(loaded.doc_providers[0].api_key.is_empty());
        }

        #[test]
        fn reset_removes_metadata_and_transcripts_but_keeps_the_lock() {
            let dir = TestDir::new();
            let mut store = NativeStore::at(dir.0.clone()).unwrap();
            exercise_store(&mut store);
            fs::write(dir.0.join("unrelated.txt"), b"keep").unwrap();
            store.reset().unwrap();
            assert_eq!(store.load_metadata().unwrap(), None);
            assert_eq!(store.len(7).unwrap(), 0);
            assert!(!dir.0.join("metadata.json").exists());
            assert!(!dir.0.join("thread-7.jsonl").exists());
            assert!(dir.0.join("unrelated.txt").exists());
            assert!(dir.0.join("store.lock").exists());
        }

        #[test]
        fn roundtrip_replays_replacements_without_rewriting_history() {
            let dir = TestDir::new();
            let mut store = NativeStore::at(dir.0.clone()).unwrap();
            assert!(NativeStore::at(dir.0.clone()).is_err());
            exercise_store(&mut store);
            let path = store.thread_path(7);
            let prefix = fs::read(&path).unwrap();
            let latest = pair("latest");
            store.replace(7, 1, &latest).unwrap();
            let bytes = fs::read(&path).unwrap();
            assert!(bytes.len() > prefix.len() && bytes.starts_with(&prefix));

            let expected = store.page(7, usize::MAX, 10).unwrap();
            drop(store);
            let mut reopened = NativeStore::at(dir.0.clone()).unwrap();
            assert_eq!(
                reopened.load_metadata().unwrap().as_deref(),
                Some("{\"version\":2}")
            );
            assert_eq!(reopened.len(7).unwrap(), 3);
            assert_eq!(reopened.page(7, usize::MAX, 10).unwrap(), expected);
            assert_eq!(reopened.page(7, 2, 1).unwrap(), [latest]);
            assert_eq!(reopened.page(8, 1, 1).unwrap(), [pair("other thread")]);
        }

        #[test]
        fn incomplete_tail_preserves_prefix_and_blocks_writes() {
            let dir = TestDir::new();
            let mut store = NativeStore::at(dir.0.clone()).unwrap();
            let committed = pair("committed");
            store.append(7, &committed).unwrap();
            let path = store.thread_path(7);
            drop(store);
            let mut bytes = fs::read(&path).unwrap();
            bytes.extend_from_slice(b"{\"index\":1,\"pair\":");
            fs::write(&path, &bytes).unwrap();

            let mut store = NativeStore::at(dir.0.clone()).unwrap();
            assert_eq!(store.len(7).unwrap(), 1);
            assert_eq!(store.page(7, 10, 10).unwrap(), [committed]);
            assert!(store.append(7, &pair("another")).is_err());
            assert!(store.replace(7, 0, &pair("edit")).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }

        #[test]
        fn corrupt_records_and_failed_metadata_save_do_not_overwrite_data() {
            let dir = TestDir::new();
            let mut store = NativeStore::at(dir.0.clone()).unwrap();
            let path = store.thread_path(7);
            let corrupt = b"not an entry\n";
            fs::write(&path, corrupt).unwrap();
            assert!(store.len(7).is_err());
            assert!(store.append(7, &pair("another")).is_err());
            assert_eq!(fs::read(&path).unwrap(), corrupt);

            store.save_metadata("{}").unwrap();
            fs::create_dir(dir.0.join("metadata.json.tmp")).unwrap();
            assert!(store.save_metadata("[]").is_err());
            assert_eq!(store.load_metadata().unwrap().as_deref(), Some("{}"));
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod platform {
    use web_sys::Storage;

    use super::*;

    // No durable or server storage on Web. Use the same record format in a
    // tab-local namespace; a refresh keeps it, while other tabs need no lock.
    const NAMESPACE: &str = "ziel:sessions:v1:";

    pub(crate) fn open() -> Result<Box<dyn SessionStore>, String> {
        Ok(Box::new(BrowserStore::new(NAMESPACE)?))
    }

    struct BrowserStore {
        storage: Storage,
        namespace: &'static str,
    }

    impl BrowserStore {
        fn new(namespace: &'static str) -> Result<Self, String> {
            let window = web_sys::window().ok_or("Browser window is unavailable")?;
            let storage = window
                .session_storage()
                .map_err(|error| format!("Could not open sessionStorage: {error:?}"))?
                .ok_or("sessionStorage is unavailable")?;
            Ok(Self { storage, namespace })
        }

        fn thread_prefix(&self, thread: ThreadId) -> String {
            format!("{}thread:{thread}:", self.namespace)
        }

        fn get(&self, key: &str) -> Result<Option<String>, String> {
            self.storage
                .get_item(key)
                .map_err(|error| format!("Could not read sessionStorage key {key}: {error:?}"))
        }

        fn set(&self, key: &str, value: &str) -> Result<(), String> {
            self.storage
                .set_item(key, value)
                .map_err(|error| format!("Could not write sessionStorage key {key}: {error:?}"))
        }

        fn write_pair(
            &self,
            thread: ThreadId,
            index: usize,
            pair: &StoredPair,
        ) -> Result<(), String> {
            let key = format!("{}{index}", self.thread_prefix(thread));
            let value = serde_json::to_string(pair)
                .map_err(|error| format!("Could not serialize pair {index}: {error}"))?;
            self.set(&key, &value)
        }

        fn count(&self, thread: ThreadId) -> Result<usize, String> {
            let prefix = self.thread_prefix(thread);
            let keys = self
                .storage
                .length()
                .map_err(|error| format!("Could not list sessionStorage keys: {error:?}"))?;
            let mut count = 0;
            let mut end = 0;
            // Inspect keys, not values. There is no separate counter that can get ahead of the
            // data on quota failure. The store is normally private to one tab.
            for position in 0..keys {
                let key = self
                    .storage
                    .key(position)
                    .map_err(|error| format!("Could not list sessionStorage keys: {error:?}"))?
                    .ok_or("sessionStorage keys changed while listing the transcript")?;
                let Some(suffix) = key.strip_prefix(&prefix) else {
                    continue;
                };
                let index = suffix
                    .parse::<usize>()
                    .ok()
                    .filter(|index| suffix == index.to_string())
                    .and_then(|index| index.checked_add(1))
                    .ok_or_else(|| format!("Invalid sessionStorage transcript key {key}"))?;
                end = end.max(index);
                count += 1;
            }
            if end != count {
                return Err(format!(
                    "Thread {thread} is missing sessionStorage transcript entries"
                ));
            }
            Ok(count)
        }
    }

    impl SessionStore for BrowserStore {
        fn load_metadata(&self) -> Result<Option<String>, String> {
            self.get(&format!("{}metadata", self.namespace))
        }

        fn save_metadata(&mut self, json: &str) -> Result<(), String> {
            self.set(&format!("{}metadata", self.namespace), json)
        }

        fn len(&mut self, thread: ThreadId) -> Result<usize, String> {
            self.count(thread)
        }

        fn page(
            &mut self,
            thread: ThreadId,
            before: usize,
            limit: usize,
        ) -> Result<Vec<StoredPair>, String> {
            let prefix = self.thread_prefix(thread);
            page_range(self.count(thread)?, before, limit)
                .map(|index| {
                    let key = format!("{prefix}{index}");
                    let value = self.get(&key)?.ok_or_else(|| missing_pair(thread, index))?;
                    serde_json::from_str(&value)
                        .map_err(|error| format!("Invalid sessionStorage value for {key}: {error}"))
                })
                .collect()
        }

        fn append(&mut self, thread: ThreadId, pair: &StoredPair) -> Result<(), String> {
            self.write_pair(thread, self.count(thread)?, pair)
        }

        fn replace(
            &mut self,
            thread: ThreadId,
            index: usize,
            pair: &StoredPair,
        ) -> Result<(), String> {
            if index >= self.count(thread)? {
                return Err(missing_pair(thread, index));
            }
            self.write_pair(thread, index, pair)
        }

        fn remove(&mut self, thread: ThreadId) -> Result<(), String> {
            let prefix = self.thread_prefix(thread);
            let length = self
                .storage
                .length()
                .map_err(|error| format!("Could not list sessionStorage keys: {error:?}"))?;
            let mut keys = Vec::new();
            for position in 0..length {
                let key = self
                    .storage
                    .key(position)
                    .map_err(|error| format!("Could not list sessionStorage keys: {error:?}"))?
                    .ok_or("sessionStorage keys changed while deleting the transcript")?;
                if key.starts_with(&prefix) {
                    keys.push(key);
                }
            }
            for key in keys {
                self.storage.remove_item(&key).map_err(|error| {
                    format!("Could not remove sessionStorage key {key}: {error:?}")
                })?;
            }
            Ok(())
        }

        fn reset(&mut self) -> Result<(), String> {
            let prefix = self.namespace;
            let length = self
                .storage
                .length()
                .map_err(|error| format!("Could not list sessionStorage keys: {error:?}"))?;
            let mut keys = Vec::new();
            for position in 0..length {
                let key = self
                    .storage
                    .key(position)
                    .map_err(|error| format!("Could not list sessionStorage keys: {error:?}"))?
                    .ok_or("sessionStorage keys changed while resetting the transcript")?;
                if key.starts_with(prefix) {
                    keys.push(key);
                }
            }
            for key in keys {
                self.storage.remove_item(&key).map_err(|error| {
                    format!("Could not remove sessionStorage key {key}: {error:?}")
                })?;
            }
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::session_store::tests::{exercise_store, pair};

        fn clear(store: &BrowserStore) {
            let keys: Vec<_> = (0..store.storage.length().unwrap())
                .filter_map(|index| store.storage.key(index).unwrap())
                .filter(|key| key.starts_with(store.namespace))
                .collect();
            for key in keys {
                store.storage.remove_item(&key).unwrap();
            }
        }

        #[wasm_bindgen_test::wasm_bindgen_test]
        fn reset_removes_only_this_session_namespace() {
            let namespace = "ziel:session-store-reset:v1:";
            let mut store = BrowserStore::new(namespace).unwrap();
            clear(&store);
            exercise_store(&mut store);
            let config_key = "ziel:sessions-v1:config.toml";
            store.storage.set_item(config_key, "keep").unwrap();
            store.reset().unwrap();
            assert_eq!(store.load_metadata().unwrap(), None);
            assert_eq!(store.len(7).unwrap(), 0);
            assert_eq!(
                store.storage.get_item(config_key).unwrap().as_deref(),
                Some("keep")
            );
            store.storage.remove_item(config_key).unwrap();
            clear(&store);
        }

        #[wasm_bindgen_test::wasm_bindgen_test]
        fn session_storage_roundtrip_and_missing_entry_error() {
            let namespace = "ziel:session-store-test:v1:";
            let mut store = BrowserStore::new(namespace).unwrap();
            clear(&store);
            exercise_store(&mut store);
            let expected = store.page(7, 3, 3).unwrap();
            let window = web_sys::window().unwrap();
            let metadata = format!("{namespace}metadata");
            let history = format!("{namespace}thread:7:0");
            let tab_storage = window.session_storage().unwrap().unwrap();
            let durable_storage = window.local_storage().unwrap().unwrap();
            for key in [&metadata, &history] {
                assert!(tab_storage.get_item(key).unwrap().is_some());
                assert!(durable_storage.get_item(key).unwrap().is_none());
            }

            let mut reopened = BrowserStore::new(namespace).unwrap();
            assert_eq!(
                reopened.load_metadata().unwrap().as_deref(),
                Some("{\"version\":2}")
            );
            assert_eq!(reopened.page(7, 3, 3).unwrap(), expected);
            reopened
                .storage
                .remove_item(&format!("{namespace}thread:7:1"))
                .unwrap();
            assert!(reopened.len(7).is_err());
            assert!(reopened.append(7, &pair("another")).is_err());
            clear(&reopened);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn pair(question: &str) -> StoredPair {
        StoredPair {
            question: question.into(),
            alternatives: Vec::new(),
            answer: "回答\n\"quoted\"".into(),
            reasoning: None,
            bookmarked: false,
            hidden: false,
            attachments: Vec::new(),
            created_at: None,
            sources: Vec::new(),
            notices: Vec::new(),
        }
    }

    #[test]
    fn memory_reset_clears_metadata_and_threads() {
        let mut store = MemoryStore::default();
        exercise_store(&mut store);
        store.reset().unwrap();
        assert_eq!(store.load_metadata().unwrap(), None);
        assert_eq!(store.len(7).unwrap(), 0);
        assert!(store.page(7, usize::MAX, 10).unwrap().is_empty());
    }

    pub(crate) fn exercise_store(store: &mut dyn SessionStore) {
        assert_eq!(store.load_metadata().unwrap(), None);
        store.save_metadata("{}").unwrap();
        store.save_metadata("{\"version\":2}").unwrap();
        assert_eq!(
            store.load_metadata().unwrap().as_deref(),
            Some("{\"version\":2}")
        );
        assert_eq!(store.len(7).unwrap(), 0);
        assert!(store.page(7, usize::MAX, usize::MAX).unwrap().is_empty());
        assert!(store.replace(7, 0, &pair("missing")).is_err());

        let first = pair("first");
        let third = pair("third");
        store.append(7, &first).unwrap();
        store.append(7, &pair("second")).unwrap();
        store.append(7, &third).unwrap();
        store.append(8, &pair("other thread")).unwrap();
        let edited = StoredPair {
            bookmarked: true,
            hidden: true,
            ..pair("edited")
        };
        store.replace(7, 1, &edited).unwrap();

        assert_eq!(store.len(7).unwrap(), 3);
        assert_eq!(store.len(8).unwrap(), 1);
        assert_eq!(
            store.page(7, usize::MAX, 2).unwrap(),
            [edited.clone(), third]
        );
        assert_eq!(store.page(7, 2, usize::MAX).unwrap(), [first, edited]);
        assert!(store.page(7, 0, 10).unwrap().is_empty());
        assert!(store.page(7, 3, 0).unwrap().is_empty());
        assert!(store.replace(7, 3, &pair("past end")).is_err());

        store.append(9, &pair("transient")).unwrap();
        store.remove(9).unwrap();
        assert_eq!(store.len(9).unwrap(), 0);
        assert!(store.page(9, usize::MAX, usize::MAX).unwrap().is_empty());
        store.remove(9).unwrap(); // missing transcript is not a removal failure
        assert_eq!(store.len(7).unwrap(), 3, "other threads survive");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn old_records_without_attachment_names_still_load() {
        let old = r#"{"question":"q","answer":"a","bookmarked":false,"hidden":false}"#;
        let old_pair: StoredPair = serde_json::from_str(old).expect("old JSONL record");
        assert!(old_pair.attachments.is_empty());
        assert!(old_pair.created_at.is_none());
        assert!(old_pair.sources.is_empty());
        assert!(old_pair.reasoning.is_none());

        let mut reasoning = crate::reasoning::Reasoning::default();
        reasoning.append("Provider preview");
        let with_files = StoredPair {
            reasoning: Some(reasoning),
            attachments: vec!["note.txt".into()],
            ..pair("new")
        };
        let json = serde_json::to_string(&with_files).expect("serialize");
        assert!(json.contains("note.txt"));
        let restored: StoredPair = serde_json::from_str(&json).expect("round trip");
        assert_eq!(restored, with_files);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn memory_follows_store_contract() {
        exercise_store(memory().as_mut());
    }
}
