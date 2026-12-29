//! Core deterministic pure-integer tabletop audio, OST crossfade, ducking, and haptics director.

use serde::{Deserialize, Serialize};

use crate::error::AudioHapticsError;
use crate::governor::{VoiceCapGovernor, VoiceRequest};
use crate::haptics::compute_haptic_pulse;
use crate::types::{
    AccessibilityConfig, BPS_SCALE, DirectorConfig, DirectorSnapshot, DuckEnvelopeState,
    DuckReason, EventDispatchReport, FNV1A_OFFSET_BASIS, OstCrossfadeState, TabletopAudioEvent,
    ThrottleReason, VoiceOutcome, VoiceState, fnv1a_extend,
};

/// Maximum accepted JSON byte length for [`TabletopAudioHapticsDirector::from_json`].
pub const MAX_DIRECTOR_JSON_BYTES: usize = 1024 * 1024;

/// Validates a [`DirectorConfig`] for integer bounds and non-zero invariants.
pub fn validate_config(config: &DirectorConfig) -> Result<(), AudioHapticsError> {
    if config.max_simultaneous_voices == 0 {
        return Err(AudioHapticsError::ZeroMaxVoices);
    }
    if config.ost_crossfade_ms == 0 {
        return Err(AudioHapticsError::InvalidCrossfadeDuration {
            duration_ms: config.ost_crossfade_ms,
        });
    }
    validate_bps("commander_duck_bps", config.commander_duck_bps)?;
    validate_bps("boss_transition_duck_bps", config.boss_transition_duck_bps)?;
    validate_bps("siren_duck_bps", config.siren_duck_bps)?;
    validate_bps("board_wipe_duck_bps", config.board_wipe_duck_bps)?;
    validate_accessibility(&config.accessibility)?;
    Ok(())
}

fn validate_accessibility(a: &AccessibilityConfig) -> Result<(), AudioHapticsError> {
    validate_bps("haptic_intensity_bps", a.haptic_intensity_bps)?;
    validate_bps("master_volume_bps", a.master_volume_bps)?;
    Ok(())
}

fn validate_bps(field: &'static str, value: u16) -> Result<(), AudioHapticsError> {
    if value > BPS_SCALE {
        return Err(AudioHapticsError::InvalidBasisPoints { field, value });
    }
    Ok(())
}

fn scale_bps(value: u16, factor_bps: u16) -> u16 {
    let scaled = (u32::from(value) * u32::from(factor_bps)) / u32::from(BPS_SCALE);
    u16::try_from(scaled.min(u32::from(BPS_SCALE))).unwrap_or(BPS_SCALE)
}

/// Deterministic tabletop audio, WUBRG mana-chime, HOYO-MiX OST crossfade,
/// voice-cap governor, BGM ducking, and combat haptics director.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabletopAudioHapticsDirector {
    config: DirectorConfig,
    now_ms: u64,
    governor: VoiceCapGovernor,
    duck: DuckEnvelopeState,
    current_ost_stem: Option<String>,
    ost_crossfade: Option<OstCrossfadeState>,
    total_events_received: u64,
    total_haptics_emitted: u64,
    min_bgm_duck_bps: u16,
    rolling_digest: u64,
}

impl Default for TabletopAudioHapticsDirector {
    fn default() -> Self {
        Self {
            config: DirectorConfig::default(),
            now_ms: 0,
            governor: VoiceCapGovernor::new(DirectorConfig::default().max_simultaneous_voices),
            duck: DuckEnvelopeState::default(),
            current_ost_stem: None,
            ost_crossfade: None,
            total_events_received: 0,
            total_haptics_emitted: 0,
            min_bgm_duck_bps: BPS_SCALE,
            rolling_digest: FNV1A_OFFSET_BASIS,
        }
    }
}

impl TabletopAudioHapticsDirector {
    /// Constructs a validated director with the provided configuration.
    pub fn new(config: DirectorConfig) -> Result<Self, AudioHapticsError> {
        validate_config(&config)?;
        let max_voices = config.max_simultaneous_voices;
        Ok(Self {
            config,
            now_ms: 0,
            governor: VoiceCapGovernor::new(max_voices),
            duck: DuckEnvelopeState::default(),
            current_ost_stem: None,
            ost_crossfade: None,
            total_events_received: 0,
            total_haptics_emitted: 0,
            min_bgm_duck_bps: BPS_SCALE,
            rolling_digest: FNV1A_OFFSET_BASIS,
        })
    }

