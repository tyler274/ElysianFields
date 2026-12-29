//! Bevy `0.20.1` ECS bridge wiring five G124 progression, cosmetics, spatial
//! audio/haptics, and commercial-safe voice modules into `ArenaBevyGuiPlugin`:
//! - `ef_arena_deckbuilder_ui::rule0_privacy_and_protection_badges` (Rule-0 privacy and starter protection badges)
//! - `ef_deck_collection_manager::starter_vault_and_lapidary_stash` (unloseable starter vault and permanent designs)
//! - `ef_cosmetics_playmats::weather_and_intaglio_showcase` (weather playmat params and intaglio sleeve licensing)
//! - `ef_tabletop_audio_haptics::weather_lapidary_spatial_cues` (343 m/s thunder haptics, lapidary reveals, auto-pass throttle)
//! - `ef_voice_emote_director::weather_and_commercial_cues` (weather banter, commercial narrator fallback, spoiler firewall)

use bevy::app::{App, Plugin, Update};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Res, ResMut};
use bevy_weather_core::{WeatherDirector, WeatherPreset};
use serde::{Deserialize, Serialize};

use crate::g115_unified_mount::G115UnifiedGuiState;
use ef_arena_deckbuilder_ui::{
    CardProvenance, CustomBanlistOverrideBadge, FormatId, Rule0OverridePayload, Rule0PrivacyBadge,
    StarterProtectionUxBadge, build_rule0_privacy_and_override_badges,
    evaluate_starter_deck_protection_badge, fnv1a_64,
};
use ef_cosmetics_playmats::DistributionProfile as CosmeticsDistributionProfile;
use ef_cosmetics_playmats::weather_and_intaglio_showcase::{
    COMMERCIAL_FALLBACK_NARRATOR_UUID, PlaymatWeatherInput, PlaymatWeatherKind,
    WeatherIntaglioShowcaseReport, build_weather_intaglio_showcase,
};
use ef_deck_collection_manager::starter_vault_and_lapidary_stash::LapidaryStashAccount;
use ef_live_settings::ListeningMode as SettingsListeningMode;
use ef_mtg_deckbuilder::DecklistVisibility;
use ef_tabletop_audio_haptics::weather_lapidary_spatial_cues::{
    AutoPassTickThrottle, DEFAULT_AUTOPASS_TICK_INTERVAL_MS, LapidaryCueTier, LapidaryRevealCue,
    MAX_THUNDER_DISTANCE_M, SpatialAudioProfile, ThunderAudioHapticCue, WeatherLapidaryCueBundle,
};
use ef_voice_emote_director::weather_and_commercial_cues::{
    LapidaryFanfareCue, WeatherBanterCue, WeatherCommercialCueBundle,
    build_weather_commercial_cue_bundle, schedule_lapidary_fanfare_cue,
    schedule_weather_banter_cue,
};
use ef_voice_emote_director::{
    DistributionProfile as VoiceDistributionProfile, GemIntaglioTier, PersonaId, WeatherCondition,
};

/// Canonical narrator UUID enforced as fallback under `DistributionProfile::Commercial`.
pub const G124_COMMERCIAL_FALLBACK_NARRATOR_UUID: &str = COMMERCIAL_FALLBACK_NARRATOR_UUID;

/// Basis-point ceiling for audio, haptic, and weather intensity fields (`100.00%`).
pub const MAX_AUDIO_BPS: u16 = 10_000;

/// Maximum queued transient weather or lapidary voice cues retained in memory.
pub const MAX_QUEUED_VOICE_CUES: usize = 128;

/// Converts a unit float (`0.0..=1.0`) into basis points (`0..=10_000`), mapping
/// non-finite values (`NaN`, infinities) deterministically to `0`.
#[must_use]
pub fn unit_float_to_bps(value: f32) -> u32 {
    if !value.is_finite() {
        return 0;
    }
    (value.clamp(0.0, 1.0) * f32::from(MAX_AUDIO_BPS)) as u32
}

/// Clamps thunder distance in meters to `[0, MAX_THUNDER_DISTANCE_M]`.
#[must_use]
pub const fn clamp_thunder_distance_m(distance_m: u32) -> u32 {
    if distance_m > MAX_THUNDER_DISTANCE_M {
        MAX_THUNDER_DISTANCE_M
    } else {
        distance_m
    }
}

