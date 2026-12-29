//! Deterministic `VoiceEmoteDirector` scheduler with anti-spam ducking,
//! per-speaker cooldowns, global minimum gap, priority preemption, commercial gating,
//! JSON snapshot round-tripping, and FNV-1a 64-bit state digesting.

use std::collections::BTreeMap;

use ef_stage3d_core::DistributionProfile;

use crate::catalog::canonical_voice_cues;
use crate::error::VoiceDirectorError;
use crate::types::SplitMixNextIndexExt;
use crate::types::{
    ActiveCueState, BPS_SCALE, CuePriority, DirectorCounters, DirectorSnapshot, DispatchDecision,
    DuckEnvelopeState, FNV1A_OFFSET_BASIS, SplitMix64, SuppressionReason, VoiceCueDescriptor,
    VoiceDirectorConfig, VoiceEventKind, fnv1a_extend, validate_omnivoice_tags,
};

/// Maximum serialized JSON payload accepted by offline decode helpers (1 MiB).
pub const MAX_DIRECTOR_JSON_BYTES: usize = 1024 * 1024;

/// Validates a [`VoiceDirectorConfig`] before constructing or restoring a director.
pub fn validate_config(config: &VoiceDirectorConfig) -> Result<(), VoiceDirectorError> {
    if config.max_history_len == 0 {
        return Err(VoiceDirectorError::InvalidConfig {
            reason: "max_history_len must be at least 1".to_owned(),
        });
    }
    if config.global_min_gap_ms > 60_000 {
        return Err(VoiceDirectorError::InvalidConfig {
            reason: "global_min_gap_ms must not exceed 60_000".to_owned(),
        });
    }
    if config.min_speaker_cooldown_ms > 120_000 {
        return Err(VoiceDirectorError::InvalidConfig {
            reason: "min_speaker_cooldown_ms must not exceed 120_000".to_owned(),
        });
    }
    Ok(())
}

/// Validates a cue catalog's identifiers, tags, and durations.
pub fn validate_cue_catalog(cues: &[VoiceCueDescriptor]) -> Result<(), VoiceDirectorError> {
    if cues.is_empty() {
        return Err(VoiceDirectorError::InvalidConfig {
            reason: "cue catalog must not be empty".to_owned(),
        });
    }
    for cue in cues {
        if cue.cue_id.trim().is_empty() {
            return Err(VoiceDirectorError::InvalidCue {
                cue_id: cue.cue_id.clone(),
                reason: "cue_id must not be empty".to_owned(),
            });
        }
        if cue.speaker_id.trim().is_empty() {
            return Err(VoiceDirectorError::InvalidCue {
                cue_id: cue.cue_id.clone(),
                reason: "speaker_id must not be empty".to_owned(),
            });
        }
        if cue.fallback_voice_id.trim().is_empty() {
            return Err(VoiceDirectorError::InvalidCue {
                cue_id: cue.cue_id.clone(),
                reason: "fallback_voice_id must not be empty".to_owned(),
            });
        }
        if cue.estimated_duration_ms == 0 {
            return Err(VoiceDirectorError::InvalidCue {
                cue_id: cue.cue_id.clone(),
                reason: "estimated_duration_ms must be > 0".to_owned(),
            });
        }
        if let Err(err) = validate_omnivoice_tags(&cue.omnivoice_tags) {
            return Err(VoiceDirectorError::InvalidCue {
                cue_id: cue.cue_id.clone(),
                reason: err,
            });
        }
    }
    Ok(())
}

/// Deterministic tabletop voice-line and frame-narrator quip director.
#[derive(Debug, Clone)]
pub struct VoiceEmoteDirector {
    config: VoiceDirectorConfig,
    catalog: Vec<VoiceCueDescriptor>,
    rng: SplitMix64,
    last_time_ms: u64,
    last_global_played_ms: Option<u64>,
    last_global_priority: Option<CuePriority>,
    active_cue: Option<ActiveCueState>,
    speaker_cooldown_until_ms: BTreeMap<String, u64>,
    last_cue_by_event: BTreeMap<VoiceEventKind, String>,
    duck_state: DuckEnvelopeState,
    counters: DirectorCounters,
    history: Vec<DispatchDecision>,
}

