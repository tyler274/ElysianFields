//! Core stem mixer domain types using pure integer centi-dB arithmetic.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::StemMixerError;

/// Minimum allowed channel gain in centi-dB (`-60` dB).
pub const GAIN_MIN_CDB: i32 = -6000;
/// Maximum allowed channel gain in centi-dB (`+6` dB).
pub const GAIN_MAX_CDB: i32 = 600;
/// Unity gain in centi-dB (`0` dB).
pub const GAIN_UNITY_CDB: i32 = 0;
/// Default speech-triggered duck attenuation on `Music` and `Ambient` (`-6` dB).
pub const DEFAULT_DUCK_ATTENUATION_CDB: i32 = -600;
/// Default duck envelope fade duration in milliseconds.
pub const DEFAULT_DUCK_FADE_MS: u32 = 150;
/// Default scene-phase crossfade duration in milliseconds.
pub const DEFAULT_CROSSFADE_MS: u32 = 600;
/// Full-scale permille value used for integer fade interpolation (`1000` = complete).
pub const FULL_PERMILLE: u16 = 1000;

/// Seven canonical audio buses exposed in the live stem mixer HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum StemChannel {
    Master,
    Music,
    Ambient,
    Sfx,
    Voice,
    Narrator,
    CardFoley,
}

impl StemChannel {
    /// All 7 channels in canonical HUD display order.
    pub const ALL: [Self; 7] = [
        Self::Master,
        Self::Music,
        Self::Ambient,
        Self::Sfx,
        Self::Voice,
        Self::Narrator,
        Self::CardFoley,
    ];

    /// Stable machine key for serialization, diagnostics, and hashing.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Master => "master",
            Self::Music => "music",
            Self::Ambient => "ambient",
            Self::Sfx => "sfx",
            Self::Voice => "voice",
            Self::Narrator => "narrator",
            Self::CardFoley => "card_foley",
        }
    }

    /// Human-readable HUD channel label.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Master => "Master",
            Self::Music => "Music",
            Self::Ambient => "Ambient",
            Self::Sfx => "SFX",
            Self::Voice => "Voice",
            Self::Narrator => "Narrator",
            Self::CardFoley => "Card Foley",
        }
    }

    /// Returns `true` for the master bus.
    #[must_use]
    pub const fn is_master(self) -> bool {
        matches!(self, Self::Master)
    }

    /// Returns `true` for stems attenuated by speech ducking (`Music` and `Ambient`).
    #[must_use]
    pub const fn is_duckable(self) -> bool {
        matches!(self, Self::Music | Self::Ambient)
    }

    /// Returns `true` for speech stems that can trigger automatic ducking and carry voice bindings.
    #[must_use]
    pub const fn is_speech(self) -> bool {
        matches!(self, Self::Voice | Self::Narrator)
    }
}

/// Validated integer gain in centi-decibels (`-6000..=600`, where `-600` equals `-6` dB).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct StemGain(i32);

impl StemGain {
    /// Unity gain (`0` centi-dB).
    pub const UNITY: Self = Self(GAIN_UNITY_CDB);
    /// Minimum gain floor (`-6000` centi-dB).
    pub const MIN: Self = Self(GAIN_MIN_CDB);
    /// Maximum headroom gain (`+600` centi-dB).
    pub const MAX: Self = Self(GAIN_MAX_CDB);

    /// Constructs a `StemGain`, clamping into `GAIN_MIN_CDB..=GAIN_MAX_CDB`.
    #[must_use]
    pub const fn new_clamped(centi_db: i32) -> Self {
        if centi_db < GAIN_MIN_CDB {
            Self(GAIN_MIN_CDB)
        } else if centi_db > GAIN_MAX_CDB {
            Self(GAIN_MAX_CDB)
        } else {
            Self(centi_db)
        }
    }

    /// Validates that `centi_db` falls strictly within `GAIN_MIN_CDB..=GAIN_MAX_CDB`.
    pub const fn try_new(centi_db: i32) -> Result<Self, StemMixerError> {
        if centi_db < GAIN_MIN_CDB || centi_db > GAIN_MAX_CDB {
            return Err(StemMixerError::GainOutOfRange { centi_db });
        }
        Ok(Self(centi_db))
    }

