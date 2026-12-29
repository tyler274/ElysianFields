//! Live 7-stem mixer HUD controller, presets, JSON persistence, digest, and showcase.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::digest::{
    FNV1A_OFFSET_BASIS, fnv1a_hex, hash_bool, hash_i32, hash_str, hash_u32, hash_u64,
};
use crate::error::StemMixerError;
use crate::licensing::{
    CANONICAL_NARRATOR_FALLBACK_ID, CANONICAL_NARRATOR_NAME, DistributionProfile,
    LicensingComplianceReport, VoiceStemBinding, evaluate_licensing,
};
use crate::types::{
    ChannelState, CrossfadeState, DEFAULT_CROSSFADE_MS, DuckEngineState, DuckTrigger,
    EffectiveChannelGain, EffectiveGainMatrix, GAIN_MIN_CDB, MixerPreset, ScenePhase,
    SilenceReason, StemChannel, StemGain,
};

/// Schema identifier hashed into digests and serialized state.
pub const MIXER_SCHEMA_TAG: &str = "ef_stem_mixer_hud_v1";

/// Maximum serialized JSON payload accepted by [`StemMixerHud::from_json`] (1 MiB).
pub const MAX_MIXER_JSON_BYTES: usize = 1024 * 1024;

/// Live state model for the 7-stem HOYO-MiX & Voicebox mixer HUD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StemMixerHud {
    channels: BTreeMap<StemChannel, ChannelState>,
    duck: DuckEngineState,
    crossfade: CrossfadeState,
    /// When `true`, all duck and scene-phase fades collapse to `0 ms` instant cuts.
    instant_skip_a11y: bool,
    active_preset: Option<MixerPreset>,
    distribution_profile: DistributionProfile,
    voice_bindings: BTreeMap<String, VoiceStemBinding>,
}

impl Default for StemMixerHud {
    fn default() -> Self {
        Self::new()
    }
}

impl StemMixerHud {
    /// Creates a balanced 7-stem mixer HUD at unity gain under `DistributionProfile::NonCommercial`.
    #[must_use]
    pub fn new() -> Self {
        let mut channels = BTreeMap::new();
        for ch in StemChannel::ALL {
            let _ = channels.insert(ch, ChannelState::default());
        }
        Self {
            channels,
            duck: DuckEngineState::default(),
            crossfade: CrossfadeState::default(),
            instant_skip_a11y: false,
            active_preset: Some(MixerPreset::Balanced),
            distribution_profile: DistributionProfile::NonCommercial,
            voice_bindings: BTreeMap::new(),
        }
    }

    /// Returns the control state for `channel`.
    #[must_use]
    pub fn channel(&self, channel: StemChannel) -> ChannelState {
        self.channels.get(&channel).copied().unwrap_or_default()
    }

    /// Sets a validated gain on `channel` (fails if outside `-6000..=600` centi-dB).
    pub fn set_gain_cdb(
        &mut self,
        channel: StemChannel,
        centi_db: i32,
    ) -> Result<(), StemMixerError> {
        let gain = StemGain::try_new(centi_db)?;
        self.entry_mut(channel).gain = gain;
        self.active_preset = None;
        Ok(())
    }

    /// Sets gain on `channel`, clamping out-of-range inputs to `-6000..=600` centi-dB.
    pub fn set_gain_clamped(&mut self, channel: StemChannel, centi_db: i32) {
        self.entry_mut(channel).gain = StemGain::new_clamped(centi_db);
        self.active_preset = None;
    }

    /// Toggles or sets the mute flag on `channel`.
    pub fn set_muted(&mut self, channel: StemChannel, muted: bool) {
        self.entry_mut(channel).muted = muted;
        self.active_preset = None;
    }

    /// Toggles or sets the solo flag on `channel`.
    pub fn set_soloed(&mut self, channel: StemChannel, soloed: bool) {
        self.entry_mut(channel).soloed = soloed;
        self.active_preset = None;
    }

    /// Clears solo flags across all 7 channels.
    pub fn clear_solos(&mut self) {
        for state in self.channels.values_mut() {
            state.soloed = false;
        }
    }

    /// Returns the current ducking engine state.
    #[must_use]
    pub const fn duck_state(&self) -> DuckEngineState {
        self.duck
    }