impl VoiceEmoteDirector {
    /// Creates a director loaded with the canonical HSR + Aeon Aha cue bank.
    pub fn new(config: VoiceDirectorConfig) -> Result<Self, VoiceDirectorError> {
        Self::with_catalog(config, canonical_voice_cues())
    }

    /// Creates a director with a custom validated cue catalog.
    pub fn with_catalog(
        config: VoiceDirectorConfig,
        catalog: Vec<VoiceCueDescriptor>,
    ) -> Result<Self, VoiceDirectorError> {
        validate_config(&config)?;
        validate_cue_catalog(&catalog)?;
        let rng = SplitMix64::new(config.seed);
        Ok(Self {
            config,
            catalog,
            rng,
            last_time_ms: 0,
            last_global_played_ms: None,
            last_global_priority: None,
            active_cue: None,
            speaker_cooldown_until_ms: BTreeMap::new(),
            last_cue_by_event: BTreeMap::new(),
            duck_state: DuckEnvelopeState::default(),
            counters: DirectorCounters::default(),
            history: Vec::new(),
        })
    }

    /// Returns the active director configuration.
    #[must_use]
    pub fn config(&self) -> &VoiceDirectorConfig {
        &self.config
    }

    /// Updates the active distribution profile (`NonCommercial` or `Commercial`).
    pub fn set_distribution_profile(&mut self, profile: DistributionProfile) {
        self.config.distribution_profile = profile;
    }

    /// Returns the registered cue catalog slice.
    #[must_use]
    pub fn catalog(&self) -> &[VoiceCueDescriptor] {
        &self.catalog
    }

    /// Returns the current background-music ducking envelope state.
    #[must_use]
    pub const fn duck_state(&self) -> DuckEnvelopeState {
        self.duck_state
    }

    /// Returns the currently active playing cue, if any.
    #[must_use]
    pub const fn active_cue(&self) -> Option<&ActiveCueState> {
        self.active_cue.as_ref()
    }

    /// Returns cumulative dispatch telemetry counters.
    #[must_use]
    pub const fn counters(&self) -> &DirectorCounters {
        &self.counters
    }

    /// Returns the bounded dispatch decision history.
    #[must_use]
    pub fn history(&self) -> &[DispatchDecision] {
        &self.history
    }

    /// Resolves every cue in the catalog for a target [`DistributionProfile`].
    ///
    /// Commercial profiles fail closed on non-commercial cloned lines and emit
    /// commercial-safe `aha_narrator` fallback descriptors.
    #[must_use]
    pub fn resolve_for_profile(&self, profile: DistributionProfile) -> Vec<VoiceCueDescriptor> {
        self.catalog
            .iter()
            .map(|cue| cue.resolve_for_profile(profile))
            .collect()
    }

    /// Advances internal playback and ducking clocks to `timestamp_ms`.
    pub fn tick(&mut self, timestamp_ms: u64) -> DuckEnvelopeState {
        let now_ms = timestamp_ms.max(self.last_time_ms);
        self.last_time_ms = now_ms;
        if self
            .active_cue
            .as_ref()
            .is_some_and(|active| active.ends_at_ms <= now_ms)
        {
            self.active_cue = None;
        }
        if self.duck_state.duck_active && self.duck_state.release_at_ms <= now_ms {
            self.duck_state = DuckEnvelopeState::default();
        }
        self.duck_state
    }

    /// Dispatches an unrestricted live tabletop event using seeded non-repeating rotation.
    pub fn dispatch_event(
        &mut self,
        event_kind: VoiceEventKind,
        timestamp_ms: u64,
    ) -> DispatchDecision {
        self.dispatch_internal(event_kind, timestamp_ms, None)
    }