    /// Updates accessibility toggles (mute, reduced haptics, volume/intensity scaling).
    pub fn set_accessibility(
        &mut self,
        accessibility: AccessibilityConfig,
    ) -> Result<(), AudioHapticsError> {
        validate_accessibility(&accessibility)?;
        self.config.accessibility = accessibility;
        Ok(())
    }

    /// Convenience setter for the global mute toggle.
    pub fn set_muted(&mut self, muted: bool) {
        self.config.accessibility.muted = muted;
    }

    /// Convenience setter for the reduced-haptics accessibility toggle.
    pub fn set_reduced_haptics(&mut self, reduced_haptics: bool) {
        self.config.accessibility.reduced_haptics = reduced_haptics;
    }

    /// Returns a reference to the active configuration.
    #[must_use]
    pub fn config(&self) -> &DirectorConfig {
        &self.config
    }

    /// Returns the current monotonic timestamp in milliseconds.
    #[must_use]
    pub fn now_ms(&self) -> u64 {
        self.now_ms
    }

    /// Returns the slice of currently active voices.
    #[must_use]
    pub fn active_voices(&self) -> &[VoiceState] {
        &self.governor.active_voices
    }

    /// Returns the current BGM ducking multiplier (`0..=10_000` bps).
    #[must_use]
    pub fn bgm_duck_bps(&self) -> u16 {
        self.duck.current_bgm_gain_bps
    }

    /// Returns the current active OST stem name, if any.
    #[must_use]
    pub fn active_ost_stem(&self) -> Option<&str> {
        self.current_ost_stem.as_deref()
    }

    /// Returns the live OST crossfade state, if a transition is underway or completed.
    #[must_use]
    pub fn ost_crossfade(&self) -> Option<&OstCrossfadeState> {
        self.ost_crossfade.as_ref()
    }

    /// Returns the lowest BGM duck level observed over this director's lifetime.
    #[must_use]
    pub fn min_bgm_duck_bps(&self) -> u16 {
        self.min_bgm_duck_bps
    }

    /// Advances the deterministic clock to `timestamp_ms`, expiring finished voices,
    /// stepping BGM ducking attack/release, and updating HOYO-MiX OST crossfade progress.
    pub fn advance_to(&mut self, timestamp_ms: u64) -> Result<(), AudioHapticsError> {
        if timestamp_ms < self.now_ms {
            return Err(AudioHapticsError::TimeRegression {
                current_ms: self.now_ms,
                requested_ms: timestamp_ms,
            });
        }
        let dt_ms = timestamp_ms - self.now_ms;
        self.now_ms = timestamp_ms;

        self.governor.expire_finished(timestamp_ms);
        self.step_duck_envelope(dt_ms, timestamp_ms);
        self.step_ost_crossfade(timestamp_ms);
        Ok(())
    }

