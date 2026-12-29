//! SFX priority ducking mixer with deterministic attack/hold/release envelopes.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::AudioDirectorError;

/// Default attenuation applied to the `Music` bus during voice or mythic ETB cues.
pub const DEFAULT_DUCK_ATTENUATION_DB: f32 = -6.0;
/// Default attack time in milliseconds for voice-line ducking.
pub const DEFAULT_VOICE_ATTACK_MS: u32 = 40;
/// Default hold time in milliseconds after a voice line completes.
pub const DEFAULT_VOICE_HOLD_MS: u32 = 180;
/// Default release time in milliseconds after the voice hold expires.
pub const DEFAULT_VOICE_RELEASE_MS: u32 = 320;
/// Default attack time in milliseconds for mythic ETB cue ducking.
pub const DEFAULT_MYTHIC_ATTACK_MS: u32 = 25;
/// Default hold time in milliseconds after a mythic ETB cue completes.
pub const DEFAULT_MYTHIC_HOLD_MS: u32 = 250;
/// Default release time in milliseconds after the mythic ETB hold expires.
pub const DEFAULT_MYTHIC_RELEASE_MS: u32 = 400;
/// Maximum concurrent active cues retained in [`MixerState`].
pub const MAX_ACTIVE_CUES: usize = 256;

/// Logical mix buses routed into the master output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioBus {
    /// Final stereo master bus.
    Master,
    /// Adaptive soundtrack music bus.
    Music,
    /// Character dialogue and narration bus.
    Voice,
    /// High-priority mythic ETB and ultimate SFX bus.
    SfxMythic,
    /// Standard combat foley and hit SFX bus.
    SfxCombat,
    /// Interface click and hover SFX bus.
    Ui,
}

impl AudioBus {
    /// All logical mixer buses in canonical order.
    pub const ALL: [Self; 6] = [
        Self::Master,
        Self::Music,
        Self::Voice,
        Self::SfxMythic,
        Self::SfxCombat,
        Self::Ui,
    ];

    /// Snake-case identifier for this bus.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Master => "master",
            Self::Music => "music",
            Self::Voice => "voice",
            Self::SfxMythic => "sfx_mythic",
            Self::SfxCombat => "sfx_combat",
            Self::Ui => "ui",
        }
    }

    /// `true` for buses configured by default to duck `Music`.
    #[must_use]
    pub const fn is_ducking_source(self) -> bool {
        matches!(self, Self::Voice | Self::SfxMythic)
    }
}

/// Deterministic envelope rule ducking `target_bus` whenever `trigger_bus` has active cues.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DuckingRule {
    /// High-priority bus whose active cues engage ducking.
    pub trigger_bus: AudioBus,
    /// Lower-priority bus attenuated by this rule.
    pub target_bus: AudioBus,
    /// Full attenuation in decibels (must be finite and `<= 0.0`, e.g. `-6.0`).
    pub attenuation_db: f32,
    /// Ramp-down duration to full attenuation in milliseconds.
    pub attack_ms: u32,
    /// Hold duration after the last trigger cue ends before release begins.
    pub hold_ms: u32,
    /// Smooth recovery duration back to `0.0 dB` in milliseconds.
    pub release_ms: u32,
}

impl DuckingRule {
    /// Standard rule ducking `Music` by `-6.0 dB` during `Voice` playback.
    #[must_use]
    pub const fn voice_over_music() -> Self {
        Self {
            trigger_bus: AudioBus::Voice,
            target_bus: AudioBus::Music,
            attenuation_db: DEFAULT_DUCK_ATTENUATION_DB,
            attack_ms: DEFAULT_VOICE_ATTACK_MS,
            hold_ms: DEFAULT_VOICE_HOLD_MS,
            release_ms: DEFAULT_VOICE_RELEASE_MS,
        }
    }

