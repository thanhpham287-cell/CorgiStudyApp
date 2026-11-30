use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};

use crate::AudioError;

/// Default maximum disk cache size: 50 MB.
pub const DEFAULT_MAX_CACHE_BYTES: u64 = 50 * 1024 * 1024;

/// Streaming chunk size for downloading / writing cached audio files (16 KB).
const IO_CHUNK_SIZE: usize = 16 * 1024;

/// LRU disk cache for downloaded audio files with a strict configurable size ceiling.
#[derive(Clone, Debug)]
pub struct AudioCache {
    cache_dir: PathBuf,
    max_cache_bytes: u64,
    /// In-memory monotonic access sequence per file path to break filesystem mtime ties
    /// deterministically (e.g. coarse mtime granularity or rapid accesses).
    access_order: Arc<Mutex<HashMap<PathBuf, u64>>>,
    access_seq: Arc<AtomicU64>,
    /// Serializes writes and evictions so concurrent downloads never violate `max_cache_bytes`.
    io_lock: Arc<Mutex<()>>,
}

impl AudioCache {
    /// Creates a new `AudioCache` rooted at `cache_dir` with a strict `max_cache_bytes` cap.
    pub fn new(cache_dir: PathBuf, max_cache_bytes: u64) -> Self {
        let _ = fs::create_dir_all(&cache_dir);
        let cache = Self {
            cache_dir,
            max_cache_bytes,
            access_order: Arc::new(Mutex::new(HashMap::new())),
            access_seq: Arc::new(AtomicU64::new(1)),
            io_lock: Arc::new(Mutex::new(())),
        };
        let _ = cache.evict_to_cap();
        cache
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    pub fn max_cache_bytes(&self) -> u64 {
        self.max_cache_bytes
    }

    /// Generates a deterministic, filesystem-safe filename for a URL or key,
    /// preserving a known audio file extension if present.
    pub fn cache_filename(key_or_url: &str) -> String {
        let hash = fnv1a_64(key_or_url.as_bytes());
        let ext = extract_audio_extension(key_or_url).unwrap_or("audio");
        format!("{hash:016x}.{ext}")
    }

    /// Returns the path of a cached entry if it exists on disk, updating its LRU recency.
    pub fn get(&self, key_or_url: &str) -> Option<PathBuf> {
        let path = self.cache_dir.join(Self::cache_filename(key_or_url));
        if path.is_file() {
            self.record_access(&path);
            Some(path)
        } else {
            None
        }
    }

    /// Stores raw bytes under `key_or_url`, enforcing `max_cache_bytes` via LRU eviction.
    pub fn put_bytes(&self, key_or_url: &str, data: &[u8]) -> Result<PathBuf, AudioError> {
        let mut cursor = io::Cursor::new(data);
        self.put_reader(key_or_url, &mut cursor)
    }

    /// Streams data from `reader` into the cache under `key_or_url` without buffering the whole
    /// file in memory. Aborts immediately if the stream exceeds `max_cache_bytes`.
    pub fn put_reader<R: Read>(
        &self,
        key_or_url: &str,
        reader: &mut R,
    ) -> Result<PathBuf, AudioError> {
        let _guard = self.io_lock.lock().unwrap_or_else(|e| e.into_inner());
        fs::create_dir_all(&self.cache_dir)?;

        let final_name = Self::cache_filename(key_or_url);
        let final_path = self.cache_dir.join(&final_name);
        let seq = self.access_seq.fetch_add(1, Ordering::Relaxed);
        let tmp_path = self.cache_dir.join(format!("{final_name}.{seq}.tmp"));

        let write_result = (|| -> Result<u64, AudioError> {
            let mut tmp_file = File::create(&tmp_path)?;
            let mut buf = [0u8; IO_CHUNK_SIZE];
            let mut total_written: u64 = 0;

            loop {
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                total_written = total_written.saturating_add(n as u64);
                if total_written > self.max_cache_bytes {
                    return Err(AudioError::CacheLimitExceeded {
                        attempted: total_written,
                        limit: self.max_cache_bytes,
                    });
                }
                tmp_file.write_all(&buf[..n])?;
            }
            tmp_file.flush()?;
            Ok(total_written)
        })();

        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }

        // Atomically move temp file into place (remove existing target first on Windows).
        if final_path.exists() {
            let _ = fs::remove_file(&final_path);
        }
        fs::rename(&tmp_path, &final_path)?;
        self.record_access(&final_path);
        self.evict_locked()?;
        Ok(final_path)
    }

    /// Synchronously fetches a remote URL via `ureq` and streams it into the LRU disk cache.
    /// If the URL is already cached, returns the cached path immediately without network I/O.
    pub fn fetch_and_cache_sync(&self, url: &str) -> Result<PathBuf, AudioError> {
        if let Some(cached) = self.get(url) {
            return Ok(cached);
        }

        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(30))
            .build();

        let response = agent
            .get(url)
            .call()
            .map_err(|e| AudioError::Network(e.to_string()))?;