    /// Dispatches a live tabletop event filtered to a specific speaker ID.
    pub fn dispatch_from_speaker(
        &mut self,
        event_kind: VoiceEventKind,
        speaker_id: &str,
        timestamp_ms: u64,
    ) -> DispatchDecision {
        self.dispatch_internal(event_kind, timestamp_ms, Some(speaker_id))
    }

    fn dispatch_internal(
        &mut self,
        event_kind: VoiceEventKind,
        timestamp_ms: u64,
        preferred_speaker: Option<&str>,
    ) -> DispatchDecision {
        let _ = self.tick(timestamp_ms);
        let now_ms = self.last_time_ms;
        self.counters.total_events = self.counters.total_events.saturating_add(1);

        let matching: Vec<&VoiceCueDescriptor> = self
            .catalog
            .iter()
            .filter(|cue| cue.event_kind == event_kind)
            .filter(|cue| preferred_speaker.is_none_or(|spk| cue.speaker_id == spk))
            .collect();

        if matching.is_empty() {
            return self.record_suppression(now_ms, event_kind, SuppressionReason::NoEligibleCue);
        }

        let last_cue_id = self.last_cue_by_event.get(&event_kind).map(String::as_str);
        let eligible: Vec<&VoiceCueDescriptor> = if matching.len() > 1 {
            let filtered: Vec<&VoiceCueDescriptor> = matching
                .iter()
                .copied()
                .filter(|cue| last_cue_id != Some(cue.cue_id.as_str()))
                .collect();
            if filtered.is_empty() {
                matching
            } else {
                filtered
            }
        } else {
            matching
        };

        let pick_idx = self.rng.next_index(eligible.len());
        let chosen_raw = eligible[pick_idx].clone();
        let chosen_resolved = chosen_raw.resolve_for_profile(self.config.distribution_profile);
        let cooldown_speaker = chosen_raw.speaker_id.as_str();

        // Check active cue priority preemption.
        let mut preempted_cue_id = None;
        if let Some(ref active) = self.active_cue {
            if chosen_resolved.priority > active.cue.priority {
                preempted_cue_id = Some(active.cue.cue_id.clone());
            } else {
                return self.record_suppression(
                    now_ms,
                    event_kind,
                    SuppressionReason::ActiveCuePriority,
                );
            }
        } else {
            let outranks_recent_global = self
                .last_global_priority
                .is_none_or(|prev| chosen_resolved.priority > prev);

            // Enforce per-speaker cooldown unless a strictly higher-priority dramatic/critical cue overrides.
            if let Some(&cooldown_until) = self.speaker_cooldown_until_ms.get(cooldown_speaker)
                && now_ms < cooldown_until
                && !(chosen_resolved.priority >= CuePriority::Critical && outranks_recent_global)
            {
                return self.record_suppression(
                    now_ms,
                    event_kind,
                    SuppressionReason::SpeakerCooldown,
                );
            }

            // Enforce global minimum gap unless strictly higher-priority cue preempts the window.
            if let Some(last_ms) = self.last_global_played_ms {
                let gap_until = last_ms.saturating_add(self.config.global_min_gap_ms);
                if now_ms < gap_until && !outranks_recent_global {
                    return self.record_suppression(
                        now_ms,
                        event_kind,
                        SuppressionReason::GlobalMinGap,
                    );
                }
            }
        }

        let effective_cooldown = chosen_resolved
            .cooldown_ms
            .max(self.config.min_speaker_cooldown_ms);
        let ends_at_ms = now_ms.saturating_add(chosen_resolved.estimated_duration_ms);
        let release_at_ms = ends_at_ms.saturating_add(self.config.duck_release_ms);

        self.last_global_played_ms = Some(now_ms);
        self.last_global_priority = Some(chosen_resolved.priority);
        let _ = self.speaker_cooldown_until_ms.insert(
            cooldown_speaker.to_owned(),
            now_ms.saturating_add(effective_cooldown),
        );
        let _ = self
            .last_cue_by_event
            .insert(event_kind, chosen_raw.cue_id.clone());

        self.active_cue = Some(ActiveCueState {
            cue: chosen_resolved.clone(),
            started_at_ms: now_ms,
            ends_at_ms,
        });
        self.duck_state = DuckEnvelopeState {
            target_gain_bps: chosen_resolved.priority.duck_gain_bps().min(BPS_SCALE),
            duck_active: true,
            release_at_ms,
        };

        self.counters.total_played = self.counters.total_played.saturating_add(1);
        if preempted_cue_id.is_some() {
            self.counters.total_preemptions = self.counters.total_preemptions.saturating_add(1);
        }
        if chosen_resolved.fallback_applied {
            self.counters.total_commercial_fallbacks =
                self.counters.total_commercial_fallbacks.saturating_add(1);
        }

        let decision = DispatchDecision {
            timestamp_ms: now_ms,
            event_kind,
            played: true,
            cue: Some(chosen_resolved),
            preempted_cue_id,
            suppression: None,
            duck_state: self.duck_state,
        };
        self.push_history(decision.clone());
        decision
    }