/// Clamps an audio or haptic intensity in basis points to `[0, MAX_AUDIO_BPS]`.
#[must_use]
pub const fn clamp_audio_bps(bps: u16) -> u16 {
    if bps > MAX_AUDIO_BPS {
        MAX_AUDIO_BPS
    } else {
        bps
    }
}

/// Ordered system sets executed by [`G124ProgressionAudioBridgePlugin`] during `Update`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum G124ProgressionAudioSystems {
    /// Refreshes Rule-0 privacy badges, starter-deck protection badges, and vault telemetry.
    SyncProgressionAndVault,
    /// Syncs weather/motion/listening preferences into playmat showcase and spatial audio/haptics.
    SyncCosmeticsAndHaptics,
    /// Rebuilds commercial-safe voice cue bundle and deterministic FNV-1a snapshot digest.
    SyncVoiceAndDigest,
}

/// Motion and haptic accessibility preferences mirrored from live settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct G124AccessibilityPrefs {
    /// Caps lightning flash tint and visual motion spikes.
    pub reduced_motion: bool,
    /// Caps haptic rumble intensity for sensitive/accessible play.
    pub reduced_haptics: bool,
}

/// Consolidated Bevy ECS resource uniting all five G124 progression, cosmetic, haptic, and voice modules.
#[derive(Resource, Debug, Clone)]
pub struct G124ProgressionAudioBridgeState {
    /// Active Rule-0 override configuration for deckbuilder privacy/override badge generation.
    pub rule0_payload: Rule0OverridePayload,
    /// Active decklist visibility (`Closed` default keeps opponents from inspecting lists).
    pub decklist_visibility: DecklistVisibility,
    /// Derived Rule-0 privacy pill for deckbuilder UI.
    pub privacy_badge: Rule0PrivacyBadge,
    /// Derived Rule-0 custom banlist/policy override pills.
    pub override_badges: Vec<CustomBanlistOverrideBadge>,
    /// Active starter deck identifier tracked by protection badge evaluation.
    pub starter_deck_id: String,
    /// Active starter deck card provenance tuples.
    pub starter_cards: Vec<(String, CardProvenance)>,
    /// Derived unloseable starter-deck protection badge.
    pub starter_protection_badge: StarterProtectionUxBadge,
    /// Persistent player account separating starters, learned designs, and raid satchel.
    pub lapidary_stash: LapidaryStashAccount,
    /// Active distribution profile governing fail-closed commercial licensing gates.
    pub distribution_profile: VoiceDistributionProfile,
    /// Active story chapter index for fail-closed Book 5A spoiler scrubbing.
    pub current_chapter: u16,
    /// Active persona speaker for reactive weather and lapidary voice cues.
    pub active_persona: PersonaId,
    /// Marks the active persona voice as a non-commercial clone (triggers fallback in Commercial).
    pub is_non_commercial_clone: bool,
    /// Active spatial audio/haptic output profile.
    pub spatial_profile: SpatialAudioProfile,
    /// Motion and haptic accessibility flags synced from `G115UnifiedGuiState`.
    pub accessibility: G124AccessibilityPrefs,
    /// Current weather playmat visual input.
    pub weather_input: PlaymatWeatherInput,
    /// Most recently computed weather-playmat and intaglio-sleeve showcase report.
    pub showcase_report: WeatherIntaglioShowcaseReport,
    /// Active bolt-to-listener distance in meters (`343 m` -> `1_000 ms` propagation delay).
    pub thunder_distance_m: u32,
    /// Active thunder intensity in basis points (`0..=10_000`).
    pub thunder_intensity_bps: u16,
    /// Post-arrival character reaction pause in milliseconds.
    pub thunder_reaction_lag_ms: u32,
    /// Active lapidary spatial cue tier.
    pub lapidary_cue_tier: LapidaryCueTier,
    /// Active voice fanfare intaglio tier.
    pub lapidary_fanfare_tier: GemIntaglioTier,
    /// Most recently computed thunder audio/haptic cue.
    pub thunder_cue: Option<ThunderAudioHapticCue>,
    /// Most recently computed lapidary reveal audio/haptic cue.
    pub lapidary_reveal_cue: Option<LapidaryRevealCue>,
    /// Most recently computed combined spatial audio/haptic bundle.
    pub last_cue_bundle: Option<WeatherLapidaryCueBundle>,
    /// Fast-forward auto-pass audio cue throttle.
    pub autopass_throttle: AutoPassTickThrottle,
    /// Queued weather banter cues awaiting/completing commercial routing and spoiler scrubbing.
    pub weather_cues: Vec<WeatherBanterCue>,
    /// Queued lapidary fanfare cues awaiting/completing commercial routing and spoiler scrubbing.
    pub lapidary_cues: Vec<LapidaryFanfareCue>,
    /// Latest consolidated voice cue bundle and digest.
    pub voice_bundle: Option<WeatherCommercialCueBundle>,
    /// Dirty flag triggering recomputation on the next update tick.
    pub dirty: bool,
    /// Total completed bridge update ticks.
    pub tick_count: u64,
    /// Deterministic FNV-1a 64-bit snapshot digest across all five wired modules.
    pub snapshot_digest: u64,
}

