//! Opt-in Bevy `0.20.1` plugin exposing the 7-stem mixer HUD, ducking/phase messages,
//! deterministic tick progression, and fail-closed commercial voice licensing gate.

use std::collections::BTreeMap;

use bevy::app::{App, Plugin, Update};
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::ResMut;

use crate::error::StemMixerError;
use crate::licensing::{
    CANONICAL_NARRATOR_FALLBACK_ID, CANONICAL_NARRATOR_NAME, DistributionProfile,
    LicensingComplianceReport, StemLicenseDisposition, VoiceStemBinding,
};
use crate::mixer::{StemMixerHud, StemMixerHudSnapshot};
use crate::types::{
    DEFAULT_CROSSFADE_MS, EffectiveGainMatrix, GAIN_MAX_CDB, GAIN_MIN_CDB, MixerPreset, ScenePhase,
    StemChannel,
};

/// Converts an integer centi-dB gain value (e.g. `-600` = `-6.00 dB`) into a finite,
/// bounded linear amplitude multiplier for downstream `bevy::audio` `Volume::Linear`.
#[must_use]
pub fn centi_db_to_linear_gain(centi_db: i32) -> f32 {
    let clamped = centi_db.clamp(GAIN_MIN_CDB, GAIN_MAX_CDB);
    10.0_f32.powf(clamped as f32 / 2000.0_f32)
}

/// System ordering stages registered by [`EfStemMixerBevyPlugin`] in [`Update`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StemMixerSystemSet {
    /// Drain incoming duck, scene-phase, and tick messages into [`StemMixerResource`].
    ApplyEvents,
    /// Refresh snapshot and enforce [`CommercialAudioGateResource`] invariants.
    SyncGate,
}

/// Live Bevy ECS resource wrapping [`StemMixerHud`] and its cached render snapshot.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct StemMixerResource {
    /// Mutable 7-stem mixer controller using pure-integer centi-dB math.
    pub mixer: StemMixerHud,
    /// Cached read-only snapshot refreshed automatically every frame.
    pub last_snapshot: StemMixerHudSnapshot,
    /// Cumulative deterministic milliseconds advanced via [`StemMixerTickEvent`].
    pub total_elapsed_ms: u64,
}

impl Default for StemMixerResource {
    fn default() -> Self {
        Self::new(StemMixerHud::new())
    }
}

impl StemMixerResource {
    /// Wraps an existing [`StemMixerHud`] and computes its initial snapshot.
    #[must_use]
    pub fn new(mixer: StemMixerHud) -> Self {
        let last_snapshot = mixer.snapshot();
        Self {
            mixer,
            last_snapshot,
            total_elapsed_ms: 0,
        }
    }

    /// Recomputes `last_snapshot` from the current `mixer` state.
    pub fn refresh_snapshot(&mut self) {
        self.last_snapshot = self.mixer.snapshot();
    }

    /// Returns the cached resolved effective gain matrix across all 7 stems.
    #[must_use]
    pub const fn effective_gains(&self) -> &EffectiveGainMatrix {
        &self.last_snapshot.effective_gains
    }

    /// Returns the effective output gain in centi-dB for `channel`, or `None` when silenced.
    #[must_use]
    pub fn output_cdb(&self, channel: StemChannel) -> Option<i32> {
        self.last_snapshot.effective_gains.output_cdb(channel)
    }

    /// Maps the effective output gain of `channel` to a linear amplitude (`0.0` when silenced).
    #[must_use]
    pub fn linear_gain(&self, channel: StemChannel) -> f32 {
        self.output_cdb(channel)
            .map_or(0.0, centi_db_to_linear_gain)
    }

    /// Sets validated centi-dB gain on `channel` and refreshes the snapshot.
    pub fn set_gain_cdb(
        &mut self,
        channel: StemChannel,
        centi_db: i32,
    ) -> Result<(), StemMixerError> {
        self.mixer.set_gain_cdb(channel, centi_db)?;
        self.refresh_snapshot();
        Ok(())
    }

