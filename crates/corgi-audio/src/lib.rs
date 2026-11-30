//! `corgi-audio`: Ultra-lightweight Pure Rust audio engine for Lo-fi playback and a 4-channel
//! Ambient Mixer with minimal RAM usage and a strict LRU disk cache cap.

pub mod cache;
pub mod mixer;
pub mod player;

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::thread;
use std::time::Duration;

use rodio::{OutputStream, OutputStreamHandle};

pub use cache::{AudioCache, DEFAULT_MAX_CACHE_BYTES};
pub use mixer::{AmbientChannel, AmbientChannelState, AmbientMixer, ProceduralAmbientSource};
pub use player::{LofiPlayer, PlayOutcome, TrackInfo, TrackSource};

/// Errors returned by `corgi-audio` operations.
#[derive(Debug)]
pub enum AudioError {
    Io(io::Error),
    Playback(String),
    Decode(String),
    Network(String),
    CacheLimitExceeded { attempted: u64, limit: u64 },
    NoTrackSelected,
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AudioError::Io(e) => write!(f, "audio I/O error: {e}"),
            AudioError::Playback(msg) => write!(f, "audio playback error: {msg}"),
            AudioError::Decode(msg) => write!(f, "audio decode error: {msg}"),
            AudioError::Network(msg) => write!(f, "audio network error: {msg}"),
            AudioError::CacheLimitExceeded { attempted, limit } => {
                write!(
                    f,
                    "audio cache limit exceeded: attempted {attempted} bytes, limit is {limit} bytes"
                )
            }
            AudioError::NoTrackSelected => write!(f, "no Lo-fi track is currently selected"),
        }
    }
}

impl std::error::Error for AudioError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            AudioError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for AudioError {
    fn from(value: io::Error) -> Self {
        AudioError::Io(value)
    }
}

/// Cheap-to-read snapshot of the entire audio engine state for UI rendering without lock
/// contention.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioState {
    pub has_audio_device: bool,
    pub lofi_playing: bool,
    pub current_track_name: Option<String>,
    pub current_track_index: Option<usize>,
    pub playlist_len: usize,
    pub lofi_volume: f32,
    pub ambient: [AmbientChannelState; 4],
    pub cache_bytes: u64,
    pub max_cache_bytes: u64,
    pub is_fetching_remote: bool,
}

struct EngineCore {
    player: LofiPlayer,
    mixer: AmbientMixer,
    cache: AudioCache,
    is_fetching_remote: bool,
    fetch_generation: u64,
    fade_cancel: Option<Arc<AtomicBool>>,
}

impl EngineCore {
    fn cancel_fade(&mut self) {
        if let Some(flag) = self.fade_cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
    }

    fn build_snapshot(&self, has_audio_device: bool) -> AudioState {
        AudioState {
            has_audio_device,
            lofi_playing: self.player.is_playing(),
            current_track_name: self.player.current_track().map(|t| t.name.clone()),
            current_track_index: self.player.current_index(),
            playlist_len: self.player.playlist().len(),
            lofi_volume: self.player.volume(),
            ambient: self.mixer.states(),
            cache_bytes: self.cache.cache_size_bytes(),
            max_cache_bytes: self.cache.max_cache_bytes(),
            is_fetching_remote: self.is_fetching_remote,
        }
    }
}

struct AudioEngineInner {
    stream_handle: Option<OutputStreamHandle>,
    /// Keeps the dedicated `OutputStream` owner thread alive until the last `AudioEngine` handle
    /// is dropped.
    _output_shutdown: Option<mpsc::Sender<()>>,
    core: Mutex<EngineCore>,
    snapshot: RwLock<AudioState>,
}

/// Thread-safe (`Clone + Send + Sync`) handle to the `corgi-audio` engine.
///
/// Gracefully degrades to a headless/no-op playback state when no audio output device is
/// available (e.g., CI or headless environments).
#[derive(Clone)]
pub struct AudioEngine {
    inner: Arc<AudioEngineInner>,
}

