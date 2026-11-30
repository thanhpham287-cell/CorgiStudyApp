use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::time::Duration;

use rodio::{Decoder, OutputStreamHandle, Sink, Source};

use crate::AudioError;

/// The 4 ambient mixer channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AmbientChannel {
    Rain,
    Cafe,
    Fireplace,
    Forest,
}

impl AmbientChannel {
    pub const ALL: [AmbientChannel; 4] = [
        AmbientChannel::Rain,
        AmbientChannel::Cafe,
        AmbientChannel::Fireplace,
        AmbientChannel::Forest,
    ];

    pub const fn index(self) -> usize {
        match self {
            AmbientChannel::Rain => 0,
            AmbientChannel::Cafe => 1,
            AmbientChannel::Fireplace => 2,
            AmbientChannel::Forest => 3,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            AmbientChannel::Rain => "Rain",
            AmbientChannel::Cafe => "Cafe",
            AmbientChannel::Fireplace => "Fireplace",
            AmbientChannel::Forest => "Forest",
        }
    }
}

/// Snapshot of a single ambient channel's state for UI rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct AmbientChannelState {
    pub channel: AmbientChannel,
    pub enabled: bool,
    pub volume: f32,
    pub custom_file: Option<PathBuf>,
}

struct ChannelSlot {
    channel: AmbientChannel,
    enabled: bool,
    volume: f32,
    custom_file: Option<PathBuf>,
    sink: Option<Sink>,
}

impl ChannelSlot {
    fn new(channel: AmbientChannel) -> Self {
        Self {
            channel,
            enabled: false,
            volume: 0.5,
            custom_file: None,
            sink: None,
        }
    }

    fn drop_sink(&mut self) {
        if let Some(sink) = self.sink.take() {
            sink.stop();
            drop(sink);
        }
    }

    fn snapshot(&self) -> AmbientChannelState {
        AmbientChannelState {
            channel: self.channel,
            enabled: self.enabled,
            volume: self.volume,
            custom_file: self.custom_file.clone(),
        }
    }
}

/// 4-channel ambient mixer with zero-idle-overhead Sink dropping and built-in procedural noise
/// fallback when no custom audio file is configured.
pub struct AmbientMixer {
    slots: [ChannelSlot; 4],
}

impl Default for AmbientMixer {
    fn default() -> Self {
        Self::new()
    }
}

impl AmbientMixer {
    pub fn new() -> Self {
        Self {
            slots: [
                ChannelSlot::new(AmbientChannel::Rain),
                ChannelSlot::new(AmbientChannel::Cafe),
                ChannelSlot::new(AmbientChannel::Fireplace),
                ChannelSlot::new(AmbientChannel::Forest),
            ],
        }
    }

    /// Enables/disables an ambient channel and sets its volume (clamped to `0.0..=1.0`).
    /// Immediately drops the underlying `Sink` when disabled or muted (`volume == 0.0`).
    pub fn set_channel(
        &mut self,
        channel: AmbientChannel,
        enabled: bool,
        volume: f32,
        stream_handle: Option<&OutputStreamHandle>,
    ) -> Result<(), AudioError> {
        let clamped_vol = volume.clamp(0.0, 1.0);
        let slot = &mut self.slots[channel.index()];
        slot.enabled = enabled;
        slot.volume = clamped_vol;

        // Drop Sink immediately when disabled or muted to guarantee zero idle RAM/CPU.
        if !enabled || clamped_vol <= 0.0 {
            slot.drop_sink();
            return Ok(());
        }

        if let Some(sink) = slot.sink.as_ref() {
            sink.set_volume(clamped_vol);
            return Ok(());
        }

        if let Some(handle) = stream_handle {
            let sink = create_channel_sink(handle, channel, slot.custom_file.as_ref(), clamped_vol)?;
            slot.sink = Some(sink);
        }

        Ok(())
    }

    /// Sets or clears a custom local audio file for `channel`.
    /// If the channel is currently active, seamlessly reloads its `Sink`.
    pub fn set_channel_file(
        &mut self,
        channel: AmbientChannel,
        path: Option<PathBuf>,
        stream_handle: Option<&OutputStreamHandle>,
    ) -> Result<(), AudioError> {
        let slot = &mut self.slots[channel.index()];
        slot.custom_file = path;

        if slot.enabled && slot.volume > 0.0 {
            slot.drop_sink();
            if let Some(handle) = stream_handle {
                let sink =
                    create_channel_sink(handle, channel, slot.custom_file.as_ref(), slot.volume)?;
                slot.sink = Some(sink);
            }
        }
        Ok(())
    }

    /// Disables all 4 channels and immediately drops all `Sink`s.
    pub fn stop_all(&mut self) {
        for slot in &mut self.slots {
            slot.enabled = false;
            slot.drop_sink();
        }
    }

    /// Returns a snapshot of all 4 ambient channels.
    pub fn states(&self) -> [AmbientChannelState; 4] {
        [
            self.slots[0].snapshot(),
            self.slots[1].snapshot(),
            self.slots[2].snapshot(),
            self.slots[3].snapshot(),
        ]
    }

    /// Returns true if the given channel currently owns a live `Sink`.
    pub fn has_active_sink(&self, channel: AmbientChannel) -> bool {
        self.slots[channel.index()].sink.is_some()
    }
}