impl Default for G124ProgressionAudioBridgeState {
    fn default() -> Self {
        let rule0_payload = Rule0OverridePayload::from_format_defaults(FormatId::Commander);
        let decklist_visibility = DecklistVisibility::Closed;
        let (privacy_badge, override_badges) =
            build_rule0_privacy_and_override_badges(&rule0_payload, decklist_visibility);
        let starter_deck_id = "starter-core-001".to_owned();
        let starter_cards = Vec::new();
        let starter_protection_badge =
            evaluate_starter_deck_protection_badge(&starter_deck_id, &starter_cards);
        let distribution_profile = VoiceDistributionProfile::Commercial;
        let weather_input = PlaymatWeatherInput {
            kind: PlaymatWeatherKind::ClearDay,
            rain_intensity_bps: 0,
            fog_density_bps: 0,
            flash_intensity_bps: 0,
            reduced_motion: false,
        };
        let showcase_report =
            build_weather_intaglio_showcase(cosmetics_profile(distribution_profile), weather_input);

        let mut state = Self {
            rule0_payload,
            decklist_visibility,
            privacy_badge,
            override_badges,
            starter_deck_id,
            starter_cards,
            starter_protection_badge,
            lapidary_stash: LapidaryStashAccount::default(),
            distribution_profile,
            current_chapter: 1,
            active_persona: PersonaId::Stelle,
            is_non_commercial_clone: false,
            spatial_profile: SpatialAudioProfile::HeadphoneBinauralHrtf,
            accessibility: G124AccessibilityPrefs::default(),
            weather_input,
            showcase_report,
            thunder_distance_m: 343,
            thunder_intensity_bps: 7_500,
            thunder_reaction_lag_ms: 180,
            lapidary_cue_tier: LapidaryCueTier::StandardCut,
            lapidary_fanfare_tier: GemIntaglioTier::None,
            thunder_cue: None,
            lapidary_reveal_cue: None,
            last_cue_bundle: None,
            autopass_throttle: AutoPassTickThrottle::new(DEFAULT_AUTOPASS_TICK_INTERVAL_MS),
            weather_cues: Vec::new(),
            lapidary_cues: Vec::new(),
            voice_bundle: None,
            dirty: true,
            tick_count: 0,
            snapshot_digest: 0,
        };
        let _ = state.recompute_digest();
        state
    }
}

impl G124ProgressionAudioBridgeState {
    /// Updates Rule-0 override payload and decklist visibility, marking the bridge dirty.
    pub fn set_rule0_privacy(
        &mut self,
        payload: Rule0OverridePayload,
        visibility: DecklistVisibility,
    ) {
        self.rule0_payload = payload;
        self.decklist_visibility = visibility;
        self.dirty = true;
    }

    /// Updates starter deck card provenance inputs used for unloseable badge evaluation.
    pub fn set_starter_deck_cards(
        &mut self,
        deck_id: impl Into<String>,
        cards: Vec<(String, CardProvenance)>,
    ) {
        self.starter_deck_id = deck_id.into();
        self.starter_cards = cards;
        self.dirty = true;
    }

    /// Recomputes Rule-0 privacy/override badges and starter-deck protection badge immediately.
    pub fn refresh_progression_badges(&mut self) {
        let (privacy, overrides) =
            build_rule0_privacy_and_override_badges(&self.rule0_payload, self.decklist_visibility);
        self.privacy_badge = privacy;
        self.override_badges = overrides;
        self.starter_protection_badge =
            evaluate_starter_deck_protection_badge(&self.starter_deck_id, &self.starter_cards);
    }