    /// Enables or disables automatic speech ducking.
    pub fn set_duck_enabled(&mut self, enabled: bool) {
        self.duck.enabled = enabled;
        self.duck
            .set_trigger(self.duck.trigger, self.instant_skip_a11y);
        self.active_preset = None;
    }

    /// Configures the duck attenuation depth (`-6000..=0` centi-dB).
    pub fn set_duck_attenuation_cdb(&mut self, centi_db: i32) -> Result<(), StemMixerError> {
        if !(GAIN_MIN_CDB..=0).contains(&centi_db) {
            return Err(StemMixerError::DuckDepthOutOfRange { centi_db });
        }
        self.duck.attenuation_cdb = centi_db;
        self.active_preset = None;
        Ok(())
    }

    /// Configures duck fade duration in milliseconds (`0` for instant cuts).
    pub fn set_duck_fade_ms(&mut self, fade_ms: u32) {
        self.duck.fade_ms = fade_ms;
        if fade_ms == 0 || self.instant_skip_a11y {
            self.duck.snap_to_target();
        }
    }

    /// Sets speech activity (`Voice`, `Narrator`) and updates the automatic ducking envelope.
    pub fn set_speech_activity(&mut self, voice_active: bool, narrator_active: bool) {
        let trigger = DuckTrigger::from_activity(voice_active, narrator_active);
        self.duck.set_trigger(trigger, self.instant_skip_a11y);
    }

    /// Returns the current scene-phase crossfade state.
    #[must_use]
    pub const fn crossfade_state(&self) -> CrossfadeState {
        self.crossfade
    }

    /// Returns the target `ScenePhase`.
    #[must_use]
    pub const fn active_phase(&self) -> ScenePhase {
        self.crossfade.to
    }

    /// Transitions to `phase` over `duration_ms` (`0 ms` when accessibility skip is enabled).
    pub fn transition_phase(&mut self, phase: ScenePhase, duration_ms: u32) {
        self.crossfade
            .transition_to(phase, duration_ms, self.instant_skip_a11y);
    }

    /// Transitions to `phase` using the default crossfade duration (`0 ms` if skip enabled).
    pub fn set_phase(&mut self, phase: ScenePhase) {
        self.transition_phase(phase, DEFAULT_CROSSFADE_MS);
    }

    /// Advances both the ducking envelope and active phase crossfade by `delta_ms`.
    pub fn tick_ms(&mut self, delta_ms: u32) {
        self.duck.advance_ms(delta_ms, self.instant_skip_a11y);
        if self.instant_skip_a11y {
            self.crossfade.snap_complete();
        } else {
            self.crossfade.advance_ms(delta_ms);
        }
    }

    /// Enables or disables instant `0 ms` fade skip for accessibility.
    ///
    /// Enabling immediately snaps any in-flight duck or phase crossfade to completion.
    pub fn set_instant_skip_a11y(&mut self, enabled: bool) {
        self.instant_skip_a11y = enabled;
        if enabled {
            self.duck.snap_to_target();
            self.crossfade.snap_complete();
        }
    }

    /// Returns whether instant `0 ms` fade skip is active.
    #[must_use]
    pub const fn instant_skip_a11y(&self) -> bool {
        self.instant_skip_a11y
    }

    /// Returns the currently applied preset, or `None` after manual divergence.
    #[must_use]
    pub const fn active_preset(&self) -> Option<MixerPreset> {
        self.active_preset
    }