    /// Mutes or unmutes `channel` and refreshes the snapshot.
    pub fn set_muted(&mut self, channel: StemChannel, muted: bool) {
        self.mixer.set_muted(channel, muted);
        self.refresh_snapshot();
    }

    /// Solos or unsolos `channel` and refreshes the snapshot.
    pub fn set_soloed(&mut self, channel: StemChannel, soloed: bool) {
        self.mixer.set_soloed(channel, soloed);
        self.refresh_snapshot();
    }

    /// Clears all solo flags and refreshes the snapshot.
    pub fn clear_solos(&mut self) {
        self.mixer.clear_solos();
        self.refresh_snapshot();
    }

    /// Applies a built-in [`MixerPreset`] and refreshes the snapshot.
    pub fn apply_preset(&mut self, preset: MixerPreset) {
        self.mixer.apply_preset(preset);
        self.refresh_snapshot();
    }

    /// Enables or disables instant `0 ms` accessibility fade skip and refreshes the snapshot.
    pub fn set_instant_skip_a11y(&mut self, enabled: bool) {
        self.mixer.set_instant_skip_a11y(enabled);
        self.refresh_snapshot();
    }

    /// Sets the active [`DistributionProfile`] and refreshes the snapshot.
    pub fn set_distribution_profile(&mut self, profile: DistributionProfile) {
        self.mixer.set_distribution_profile(profile);
        self.refresh_snapshot();
    }

    /// Registers a [`VoiceStemBinding`] and refreshes the snapshot.
    pub fn register_voice_binding(
        &mut self,
        binding: VoiceStemBinding,
    ) -> Result<(), StemMixerError> {
        self.mixer.register_voice_binding(binding)?;
        self.refresh_snapshot();
        Ok(())
    }

    /// Advances duck and phase crossfade envelopes by `delta_ms` and refreshes the snapshot.
    pub fn tick_ms(&mut self, delta_ms: u32) {
        self.mixer.tick_ms(delta_ms);
        self.total_elapsed_ms = self.total_elapsed_ms.saturating_add(u64::from(delta_ms));
        self.refresh_snapshot();
    }
}

/// Bevy message updating speech-triggered automatic ducking on `Music` and `Ambient` stems.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StemDuckEvent {
    /// Whether character dialogue voice is active.
    pub voice_active: bool,
    /// Whether the narrator voice is active.
    pub narrator_active: bool,
    /// Optional validated attenuation override in centi-dB (`-6000..=0`).
    pub attenuation_cdb: Option<i32>,
    /// Optional override for instant `0 ms` accessibility skip.
    pub instant_skip_a11y: Option<bool>,
}

impl StemDuckEvent {
    /// Signals active character voice dialogue using the configured duck attenuation.
    #[must_use]
    pub const fn voice_start() -> Self {
        Self {
            voice_active: true,
            narrator_active: false,
            attenuation_cdb: None,
            instant_skip_a11y: None,
        }
    }

    /// Signals active narrator speech using the configured duck attenuation.
    #[must_use]
    pub const fn narrator_start() -> Self {
        Self {
            voice_active: false,
            narrator_active: true,
            attenuation_cdb: None,
            instant_skip_a11y: None,
        }
    }

    /// Signals both voice and narrator speech inactive, releasing duck attenuation.
    #[must_use]
    pub const fn idle() -> Self {
        Self {
            voice_active: false,
            narrator_active: false,
            attenuation_cdb: None,
            instant_skip_a11y: None,
        }
    }

    /// Constructs a duck event with an explicit centi-dB attenuation override (e.g. `-600`).
    #[must_use]
    pub const fn with_attenuation_cdb(
        voice_active: bool,
        narrator_active: bool,
        attenuation_cdb: i32,
    ) -> Self {
        Self {
            voice_active,
            narrator_active,
            attenuation_cdb: Some(attenuation_cdb),
            instant_skip_a11y: None,
        }
    }
}