    /// Clears transient per-match audio, haptic, and voice cues while preserving
    /// persistent vault, Rule-0 privacy, accessibility, and licensing settings.
    pub fn reset_for_match_restart(&mut self) {
        self.thunder_cue = None;
        self.lapidary_reveal_cue = None;
        self.last_cue_bundle = None;
        self.weather_cues.clear();
        self.lapidary_cues.clear();
        self.voice_bundle = None;
        self.autopass_throttle = AutoPassTickThrottle::new(self.autopass_throttle.min_interval_ms);
        self.refresh_progression_badges();
        let _ = self.recompute_digest();
        self.dirty = true;
    }

    /// Schedules a speed-of-sound (`343 m/s`) thunder haptic/audio cue paired with a
    /// commercial-safe, spoiler-scrubbed weather banter cue.
    pub fn trigger_thunder_event(
        &mut self,
        cue_id: impl Into<String>,
        distance_m: u32,
        intensity_bps: u16,
        reaction_lag_ms: u32,
        custom_line: Option<&str>,
    ) {
        let clamped_distance_m = clamp_thunder_distance_m(distance_m);
        let clamped_intensity_bps = clamp_audio_bps(intensity_bps);
        self.thunder_distance_m = clamped_distance_m;
        self.thunder_intensity_bps = clamped_intensity_bps;
        self.thunder_reaction_lag_ms = reaction_lag_ms;
        let rain_muffle_bps = self.showcase_report.weather.rain_ripple_bps;
        let bundle = WeatherLapidaryCueBundle::build(
            clamped_distance_m,
            clamped_intensity_bps,
            rain_muffle_bps,
            self.lapidary_cue_tier,
            self.spatial_profile,
            self.accessibility.reduced_haptics,
        );
        self.thunder_cue = Some(bundle.thunder_cue);
        self.last_cue_bundle = Some(bundle);

        let voice_cue = schedule_weather_banter_cue(
            cue_id,
            WeatherCondition::Thunderstorm,
            clamped_distance_m,
            reaction_lag_ms,
            self.active_persona,
            self.is_non_commercial_clone,
            self.distribution_profile,
            self.current_chapter,
            custom_line,
        );
        self.weather_cues.push(voice_cue);
        let overflow = self
            .weather_cues
            .len()
            .saturating_sub(MAX_QUEUED_VOICE_CUES);
        if overflow > 0 {
            self.weather_cues.drain(..overflow);
        }
        self.dirty = true;
    }

    /// Schedules a synchronized lapidary reveal chime/haptic cue paired with a
    /// commercial-safe, spoiler-scrubbed voice fanfare cue.
    pub fn trigger_lapidary_reveal(
        &mut self,
        cue_id: impl Into<String>,
        cue_tier: LapidaryCueTier,
        fanfare_tier: GemIntaglioTier,
        custom_callout: Option<&str>,
    ) {
        self.lapidary_cue_tier = cue_tier;
        self.lapidary_fanfare_tier = fanfare_tier;
        let rain_muffle_bps = self.showcase_report.weather.rain_ripple_bps;
        let bundle = WeatherLapidaryCueBundle::build(
            clamp_thunder_distance_m(self.thunder_distance_m),
            clamp_audio_bps(self.thunder_intensity_bps),
            rain_muffle_bps,
            cue_tier,
            self.spatial_profile,
            self.accessibility.reduced_haptics,
        );
        self.lapidary_reveal_cue = Some(bundle.lapidary_cue);
        self.last_cue_bundle = Some(bundle);

        let fanfare = schedule_lapidary_fanfare_cue(
            cue_id,
            fanfare_tier,
            self.active_persona,
            self.is_non_commercial_clone,
            self.distribution_profile,
            self.current_chapter,
            custom_callout,
        );
        self.lapidary_cues.push(fanfare);
        let overflow = self
            .lapidary_cues
            .len()
            .saturating_sub(MAX_QUEUED_VOICE_CUES);
        if overflow > 0 {
            self.lapidary_cues.drain(..overflow);
        }
        self.dirty = true;
    }