    /// Raw centi-dB integer value.
    #[must_use]
    pub const fn centi_db(self) -> i32 {
        self.0
    }

    /// Applies an integer centi-dB delta, clamping the result into valid range.
    #[must_use]
    pub const fn saturating_add_cdb(self, delta_cdb: i32) -> Self {
        let sum = self.0.saturating_add(delta_cdb);
        Self::new_clamped(sum)
    }

    /// Formats the centi-dB gain strictly with integer math (e.g. `"-6.00 dB"`, `"+2.50 dB"`).
    #[must_use]
    pub fn format_db(self) -> String {
        format_centi_db(self.0)
    }
}

impl Default for StemGain {
    fn default() -> Self {
        Self::UNITY
    }
}

impl fmt::Display for StemGain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.format_db())
    }
}

/// Formats an integer centi-dB value as a fixed-point dB label without floating point.
#[must_use]
pub fn format_centi_db(centi_db: i32) -> String {
    let abs = centi_db.unsigned_abs();
    let whole = abs / 100;
    let frac = abs % 100;
    let sign = if centi_db < 0 {
        "-"
    } else if centi_db > 0 {
        "+"
    } else {
        ""
    };
    format!("{sign}{whole}.{frac:02} dB")
}

/// Per-channel mixer control state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelState {
    pub gain: StemGain,
    pub muted: bool,
    pub soloed: bool,
}

impl Default for ChannelState {
    fn default() -> Self {
        Self {
            gain: StemGain::UNITY,
            muted: false,
            soloed: false,
        }
    }
}

/// Reason a channel produces silence in the computed effective gain matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SilenceReason {
    /// Channel's own mute switch is engaged.
    Muted,
    /// `Master` bus mute silenced this dependent channel.
    MasterMuted,
    /// Another channel is soloed, excluding this non-Master channel.
    SoloExcluded,
}

/// Resolved output gain for a single stem channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectiveChannelGain {
    pub channel: StemChannel,
    pub fader_cdb: i32,
    pub master_cdb: i32,
    pub duck_cdb: i32,
    pub phase_cdb: i32,
    pub output_cdb: Option<i32>,
    pub silence_reason: Option<SilenceReason>,
}

impl EffectiveChannelGain {
    /// Returns `true` when the channel is actively audible (not muted or solo-excluded).
    #[must_use]
    pub const fn is_audible(self) -> bool {
        self.output_cdb.is_some()
    }
}

/// Complete resolved gain matrix across all 7 stem channels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectiveGainMatrix {
    pub any_solo: bool,
    pub master_muted: bool,
    pub channels: BTreeMap<StemChannel, EffectiveChannelGain>,
}

impl EffectiveGainMatrix {
    /// Looks up the resolved output entry for `channel`.
    #[must_use]
    pub fn get(&self, channel: StemChannel) -> Option<EffectiveChannelGain> {
        self.channels.get(&channel).copied()
    }

    /// Returns the effective centi-dB output for `channel`, or `None` when silenced.
    #[must_use]
    pub fn output_cdb(&self, channel: StemChannel) -> Option<i32> {
        self.channels
            .get(&channel)
            .and_then(|entry| entry.output_cdb)
    }

    /// Returns whether `channel` is silenced.
    #[must_use]
    pub fn is_silenced(&self, channel: StemChannel) -> bool {
        self.channels
            .get(&channel)
            .is_some_and(|entry| entry.output_cdb.is_none())
    }
}

/// Active speech activity flags driving automatic music/ambient ducking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DuckTrigger {
    Idle,
    VoiceActive,
    NarratorActive,
    VoiceAndNarrator,
}

impl DuckTrigger {
    /// Derives the trigger enum from voice and narrator activity indicators.
    #[must_use]
    pub const fn from_activity(voice_active: bool, narrator_active: bool) -> Self {
        match (voice_active, narrator_active) {
            (false, false) => Self::Idle,
            (true, false) => Self::VoiceActive,
            (false, true) => Self::NarratorActive,
            (true, true) => Self::VoiceAndNarrator,
        }
    }