/// Bevy message requesting a combat/exploration/boss scene-phase stem crossfade.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScenePhaseChanged {
    /// Target scene phase.
    pub phase: ScenePhase,
    /// Crossfade duration in milliseconds (`None` uses [`DEFAULT_CROSSFADE_MS`]; `Some(0)` cuts).
    pub duration_ms: Option<u32>,
    /// When `true`, snaps immediately (`0 ms`) regardless of `duration_ms`.
    pub instant_skip_a11y: bool,
}

impl ScenePhaseChanged {
    /// Transitions to `phase` using the default crossfade duration.
    #[must_use]
    pub const fn to(phase: ScenePhase) -> Self {
        Self {
            phase,
            duration_ms: None,
            instant_skip_a11y: false,
        }
    }

    /// Transitions to `phase` over an explicit duration in milliseconds.
    #[must_use]
    pub const fn with_duration(phase: ScenePhase, duration_ms: u32) -> Self {
        Self {
            phase,
            duration_ms: Some(duration_ms),
            instant_skip_a11y: false,
        }
    }

    /// Transitions instantaneously (`0 ms`) to `phase` for accessibility or scene cuts.
    #[must_use]
    pub const fn instant(phase: ScenePhase) -> Self {
        Self {
            phase,
            duration_ms: Some(0),
            instant_skip_a11y: true,
        }
    }
}

/// Bevy message advancing duck and crossfade envelopes by an exact integer millisecond step.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StemMixerTickEvent {
    /// Milliseconds to advance.
    pub delta_ms: u32,
}

/// Bevy ECS resource enforcing the fail-closed commercial voice licensing gate.
///
/// Under [`DistributionProfile::Commercial`], every non-commercial `.ogg`-cloned voice stem
/// either substitutes to **`Aha | Calibre narrator`** (`00613a3b-6460-4b4c-81df-13b06418310e`)
/// or is placed in [`Self::blocked_stems`] and omitted from [`Self::resolved_voice_ids`].
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct CommercialAudioGateResource {
    /// Active distribution profile synced from [`StemMixerResource`].
    pub profile: DistributionProfile,
    /// Latest licensing audit report across all registered voice bindings.
    pub report: LicensingComplianceReport,
    /// `true` iff zero commercial leaks and zero blocked stems occurred.
    pub compliant: bool,
    /// Locked canonical narrator fallback UUID.
    pub fallback_voice_id: &'static str,
    /// Locked canonical narrator fallback display name.
    pub fallback_voice_name: &'static str,
    /// Stem IDs rejected by the fail-closed gate due to missing/invalid commercial fallback.
    pub blocked_stems: Vec<String>,
    /// Safe resolved voice ID per stem (`None` / absent for blocked stems).
    pub resolved_voice_ids: BTreeMap<String, String>,
    /// Count of non-commercial stems substituted with [`Self::fallback_voice_id`].
    pub fallback_substituted_count: usize,
}

impl Default for CommercialAudioGateResource {
    fn default() -> Self {
        Self::from_mixer(&StemMixerHud::new())
    }
}

impl CommercialAudioGateResource {
    /// Builds a gate resource synchronized with `mixer`.
    #[must_use]
    pub fn from_mixer(mixer: &StemMixerHud) -> Self {
        let mut gate = Self {
            profile: mixer.distribution_profile(),
            report: mixer.licensing_report(),
            compliant: true,
            fallback_voice_id: CANONICAL_NARRATOR_FALLBACK_ID,
            fallback_voice_name: CANONICAL_NARRATOR_NAME,
            blocked_stems: Vec::new(),
            resolved_voice_ids: BTreeMap::new(),
            fallback_substituted_count: 0,
        };
        gate.sync_from_mixer(mixer);
        gate
    }