    /// Computes and stores a deterministic FNV-1a 64-bit snapshot digest across all five modules.
    pub fn recompute_digest(&mut self) -> u64 {
        let mut buf = Vec::with_capacity(256);
        buf.extend_from_slice(self.privacy_badge.label.as_bytes());
        buf.push(u8::from(self.privacy_badge.exposes_mainboard_to_opponents));
        buf.extend_from_slice(&(self.override_badges.len() as u64).to_le_bytes());
        buf.extend_from_slice(self.starter_protection_badge.deck_id.as_bytes());
        buf.extend_from_slice(
            &(self.starter_protection_badge.protected_card_count as u64).to_le_bytes(),
        );
        buf.extend_from_slice(self.lapidary_stash.digest_hex().as_bytes());
        buf.extend_from_slice(self.showcase_report.digest_hex.as_bytes());
        buf.extend_from_slice(&(self.showcase_report.blocked_fallback_count as u64).to_le_bytes());
        buf.extend_from_slice(self.spatial_profile.as_str().as_bytes());
        buf.push(u8::from(self.accessibility.reduced_motion));
        buf.push(u8::from(self.accessibility.reduced_haptics));
        if let Some(ref bundle) = self.last_cue_bundle {
            buf.extend_from_slice(&bundle.digest.to_le_bytes());
        }
        if let Some(ref thunder) = self.thunder_cue {
            buf.extend_from_slice(&thunder.arrival_delay_ms.to_le_bytes());
        }
        if let Some(ref voice) = self.voice_bundle {
            buf.extend_from_slice(&voice.digest_fnv1a.to_le_bytes());
        }
        buf.extend_from_slice(&self.current_chapter.to_le_bytes());
        let digest = fnv1a_64(&buf);
        self.snapshot_digest = digest;
        self.dirty = false;
        digest
    }

    /// Returns a compact serializable summary snapshot of the live bridge state.
    #[must_use]
    pub fn summary(&self) -> G124ProgressionAudioSummarySnapshot {
        G124ProgressionAudioSummarySnapshot {
            decklist_exposes_mainboard: self.privacy_badge.exposes_mainboard_to_opponents,
            override_badge_count: self.override_badges.len(),
            protected_starter_cards: self.starter_protection_badge.protected_card_count,
            starter_vault_deck_count: self.lapidary_stash.starter_vault.len(),
            learned_design_count: self.lapidary_stash.design_registry.len(),
            blocked_cosmetic_fallback_count: self.showcase_report.blocked_fallback_count,
            reduced_motion: self.accessibility.reduced_motion,
            thunder_delay_ms: self.thunder_cue.map(|cue| cue.arrival_delay_ms),
            weather_cue_count: self.weather_cues.len(),
            lapidary_cue_count: self.lapidary_cues.len(),
            snapshot_digest: self.snapshot_digest,
        }
    }
}

/// Pure serializable summary snapshot exported for telemetry and QA assertions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct G124ProgressionAudioSummarySnapshot {
    pub decklist_exposes_mainboard: bool,
    pub override_badge_count: usize,
    pub protected_starter_cards: usize,
    pub starter_vault_deck_count: usize,
    pub learned_design_count: usize,
    pub blocked_cosmetic_fallback_count: usize,
    pub reduced_motion: bool,
    pub thunder_delay_ms: Option<u32>,
    pub weather_cue_count: usize,
    pub lapidary_cue_count: usize,
    pub snapshot_digest: u64,
}

/// Idempotent Bevy `0.20.1` plugin wiring all five G124 progression, cosmetic, haptic, and voice modules.
#[derive(Debug, Clone, Copy, Default)]
pub struct G124ProgressionAudioBridgePlugin;

impl Plugin for G124ProgressionAudioBridgePlugin {
    fn build(&self, app: &mut App) {
        if !app
            .world()
            .contains_resource::<G124ProgressionAudioBridgeState>()
        {
            app.init_resource::<G124ProgressionAudioBridgeState>();
        }

        app.configure_sets(
            Update,
            (
                G124ProgressionAudioSystems::SyncProgressionAndVault,
                G124ProgressionAudioSystems::SyncCosmeticsAndHaptics,
                G124ProgressionAudioSystems::SyncVoiceAndDigest,
            )
                .chain(),
        )
        .add_systems(
            Update,
            sync_g124_progression_and_vault_system
                .in_set(G124ProgressionAudioSystems::SyncProgressionAndVault),
        )
        .add_systems(
            Update,
            sync_g124_cosmetics_and_haptics_system
                .in_set(G124ProgressionAudioSystems::SyncCosmeticsAndHaptics),
        )
        .add_systems(
            Update,
            sync_g124_voice_and_digest_system
                .in_set(G124ProgressionAudioSystems::SyncVoiceAndDigest),
        );
    }
}

/// Recomputes Rule-0 privacy/override badges and unloseable starter-deck protection badges.
pub fn sync_g124_progression_and_vault_system(mut state: ResMut<G124ProgressionAudioBridgeState>) {
    if !state.dirty {
        return;
    }
    state.refresh_progression_badges();
}