    /// Returns `true` whenever ducking attenuation should engage.
    #[must_use]
    pub const fn is_active(self) -> bool {
        !matches!(self, Self::Idle)
    }

    /// Stable machine label for hashing and reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::VoiceActive => "voice_active",
            Self::NarratorActive => "narrator_active",
            Self::VoiceAndNarrator => "voice_and_narrator",
        }
    }
}

/// Automatic ducking configuration and integer envelope state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuckEngineState {
    pub enabled: bool,
    /// Attenuation applied to duckable stems (`Music`, `Ambient`) when fully ducked (`-6000..=0`).
    pub attenuation_cdb: i32,
    /// Fade duration in milliseconds (`0` when accessibility instant skip is active).
    pub fade_ms: u32,
    /// Current trigger state.
    pub trigger: DuckTrigger,
    /// Integer envelope depth in permille (`0` = unducked, `1000` = fully ducked).
    pub depth_permille: u16,
    /// Target envelope depth in permille (`0` or `1000`).
    pub target_permille: u16,
    /// Elapsed milliseconds in the current duck transition.
    pub elapsed_ms: u32,
    /// Starting envelope depth in permille for the active transition.
    pub start_permille: u16,
}

impl Default for DuckEngineState {
    fn default() -> Self {
        Self {
            enabled: true,
            attenuation_cdb: DEFAULT_DUCK_ATTENUATION_CDB,
            fade_ms: DEFAULT_DUCK_FADE_MS,
            trigger: DuckTrigger::Idle,
            depth_permille: 0,
            target_permille: 0,
            elapsed_ms: 0,
            start_permille: 0,
        }
    }
}

impl DuckEngineState {
    /// Validates ducking parameters against integer invariants.
    pub const fn validate(&self) -> Result<(), StemMixerError> {
        if self.attenuation_cdb < GAIN_MIN_CDB || self.attenuation_cdb > 0 {
            return Err(StemMixerError::DuckDepthOutOfRange {
                centi_db: self.attenuation_cdb,
            });
        }
        Ok(())
    }

    /// Computes the current duck attenuation in centi-dB for `channel`.
    #[must_use]
    pub const fn offset_cdb_for(self, channel: StemChannel) -> i32 {
        if !self.enabled || !channel.is_duckable() || self.depth_permille == 0 {
            return 0;
        }
        let depth = if self.depth_permille > FULL_PERMILLE {
            FULL_PERMILLE
        } else {
            self.depth_permille
        };
        let attenuation = if self.attenuation_cdb < GAIN_MIN_CDB {
            GAIN_MIN_CDB
        } else if self.attenuation_cdb > 0 {
            0
        } else {
            self.attenuation_cdb
        };
        let scaled = (attenuation as i64) * (depth as i64);
        let rounded = scaled / (FULL_PERMILLE as i64);
        rounded as i32
    }

    /// Updates the speech trigger, snapping immediately when `instant_skip_a11y` or `fade_ms == 0`.
    pub fn set_trigger(&mut self, trigger: DuckTrigger, instant_skip_a11y: bool) {
        self.trigger = trigger;
        let next_target = if self.enabled && trigger.is_active() {
            FULL_PERMILLE
        } else {
            0
        };
        if instant_skip_a11y || self.fade_ms == 0 {
            self.start_permille = next_target;
            self.target_permille = next_target;
            self.depth_permille = next_target;
            self.elapsed_ms = 0;
            return;
        }
        if next_target != self.target_permille {
            self.start_permille = self.depth_permille;
            self.target_permille = next_target;
            self.elapsed_ms = 0;
        }
    }