    fn record_suppression(
        &mut self,
        now_ms: u64,
        event_kind: VoiceEventKind,
        reason: SuppressionReason,
    ) -> DispatchDecision {
        self.counters.total_suppressed = self.counters.total_suppressed.saturating_add(1);
        let decision = DispatchDecision {
            timestamp_ms: now_ms,
            event_kind,
            played: false,
            cue: None,
            preempted_cue_id: None,
            suppression: Some(reason),
            duck_state: self.duck_state,
        };
        self.push_history(decision.clone());
        decision
    }

    fn push_history(&mut self, decision: DispatchDecision) {
        if self.history.len() >= self.config.max_history_len {
            let overflow = self
                .history
                .len()
                .saturating_add(1)
                .saturating_sub(self.config.max_history_len)
                .min(self.history.len());
            let _ = self.history.drain(0..overflow);
        }
        self.history.push(decision);
    }

    /// Captures a lossless snapshot of the scheduler's runtime state.
    #[must_use]
    pub fn snapshot(&self) -> DirectorSnapshot {
        DirectorSnapshot {
            config: self.config.clone(),
            rng_state: self.rng.state(),
            last_time_ms: self.last_time_ms,
            last_global_played_ms: self.last_global_played_ms,
            active_cue: self.active_cue.clone(),
            speaker_cooldown_until_ms: self.speaker_cooldown_until_ms.clone(),
            last_cue_by_event: self.last_cue_by_event.clone(),
            duck_state: self.duck_state,
            counters: self.counters.clone(),
            history: self.history.clone(),
        }
    }

    /// Restores a director backed by the canonical cue bank from a snapshot.
    pub fn from_snapshot(snapshot: DirectorSnapshot) -> Result<Self, VoiceDirectorError> {
        Self::from_snapshot_with_catalog(snapshot, canonical_voice_cues())
    }

    /// Restores a director backed by a custom validated cue bank from a snapshot.
    pub fn from_snapshot_with_catalog(
        snapshot: DirectorSnapshot,
        catalog: Vec<VoiceCueDescriptor>,
    ) -> Result<Self, VoiceDirectorError> {
        validate_config(&snapshot.config)?;
        validate_cue_catalog(&catalog)?;
        if snapshot.duck_state.target_gain_bps > BPS_SCALE {
            return Err(VoiceDirectorError::InvalidSnapshot {
                reason: "duck_state.target_gain_bps exceeds BPS_SCALE".to_owned(),
            });
        }
        let last_global_priority = snapshot
            .history
            .iter()
            .rev()
            .find(|d| d.played)
            .and_then(|d| d.cue.as_ref().map(|c| c.priority));
        Ok(Self {
            config: snapshot.config,
            catalog,
            rng: SplitMix64::new(snapshot.rng_state),
            last_time_ms: snapshot.last_time_ms,
            last_global_played_ms: snapshot.last_global_played_ms,
            last_global_priority,
            active_cue: snapshot.active_cue,
            speaker_cooldown_until_ms: snapshot.speaker_cooldown_until_ms,
            last_cue_by_event: snapshot.last_cue_by_event,
            duck_state: snapshot.duck_state,
            counters: snapshot.counters,
            history: snapshot.history,
        })
    }