/// Mirrors `reduced_motion` and listening mode from `G115UnifiedGuiState` and weather presets
/// from `WeatherDirector` (when mounted), then rebuilds the showcase report.
pub fn sync_g124_cosmetics_and_haptics_system(
    unified: Option<Res<G115UnifiedGuiState>>,
    weather: Option<Res<WeatherDirector>>,
    mut state: ResMut<G124ProgressionAudioBridgeState>,
) {
    if let Some(g115) = unified {
        if state.accessibility.reduced_motion != g115.last_reduced_motion {
            state.accessibility.reduced_motion = g115.last_reduced_motion;
            state.accessibility.reduced_haptics = g115.last_reduced_motion;
            state.weather_input.reduced_motion = g115.last_reduced_motion;
            state.dirty = true;
        }
        let target_profile = settings_listening_to_spatial(g115.last_listening_mode);
        if state.spatial_profile != target_profile {
            state.spatial_profile = target_profile;
            state.dirty = true;
        }
    }

    if let Some(director) = weather {
        let kind = map_weather_preset_to_playmat(director.active_preset);
        let rain_bps = unit_float_to_bps(director.current.rain_intensity);
        let fog_bps = unit_float_to_bps(director.current.fog_density);
        if state.weather_input.kind != kind
            || state.weather_input.rain_intensity_bps != rain_bps
            || state.weather_input.fog_density_bps != fog_bps
        {
            state.weather_input.kind = kind;
            state.weather_input.rain_intensity_bps = rain_bps;
            state.weather_input.fog_density_bps = fog_bps;
            state.dirty = true;
        }
    }

    if !state.dirty {
        return;
    }

    state.weather_input.rain_intensity_bps = state
        .weather_input
        .rain_intensity_bps
        .min(u32::from(MAX_AUDIO_BPS));
    state.weather_input.fog_density_bps = state
        .weather_input
        .fog_density_bps
        .min(u32::from(MAX_AUDIO_BPS));
    state.weather_input.flash_intensity_bps = state
        .weather_input
        .flash_intensity_bps
        .min(u32::from(MAX_AUDIO_BPS));

    state.showcase_report = build_weather_intaglio_showcase(
        cosmetics_profile(state.distribution_profile),
        state.weather_input,
    );
}

/// Rebuilds the commercial-safe voice cue bundle, updates deterministic digest, and increments tick.
pub fn sync_g124_voice_and_digest_system(mut state: ResMut<G124ProgressionAudioBridgeState>) {
    if state.dirty {
        let bundle = build_weather_commercial_cue_bundle(
            state.distribution_profile,
            state.current_chapter,
            state.weather_cues.clone(),
            state.lapidary_cues.clone(),
        );
        state.voice_bundle = Some(bundle);
        let _ = state.recompute_digest();
    }
    state.tick_count = state.tick_count.wrapping_add(1);
}

#[inline]
const fn cosmetics_profile(profile: VoiceDistributionProfile) -> CosmeticsDistributionProfile {
    match profile {
        VoiceDistributionProfile::Commercial => CosmeticsDistributionProfile::Commercial,
        VoiceDistributionProfile::NonCommercial => CosmeticsDistributionProfile::NonCommercial,
    }
}

#[inline]
const fn settings_listening_to_spatial(mode: SettingsListeningMode) -> SpatialAudioProfile {
    match mode {
        SettingsListeningMode::HeadphonesBinaural => SpatialAudioProfile::HeadphoneBinauralHrtf,
        SettingsListeningMode::SpeakersStereo => SpatialAudioProfile::StereoSpeakers,
    }
}

#[inline]
const fn map_weather_preset_to_playmat(preset: WeatherPreset) -> PlaymatWeatherKind {
    match preset {
        WeatherPreset::Clear | WeatherPreset::Overcast => PlaymatWeatherKind::ClearDay,
        WeatherPreset::Drizzle | WeatherPreset::DenseFog => PlaymatWeatherKind::MistyRain,
        WeatherPreset::Downpour | WeatherPreset::AshStorm => PlaymatWeatherKind::DownpourStorm,
        WeatherPreset::Thunderstorm => PlaymatWeatherKind::ThunderstormPeak,
        WeatherPreset::Blizzard => PlaymatWeatherKind::SnowWhiteout,
    }
}
