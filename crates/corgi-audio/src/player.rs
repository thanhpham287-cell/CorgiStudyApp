use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use rodio::{Decoder, OutputStreamHandle, Sink};

use crate::cache::AudioCache;
use crate::AudioError;

/// Supported audio file extensions for local Lo-fi scanning.
pub const SUPPORTED_EXTENSIONS: &[&str] = &["mp3", "wav", "ogg", "flac"];

/// Where a Lo-fi track is sourced from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackSource {
    Local(PathBuf),
    RemoteUrl(String),
}

/// Metadata for a track in the Lo-fi playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackInfo {
    pub name: String,
    pub source: TrackSource,
}

impl TrackInfo {
    pub fn from_local_path(path: PathBuf) -> Self {
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| "Unknown Track".to_string());
        Self {
            name,
            source: TrackSource::Local(path),
        }
    }

    pub fn from_remote_url(url: String, name: Option<String>) -> Self {
        let resolved_name = name.unwrap_or_else(|| {
            let trimmed = url.split('?').next().unwrap_or(&url);
            let segment = trimmed.rsplit('/').next().unwrap_or("Online Lo-fi");
            let stem = Path::new(segment)
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty());
            stem.unwrap_or("Online Lo-fi").to_string()
        });
        Self {
            name: resolved_name,
            source: TrackSource::RemoteUrl(url),
        }
    }
}

/// Result of attempting to start Lo-fi playback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayOutcome {
    /// Playback is active (or state updated in headless mode).
    Started,
    /// Track is a remote URL not yet in the disk cache; caller should fetch it asynchronously.
    NeedsRemoteFetch(String),
}

/// Streaming Lo-fi track player that never loads full decoded PCM into RAM and immediately
/// drops its `Sink` / decoder whenever paused or stopped.
pub struct LofiPlayer {
    playlist: Vec<TrackInfo>,
    current_index: Option<usize>,
    playing: bool,
    volume: f32,
    sink: Option<Sink>,
}

impl Default for LofiPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl LofiPlayer {
    pub fn new() -> Self {
        Self {
            playlist: Vec::new(),
            current_index: None,
            playing: false,
            volume: 0.7,
            sink: None,
        }
    }

    /// Scans `dir` recursively for supported audio files (`.mp3`, `.wav`, `.ogg`, `.flac`)
    /// and replaces the current playlist. Returns the number of tracks discovered.
    pub fn scan_local_folder(&mut self, dir: &Path) -> Result<usize, AudioError> {
        let mut found = Vec::new();
        collect_audio_files(dir, &mut found, 0)?;
        found.sort();

        self.drop_sink();
        self.playing = false;
        self.playlist = found.into_iter().map(TrackInfo::from_local_path).collect();
        self.current_index = if self.playlist.is_empty() {
            None
        } else {
            Some(0)
        };

        Ok(self.playlist.len())
    }

    /// Appends a remote URL track (or selects it if already in the playlist) and returns its index.
    pub fn add_or_select_remote_track(&mut self, url: String, name: Option<String>) -> usize {
        if let Some(idx) = self
            .playlist
            .iter()
            .position(|t| matches!(&t.source, TrackSource::RemoteUrl(u) if u == &url))
        {
            self.current_index = Some(idx);
            return idx;
        }
        let idx = self.playlist.len();
        self.playlist.push(TrackInfo::from_remote_url(url, name));
        self.current_index = Some(idx);
        idx
    }

    pub fn playlist(&self) -> &[TrackInfo] {
        &self.playlist
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current_index
    }