        // Reject early if Content-Length already exceeds max_cache_bytes.
        if let Some(len_str) = response.header("Content-Length") {
            if let Ok(content_len) = len_str.parse::<u64>() {
                if content_len > self.max_cache_bytes {
                    return Err(AudioError::CacheLimitExceeded {
                        attempted: content_len,
                        limit: self.max_cache_bytes,
                    });
                }
            }
        }

        let mut reader = response.into_reader();
        self.put_reader(url, &mut reader)
    }

    /// Fetches and caches `url` on a background `std::thread`, invoking `on_complete` when done.
    pub fn fetch_and_cache_async<F>(
        &self,
        url: String,
        on_complete: F,
    ) -> io::Result<thread::JoinHandle<()>>
    where
        F: FnOnce(Result<PathBuf, AudioError>) + Send + 'static,
    {
        let cache = self.clone();
        thread::Builder::new()
            .name("corgi-audio-fetch".to_string())
            .spawn(move || {
                let res = cache.fetch_and_cache_sync(&url);
                on_complete(res);
            })
    }

    /// Returns total bytes currently used by cached audio files (excluding `.tmp` files).
    pub fn cache_size_bytes(&self) -> u64 {
        self.list_entries()
            .into_iter()
            .map(|entry| entry.size)
            .sum()
    }

    /// Removes all cached audio files from `cache_dir`.
    pub fn clear_cache(&self) -> Result<(), AudioError> {
        let _guard = self.io_lock.lock().unwrap_or_else(|e| e.into_inner());
        if !self.cache_dir.exists() {
            return Ok(());
        }
        for entry in fs::read_dir(&self.cache_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() {
                let _ = fs::remove_file(&path);
            }
        }
        if let Ok(mut map) = self.access_order.lock() {
            map.clear();
        }
        Ok(())
    }

    /// Evicts oldest-accessed cached files until total size is `<= max_cache_bytes`.
    pub fn evict_to_cap(&self) -> Result<u64, AudioError> {
        let _guard = self.io_lock.lock().unwrap_or_else(|e| e.into_inner());
        self.evict_locked()
    }

    fn evict_locked(&self) -> Result<u64, AudioError> {
        let mut entries = self.list_entries();
        let mut total: u64 = entries.iter().map(|e| e.size).sum();

        if total <= self.max_cache_bytes {
            return Ok(total);
        }

        let order_snapshot = self
            .access_order
            .lock()
            .map(|m| m.clone())
            .unwrap_or_default();

        // Sort oldest-accessed first:
        // - If both have an in-memory access sequence, smaller sequence is older.
        // - Otherwise fall back to filesystem modified time (oldest first), then path name.
        entries.sort_by(|a, b| {
            let seq_a = order_snapshot.get(&a.path).copied();
            let seq_b = order_snapshot.get(&b.path).copied();
            match (seq_a, seq_b) {
                (Some(sa), Some(sb)) => sa.cmp(&sb),
                (None, Some(_)) => std::cmp::Ordering::Less,
                (Some(_), None) => std::cmp::Ordering::Greater,
                (None, None) => a.modified.cmp(&b.modified).then_with(|| a.path.cmp(&b.path)),
            }
        });

        for entry in entries {
            if total <= self.max_cache_bytes {
                break;
            }
            if fs::remove_file(&entry.path).is_ok() {
                total = total.saturating_sub(entry.size);
                if let Ok(mut map) = self.access_order.lock() {
                    map.remove(&entry.path);
                }
            }
        }

        Ok(total)
    }

    fn list_entries(&self) -> Vec<CacheEntry> {
        let Ok(read_dir) = fs::read_dir(&self.cache_dir) else {
            return Vec::new();
        };

        let mut entries = Vec::new();
        for item in read_dir.flatten() {
            let path = item.path();
            if !path.is_file() {
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) == Some("tmp") {
                continue;
            }
            if let Ok(meta) = item.metadata() {
                let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                entries.push(CacheEntry {
                    path,
                    size: meta.len(),
                    modified,
                });
            }
        }
        entries
    }

    fn record_access(&self, path: &Path) {
        let seq = self.access_seq.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut map) = self.access_order.lock() {
            map.insert(path.to_path_buf(), seq);
        }
        // Also touch file mtime so LRU ordering persists across restarts.
        if let Ok(file) = OpenOptions::new().write(true).open(path) {
            let _ = file.set_modified(SystemTime::now());
        }
    }
}

struct CacheEntry {
    path: PathBuf,
    size: u64,
    modified: SystemTime,
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = FNV_OFFSET;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn extract_audio_extension(key_or_url: &str) -> Option<&'static str> {
    let without_query = key_or_url.split('?').next().unwrap_or(key_or_url);
    let without_frag = without_query.split('#').next().unwrap_or(without_query);
    let ext = Path::new(without_frag).extension()?.to_str()?;
    match ext.to_ascii_lowercase().as_str() {
        "mp3" => Some("mp3"),
        "wav" => Some("wav"),
        "ogg" => Some("ogg"),
        "flac" => Some("flac"),
        _ => None,
    }
}