    /// Routes a tabletop audio event through voice-cap governance, crescendo coalescing,
    /// BGM ducking, OST crossfade triggering, and haptic envelope generation.
    pub fn trigger(
        &mut self,
        timestamp_ms: u64,
        event: &TabletopAudioEvent,
    ) -> Result<EventDispatchReport, AudioHapticsError> {
        self.advance_to(timestamp_ms)?;
        self.total_events_received = self.total_events_received.saturating_add(1);

        let kind = event.kind();
        let priority = event.priority();
        let (base_midi_note, base_freq_millihz, cue_tag) = event.pitch_and_cue();

        // Update OST crossfade state on boss phase transitions regardless of mute state
        // so visual/state timelines remain synchronized.
        if let TabletopAudioEvent::BossPhaseTransition {
            boss_id,
            phase_index,
            ost_stem,
        } = event
        {
            let from_stem = self.current_ost_stem.clone();
            self.current_ost_stem = Some(ost_stem.clone());
            self.ost_crossfade = Some(OstCrossfadeState {
                from_stem,
                to_stem: ost_stem.clone(),
                boss_id: boss_id.clone(),
                phase_index: *phase_index,
                started_ms: timestamp_ms,
                duration_ms: self.config.ost_crossfade_ms,
                progress_bps: 0,
                from_gain_bps: self.duck.current_bgm_gain_bps,
                to_gain_bps: 0,
            });
        }

        // Apply automatic BGM ducking for critical voice/stinger moments.
        self.maybe_trigger_duck(timestamp_ms, event);

        // Compute haptic pulse respecting mute, intensity, and reduced_haptics toggles.
        let haptic = compute_haptic_pulse(event, &self.config.accessibility);
        if haptic.is_some() {
            self.total_haptics_emitted = self.total_haptics_emitted.saturating_add(1);
        }

        let outcome = if self.config.accessibility.muted {
            self.governor.total_throttled = self.governor.total_throttled.saturating_add(1);
            VoiceOutcome::Throttled {
                reason: ThrottleReason::Muted,
            }
        } else {
            let coalesce_window_ms = self
                .config
                .coalesce_window_override_ms
                .unwrap_or_else(|| kind.default_coalesce_window_ms());
            let scaled_gain = scale_bps(
                event.base_gain_bps(),
                self.config.accessibility.master_volume_bps,
            );
            self.governor.schedule(VoiceRequest {
                now_ms: timestamp_ms,
                kind,
                priority,
                coalesce_window_ms,
                max_crescendo_semitones: self.config.max_crescendo_semitones,
                duration_ms: kind.base_duration_ms(),
                base_midi_note,
                base_freq_millihz,
                gain_bps: scaled_gain,
                cue_tag: &cue_tag,
            })
        };

        let active_voices = self.governor.active_voices.len();
        self.record_digest(
            timestamp_ms,
            event,
            &outcome,
            haptic.as_ref(),
            active_voices,
        );

        Ok(EventDispatchReport {
            timestamp_ms,
            kind,
            priority,
            outcome,
            haptic,
            bgm_duck_bps: self.duck.current_bgm_gain_bps,
            active_voices,
            cue_tag,
        })
    }

    /// Returns a deterministic FNV-1a 64-bit digest covering the full event history and state.
    #[must_use]
    pub fn digest_fnv1a64(&self) -> u64 {
        let mut h = self.rolling_digest;
        let put_u64 = |state: &mut u64, v: u64| {
            *state = fnv1a_extend(*state, &v.to_le_bytes());
        };
        let put_str = |state: &mut u64, s: &str| {
            *state = fnv1a_extend(*state, &(s.len() as u64).to_le_bytes());
            *state = fnv1a_extend(*state, s.as_bytes());
        };
        put_u64(&mut h, self.now_ms);
        put_u64(&mut h, self.governor.active_voices.len() as u64);
        put_u64(&mut h, u64::from(self.duck.current_bgm_gain_bps));
        put_u64(&mut h, self.total_events_received);
        put_u64(&mut h, self.governor.total_played);
        put_u64(&mut h, self.governor.total_coalesced);
        put_u64(&mut h, self.governor.total_preempted);
        put_u64(&mut h, self.governor.total_throttled);
        if let Some(stem) = &self.current_ost_stem {
            put_str(&mut h, stem);
        }
        h
    }

    /// Builds an immutable snapshot of the director state.
    #[must_use]
    pub fn snapshot(&self) -> DirectorSnapshot {
        DirectorSnapshot {
            now_ms: self.now_ms,
            active_voices: self.governor.active_voices.clone(),
            max_simultaneous_voices: self.governor.max_simultaneous_voices,
            peak_active_voices: self.governor.peak_active_voices,
            total_events_received: self.total_events_received,
            total_played: self.governor.total_played,
            total_coalesced: self.governor.total_coalesced,
            total_preempted: self.governor.total_preempted,
            total_throttled: self.governor.total_throttled,
            total_haptics_emitted: self.total_haptics_emitted,
            bgm_duck_bps: self.duck.current_bgm_gain_bps,
            active_ost_stem: self.current_ost_stem.clone(),
            ost_crossfade: self.ost_crossfade.clone(),
            digest_fnv1a64: self.digest_fnv1a64(),
        }
    }