    /// Applies one of the 5 built-in presets deterministically.
    pub fn apply_preset(&mut self, preset: MixerPreset) {
        self.clear_solos();
        for ch in StemChannel::ALL {
            self.entry_mut(ch).muted = false;
        }
        match preset {
            MixerPreset::Balanced => {
                for ch in StemChannel::ALL {
                    self.entry_mut(ch).gain = StemGain::UNITY;
                }
                self.duck.enabled = true;
                self.duck.attenuation_cdb = -600;
            }
            MixerPreset::StoryFocus => {
                self.set_raw_gain(StemChannel::Master, 0);
                self.set_raw_gain(StemChannel::Music, -600);
                self.set_raw_gain(StemChannel::Ambient, -800);
                self.set_raw_gain(StemChannel::Sfx, -400);
                self.set_raw_gain(StemChannel::Voice, 200);
                self.set_raw_gain(StemChannel::Narrator, 300);
                self.set_raw_gain(StemChannel::CardFoley, -600);
                self.duck.enabled = true;
                self.duck.attenuation_cdb = -1000;
            }
            MixerPreset::StreamSafe => {
                self.set_raw_gain(StemChannel::Master, -100);
                self.set_raw_gain(StemChannel::Music, -1200);
                self.set_raw_gain(StemChannel::Ambient, -600);
                self.set_raw_gain(StemChannel::Sfx, 0);
                self.set_raw_gain(StemChannel::Voice, 100);
                self.set_raw_gain(StemChannel::Narrator, 100);
                self.set_raw_gain(StemChannel::CardFoley, -200);
                self.duck.enabled = true;
                self.duck.attenuation_cdb = -900;
                self.distribution_profile = DistributionProfile::Commercial;
            }
            MixerPreset::LateNight => {
                self.set_raw_gain(StemChannel::Master, -600);
                self.set_raw_gain(StemChannel::Music, -400);
                self.set_raw_gain(StemChannel::Ambient, -400);
                self.set_raw_gain(StemChannel::Sfx, -600);
                self.set_raw_gain(StemChannel::Voice, 150);
                self.set_raw_gain(StemChannel::Narrator, 150);
                self.set_raw_gain(StemChannel::CardFoley, -800);
                self.duck.enabled = true;
                self.duck.attenuation_cdb = -800;
            }
            MixerPreset::SfxOnly => {
                self.set_raw_gain(StemChannel::Master, 0);
                self.set_raw_gain(StemChannel::Music, GAIN_MIN_CDB);
                self.entry_mut(StemChannel::Music).muted = true;
                self.set_raw_gain(StemChannel::Ambient, GAIN_MIN_CDB);
                self.entry_mut(StemChannel::Ambient).muted = true;
                self.set_raw_gain(StemChannel::Sfx, 0);
                self.set_raw_gain(StemChannel::Voice, GAIN_MIN_CDB);
                self.entry_mut(StemChannel::Voice).muted = true;
                self.set_raw_gain(StemChannel::Narrator, GAIN_MIN_CDB);
                self.entry_mut(StemChannel::Narrator).muted = true;
                self.set_raw_gain(StemChannel::CardFoley, 0);
                self.duck.enabled = false;
                self.duck.attenuation_cdb = 0;
            }
        }
        self.duck
            .set_trigger(self.duck.trigger, self.instant_skip_a11y);
        self.active_preset = Some(preset);
    }

    /// Sets the active distribution profile (`Commercial` vs `NonCommercial`).
    pub fn set_distribution_profile(&mut self, profile: DistributionProfile) {
        self.distribution_profile = profile;
    }

    /// Returns the active distribution profile.
    #[must_use]
    pub const fn distribution_profile(&self) -> DistributionProfile {
        self.distribution_profile
    }

    /// Registers or replaces a voice stem binding after validating invariants.
    pub fn register_voice_binding(
        &mut self,
        binding: VoiceStemBinding,
    ) -> Result<(), StemMixerError> {
        binding.validate()?;
        let _ = self.voice_bindings.insert(binding.stem_id.clone(), binding);
        Ok(())
    }

    /// Removes a voice stem binding by `stem_id`.
    pub fn remove_voice_binding(&mut self, stem_id: &str) -> Option<VoiceStemBinding> {
        self.voice_bindings.remove(stem_id)
    }

    /// Computes the licensing compliance report across all registered voice stems.
    #[must_use]
    pub fn licensing_report(&self) -> LicensingComplianceReport {
        let list: Vec<VoiceStemBinding> = self.voice_bindings.values().cloned().collect();
        evaluate_licensing(self.distribution_profile, &list)
    }

    /// Fails closed if `Commercial` distribution would emit any un-substituted non-commercial voice.
    pub fn assert_commercial_safe(&self) -> Result<LicensingComplianceReport, StemMixerError> {
        let report = self.licensing_report();
        if self.distribution_profile == DistributionProfile::Commercial && !report.compliant {
            if let Some(entry) = report
                .entries
                .iter()
                .find(|entry| entry.flagged_non_commercial && !entry.fallback_active)
            {
                return Err(StemMixerError::MissingCommercialFallback {
                    stem_id: entry.stem_id.clone(),
                });
            }
            return Err(StemMixerError::CommercialLeakDetected {
                stem_id: "unknown".to_owned(),
                voice_id: "unknown".to_owned(),
            });
        }
        Ok(report)
    }