fn create_channel_sink(
    handle: &OutputStreamHandle,
    channel: AmbientChannel,
    custom_file: Option<&PathBuf>,
    volume: f32,
) -> Result<Sink, AudioError> {
    let sink = Sink::try_new(handle).map_err(|e| AudioError::Playback(e.to_string()))?;
    sink.set_volume(volume);

    if let Some(path) = custom_file {
        let file = File::open(path)?;
        let reader = BufReader::new(file);
        let source = Decoder::new_looped(reader).map_err(|e| AudioError::Decode(e.to_string()))?;
        sink.append(source);
    } else {
        sink.append(ProceduralAmbientSource::new(channel));
    }

    Ok(sink)
}

/// Ultra-lightweight procedural ambient sound generator (0 bytes of asset data, zero heap
/// allocations) used as a fallback when no custom audio file is assigned to a channel.
pub struct ProceduralAmbientSource {
    channel: AmbientChannel,
    sample_rate: u32,
    rng_state: u64,
    // Paul Kellet pink noise filter state
    b0: f32,
    b1: f32,
    b2: f32,
    b3: f32,
    b4: f32,
    b5: f32,
    b6: f32,
    // Brown noise / low-pass state
    brown: f32,
    lp: f32,
    // Slow modulation phase for natural movement
    sample_count: u64,
}

impl ProceduralAmbientSource {
    pub fn new(channel: AmbientChannel) -> Self {
        let seed = match channel {
            AmbientChannel::Rain => 0x9E37_79B9_7F4A_7C15,
            AmbientChannel::Cafe => 0xBF58_476D_1CE4_E5B9,
            AmbientChannel::Fireplace => 0x94D0_49BB_1331_11EB,
            AmbientChannel::Forest => 0xD1B5_4A32_D192_ED03,
        };
        Self {
            channel,
            sample_rate: 44_100,
            rng_state: seed,
            b0: 0.0,
            b1: 0.0,
            b2: 0.0,
            b3: 0.0,
            b4: 0.0,
            b5: 0.0,
            b6: 0.0,
            brown: 0.0,
            lp: 0.0,
            sample_count: 0,
        }
    }

    #[inline]
    fn next_white(&mut self) -> f32 {
        // Fast xorshift64* PRNG
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        let bits = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
        // Map top 24 bits to [-1.0, 1.0]
        ((bits >> 40) as f32) * (1.0 / 8_388_608.0) - 1.0
    }

    #[inline]
    fn next_pink(&mut self, white: f32) -> f32 {
        self.b0 = 0.99886 * self.b0 + white * 0.0555179;
        self.b1 = 0.99332 * self.b1 + white * 0.0750759;
        self.b2 = 0.96900 * self.b2 + white * 0.153_852;
        self.b3 = 0.86650 * self.b3 + white * 0.3104856;
        self.b4 = 0.55000 * self.b4 + white * 0.5329522;
        self.b5 = -0.7616 * self.b5 - white * 0.0168980;
        let pink = self.b0 + self.b1 + self.b2 + self.b3 + self.b4 + self.b5 + self.b6 + white * 0.5362;
        self.b6 = white * 0.115926;
        pink * 0.11
    }

    #[inline]
    fn next_brown(&mut self, white: f32) -> f32 {
        self.brown = (self.brown + 0.02 * white) * 0.992;
        self.brown.clamp(-1.0, 1.0)
    }
}

impl Iterator for ProceduralAmbientSource {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        let white = self.next_white();
        let t = self.sample_count as f32 / self.sample_rate as f32;
        self.sample_count = self.sample_count.wrapping_add(1);

        let sample = match self.channel {
            AmbientChannel::Rain => {
                // Soft pink noise with a gentle high-frequency drizzle shimmer
                let pink = self.next_pink(white);
                let shimmer = white * 0.08;
                (pink * 0.85 + shimmer) * 0.35
            }
            AmbientChannel::Fireplace => {
                // Deep warm brown rumble + occasional crisp crackle impulses
                let rumble = self.next_brown(white) * 0.55;
                let crackle_trigger = self.next_white();
                let crackle = if crackle_trigger > 0.9985 {
                    (crackle_trigger - 0.9985) * 260.0
                } else {
                    0.0
                };
                (rumble + crackle).clamp(-1.0, 1.0) * 0.45
            }
            AmbientChannel::Forest => {
                // Slow-breathing wind swell through trees (low-passed pink noise)
                let pink = self.next_pink(white);
                self.lp = self.lp * 0.92 + pink * 0.08;
                let swell = 0.65 + 0.35 * (t * 0.35).sin();
                self.lp * swell * 0.65
            }
            AmbientChannel::Cafe => {
                // Warm low-mid room ambience (blended brown + filtered pink murmur)
                let brown = self.next_brown(white);
                let pink = self.next_pink(white);
                self.lp = self.lp * 0.85 + pink * 0.15;
                let murmur = 0.85 + 0.15 * (t * 0.9).sin();
                (brown * 0.4 + self.lp * 0.6) * murmur * 0.40
            }
        };

        Some(sample.clamp(-1.0, 1.0))
    }
}

impl Source for ProceduralAmbientSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        1
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