    /// Serializes the entire director state to JSON.
    pub fn to_json(&self) -> Result<String, AudioHapticsError> {
        serde_json::to_string(self).map_err(|err| AudioHapticsError::Serialization(err.to_string()))
    }

    /// Restores and validates director state from JSON.
    pub fn from_json(json: &str) -> Result<Self, AudioHapticsError> {
        if json.len() > MAX_DIRECTOR_JSON_BYTES {
            return Err(AudioHapticsError::Serialization(format!(
                "director JSON size {} exceeds maximum {MAX_DIRECTOR_JSON_BYTES} bytes",
                json.len()
            )));
        }
        let director: Self = serde_json::from_str(json)
            .map_err(|err| AudioHapticsError::Serialization(err.to_string()))?;
        validate_config(&director.config)?;
        if director.governor.max_simultaneous_voices != director.config.max_simultaneous_voices {
            return Err(AudioHapticsError::Serialization(format!(
                "governor voice cap {} does not match config {}",
                director.governor.max_simultaneous_voices, director.config.max_simultaneous_voices
            )));
        }
        if director.governor.active_voices.len() > director.config.max_simultaneous_voices {
            return Err(AudioHapticsError::Serialization(format!(
                "active voice count {} exceeds cap {}",
                director.governor.active_voices.len(),
                director.config.max_simultaneous_voices
            )));
        }
        Ok(director)
    }

    fn maybe_trigger_duck(&mut self, timestamp_ms: u64, event: &TabletopAudioEvent) {
        let spec = match event {
            TabletopAudioEvent::CommanderSummonFanfare { .. } => Some((
                DuckReason::CommanderFanfare,
                self.config.commander_duck_bps,
                1_800u64,
            )),
            TabletopAudioEvent::BossPhaseTransition { .. } => Some((
                DuckReason::BossPhaseTransition,
                self.config.boss_transition_duck_bps,
                2_200u64,
            )),
            TabletopAudioEvent::RaccoonBetrayalSiren => Some((
                DuckReason::BetrayalSiren,
                self.config.siren_duck_bps,
                1_600u64,
            )),
            TabletopAudioEvent::BoardWipeShockwave => Some((
                DuckReason::BoardWipe,
                self.config.board_wipe_duck_bps,
                1_400u64,
            )),
            TabletopAudioEvent::VictoryFanfare => Some((
                DuckReason::Victory,
                self.config.commander_duck_bps,
                3_000u64,
            )),
            TabletopAudioEvent::DefeatStinger => Some((
                DuckReason::Defeat,
                self.config.boss_transition_duck_bps,
                2_600u64,
            )),
            _ => None,
        };

        if let Some((reason, target_bps, hold_ms)) = spec {
            self.duck.target_bgm_gain_bps = self.duck.target_bgm_gain_bps.min(target_bps);
            self.duck.active_reason = Some(reason);
            self.duck.hold_until_ms = self
                .duck
                .hold_until_ms
                .max(timestamp_ms.saturating_add(hold_ms));
            // Immediate attack kick on critical events if attack_ms == 0.
            if self.config.duck_attack_ms == 0 {
                self.duck.current_bgm_gain_bps = self.duck.target_bgm_gain_bps;
            }
            self.min_bgm_duck_bps = self.min_bgm_duck_bps.min(self.duck.current_bgm_gain_bps);
        }
    }

    fn step_duck_envelope(&mut self, dt_ms: u64, now_ms: u64) {
        let prev_ms = now_ms.saturating_sub(dt_ms);

        // Split the step across `hold_until_ms` so duck attack/release is frame-rate independent.
        if self.duck.active_reason.is_some() && now_ms >= self.duck.hold_until_ms {
            let hold_dt = self.duck.hold_until_ms.saturating_sub(prev_ms);
            if hold_dt > 0 {
                self.apply_duck_ramp(hold_dt);
            }
            self.duck.target_bgm_gain_bps = BPS_SCALE;
            self.duck.active_reason = None;
            let release_dt = now_ms.saturating_sub(self.duck.hold_until_ms.max(prev_ms));
            if release_dt > 0 {
                self.apply_duck_ramp(release_dt);
            }
        } else {
            self.apply_duck_ramp(dt_ms);
        }
    }