    /// Computes the resolved effective gain matrix across all 7 channels.
    ///
    /// Rule: if any channel is soloed, non-soloed non-Master channels silence cleanly.
    #[must_use]
    pub fn effective_gain_matrix(&self) -> EffectiveGainMatrix {
        let master = self.channel(StemChannel::Master);
        let any_solo = StemChannel::ALL.iter().any(|&ch| self.channel(ch).soloed);
        let mut channels = BTreeMap::new();

        for ch in StemChannel::ALL {
            let state = self.channel(ch);
            let fader_cdb = state.gain.centi_db();
            let master_cdb = if ch.is_master() {
                0
            } else {
                master.gain.centi_db()
            };
            let duck_cdb = self.duck.offset_cdb_for(ch);
            let phase_cdb = self.crossfade.offset_cdb_for(ch);

            let silence_reason = if state.muted {
                Some(SilenceReason::Muted)
            } else if !ch.is_master() && master.muted {
                Some(SilenceReason::MasterMuted)
            } else if any_solo && !ch.is_master() && !state.soloed {
                Some(SilenceReason::SoloExcluded)
            } else {
                None
            };

            let output_cdb = if silence_reason.is_some() {
                None
            } else {
                let raw = fader_cdb
                    .saturating_add(master_cdb)
                    .saturating_add(duck_cdb)
                    .saturating_add(phase_cdb);
                Some(StemGain::new_clamped(raw).centi_db())
            };

            let _ = channels.insert(
                ch,
                EffectiveChannelGain {
                    channel: ch,
                    fader_cdb,
                    master_cdb,
                    duck_cdb,
                    phase_cdb,
                    output_cdb,
                    silence_reason,
                },
            );
        }

        EffectiveGainMatrix {
            any_solo,
            master_muted: master.muted,
            channels,
        }
    }

    /// Validates all serialized invariants (channels, gains, duck depth, permille bounds, bindings).
    pub fn validate(&self) -> Result<(), StemMixerError> {
        for ch in StemChannel::ALL {
            if !self.channels.contains_key(&ch) {
                return Err(StemMixerError::InvalidState {
                    reason: format!("missing required stem channel '{}'", ch.as_str()),
                });
            }
            let _ = StemGain::try_new(self.channel(ch).gain.centi_db())?;
        }
        self.duck.validate()?;
        if self.duck.depth_permille > 1000
            || self.duck.target_permille > 1000
            || self.duck.start_permille > 1000
        {
            return Err(StemMixerError::InvalidState {
                reason: "duck envelope permille exceeds 1000".to_owned(),
            });
        }
        if self.crossfade.elapsed_ms > self.crossfade.duration_ms && self.crossfade.duration_ms > 0
        {
            return Err(StemMixerError::InvalidState {
                reason: "crossfade elapsed_ms exceeds duration_ms".to_owned(),
            });
        }
        for (key, binding) in &self.voice_bindings {
            if key != &binding.stem_id {
                return Err(StemMixerError::InvalidState {
                    reason: format!(
                        "voice binding key '{key}' does not match stem_id '{}'",
                        binding.stem_id
                    ),
                });
            }
            binding.validate()?;
        }
        Ok(())
    }