    /// Standard rule ducking `Music` by `-6.0 dB` during `SfxMythic` ETB cues.
    #[must_use]
    pub const fn mythic_over_music() -> Self {
        Self {
            trigger_bus: AudioBus::SfxMythic,
            target_bus: AudioBus::Music,
            attenuation_db: DEFAULT_DUCK_ATTENUATION_DB,
            attack_ms: DEFAULT_MYTHIC_ATTACK_MS,
            hold_ms: DEFAULT_MYTHIC_HOLD_MS,
            release_ms: DEFAULT_MYTHIC_RELEASE_MS,
        }
    }

    /// Validates rule buses and attenuation range.
    pub fn validate(&self) -> Result<(), AudioDirectorError> {
        if self.trigger_bus == self.target_bus {
            return Err(AudioDirectorError::InvalidDuckingRule {
                reason: format!(
                    "trigger_bus and target_bus must differ ('{}')",
                    self.trigger_bus.as_str()
                ),
            });
        }
        if !self.attenuation_db.is_finite() || !(-144.0..=0.0).contains(&self.attenuation_db) {
            return Err(AudioDirectorError::InvalidDuckingRule {
                reason: format!(
                    "attenuation_db ({}) must be finite and within [-144.0, 0.0]",
                    self.attenuation_db
                ),
            });
        }
        Ok(())
    }
}

/// Currently active playback cue tracked on a mixer bus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveCue {
    /// Unique or logical cue identifier.
    pub cue_id: String,
    /// Bus carrying this cue.
    pub bus: AudioBus,
    /// Remaining playback time in milliseconds.
    pub remaining_ms: u32,
}

/// Current stage of a ducking envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvelopePhase {
    /// Inactive at `0.0 dB` attenuation.
    Idle,
    /// Ramping toward full attenuation.
    Attack,
    /// Holding full attenuation while trigger cues remain active.
    Sustain,
    /// Holding attenuation after trigger cues ended.
    Hold,
    /// Smoothly recovering toward `0.0 dB`.
    Release,
}

/// Per-rule runtime ducking envelope state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DuckingEnvelope {
    /// Associated rule definition.
    pub rule: DuckingRule,
    /// Normalized attenuation depth in `[0.0, 1.0]`.
    depth: f64,
    /// Remaining hold duration in milliseconds after trigger cues end.
    hold_remaining_ms: f64,
    /// Current envelope stage.
    phase: EnvelopePhase,
}

impl DuckingEnvelope {
    fn new(rule: DuckingRule) -> Self {
        Self {
            rule,
            depth: 0.0,
            hold_remaining_ms: 0.0,
            phase: EnvelopePhase::Idle,
        }
    }

    /// Normalized depth in `[0.0, 1.0]`.
    #[must_use]
    pub const fn depth(&self) -> f64 {
        self.depth
    }

    /// Current envelope stage.
    #[must_use]
    pub const fn phase(&self) -> EnvelopePhase {
        self.phase
    }

    /// Current attenuation emitted by this envelope in decibels (`<= 0.0`).
    #[must_use]
    pub fn current_attenuation_db(&self) -> f32 {
        let out = self.depth * f64::from(self.rule.attenuation_db);
        if out.is_finite() {
            (out as f32).min(0.0)
        } else {
            0.0
        }
    }

    fn advance(&mut self, active: bool, dt_ms: u32) {
        if dt_ms == 0 {
            return;
        }
        let rem = f64::from(dt_ms);
        if active {
            self.hold_remaining_ms = f64::from(self.rule.hold_ms);
            if self.rule.attack_ms == 0 || self.depth >= 1.0 {
                self.depth = 1.0;
                self.phase = EnvelopePhase::Sustain;
            } else {
                let delta = rem / f64::from(self.rule.attack_ms);
                self.depth = (self.depth + delta).min(1.0);
                self.phase = if self.depth >= 1.0 {
                    EnvelopePhase::Sustain
                } else {
                    EnvelopePhase::Attack
                };
            }
            return;
        }

        if self.depth <= 0.0 {
            self.depth = 0.0;
            self.hold_remaining_ms = 0.0;
            self.phase = EnvelopePhase::Idle;
            return;
        }

        let hold_used = rem.min(self.hold_remaining_ms);
        self.hold_remaining_ms = (self.hold_remaining_ms - hold_used).max(0.0);
        let release_dt = rem - hold_used;

        if release_dt <= 0.0 {
            self.phase = EnvelopePhase::Hold;
            return;
        }

        if self.rule.release_ms == 0 {
            self.depth = 0.0;
            self.phase = EnvelopePhase::Idle;
        } else {
            let delta = release_dt / f64::from(self.rule.release_ms);
            self.depth = (self.depth - delta).max(0.0);
            self.phase = if self.depth <= 0.0 {
                EnvelopePhase::Idle
            } else {
                EnvelopePhase::Release
            };
        }
    }
}