    /// Recomputes fail-closed commercial gate state from `mixer`.
    pub fn sync_from_mixer(&mut self, mixer: &StemMixerHud) {
        let report = mixer.licensing_report();
        let profile = mixer.distribution_profile();
        let mut blocked_stems = Vec::new();
        let mut resolved_voice_ids = BTreeMap::new();

        for entry in &report.entries {
            match &entry.disposition {
                StemLicenseDisposition::Cleared
                | StemLicenseDisposition::AllowedWithAttribution { .. } => {
                    let _ = resolved_voice_ids
                        .insert(entry.stem_id.clone(), entry.resolved_voice_id.clone());
                }
                StemLicenseDisposition::FallbackSubstituted {
                    fallback_voice_id, ..
                } => {
                    let _ =
                        resolved_voice_ids.insert(entry.stem_id.clone(), fallback_voice_id.clone());
                }
                StemLicenseDisposition::BlockedMissingFallback { .. } => {
                    blocked_stems.push(entry.stem_id.clone());
                }
            }
        }

        // Defense-in-depth fail-closed assertion: never retain a blocked stem under Commercial.
        let commercial_ok = profile != DistributionProfile::Commercial
            || (report.compliant && blocked_stems.is_empty());

        self.profile = profile;
        self.compliant = commercial_ok;
        self.blocked_stems = blocked_stems;
        self.resolved_voice_ids = resolved_voice_ids;
        self.fallback_substituted_count = report.fallback_substituted_count;
        self.report = report;
    }

    /// Returns the safe resolved voice ID for `stem_id`, or `None` if blocked.
    #[must_use]
    pub fn resolve_voice_id(&self, stem_id: &str) -> Option<&str> {
        self.resolved_voice_ids.get(stem_id).map(String::as_str)
    }

    /// Returns `true` when the active mixer state passes commercial distribution invariants.
    #[must_use]
    pub const fn is_commercial_safe(&self) -> bool {
        self.compliant
    }
}

/// Bevy `0.20.1` plugin registering the 7-stem mixer HUD resource, duck/phase/tick messages,
/// and fail-closed [`CommercialAudioGateResource`].
#[derive(Debug, Default, Clone)]
pub struct EfStemMixerBevyPlugin {
    initial_mixer: Option<StemMixerHud>,
}

impl EfStemMixerBevyPlugin {
    /// Constructs a plugin seeded with a specific [`StemMixerHud`] configuration.
    #[must_use]
    pub const fn with_mixer(mixer: StemMixerHud) -> Self {
        Self {
            initial_mixer: Some(mixer),
        }
    }
}

impl Plugin for EfStemMixerBevyPlugin {
    fn build(&self, app: &mut App) {
        if let Some(mixer) = &self.initial_mixer {
            let resource = StemMixerResource::new(mixer.clone());
            let gate = CommercialAudioGateResource::from_mixer(&resource.mixer);
            app.insert_resource(resource).insert_resource(gate);
        } else {
            if !app.world().contains_resource::<StemMixerResource>() {
                app.init_resource::<StemMixerResource>();
            }
            let gate = {
                let mixer_res = app.world().resource::<StemMixerResource>();
                CommercialAudioGateResource::from_mixer(&mixer_res.mixer)
            };
            if !app
                .world()
                .contains_resource::<CommercialAudioGateResource>()
            {
                app.insert_resource(gate);
            }
        }

        app.add_message::<StemDuckEvent>()
            .add_message::<ScenePhaseChanged>()
            .add_message::<StemMixerTickEvent>()
            .configure_sets(
                Update,
                StemMixerSystemSet::ApplyEvents.before(StemMixerSystemSet::SyncGate),
            )
            .add_systems(
                Update,
                (
                    apply_stem_duck_events,
                    apply_scene_phase_changed,
                    apply_stem_mixer_tick_events,
                )
                    .chain()
                    .in_set(StemMixerSystemSet::ApplyEvents),
            );
        app.add_systems(
            Update,
            sync_stem_mixer_snapshot_and_gate.in_set(StemMixerSystemSet::SyncGate),
        );

        #[cfg(feature = "bevy-audio-live")]
        {
            if !app.is_plugin_added::<bevy::audio::AudioPlugin>() {
                if !app.is_plugin_added::<bevy::asset::AssetPlugin>()
                    && app.is_plugin_added::<bevy::app::TaskPoolPlugin>()
                {
                    app.add_plugins(bevy::asset::AssetPlugin::default());
                }
                if app.is_plugin_added::<bevy::asset::AssetPlugin>() {
                    app.add_plugins(bevy::audio::AudioPlugin::default());
                } else if !app.world().contains_resource::<bevy::audio::GlobalVolume>() {
                    app.insert_resource(bevy::audio::GlobalVolume::default());
                }
            }
            app.add_systems(
                Update,
                sync_bevy_global_volume.after(StemMixerSystemSet::SyncGate),
            );
        }
    }
}