    /// Serializes the mixer HUD state to deterministic JSON.
    pub fn to_json(&self) -> Result<String, StemMixerError> {
        self.validate()?;
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Restores mixer HUD state from JSON and validates all invariants.
    pub fn from_json(json: &str) -> Result<Self, StemMixerError> {
        if json.len() > MAX_MIXER_JSON_BYTES {
            return Err(StemMixerError::InvalidState {
                reason: format!(
                    "mixer JSON payload ({} bytes) exceeds maximum {MAX_MIXER_JSON_BYTES} bytes",
                    json.len()
                ),
            });
        }
        let parsed: Self = serde_json::from_str(json)?;
        parsed.validate()?;
        Ok(parsed)
    }

    /// Computes a deterministic pure-integer FNV-1a 64-bit digest of the mixer state.
    #[must_use]
    pub fn digest_u64(&self) -> u64 {
        let mut hash = FNV1A_OFFSET_BASIS;
        hash_str(&mut hash, MIXER_SCHEMA_TAG);
        for ch in StemChannel::ALL {
            let state = self.channel(ch);
            hash_str(&mut hash, ch.as_str());
            hash_i32(&mut hash, state.gain.centi_db());
            hash_bool(&mut hash, state.muted);
            hash_bool(&mut hash, state.soloed);
        }
        hash_bool(&mut hash, self.duck.enabled);
        hash_i32(&mut hash, self.duck.attenuation_cdb);
        hash_u32(&mut hash, self.duck.fade_ms);
        hash_str(&mut hash, self.duck.trigger.as_str());
        hash_u32(&mut hash, u32::from(self.duck.depth_permille));
        hash_u32(&mut hash, u32::from(self.duck.target_permille));
        hash_u32(&mut hash, self.duck.elapsed_ms);
        hash_u32(&mut hash, u32::from(self.duck.start_permille));
        hash_str(&mut hash, self.crossfade.from.as_str());
        hash_str(&mut hash, self.crossfade.to.as_str());
        hash_u32(&mut hash, self.crossfade.duration_ms);
        hash_u32(&mut hash, self.crossfade.elapsed_ms);
        hash_bool(&mut hash, self.instant_skip_a11y);
        hash_str(
            &mut hash,
            self.active_preset.map_or("custom", MixerPreset::as_str),
        );
        hash_str(&mut hash, self.distribution_profile.as_str());
        hash_u64(&mut hash, self.voice_bindings.len() as u64);
        for binding in self.voice_bindings.values() {
            hash_str(&mut hash, &binding.stem_id);
            hash_str(&mut hash, binding.channel.as_str());
            hash_str(&mut hash, &binding.voice_id);
            hash_str(&mut hash, binding.origin.as_str());
            hash_bool(&mut hash, binding.non_commercial_only);
            hash_str(&mut hash, &binding.fallback_voice_id);
        }
        hash
    }

    /// Computes the lowercase 16-hex-character FNV-1a digest.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        fnv1a_hex(self.digest_u64())
    }

    /// Produces a complete snapshot combining state, effective gains, licensing, and digest.
    #[must_use]
    pub fn snapshot(&self) -> StemMixerHudSnapshot {
        StemMixerHudSnapshot {
            digest_hex: self.digest_hex(),
            active_phase: self.active_phase(),
            instant_skip_a11y: self.instant_skip_a11y,
            effective_gains: self.effective_gain_matrix(),
            licensing: self.licensing_report(),
            mixer: self.clone(),
        }
    }

    fn entry_mut(&mut self, channel: StemChannel) -> &mut ChannelState {
        self.channels.entry(channel).or_default()
    }

    fn set_raw_gain(&mut self, channel: StemChannel, centi_db: i32) {
        self.entry_mut(channel).gain = StemGain::new_clamped(centi_db);
    }
}

/// Read-only HUD render snapshot combining live mixer state, gains, compliance, and digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StemMixerHudSnapshot {
    pub digest_hex: String,
    pub active_phase: ScenePhase,
    pub instant_skip_a11y: bool,
    pub effective_gains: EffectiveGainMatrix,
    pub licensing: LicensingComplianceReport,
    pub mixer: StemMixerHud,
}

/// Deterministic showcase fixture exercising 7 stems, ducking, `BossPhase2`, and commercial fallback.
#[must_use]
pub fn showcase_stem_mixer_hud() -> StemMixerHudSnapshot {
    let mut mixer = StemMixerHud::new();
    mixer.apply_preset(MixerPreset::StoryFocus);
    mixer.set_distribution_profile(DistributionProfile::Commercial);

    let _ = mixer.register_voice_binding(VoiceStemBinding::native(
        "narrator.frame",
        StemChannel::Narrator,
        CANONICAL_NARRATOR_NAME,
        CANONICAL_NARRATOR_FALLBACK_ID,
    ));
    let _ = mixer.register_voice_binding(VoiceStemBinding::ogg_cloned(
        "voice.stelle",
        StemChannel::Voice,
        "Stelle",
        "voice-ogg-stelle-v1",
        "stelle_ref_24k.ogg",
        "Deadpan grounded alto narrator, calm dry wit, steady cadence",
    ));
    let _ = mixer.register_voice_binding(VoiceStemBinding::ogg_cloned(
        "voice.march7",
        StemChannel::Voice,
        "March 7th",
        "voice-ogg-march7-v1",
        "march7_ref_24k.ogg",
        "Bright energetic young soprano, quick expressive pacing",
    ));

    mixer.set_instant_skip_a11y(true);
    mixer.set_phase(ScenePhase::BossPhase2);
    mixer.set_speech_activity(false, true);

    mixer.snapshot()
}