    pub fn current_track(&self) -> Option<&TrackInfo> {
        self.current_index.and_then(|i| self.playlist.get(i))
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    /// Returns true if the player currently owns a live `Sink`.
    pub fn has_active_sink(&self) -> bool {
        self.sink.is_some()
    }

    /// Starts streaming playback of the currently selected track.
    pub fn play(
        &mut self,
        stream_handle: Option<&OutputStreamHandle>,
        cache: &AudioCache,
    ) -> Result<PlayOutcome, AudioError> {
        let Some(track) = self.current_track().cloned() else {
            return Err(AudioError::NoTrackSelected);
        };

        self.drop_sink();

        match &track.source {
            TrackSource::Local(path) => {
                if let Some(handle) = stream_handle {
                    let sink = create_streaming_sink(handle, path, self.volume)?;
                    self.sink = Some(sink);
                }
                self.playing = true;
                Ok(PlayOutcome::Started)
            }
            TrackSource::RemoteUrl(url) => {
                if let Some(cached_path) = cache.get(url) {
                    if let Some(handle) = stream_handle {
                        let sink = create_streaming_sink(handle, &cached_path, self.volume)?;
                        self.sink = Some(sink);
                    }
                    self.playing = true;
                    Ok(PlayOutcome::Started)
                } else {
                    self.playing = false;
                    Ok(PlayOutcome::NeedsRemoteFetch(url.clone()))
                }
            }
        }
    }

    /// Starts streaming playback directly from a resolved local/cached file path.
    pub fn play_cached_path(
        &mut self,
        path: &Path,
        stream_handle: Option<&OutputStreamHandle>,
    ) -> Result<(), AudioError> {
        self.drop_sink();
        if let Some(handle) = stream_handle {
            let sink = create_streaming_sink(handle, path, self.volume)?;
            self.sink = Some(sink);
        }
        self.playing = true;
        Ok(())
    }

    /// Pauses / stops playback and **immediately drops the `Sink` and decoder** to free RAM.
    /// The selected track index is preserved so `play()` can cleanly restart it.
    pub fn pause(&mut self) {
        self.playing = false;
        self.drop_sink();
    }

    /// Advances to the next track (wrapping around). If currently playing, switches playback.
    pub fn next_track(
        &mut self,
        stream_handle: Option<&OutputStreamHandle>,
        cache: &AudioCache,
    ) -> Result<PlayOutcome, AudioError> {
        if self.playlist.is_empty() {
            return Err(AudioError::NoTrackSelected);
        }
        let next_idx = match self.current_index {
            Some(i) => (i + 1) % self.playlist.len(),
            None => 0,
        };
        self.current_index = Some(next_idx);

        if self.playing {
            self.play(stream_handle, cache)
        } else {
            Ok(PlayOutcome::Started)
        }
    }

    /// Moves to the previous track (wrapping around). If currently playing, switches playback.
    pub fn prev_track(
        &mut self,
        stream_handle: Option<&OutputStreamHandle>,
        cache: &AudioCache,
    ) -> Result<PlayOutcome, AudioError> {
        if self.playlist.is_empty() {
            return Err(AudioError::NoTrackSelected);
        }
        let len = self.playlist.len();
        let prev_idx = match self.current_index {
            Some(i) => (i + len - 1) % len,
            None => 0,
        };
        self.current_index = Some(prev_idx);

        if self.playing {
            self.play(stream_handle, cache)
        } else {
            Ok(PlayOutcome::Started)
        }
    }

    /// Sets the configured Lo-fi volume (`0.0..=1.0`) and updates the active sink if playing.
    pub fn set_volume(&mut self, volume: f32) {
        let clamped = volume.clamp(0.0, 1.0);
        self.volume = clamped;
        if let Some(sink) = self.sink.as_ref() {
            sink.set_volume(clamped);
        }
    }

    /// Temporarily overrides only the live sink's volume (used during fade-out so the user's
    /// configured volume is preserved for the next session).
    pub(crate) fn set_live_sink_volume(&self, volume: f32) {
        if let Some(sink) = self.sink.as_ref() {
            sink.set_volume(volume.clamp(0.0, 1.0));
        }
    }

    /// If the active track has finished playing, automatically advances to the next track.
    pub fn check_auto_advance(
        &mut self,
        stream_handle: Option<&OutputStreamHandle>,
        cache: &AudioCache,
    ) -> Result<Option<PlayOutcome>, AudioError> {
        if !self.playing {
            return Ok(None);
        }
        let finished = self.sink.as_ref().map(|s| s.empty()).unwrap_or(false);
        if finished && !self.playlist.is_empty() {
            let outcome = self.next_track(stream_handle, cache)?;
            return Ok(Some(outcome));
        }
        Ok(None)
    }

    fn drop_sink(&mut self) {
        if let Some(sink) = self.sink.take() {
            sink.stop();
            drop(sink);
        }
    }
}

fn create_streaming_sink(
    handle: &OutputStreamHandle,
    path: &Path,
    volume: f32,
) -> Result<Sink, AudioError> {
    let file = File::open(path)?;
    let reader = BufReader::new(file);
    let decoder = Decoder::new(reader).map_err(|e| AudioError::Decode(e.to_string()))?;
    let sink = Sink::try_new(handle).map_err(|e| AudioError::Playback(e.to_string()))?;
    sink.set_volume(volume);
    sink.append(decoder);
    Ok(sink)
}

fn collect_audio_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) -> Result<(), AudioError> {
    const MAX_SCAN_DEPTH: usize = 8;
    if depth > MAX_SCAN_DEPTH || !dir.is_dir() {
        return Ok(());
    }

    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            if name.starts_with('.') {
                continue;
            }
        }
        if path.is_dir() {
            collect_audio_files(&path, out, depth + 1)?;
        } else if path.is_file() && is_supported_audio_file(&path) {
            out.push(path);
        }
    }
    Ok(())
}

pub fn is_supported_audio_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let lower = ext.to_ascii_lowercase();
    SUPPORTED_EXTENSIONS.contains(&lower.as_str())
}