/// Converts the effective output gain of `channel` into a Bevy `0.20.1`
/// [`bevy::audio::Volume::Linear`] value (`0.0` when muted or solo-excluded).
#[cfg(feature = "bevy-audio-live")]
#[must_use]
pub fn channel_bevy_volume(
    mixer_res: &StemMixerResource,
    channel: StemChannel,
) -> bevy::audio::Volume {
    bevy::audio::Volume::Linear(mixer_res.linear_gain(channel))
}

/// Builds real Bevy `0.20.1` [`bevy::audio::PlaybackSettings`] scaled from `channel`.
#[cfg(feature = "bevy-audio-live")]
#[must_use]
pub fn channel_playback_settings(
    mixer_res: &StemMixerResource,
    channel: StemChannel,
    looping: bool,
    spatial: bool,
) -> bevy::audio::PlaybackSettings {
    bevy::audio::PlaybackSettings {
        mode: if looping {
            bevy::audio::PlaybackMode::Loop
        } else {
            bevy::audio::PlaybackMode::Despawn
        },
        volume: channel_bevy_volume(mixer_res, channel),
        spatial,
        ..Default::default()
    }
}

#[cfg(feature = "bevy-audio-live")]
fn sync_bevy_global_volume(
    mixer_res: bevy::ecs::system::Res<StemMixerResource>,
    mut global_volume: ResMut<bevy::audio::GlobalVolume>,
) {
    let linear = mixer_res.linear_gain(StemChannel::Master);
    global_volume.volume = bevy::audio::Volume::Linear(linear);
}

fn apply_stem_duck_events(
    mut events: MessageReader<StemDuckEvent>,
    mut mixer_res: ResMut<StemMixerResource>,
) {
    for event in events.read() {
        if let Some(enabled) = event.instant_skip_a11y {
            mixer_res.mixer.set_instant_skip_a11y(enabled);
        }
        if let Some(attenuation_cdb) = event.attenuation_cdb {
            let _ = mixer_res.mixer.set_duck_attenuation_cdb(attenuation_cdb);
        }
        mixer_res
            .mixer
            .set_speech_activity(event.voice_active, event.narrator_active);
    }
}

fn apply_scene_phase_changed(
    mut events: MessageReader<ScenePhaseChanged>,
    mut mixer_res: ResMut<StemMixerResource>,
) {
    for event in events.read() {
        if event.instant_skip_a11y {
            mixer_res.mixer.set_instant_skip_a11y(true);
            mixer_res.mixer.transition_phase(event.phase, 0);
        } else {
            let duration = event.duration_ms.unwrap_or(DEFAULT_CROSSFADE_MS);
            mixer_res.mixer.transition_phase(event.phase, duration);
        }
    }
}

fn apply_stem_mixer_tick_events(
    mut events: MessageReader<StemMixerTickEvent>,
    mut mixer_res: ResMut<StemMixerResource>,
) {
    for event in events.read() {
        mixer_res.mixer.tick_ms(event.delta_ms);
        mixer_res.total_elapsed_ms = mixer_res
            .total_elapsed_ms
            .saturating_add(u64::from(event.delta_ms));
    }
}

fn sync_stem_mixer_snapshot_and_gate(
    mut mixer_res: ResMut<StemMixerResource>,
    mut gate: ResMut<CommercialAudioGateResource>,
) {
    mixer_res.refresh_snapshot();
    gate.sync_from_mixer(&mixer_res.mixer);
}