/// Deterministic mixer state tracking active cues, bus trims, and priority ducking envelopes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MixerState {
    bus_base_gain_db: BTreeMap<AudioBus, f32>,
    active_cues: Vec<ActiveCue>,
    envelopes: Vec<DuckingEnvelope>,
    elapsed_ms: u64,
}

impl Default for MixerState {
    fn default() -> Self {
        Self::new()
    }
}

impl MixerState {
    /// Creates a mixer with all buses at `0.0 dB` and default `-6.0 dB` ducking rules
    /// for `Voice` and `SfxMythic` over `Music`.
    #[must_use]
    pub fn new() -> Self {
        let bus_base_gain_db = AudioBus::ALL
            .into_iter()
            .map(|bus| (bus, 0.0_f32))
            .collect();
        let envelopes = vec![
            DuckingEnvelope::new(DuckingRule::voice_over_music()),
            DuckingEnvelope::new(DuckingRule::mythic_over_music()),
        ];
        Self {
            bus_base_gain_db,
            active_cues: Vec::new(),
            envelopes,
            elapsed_ms: 0,
        }
    }

    /// Creates a mixer with validated custom ducking rules.
    pub fn with_rules(rules: Vec<DuckingRule>) -> Result<Self, AudioDirectorError> {
        let mut envelopes = Vec::with_capacity(rules.len());
        for rule in rules {
            rule.validate()?;
            envelopes.push(DuckingEnvelope::new(rule));
        }
        let bus_base_gain_db = AudioBus::ALL
            .into_iter()
            .map(|bus| (bus, 0.0_f32))
            .collect();
        Ok(Self {
            bus_base_gain_db,
            active_cues: Vec::new(),
            envelopes,
            elapsed_ms: 0,
        })
    }

    /// Sets the static base gain trim (in dB) for a bus.
    pub fn set_bus_gain_db(
        &mut self,
        bus: AudioBus,
        gain_db: f32,
    ) -> Result<(), AudioDirectorError> {
        if !gain_db.is_finite() || !(-144.0..=24.0).contains(&gain_db) {
            return Err(AudioDirectorError::InvalidGain {
                gain_db: format!("{gain_db}"),
            });
        }
        self.bus_base_gain_db.insert(bus, gain_db);
        Ok(())
    }

    /// Returns the static base gain trim (in dB) for a bus.
    #[must_use]
    pub fn bus_base_gain_db(&self, bus: AudioBus) -> f32 {
        self.bus_base_gain_db.get(&bus).copied().unwrap_or(0.0)
    }