    /// Advances the duck envelope using pure integer linear interpolation.
    pub fn advance_ms(&mut self, delta_ms: u32, instant_skip_a11y: bool) {
        if instant_skip_a11y || self.fade_ms == 0 {
            self.depth_permille = self.target_permille;
            self.start_permille = self.target_permille;
            self.elapsed_ms = 0;
            return;
        }
        if self.depth_permille == self.target_permille {
            return;
        }
        self.elapsed_ms = self.elapsed_ms.saturating_add(delta_ms).min(self.fade_ms);
        let interpolated = lerp_i64(
            i64::from(self.start_permille),
            i64::from(self.target_permille),
            u64::from(self.elapsed_ms),
            u64::from(self.fade_ms),
        );
        self.depth_permille = interpolated.clamp(0, i64::from(FULL_PERMILLE)) as u16;
    }

    /// Snaps the duck envelope immediately to its target.
    pub fn snap_to_target(&mut self) {
        self.depth_permille = self.target_permille;
        self.start_permille = self.target_permille;
        self.elapsed_ms = 0;
    }
}

/// Encounter/narrative phase selecting the active stem crossfade snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ScenePhase {
    Exploration,
    Combat,
    BossPhase2,
    Victory,
}

impl ScenePhase {
    /// All scene phases in progression order.
    pub const ALL: [Self; 4] = [
        Self::Exploration,
        Self::Combat,
        Self::BossPhase2,
        Self::Victory,
    ];

    /// Stable machine key for hashing and reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Exploration => "exploration",
            Self::Combat => "combat",
            Self::BossPhase2 => "boss_phase_2",
            Self::Victory => "victory",
        }
    }

    /// Stem centi-dB delta snapshot associated with this phase.
    #[must_use]
    pub const fn snapshot_offset_cdb(self, channel: StemChannel) -> i32 {
        match (self, channel) {
            (_, StemChannel::Master) => 0,

            (Self::Exploration, StemChannel::Music) => -150,
            (Self::Exploration, StemChannel::Ambient) => 150,
            (Self::Exploration, StemChannel::Sfx) => 0,
            (Self::Exploration, StemChannel::Voice) => 0,
            (Self::Exploration, StemChannel::Narrator) => 0,
            (Self::Exploration, StemChannel::CardFoley) => 0,

            (Self::Combat, StemChannel::Music) => 200,
            (Self::Combat, StemChannel::Ambient) => -300,
            (Self::Combat, StemChannel::Sfx) => 100,
            (Self::Combat, StemChannel::Voice) => 0,
            (Self::Combat, StemChannel::Narrator) => -100,
            (Self::Combat, StemChannel::CardFoley) => 100,

            (Self::BossPhase2, StemChannel::Music) => 350,
            (Self::BossPhase2, StemChannel::Ambient) => -600,
            (Self::BossPhase2, StemChannel::Sfx) => 200,
            (Self::BossPhase2, StemChannel::Voice) => 0,
            (Self::BossPhase2, StemChannel::Narrator) => -150,
            (Self::BossPhase2, StemChannel::CardFoley) => 150,

            (Self::Victory, StemChannel::Music) => 100,
            (Self::Victory, StemChannel::Ambient) => -100,
            (Self::Victory, StemChannel::Sfx) => 0,
            (Self::Victory, StemChannel::Voice) => 0,
            (Self::Victory, StemChannel::Narrator) => 100,
            (Self::Victory, StemChannel::CardFoley) => -100,
        }
    }
}

/// Active scene-phase crossfade state using pure integer millisecond progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossfadeState {
    pub from: ScenePhase,
    pub to: ScenePhase,
    pub duration_ms: u32,
    pub elapsed_ms: u32,
}

impl Default for CrossfadeState {
    fn default() -> Self {
        Self {
            from: ScenePhase::Exploration,
            to: ScenePhase::Exploration,
            duration_ms: 0,
            elapsed_ms: 0,
        }
    }
}

impl CrossfadeState {
    /// Returns `true` when the crossfade has reached `to`.
    #[must_use]
    pub const fn is_complete(self) -> bool {
        self.duration_ms == 0
            || self.elapsed_ms >= self.duration_ms
            || matches!(
                (self.from, self.to),
                (ScenePhase::Exploration, ScenePhase::Exploration)
                    | (ScenePhase::Combat, ScenePhase::Combat)
                    | (ScenePhase::BossPhase2, ScenePhase::BossPhase2)
                    | (ScenePhase::Victory, ScenePhase::Victory)
            )
    }