impl AudioEngine {
    /// Initializes the audio engine with the default system audio output device.
    /// If no audio output device is available, gracefully degrades to headless mode.
    pub fn new(cache_dir: PathBuf, max_cache_bytes: u64) -> Self {
        let (stream_handle, shutdown_tx) = spawn_output_stream();
        Self::from_parts(cache_dir, max_cache_bytes, stream_handle, shutdown_tx)
    }

    /// Initializes the audio engine explicitly in headless mode (no audio device opened).
    /// Useful for deterministic unit tests and headless environments.
    pub fn new_headless(cache_dir: PathBuf, max_cache_bytes: u64) -> Self {
        Self::from_parts(cache_dir, max_cache_bytes, None, None)
    }

    fn from_parts(
        cache_dir: PathBuf,
        max_cache_bytes: u64,
        stream_handle: Option<OutputStreamHandle>,
        output_shutdown: Option<mpsc::Sender<()>>,
    ) -> Self {
        let cache = AudioCache::new(cache_dir, max_cache_bytes);
        let core = EngineCore {
            player: LofiPlayer::new(),
            mixer: AmbientMixer::new(),
            cache,
            is_fetching_remote: false,
            fetch_generation: 0,
            fade_cancel: None,
        };
        let initial_snapshot = core.build_snapshot(stream_handle.is_some());
        Self {
            inner: Arc::new(AudioEngineInner {
                stream_handle,
                _output_shutdown: output_shutdown,
                core: Mutex::new(core),
                snapshot: RwLock::new(initial_snapshot),
            }),
        }
    }