    /// Total mixer simulation time elapsed in milliseconds.
    #[must_use]
    pub const fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms
    }

    /// Read-only view of all active cues across buses.
    #[must_use]
    pub fn active_cues(&self) -> &[ActiveCue] {
        &self.active_cues
    }

    /// Count of active cues currently playing on `bus`.
    #[must_use]
    pub fn active_cues_on(&self, bus: AudioBus) -> usize {
        self.active_cues.iter().filter(|cue| cue.bus == bus).count()
    }

    /// Total count of active cues across all buses.
    #[must_use]
    pub fn total_active_cues(&self) -> usize {
        self.active_cues.len()
    }

    /// Read-only view of runtime ducking envelopes.
    #[must_use]
    pub fn envelopes(&self) -> &[DuckingEnvelope] {
        &self.envelopes
    }

    /// Registers an active cue on `bus` for `duration_ms` milliseconds.
    /// Zero-duration cues are ignored. When [`MAX_ACTIVE_CUES`] is reached,
    /// the oldest cue is evicted to keep memory strictly bounded.
    pub fn trigger_cue(&mut self, bus: AudioBus, cue_id: impl Into<String>, duration_ms: u32) {
        if duration_ms == 0 {
            return;
        }
        if self.active_cues.len() >= MAX_ACTIVE_CUES {
            let overflow = self.active_cues.len() - MAX_ACTIVE_CUES + 1;
            let _ = self.active_cues.drain(0..overflow);
        }
        self.active_cues.push(ActiveCue {
            cue_id: cue_id.into(),
            bus,
            remaining_ms: duration_ms,
        });
    }

    /// Stops all active cues matching `cue_id`. Returns `true` if any cue was removed.
    pub fn stop_cue(&mut self, cue_id: &str) -> bool {
        let before = self.active_cues.len();
        self.active_cues.retain(|cue| cue.cue_id != cue_id);
        self.active_cues.len() != before
    }

    /// Removes all active cues from `bus`.
    pub fn clear_bus(&mut self, bus: AudioBus) {
        self.active_cues.retain(|cue| cue.bus != bus);
    }

    /// Advances cue lifetimes and ducking envelopes deterministically by `dt_ms` milliseconds.
    ///
    /// Sub-steps automatically at exact cue-expiry boundaries so large steps match
    /// fine-grained stepping.
    pub fn step_ms(&mut self, dt_ms: u32) {
        let mut remaining = dt_ms;
        while remaining > 0 {
            let next_expiry = self
                .active_cues
                .iter()
                .map(|cue| cue.remaining_ms)
                .min()
                .unwrap_or(remaining);
            let step = remaining.min(next_expiry.max(1));

            for envelope in &mut self.envelopes {
                let trigger_active = self
                    .active_cues
                    .iter()
                    .any(|cue| cue.bus == envelope.rule.trigger_bus);
                envelope.advance(trigger_active, step);
            }

            for cue in &mut self.active_cues {
                cue.remaining_ms = cue.remaining_ms.saturating_sub(step);
            }
            self.active_cues.retain(|cue| cue.remaining_ms > 0);
            self.elapsed_ms = self.elapsed_ms.saturating_add(u64::from(step));
            remaining -= step;
        }
    }

    /// Computes effective gain (in dB) for any bus, applying the strongest active ducking
    /// attenuation targeting that bus (avoiding double-ducking when multiple triggers overlap).
    /// Always returns a finite value clamped to `[-144.0, 24.0]` dB.
    #[must_use]
    pub fn effective_bus_gain_db(&self, bus: AudioBus) -> f32 {
        let raw_base = self.bus_base_gain_db(bus);
        let base_db = if raw_base.is_finite() {
            raw_base.clamp(-144.0, 24.0)
        } else {
            0.0
        };
        let strongest_duck_db = self
            .envelopes
            .iter()
            .filter(|env| env.rule.target_bus == bus)
            .map(DuckingEnvelope::current_attenuation_db)
            .fold(0.0_f32, f32::min);
        (base_db + strongest_duck_db).clamp(-144.0, 24.0)
    }

    /// Effective gain of the `Music` bus in decibels (e.g. `-6.0` during active ducking).
    #[must_use]
    pub fn effective_music_gain_db(&self) -> f32 {
        self.effective_bus_gain_db(AudioBus::Music)
    }

    /// Effective gain of the `Music` bus as a linear amplitude multiplier.
    #[must_use]
    pub fn effective_music_gain_linear(&self) -> f32 {
        db_to_linear(self.effective_music_gain_db())
    }
}

/// Converts a decibel gain value to a linear amplitude ratio, returning `0.0`
/// for `NaN`, `-Inf`, or overflowing results.
#[must_use]
pub fn db_to_linear(db: f32) -> f32 {
    if !db.is_finite() {
        return 0.0;
    }
    let ratio = 10_f32.powf(db / 20.0);
    if ratio.is_finite() && ratio >= 0.0 {
        ratio
    } else {
        0.0
    }
}