    /// Progress in integer permille (`0..=1000`).
    #[must_use]
    pub const fn progress_permille(self) -> u16 {
        if self.duration_ms == 0 || self.elapsed_ms >= self.duration_ms {
            return FULL_PERMILLE;
        }
        let scaled = (self.elapsed_ms as u64) * (FULL_PERMILLE as u64);
        (scaled / (self.duration_ms as u64)) as u16
    }

    /// Interpolated centi-dB phase offset for `channel` at the current crossfade position.
    #[must_use]
    pub const fn offset_cdb_for(self, channel: StemChannel) -> i32 {
        let start = self.from.snapshot_offset_cdb(channel) as i64;
        let end = self.to.snapshot_offset_cdb(channel) as i64;
        if self.duration_ms == 0 || self.elapsed_ms >= self.duration_ms {
            return end as i32;
        }
        lerp_i64(start, end, self.elapsed_ms as u64, self.duration_ms as u64) as i32
    }

    /// Begins a crossfade toward `next_phase`, collapsing to `0 ms` when `instant_skip_a11y` is set.
    pub fn transition_to(
        &mut self,
        next_phase: ScenePhase,
        duration_ms: u32,
        instant_skip_a11y: bool,
    ) {
        if instant_skip_a11y || duration_ms == 0 {
            self.from = next_phase;
            self.to = next_phase;
            self.duration_ms = 0;
            self.elapsed_ms = 0;
            return;
        }
        self.from = self.to;
        self.to = next_phase;
        self.duration_ms = duration_ms;
        self.elapsed_ms = 0;
    }

    /// Advances the active crossfade by `delta_ms`, saturating at `duration_ms`.
    pub fn advance_ms(&mut self, delta_ms: u32) {
        if self.duration_ms == 0 {
            return;
        }
        self.elapsed_ms = self
            .elapsed_ms
            .saturating_add(delta_ms)
            .min(self.duration_ms);
        if self.elapsed_ms >= self.duration_ms {
            self.from = self.to;
            self.duration_ms = 0;
            self.elapsed_ms = 0;
        }
    }

    /// Immediately finishes the crossfade (`0 ms` remaining).
    pub fn snap_complete(&mut self) {
        self.from = self.to;
        self.duration_ms = 0;
        self.elapsed_ms = 0;
    }
}

/// Built-in mixer presets tailored for reading, streaming, late-night, and SFX play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MixerPreset {
    Balanced,
    StoryFocus,
    StreamSafe,
    LateNight,
    SfxOnly,
}

impl MixerPreset {
    /// All built-in presets in HUD selector order.
    pub const ALL: [Self; 5] = [
        Self::Balanced,
        Self::StoryFocus,
        Self::StreamSafe,
        Self::LateNight,
        Self::SfxOnly,
    ];

    /// Stable machine key.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Balanced => "balanced",
            Self::StoryFocus => "story_focus",
            Self::StreamSafe => "stream_safe",
            Self::LateNight => "late_night",
            Self::SfxOnly => "sfx_only",
        }
    }

    /// Human-readable preset label.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Balanced => "Balanced",
            Self::StoryFocus => "Story Focus",
            Self::StreamSafe => "Stream Safe",
            Self::LateNight => "Late Night",
            Self::SfxOnly => "SFX Only",
        }
    }
}

/// Pure integer linear interpolation between `start` and `end`.
#[must_use]
pub(crate) const fn lerp_i64(start: i64, end: i64, elapsed: u64, duration: u64) -> i64 {
    if duration == 0 || elapsed >= duration {
        return end;
    }
    let delta = (end as i128) - (start as i128);
    let scaled = delta.saturating_mul(elapsed as i128);
    let step = scaled / (duration as i128);
    let result = (start as i128) + step;
    if result > i64::MAX as i128 {
        i64::MAX
    } else if result < i64::MIN as i128 {
        i64::MIN
    } else {
        result as i64
    }
}