    /// Returns a cheap snapshot of the current audio engine state for UI rendering.
    pub fn state(&self) -> AudioState {
        self.inner
            .snapshot
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Returns a copy of the current Lo-fi playlist.
    pub fn playlist(&self) -> Vec<TrackInfo> {
        let core = self.inner.core.lock().unwrap_or_else(|e| e.into_inner());
        core.player.playlist().to_vec()
    }

    /// Scans a local offline music folder for `.mp3`, `.wav`, `.ogg`, and `.flac` files.
    pub fn scan_local_folder(&self, dir: impl AsRef<Path>) -> Result<usize, AudioError> {
        let mut core = self.inner.core.lock().unwrap_or_else(|e| e.into_inner());
        core.cancel_fade();
        let count = core.player.scan_local_folder(dir.as_ref())?;
        self.publish_snapshot(&core);
        Ok(count)
    }

    /// Plays the currently selected Lo-fi track.
    pub fn play_lofi(&self) -> Result<(), AudioError> {
        let pending_fetch = {
            let mut core = self.inner.core.lock().unwrap_or_else(|e| e.into_inner());
            let core = &mut *core;
            core.cancel_fade();
            let outcome = core
                .player
                .play(self.inner.stream_handle.as_ref(), &core.cache)?;
            match outcome {
                PlayOutcome::Started => {
                    core.is_fetching_remote = false;
                    self.publish_snapshot(core);
                    None
                }
                PlayOutcome::NeedsRemoteFetch(url) => {
                    core.is_fetching_remote = true;
                    core.fetch_generation = core.fetch_generation.wrapping_add(1);
                    let generation = core.fetch_generation;
                    let cache = core.cache.clone();
                    self.publish_snapshot(core);
                    Some((url, generation, cache))
                }
            }
        };

        if let Some((url, generation, cache)) = pending_fetch {
            self.spawn_remote_fetch(url, generation, cache);
        }

        Ok(())
    }

    /// Adds (or selects) an online Lo-fi track URL and plays it via the LRU disk cache.
    /// Downloads happen on a background `std::thread` so the UI never blocks.
    pub fn play_url(&self, url: impl Into<String>) -> Result<(), AudioError> {
        {
            let mut core = self.inner.core.lock().unwrap_or_else(|e| e.into_inner());
            core.player.add_or_select_remote_track(url.into(), None);
            self.publish_snapshot(&core);
        }
        self.play_lofi()
    }

    /// Pauses Lo-fi playback and **immediately drops the `Sink` / decoder** to free memory.
    pub fn pause_lofi(&self) {
        let mut core = self.inner.core.lock().unwrap_or_else(|e| e.into_inner());
        core.cancel_fade();
        core.fetch_generation = core.fetch_generation.wrapping_add(1);
        core.is_fetching_remote = false;
        core.player.pause();
        self.publish_snapshot(&core);
    }

    /// Toggles Lo-fi playback between playing and paused.
    pub fn toggle_lofi(&self) -> Result<(), AudioError> {
        let is_playing = {
            let core = self.inner.core.lock().unwrap_or_else(|e| e.into_inner());
            core.player.is_playing() || core.is_fetching_remote
        };
        if is_playing {
            self.pause_lofi();
            Ok(())
        } else {
            self.play_lofi()
        }
    }

    /// Advances to the next Lo-fi track (wrapping around).
    pub fn next_track(&self) -> Result<(), AudioError> {
        let pending_fetch = {
            let mut core = self.inner.core.lock().unwrap_or_else(|e| e.into_inner());
            let core = &mut *core;
            core.cancel_fade();
            let outcome = core
                .player
                .next_track(self.inner.stream_handle.as_ref(), &core.cache)?;
            match outcome {
                PlayOutcome::Started => {
                    core.is_fetching_remote = false;
                    self.publish_snapshot(core);
                    None
                }
                PlayOutcome::NeedsRemoteFetch(url) => {
                    core.is_fetching_remote = true;
                    core.fetch_generation = core.fetch_generation.wrapping_add(1);
                    let generation = core.fetch_generation;
                    let cache = core.cache.clone();
                    self.publish_snapshot(core);
                    Some((url, generation, cache))
                }
            }
        };

        if let Some((url, generation, cache)) = pending_fetch {
            self.spawn_remote_fetch(url, generation, cache);
        }

        Ok(())
    }

    /// Moves to the previous Lo-fi track (wrapping around).
    pub fn prev_track(&self) -> Result<(), AudioError> {
        let pending_fetch = {
            let mut core = self.inner.core.lock().unwrap_or_else(|e| e.into_inner());
            let core = &mut *core;
            core.cancel_fade();
            let outcome = core
                .player
                .prev_track(self.inner.stream_handle.as_ref(), &core.cache)?;
            match outcome {
                PlayOutcome::Started => {
                    core.is_fetching_remote = false;
                    self.publish_snapshot(core);
                    None
                }
                PlayOutcome::NeedsRemoteFetch(url) => {
                    core.is_fetching_remote = true;
                    core.fetch_generation = core.fetch_generation.wrapping_add(1);
                    let generation = core.fetch_generation;
                    let cache = core.cache.clone();
                    self.publish_snapshot(core);
                    Some((url, generation, cache))
                }
            }
        };

        if let Some((url, generation, cache)) = pending_fetch {
            self.spawn_remote_fetch(url, generation, cache);
        }

        Ok(())
    }

    /// Sets the Lo-fi volume (`0.0..=1.0`).
    pub fn set_lofi_volume(&self, volume: f32) {
        let mut core = self.inner.core.lock().unwrap_or_else(|e| e.into_inner());
        core.player.set_volume(volume);
        self.publish_snapshot(&core);
    }

    /// Smoothly fades out Lo-fi playback over `duration` on a background thread, then drops
    /// the `Sink` while preserving the user's configured volume.
    pub fn fade_out_lofi(&self, duration: Duration) {
        let (start_vol, cancel_flag) = {
            let mut core = self.inner.core.lock().unwrap_or_else(|e| e.into_inner());
            core.cancel_fade();
            if !core.player.is_playing() || duration.is_zero() {
                core.player.pause();
                self.publish_snapshot(&core);
                return;
            }
            let flag = Arc::new(AtomicBool::new(false));
            core.fade_cancel = Some(Arc::clone(&flag));
            (core.player.volume(), flag)
        };

        let engine = self.clone();
        let _ = thread::Builder::new()
            .name("corgi-audio-fade".to_string())
            .spawn(move || {
                const STEP_MS: u64 = 30;
                let total_ms = duration.as_millis() as u64;
                let steps = (total_ms / STEP_MS).max(1);

                for step in 1..=steps {
                    thread::sleep(Duration::from_millis(STEP_MS));
                    if cancel_flag.load(Ordering::Relaxed) {
                        return;
                    }
                    let remaining_ratio = 1.0 - (step as f32 / steps as f32);
                    let vol = (start_vol * remaining_ratio).max(0.0);
                    let core = engine.inner.core.lock().unwrap_or_else(|e| e.into_inner());
                    core.player.set_live_sink_volume(vol);
                }

                if !cancel_flag.load(Ordering::Relaxed) {
                    let mut core = engine.inner.core.lock().unwrap_or_else(|e| e.into_inner());
                    core.fade_cancel = None;
                    core.player.pause();
                    engine.publish_snapshot(&core);
                }
            });
    }

    /// Enables/disables an ambient channel and sets its volume (`0.0..=1.0`).
    /// Drops the channel's `Sink` immediately when disabled or muted (`volume == 0.0`).
    pub fn set_ambient(
        &self,
        channel: AmbientChannel,
        enabled: bool,
        volume: f32,
    ) -> Result<(), AudioError> {
        let mut core = self.inner.core.lock().unwrap_or_else(|e| e.into_inner());
        core.mixer
            .set_channel(channel, enabled, volume, self.inner.stream_handle.as_ref())?;
        self.publish_snapshot(&core);
        Ok(())
    }

    /// Assigns (or clears with `None`) a custom local audio file for an ambient channel.
    /// Accepts either a `PathBuf` or `Option<PathBuf>`.
    pub fn set_ambient_file(
        &self,
        channel: AmbientChannel,
        path: impl Into<Option<PathBuf>>,
    ) -> Result<(), AudioError> {
        let mut core = self.inner.core.lock().unwrap_or_else(|e| e.into_inner());
        core.mixer
            .set_channel_file(channel, path.into(), self.inner.stream_handle.as_ref())?;
        self.publish_snapshot(&core);
        Ok(())
    }

    /// Disables all 4 ambient channels and drops all ambient `Sink`s immediately.
    pub fn stop_all_ambient(&self) {
        let mut core = self.inner.core.lock().unwrap_or_else(|e| e.into_inner());
        core.mixer.stop_all();
        self.publish_snapshot(&core);
    }

    /// Optional lightweight tick (e.g. called from UI frame loop) to auto-advance when a Lo-fi
    /// track reaches its end.
    pub fn tick(&self) {
        let pending_fetch = {
            let mut core = self.inner.core.lock().unwrap_or_else(|e| e.into_inner());
            let core = &mut *core;
            match core
                .player
                .check_auto_advance(self.inner.stream_handle.as_ref(), &core.cache)
            {
                Ok(Some(PlayOutcome::Started)) => {
                    self.publish_snapshot(core);
                    None
                }
                Ok(Some(PlayOutcome::NeedsRemoteFetch(url))) => {
                    core.is_fetching_remote = true;
                    core.fetch_generation = core.fetch_generation.wrapping_add(1);
                    let generation = core.fetch_generation;
                    let cache = core.cache.clone();
                    self.publish_snapshot(core);
                    Some((url, generation, cache))
                }
                _ => None,
            }
        };

        if let Some((url, generation, cache)) = pending_fetch {
            self.spawn_remote_fetch(url, generation, cache);
        }
    }

    /// Returns the total disk usage (in bytes) of the audio cache.
    pub fn cache_size_bytes(&self) -> u64 {
        let core = self.inner.core.lock().unwrap_or_else(|e| e.into_inner());
        core.cache.cache_size_bytes()
    }

    /// Clears all cached audio files from disk.
    pub fn clear_cache(&self) -> Result<(), AudioError> {
        let core = self.inner.core.lock().unwrap_or_else(|e| e.into_inner());
        core.cache.clear_cache()?;
        self.publish_snapshot(&core);
        Ok(())
    }

    fn spawn_remote_fetch(&self, url: String, generation: u64, cache: AudioCache) {
        let engine = self.clone();
        let _ = cache.fetch_and_cache_async(url, move |result| {
            let mut core = engine.inner.core.lock().unwrap_or_else(|e| e.into_inner());
            if core.fetch_generation != generation {
                return;
            }
            core.is_fetching_remote = false;
            if let Ok(cached_path) = result {
                let _ = core
                    .player
                    .play_cached_path(&cached_path, engine.inner.stream_handle.as_ref());
            }
            engine.publish_snapshot(&core);
        });
    }

    fn publish_snapshot(&self, core: &EngineCore) {
        let next = core.build_snapshot(self.inner.stream_handle.is_some());
        if let Ok(mut guard) = self.inner.snapshot.write() {
            *guard = next;
        }
    }
}

/// Spawns a tiny parked owner thread for `rodio::OutputStream` (which is `!Send`), returning its
/// `Send + Sync` `OutputStreamHandle` and a shutdown channel. If no audio output device is
/// available, the thread exits immediately and returns `(None, None)`.
fn spawn_output_stream() -> (Option<OutputStreamHandle>, Option<mpsc::Sender<()>>) {
    let (ready_tx, ready_rx) = mpsc::sync_channel::<Option<OutputStreamHandle>>(1);
    let (shutdown_tx, shutdown_rx) = mpsc::channel::<()>();

    let spawned = thread::Builder::new()
        .name("corgi-audio-device".to_string())
        .spawn(move || match OutputStream::try_default() {
            Ok((_stream, handle)) => {
                let _ = ready_tx.send(Some(handle));
                // Park cheaply in the OS kernel until AudioEngine is dropped.
                let _ = shutdown_rx.recv();
            }
            Err(_) => {
                let _ = ready_tx.send(None);
            }
        });

    if spawned.is_err() {
        return (None, None);
    }

    match ready_rx.recv() {
        Ok(Some(handle)) => (Some(handle), Some(shutdown_tx)),
        _ => (None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::AtomicUsize;

    static TEST_DIR_COUNTER: AtomicUsize = AtomicUsize::new(1);

    fn temp_test_dir(prefix: &str) -> PathBuf {
        let id = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "corgi_audio_test_{prefix}_{}_{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    #[test]
    fn lru_cache_strictly_enforces_max_bytes_and_evicts_oldest() {
        let dir = temp_test_dir("lru");
        // 100-byte strict cap
        let cache = AudioCache::new(dir.clone(), 100);

        let a = vec![1u8; 40];
        let b = vec![2u8; 40];
        let c = vec![3u8; 40];

        cache.put_bytes("https://example.com/a.mp3", &a).unwrap();
        cache.put_bytes("https://example.com/b.mp3", &b).unwrap();
        assert_eq!(cache.cache_size_bytes(), 80);

        // Access "a" so "b" becomes the least-recently-used entry.
        assert!(cache.get("https://example.com/a.mp3").is_some());

        // Inserting "c" (40 bytes) would total 120 > 100, so "b" must be evicted.
        cache.put_bytes("https://example.com/c.mp3", &c).unwrap();
        assert!(cache.cache_size_bytes() <= 100);
        assert_eq!(cache.cache_size_bytes(), 80);
        assert!(cache.get("https://example.com/a.mp3").is_some());
        assert!(cache.get("https://example.com/c.mp3").is_some());
        assert!(cache.get("https://example.com/b.mp3").is_none());

        // Reject single entry larger than max_cache_bytes without corrupting existing cache.
        let huge = vec![9u8; 101];
        let err = cache
            .put_bytes("https://example.com/huge.mp3", &huge)
            .unwrap_err();
        assert!(matches!(
            err,
            AudioError::CacheLimitExceeded {
                attempted: 101,
                limit: 100
            }
        ));
        assert_eq!(cache.cache_size_bytes(), 80);

        // Clear cache empties everything.
        cache.clear_cache().unwrap();
        assert_eq!(cache.cache_size_bytes(), 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn local_folder_scanning_and_track_navigation() {
        let music_dir = temp_test_dir("music");
        let cache_dir = temp_test_dir("cache_nav");
        let sub_dir = music_dir.join("chill_album");
        fs::create_dir_all(&sub_dir).unwrap();

        fs::write(music_dir.join("01_rainy_study.mp3"), b"fake").unwrap();
        fs::write(music_dir.join("02_midnight.wav"), b"fake").unwrap();
        fs::write(sub_dir.join("03_coffee.FLAC"), b"fake").unwrap();
        fs::write(sub_dir.join("04_breeze.ogg"), b"fake").unwrap();
        fs::write(music_dir.join("notes.txt"), b"ignore me").unwrap();
        fs::write(music_dir.join(".hidden.mp3"), b"ignore hidden").unwrap();

        let engine = AudioEngine::new_headless(cache_dir.clone(), DEFAULT_MAX_CACHE_BYTES);
        let count = engine.scan_local_folder(&music_dir).unwrap();
        assert_eq!(count, 4);

        let state = engine.state();
        assert!(!state.has_audio_device);
        assert_eq!(state.playlist_len, 4);
        assert_eq!(state.current_track_index, Some(0));
        assert_eq!(state.current_track_name.as_deref(), Some("01_rainy_study"));

        // Play / pause / volume
        engine.play_lofi().unwrap();
        assert!(engine.state().lofi_playing);

        engine.set_lofi_volume(1.5);
        assert_eq!(engine.state().lofi_volume, 1.0);
        engine.set_lofi_volume(-0.2);
        assert_eq!(engine.state().lofi_volume, 0.0);
        engine.set_lofi_volume(0.6);
        assert_eq!(engine.state().lofi_volume, 0.6);

        // Next & wrap-around
        engine.next_track().unwrap();
        assert_eq!(engine.state().current_track_index, Some(1));
        assert_eq!(engine.state().current_track_name.as_deref(), Some("02_midnight"));

        engine.prev_track().unwrap();
        assert_eq!(engine.state().current_track_index, Some(0));

        // Wrap backwards from 0 -> 3
        engine.prev_track().unwrap();
        assert_eq!(engine.state().current_track_index, Some(3));

        // Wrap forwards from 3 -> 0
        engine.next_track().unwrap();
        assert_eq!(engine.state().current_track_index, Some(0));

        // Toggle pauses
        engine.toggle_lofi().unwrap();
        assert!(!engine.state().lofi_playing);

        // Fade out with zero duration pauses immediately
        engine.play_lofi().unwrap();
        assert!(engine.state().lofi_playing);
        engine.fade_out_lofi(Duration::ZERO);
        assert!(!engine.state().lofi_playing);
        // Volume preserved after fade out
        assert_eq!(engine.state().lofi_volume, 0.6);

        let _ = fs::remove_dir_all(&music_dir);
        let _ = fs::remove_dir_all(&cache_dir);
    }

    #[test]
    fn ambient_mixer_state_transitions_and_procedural_sources() {
        let cache_dir = temp_test_dir("cache_ambient");
        let engine = AudioEngine::new_headless(cache_dir.clone(), DEFAULT_MAX_CACHE_BYTES);

        // Initially all 4 channels disabled
        let initial = engine.state();
        assert_eq!(initial.ambient.len(), 4);
        assert!(initial.ambient.iter().all(|c| !c.enabled));

        // Enable Rain & Fireplace with clamped volumes
        engine.set_ambient(AmbientChannel::Rain, true, 0.8).unwrap();
        engine
            .set_ambient(AmbientChannel::Fireplace, true, 1.4)
            .unwrap();
        let custom_path = cache_dir.join("forest_loop.ogg");
        engine
            .set_ambient_file(AmbientChannel::Forest, custom_path.clone())
            .unwrap();

        let state = engine.state();
        assert!(state.ambient[AmbientChannel::Rain.index()].enabled);
        assert_eq!(state.ambient[AmbientChannel::Rain.index()].volume, 0.8);
        assert!(state.ambient[AmbientChannel::Fireplace.index()].enabled);
        assert_eq!(state.ambient[AmbientChannel::Fireplace.index()].volume, 1.0);
        assert_eq!(
            state.ambient[AmbientChannel::Forest.index()].custom_file,
            Some(custom_path)
        );

        // Stop all ambient channels
        engine.stop_all_ambient();
        let stopped = engine.state();
        assert!(stopped.ambient.iter().all(|c| !c.enabled));

        // Verify procedural ambient sources produce bounded finite samples for all 4 channels
        for ch in AmbientChannel::ALL {
            let mut src = ProceduralAmbientSource::new(ch);
            for _ in 0..256 {
                let s = src.next().expect("infinite procedural source");
                assert!(s.is_finite() && (-1.0..=1.0).contains(&s));
            }
        }

        let _ = fs::remove_dir_all(&cache_dir);
    }

    #[test]
    fn graceful_initialization_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync + Clone>() {}
        assert_send_sync::<AudioEngine>();

        let cache_dir = temp_test_dir("cache_init");
        let engine = AudioEngine::new(cache_dir.clone(), DEFAULT_MAX_CACHE_BYTES);
        let state = engine.state();
        assert_eq!(state.max_cache_bytes, DEFAULT_MAX_CACHE_BYTES);
        assert_eq!(state.cache_bytes, 0);
        assert!(!state.lofi_playing);

        let _ = fs::remove_dir_all(&cache_dir);
    }

    #[test]
    fn fade_out_completes_and_preserves_volume() {
        let music_dir = temp_test_dir("fade_music");
        let cache_dir = temp_test_dir("fade_cache");
        fs::write(music_dir.join("lofi_loop.mp3"), b"fake").unwrap();

        let engine = AudioEngine::new_headless(cache_dir.clone(), DEFAULT_MAX_CACHE_BYTES);
        engine.scan_local_folder(&music_dir).unwrap();
        engine.set_lofi_volume(0.75);
        engine.play_lofi().unwrap();
        assert!(engine.state().lofi_playing);

        engine.fade_out_lofi(Duration::from_millis(60));
        thread::sleep(Duration::from_millis(150));

        let state = engine.state();
        assert!(!state.lofi_playing);
        assert_eq!(state.lofi_volume, 0.75);

        let _ = fs::remove_dir_all(&music_dir);
        let _ = fs::remove_dir_all(&cache_dir);
    }

    #[test]
    fn cache_evicts_excess_on_startup_with_lower_cap() {
        let dir = temp_test_dir("lru_reload");
        {
            let cache = AudioCache::new(dir.clone(), 200);
            cache.put_bytes("https://example.com/1.mp3", &[1u8; 60]).unwrap();
            cache.put_bytes("https://example.com/2.mp3", &[2u8; 60]).unwrap();
            cache.put_bytes("https://example.com/3.mp3", &[3u8; 60]).unwrap();
            assert_eq!(cache.cache_size_bytes(), 180);
        }

        // Re-open with a stricter 100-byte cap: must immediately evict down to <= 100 bytes.
        let reloaded = AudioCache::new(dir.clone(), 100);
        assert!(reloaded.cache_size_bytes() <= 100);
        assert_eq!(reloaded.cache_size_bytes(), 60);

        let _ = fs::remove_dir_all(&dir);
    }
}