    /// Serializes the current director snapshot as canonical pretty JSON.
    pub fn to_json(&self) -> Result<String, VoiceDirectorError> {
        serde_json::to_string_pretty(&self.snapshot())
            .map_err(|err| VoiceDirectorError::JsonCodec(err.to_string()))
    }

    /// Deserializes a director snapshot from JSON and restores the director.
    pub fn from_json(json: &str) -> Result<Self, VoiceDirectorError> {
        if json.len() > MAX_DIRECTOR_JSON_BYTES {
            return Err(VoiceDirectorError::JsonCodec(format!(
                "snapshot JSON length {} exceeds max {MAX_DIRECTOR_JSON_BYTES}",
                json.len()
            )));
        }
        let snapshot: DirectorSnapshot = serde_json::from_str(json)
            .map_err(|err| VoiceDirectorError::JsonCodec(err.to_string()))?;
        Self::from_snapshot(snapshot)
    }

    /// Computes a deterministic FNV-1a 64-bit digest over the director's full state.
    #[must_use]
    pub fn state_digest(&self) -> u64 {
        let mut h = FNV1A_OFFSET_BASIS;
        let put_u64 = |state: &mut u64, v: u64| {
            *state = fnv1a_extend(*state, &v.to_le_bytes());
        };
        let put_bool = |state: &mut u64, v: bool| {
            *state = fnv1a_extend(*state, &[u8::from(v)]);
        };
        let put_str = |state: &mut u64, s: &str| {
            *state = fnv1a_extend(*state, &(s.len() as u64).to_le_bytes());
            *state = fnv1a_extend(*state, s.as_bytes());
        };
        put_u64(&mut h, self.config.seed);
        put_u64(&mut h, self.config.global_min_gap_ms);
        put_u64(&mut h, self.config.min_speaker_cooldown_ms);
        put_u64(&mut h, self.config.duck_release_ms);
        put_str(
            &mut h,
            match self.config.distribution_profile {
                DistributionProfile::NonCommercial => "non_commercial",
                DistributionProfile::Commercial => "commercial",
            },
        );
        put_u64(&mut h, self.rng.state());
        put_u64(&mut h, self.last_time_ms);
        if let Some(ts) = self.last_global_played_ms {
            put_bool(&mut h, true);
            put_u64(&mut h, ts);
        } else {
            put_bool(&mut h, false);
        }
        if let Some(ref active) = self.active_cue {
            put_bool(&mut h, true);
            h = active.cue.hash_into(h);
            put_u64(&mut h, active.started_at_ms);
            put_u64(&mut h, active.ends_at_ms);
        } else {
            put_bool(&mut h, false);
        }
        put_u64(&mut h, self.speaker_cooldown_until_ms.len() as u64);
        for (spk, until) in &self.speaker_cooldown_until_ms {
            put_str(&mut h, spk);
            put_u64(&mut h, *until);
        }
        put_u64(&mut h, self.last_cue_by_event.len() as u64);
        for (ev, cue_id) in &self.last_cue_by_event {
            put_str(&mut h, ev.as_str());
            put_str(&mut h, cue_id);
        }
        put_u64(&mut h, u64::from(self.duck_state.target_gain_bps));
        put_bool(&mut h, self.duck_state.duck_active);
        put_u64(&mut h, self.duck_state.release_at_ms);
        put_u64(&mut h, self.counters.total_events);
        put_u64(&mut h, self.counters.total_played);
        put_u64(&mut h, self.counters.total_suppressed);
        put_u64(&mut h, self.counters.total_preemptions);
        put_u64(&mut h, self.counters.total_commercial_fallbacks);
        h
    }
}