    fn apply_duck_ramp(&mut self, dt_ms: u64) {
        let current = self.duck.current_bgm_gain_bps;
        let target = self.duck.target_bgm_gain_bps;
        if current == target || dt_ms == 0 {
            return;
        }

        if target < current {
            let attack = u64::from(self.config.duck_attack_ms.max(1));
            let step = (u64::from(BPS_SCALE).saturating_mul(dt_ms)) / attack;
            let next = u64::from(current).saturating_sub(step.max(1));
            self.duck.current_bgm_gain_bps =
                u16::try_from(next.max(u64::from(target))).unwrap_or(target);
        } else {
            let release = u64::from(self.config.duck_release_ms.max(1));
            let step = (u64::from(BPS_SCALE).saturating_mul(dt_ms)) / release;
            let next = u64::from(current).saturating_add(step.max(1));
            self.duck.current_bgm_gain_bps =
                u16::try_from(next.min(u64::from(target))).unwrap_or(target);
        }
        self.min_bgm_duck_bps = self.min_bgm_duck_bps.min(self.duck.current_bgm_gain_bps);
    }

    fn step_ost_crossfade(&mut self, now_ms: u64) {
        let duck_bps = self.duck.current_bgm_gain_bps;
        if let Some(cf) = self.ost_crossfade.as_mut() {
            let elapsed = now_ms.saturating_sub(cf.started_ms);
            let dur = u64::from(cf.duration_ms.max(1));
            let progress = if elapsed >= dur {
                BPS_SCALE
            } else {
                u16::try_from((elapsed.saturating_mul(u64::from(BPS_SCALE))) / dur)
                    .unwrap_or(BPS_SCALE)
            };
            cf.progress_bps = progress;
            let inv = BPS_SCALE.saturating_sub(progress);
            cf.from_gain_bps = scale_bps(inv, duck_bps);
            cf.to_gain_bps = scale_bps(progress, duck_bps);
        }
    }

    fn record_digest(
        &mut self,
        timestamp_ms: u64,
        event: &TabletopAudioEvent,
        outcome: &VoiceOutcome,
        haptic: Option<&crate::types::HapticPulse>,
        active_voices: usize,
    ) {
        let mut h = self.rolling_digest;
        let put_u64 = |state: &mut u64, v: u64| {
            *state = fnv1a_extend(*state, &v.to_le_bytes());
        };
        let put_str = |state: &mut u64, s: &str| {
            *state = fnv1a_extend(*state, &(s.len() as u64).to_le_bytes());
            *state = fnv1a_extend(*state, s.as_bytes());
        };
        put_u64(&mut h, timestamp_ms);
        put_u64(&mut h, event.kind().tag());
        put_u64(&mut h, event.priority() as u64);
        let (_, hz, cue) = event.pitch_and_cue();
        put_u64(&mut h, u64::from(hz));
        put_str(&mut h, &cue);
        match outcome {
            VoiceOutcome::Played {
                voice_id,
                preempted_voice_id,
            } => {
                put_u64(&mut h, 1);
                put_u64(&mut h, *voice_id);
                put_u64(&mut h, preempted_voice_id.unwrap_or(0));
            }
            VoiceOutcome::Coalesced {
                voice_id,
                coalesce_count,
                crescendo_semitones,
            } => {
                put_u64(&mut h, 2);
                put_u64(&mut h, *voice_id);
                put_u64(&mut h, u64::from(*coalesce_count));
                put_u64(&mut h, u64::from(*crescendo_semitones));
            }
            VoiceOutcome::Throttled { reason } => {
                put_u64(&mut h, 3);
                put_u64(
                    &mut h,
                    match reason {
                        ThrottleReason::VoiceCapReached => 1,
                        ThrottleReason::Muted => 2,
                    },
                );
            }
        }
        if let Some(p) = haptic {
            put_u64(&mut h, u64::from(p.low_freq_bps));
            put_u64(&mut h, u64::from(p.high_freq_bps));
            put_u64(&mut h, u64::from(p.duration_ms));
        }
        put_u64(&mut h, active_voices as u64);
        self.rolling_digest = h;
    }
}
