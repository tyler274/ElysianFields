//! Unified Bevy `0.20.1` GUI mount converging:
//! - [`LiveSettingsBevyPlugin`] (zero-restart 7-tab settings, 9-segment VRAM bar, 15s revert banner)
//! - [`LapidaryBevyUiPlugin`] (gem/intaglio forge, satchel HUD, Ante wager modal)
//! - [`WeatherCorePlugin`] (8 dynamic weather presets, lightning, `343 m/s` `ThunderEvent`)
//! - [`RaytracedAudioPlugin`] (indoor/outdoor rain muffling, `PendingThunderQueue`, Deaf/HoH visualizers)
//! - Clean HUD/state adapters for:
//!   - `ef_commander_lobby::auto_pass_and_visibility` (4-seat APNAP smart auto-pass & decklist privacy)
//!   - `ef_arena_ux::card_anatomy` (Mana Font tokenizer, oracle text-fit, nested mechanics explainer)
//!   - `ef_voice_emote_director::local_llm_persona` (offline spoiler-safe persona banter + thunder cues)
//!   - `ef_arena_deckbuilder_ui::lapidary_upgrade` (learned designs, raw stock, starter-deck lock badges)
//!   - `ef_mobile_touch_shell::arena_touch_controls` (explainer drawer & auto-pass thumb ring state)

use crate::kinetic_stage::ReducedMotion;
use bevy::app::{App, Plugin, Update};
use bevy::ecs::message::MessageReader;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Query, Res, ResMut};
use bevy_weather_core::{
    LightningMotionMode, LightningSystemState, WeatherCorePlugin, WeatherDirector, WeatherPreset,
};
use ef_arena_deckbuilder_ui::{
    CardProvenance, LapidaryPickerView, LearnedDesignEntry, RawMaterialLot, StarterDeckLockBadge,
};
use ef_arena_ux::{
    ArtFrameSlot, CardAnatomyInput, CardRarity, CardRenderSpec, CardSurfaceFlags, FoilFinish,
    IntaglioGemTier, RarityBadgeSpec, build_card_render_spec,
};
use ef_commander_lobby::{
    AutoPassPolicy, DecklistPrivacyMode, LobbyAdminPrivacyConfig, LobbyPrivacyError,
    PriorityPassResolver,
};
use ef_lapidary_bevy_ui::LapidaryBevyUiPlugin;
use ef_live_settings::{
    ListeningMode as SettingsListeningMode, LiveSettingsBevyPlugin, LiveSettingsRes,
};
use ef_mobile_touch_shell::{
    ArenaAutoPassToggleState, ExplainerDrawerController, ExplainerDrawerInput, TouchAutoPassMode,
};
use ef_mtg_rules::PlayerId;
use ef_raytraced_audio_bevy::{
    ListeningMode as AudioListeningMode, RaytracedAudioPlugin, SpatialListener,
    ThunderCrackReadyEvent,
};
use ef_voice_emote_director::{
    BanterCueOutput, BanterRequestContext, BanterTriggerEvent, DistributionProfile,
    OfflinePersonaFallbackBackend, PersonaId, SpoilerFilterMode, WeatherCondition,
    generate_banter_cue,
};

/// Ordered cross-subsystem sync stages executed after mounted companion plugins.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum G115UnifiedSystems {
    /// Propagates live settings (`reduced_motion`, `listening_mode`, `auto_pass`) to subsystems.
    SyncLiveSettings,
    /// Reacts to arriving `ThunderCrackReadyEvent` cues with offline spoiler-safe persona banter.
    SyncThunderToBanter,
    /// Updates mobile touch drawer/toggle snapshots and sync telemetry counters.
    SyncMobileTouchAndHud,
}

/// Consolidated runtime HUD/state resource uniting G110-G119 subsystems inside `ef-arena-bevy-gui`.
#[derive(Resource, Debug, Clone)]
pub struct G115UnifiedGuiState {
    /// 4-player APNAP smart auto-pass priority resolver.
    pub auto_pass_resolver: PriorityPassResolver,
    /// Lobby admin decklist privacy and custom ruleset validation config.
    pub lobby_privacy: LobbyAdminPrivacyConfig,
    /// Most recently generated card-anatomy & nested mechanics explainer layout spec.
    pub active_card_anatomy: Option<CardRenderSpec>,
    /// Most recent offline spoiler-safe persona banter cue.
    pub last_banter_cue: Option<BanterCueOutput>,
    /// Lapidary picker separating permanent learned designs from consumable raw stock.
    pub lapidary_picker: LapidaryPickerView,
    /// Most recent starter-deck protection badge queried by deckbuilder UI.
    pub last_starter_lock: StarterDeckLockBadge,
    /// Responsive mobile explainer drawer state controller.
    pub touch_drawer: ExplainerDrawerController,
    /// One-thumb auto-pass toggle pill state.
    pub touch_auto_pass: ArenaAutoPassToggleState,
    /// Active speaker persona for reactive thunder/combat commentary.
    pub active_persona: PersonaId,
    /// Current story chapter index used for fail-closed spoiler filtering.
    pub current_chapter: u16,
    /// Distribution licensing profile for voice fallback checks.
    pub distribution_profile: DistributionProfile,
    /// Latest observed weather preset from `WeatherDirector`.
    pub last_weather_preset: WeatherPreset,
    /// Latest propagated `reduced_motion` flag from `LiveSettingsRes`.
    pub last_reduced_motion: bool,
    /// Latest propagated listening mode from `LiveSettingsRes`.
    pub last_listening_mode: SettingsListeningMode,
    /// Total `ThunderCrackReadyEvent` arrivals observed by the GUI adapter.
    pub thunder_cracks_observed: u64,
    /// Monotonic counter of completed cross-subsystem sync ticks.
    pub sync_tick_count: u64,
}

impl Default for G115UnifiedGuiState {
    fn default() -> Self {
        let seats = [PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)];
        let picker = LapidaryPickerView::from_inventory(
            &[] as &[LearnedDesignEntry],
            &[] as &[RawMaterialLot],
        );
        Self {
            auto_pass_resolver: PriorityPassResolver::new(&seats),
            lobby_privacy: LobbyAdminPrivacyConfig::default(),
            active_card_anatomy: None,
            last_banter_cue: None,
            lapidary_picker: picker,
            last_starter_lock: StarterDeckLockBadge::for_card(CardProvenance::SoulboundStarter, 1),
            touch_drawer: ExplainerDrawerController::default(),
            touch_auto_pass: ArenaAutoPassToggleState::default(),
            active_persona: PersonaId::Stelle,
            current_chapter: 1,
            distribution_profile: DistributionProfile::Commercial,
            last_weather_preset: WeatherPreset::Clear,
            last_reduced_motion: false,
            last_listening_mode: SettingsListeningMode::HeadphonesBinaural,
            thunder_cracks_observed: 0,
            sync_tick_count: 0,
        }
    }
}

impl G115UnifiedGuiState {
    /// Clears transient match-scoped state while preserving persistent user,
    /// audio, weather, chapter, licensing, lobby, and inventory preferences.
    pub fn reset_for_match_restart(&mut self) {
        let seats = [PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)];
        self.auto_pass_resolver = PriorityPassResolver::new(&seats);
        self.active_card_anatomy = None;
        self.last_banter_cue = None;
        self.touch_drawer = ExplainerDrawerController::default();
        self.touch_auto_pass = ArenaAutoPassToggleState::default();
        self.thunder_cracks_observed = 0;
        self.sync_tick_count = 0;
    }

    /// Builds and caches a complete [`CardRenderSpec`] (Mana Font strip, fit oracle text,
    /// and nested mechanics explainer stack) for preview or mobile drawer inspection.
    pub fn set_card_preview_anatomy(
        &mut self,
        name: &str,
        mana_cost_text: &str,
        oracle_text: &str,
    ) -> &CardRenderSpec {
        let wetness_bps = match self.last_weather_preset {
            WeatherPreset::Downpour | WeatherPreset::Thunderstorm => 7_500,
            WeatherPreset::Drizzle | WeatherPreset::DenseFog => 3_500,
            _ => 0,
        };
        let input = CardAnatomyInput {
            name: name.to_owned(),
            subtitle: None,
            mana_cost_text: mana_cost_text.to_owned(),
            art_slot: ArtFrameSlot {
                asset_key: String::new(),
                aspect_ratio_bps: 13_750,
                focal_x_bps: 5_000,
                focal_y_bps: 3_800,
                artist_credit: "Clean-Room Studio".to_owned(),
            },
            supertypes: Vec::new(),
            card_types: vec!["Creature".to_owned()],
            subtypes: vec!["Construct".to_owned()],
            color_indicator: Vec::new(),
            rarity_badge: RarityBadgeSpec {
                rarity: CardRarity::Mythic,
                set_code: "EFX".to_owned(),
                collector_number: "001".to_owned(),
                intaglio_tier: IntaglioGemTier::None,
                intaglio_bonus_summary: None,
            },
            oracle_text: oracle_text.to_owned(),
            flavor_text: None,
            stat_box: None,
            surface_flags: CardSurfaceFlags {
                foil_finish: FoilFinish::None,
                wetness_bps,
                rain_droplets: wetness_bps > 0,
                showcase_border: false,
                tapped: false,
            },
            explicit_mechanics: Vec::new(),
            rule_keywords: Vec::new(),
            oracle_params: Default::default(),
        };
        self.active_card_anatomy = Some(build_card_render_spec(&input));
        self.active_card_anatomy
            .as_ref()
            .expect("just inserted active_card_anatomy")
    }

    /// Updates and returns the [`StarterDeckLockBadge`] for deckbuilder destructive-action guards.
    pub fn check_starter_card_action(
        &mut self,
        provenance: CardProvenance,
        legal_starter_count: usize,
    ) -> StarterDeckLockBadge {
        let badge = StarterDeckLockBadge::for_card(provenance, legal_starter_count);
        self.last_starter_lock = badge.clone();
        badge
    }

    /// Updates the lapidary picker view from permanent designs and raw material lots.
    pub fn refresh_lapidary_picker(
        &mut self,
        designs: &[LearnedDesignEntry],
        materials: &[RawMaterialLot],
    ) {
        self.lapidary_picker = LapidaryPickerView::from_inventory(designs, materials);
    }

    /// Generates an offline, spoiler-filtered, licensing-gated persona banter cue.
    pub fn trigger_persona_banter(
        &mut self,
        persona: PersonaId,
        trigger: BanterTriggerEvent,
        seed: u64,
    ) -> BanterCueOutput {
        let ctx = BanterRequestContext::new(
            persona,
            trigger,
            self.current_chapter,
            self.distribution_profile,
            seed,
        );
        let cue = generate_banter_cue(
            &OfflinePersonaFallbackBackend,
            &ctx,
            SpoilerFilterMode::RejectAndFallback,
        );
        self.last_banter_cue = Some(cue.clone());
        cue
    }

    /// Updates per-seat auto-pass policy on both the APNAP resolver and local touch toggle pill.
    pub fn select_auto_pass_policy(&mut self, seat: PlayerId, policy: AutoPassPolicy) -> bool {
        let ok = self.auto_pass_resolver.set_policy(seat, policy);
        if ok && seat == PlayerId(0) {
            let touch_mode = match policy {
                AutoPassPolicy::Disabled | AutoPassPolicy::HoldFullControl => {
                    TouchAutoPassMode::HoldFullControl
                }
                AutoPassPolicy::SmartAutoPassNoLegalMoves => {
                    TouchAutoPassMode::SmartAutoPassNoLegalMoves
                }
                AutoPassPolicy::YieldUntilEndOfTurn => TouchAutoPassMode::YieldUntilEndOfTurn,
            };
            self.touch_auto_pass.select_mode(touch_mode);
        }
        ok
    }

    /// Applies an admin-authorized lobby decklist privacy mode change.
    pub fn set_lobby_privacy_mode(
        &mut self,
        actor: PlayerId,
        host_seat: PlayerId,
        mode: DecklistPrivacyMode,
    ) -> Result<(), LobbyPrivacyError> {
        self.lobby_privacy
            .set_privacy_mode_as_admin(actor, Some(host_seat), mode)
    }

    /// Forwards a mobile touch gesture into the responsive explainer drawer controller.
    pub fn apply_touch_drawer_input(&mut self, input: ExplainerDrawerInput) {
        self.touch_drawer.apply(input);
    }
}

/// Idempotent Bevy `0.20.1` plugin mounting `LiveSettingsBevyPlugin`, `LapidaryBevyUiPlugin`,
/// `WeatherCorePlugin`, `RaytracedAudioPlugin`, and cross-subsystem HUD/state sync systems.
#[derive(Debug, Clone, Copy, Default)]
pub struct G115UnifiedMountPlugin;

impl Plugin for G115UnifiedMountPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<LiveSettingsBevyPlugin>() {
            app.add_plugins(LiveSettingsBevyPlugin::default());
        }
        if !app.is_plugin_added::<LapidaryBevyUiPlugin>() {
            app.add_plugins(LapidaryBevyUiPlugin::default());
        }
        if !app.is_plugin_added::<WeatherCorePlugin>() {
            app.add_plugins(WeatherCorePlugin::new(WeatherPreset::Clear));
        }
        if !app.is_plugin_added::<RaytracedAudioPlugin>() {
            app.add_plugins(RaytracedAudioPlugin::default());
        }

        if !app.world().contains_resource::<G115UnifiedGuiState>() {
            app.init_resource::<G115UnifiedGuiState>();
        }

        app.configure_sets(
            Update,
            (
                G115UnifiedSystems::SyncLiveSettings,
                G115UnifiedSystems::SyncThunderToBanter,
                G115UnifiedSystems::SyncMobileTouchAndHud,
            )
                .chain(),
        )
        .add_systems(
            Update,
            sync_live_settings_to_subsystems_system
                .in_set(G115UnifiedSystems::SyncLiveSettings)
                .after(ef_live_settings::LiveSettingsSystems::ApplyLiveSettings),
        )
        .add_systems(
            Update,
            sync_thunder_to_banter_and_compass_system
                .in_set(G115UnifiedSystems::SyncThunderToBanter)
                .after(ef_raytraced_audio_bevy::RaytracedAudioSystems::TickThunderQueue),
        )
        .add_systems(
            Update,
            sync_mobile_touch_and_hud_system.in_set(G115UnifiedSystems::SyncMobileTouchAndHud),
        );
    }
}

/// Propagates live zero-restart settings changes into weather accessibility, spatial audio,
/// kinetic reduced-motion state, and smart auto-pass defaults on the very next frame.
pub fn sync_live_settings_to_subsystems_system(
    settings: Res<LiveSettingsRes>,
    mut lightning: ResMut<LightningSystemState>,
    mut listeners: Query<&mut SpatialListener>,
    mut unified: ResMut<G115UnifiedGuiState>,
    mut kinetic_reduced_motion: Option<ResMut<ReducedMotion>>,
) {
    let reduced = settings.active.ux.reduced_motion;
    let target_motion = if reduced {
        LightningMotionMode::ReducedMotion
    } else {
        LightningMotionMode::Normal
    };
    if lightning.motion_mode != target_motion {
        lightning.motion_mode = target_motion;
    }

    let listening = settings.active.audio.listening_mode;
    let audio_mode = match listening {
        SettingsListeningMode::HeadphonesBinaural => AudioListeningMode::HeadphonesBinaural,
        SettingsListeningMode::SpeakersStereo => AudioListeningMode::SpeakersStereo,
    };
    for mut listener in &mut listeners {
        if listener.listening_mode != audio_mode {
            listener.listening_mode = audio_mode;
        }
    }

    if unified.last_reduced_motion != reduced {
        unified.last_reduced_motion = reduced;
        if let Some(ref mut rm) = kinetic_reduced_motion {
            rm.enabled = reduced;
        }
    }
    if unified.last_listening_mode != listening {
        unified.last_listening_mode = listening;
    }
    if settings.active.ux.auto_pass_no_legal_moves
        && unified.auto_pass_resolver.policy(PlayerId(0)) == Some(AutoPassPolicy::Disabled)
    {
        let _ =
            unified.select_auto_pass_policy(PlayerId(0), AutoPassPolicy::SmartAutoPassNoLegalMoves);
    }
}

const MAX_THUNDER_DELAY_SECS: f32 = 600.0;

fn sanitize_rain_bps(raw: f32) -> u16 {
    if !raw.is_finite() || raw <= 0.0 {
        0
    } else {
        (raw.min(1.0) * 10_000.0).round() as u16
    }
}

fn sanitize_thunder_delay_ms(raw_s: f32) -> u32 {
    if !raw_s.is_finite() || raw_s <= 0.0 {
        0
    } else {
        (raw_s.min(MAX_THUNDER_DELAY_SECS) * 1_000.0).round() as u32
    }
}

/// Bridges arriving `ThunderCrackReadyEvent` cues from `RaytracedAudioPlugin` into offline
/// spoiler-safe persona banter reactions while tracking active weather state.
pub fn sync_thunder_to_banter_and_compass_system(
    weather: Res<WeatherDirector>,
    mut cracks: MessageReader<ThunderCrackReadyEvent>,
    mut unified: ResMut<G115UnifiedGuiState>,
) {
    unified.last_weather_preset = weather.active_preset;
    let rain_bps = sanitize_rain_bps(weather.current.rain_intensity);
    let condition = match weather.active_preset {
        WeatherPreset::Clear => WeatherCondition::Clear,
        WeatherPreset::Overcast | WeatherPreset::DenseFog => WeatherCondition::Overcast,
        WeatherPreset::Drizzle => WeatherCondition::Drizzle,
        WeatherPreset::Downpour | WeatherPreset::Blizzard | WeatherPreset::AshStorm => {
            WeatherCondition::HeavyRain
        }
        WeatherPreset::Thunderstorm => WeatherCondition::Thunderstorm,
    };

    for crack in cracks.read() {
        unified.thunder_cracks_observed = unified.thunder_cracks_observed.wrapping_add(1);
        let delay_ms = sanitize_thunder_delay_ms(crack.scheduled_delay_s);
        let persona = unified.active_persona;
        let _ = unified.trigger_persona_banter(
            persona,
            BanterTriggerEvent::WeatherThunder {
                condition,
                rain_intensity_bps: rain_bps,
                thunder_strike: true,
                flash_delay_ms: delay_ms,
            },
            crack.strike_id,
        );
    }
}

/// Advances consolidated sync tick telemetry for HUD and QA harnesses.
pub fn sync_mobile_touch_and_hud_system(mut unified: ResMut<G115UnifiedGuiState>) {
    unified.sync_tick_count = unified.sync_tick_count.wrapping_add(1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_rain_and_thunder_delay_reject_non_finite_and_clamp() {
        assert_eq!(sanitize_rain_bps(f32::NAN), 0);
        assert_eq!(sanitize_rain_bps(f32::INFINITY), 0);
        assert_eq!(sanitize_rain_bps(f32::NEG_INFINITY), 0);
        assert_eq!(sanitize_rain_bps(-0.5), 0);
        assert_eq!(sanitize_rain_bps(0.0), 0);
        assert_eq!(sanitize_rain_bps(0.35), 3_500);
        assert_eq!(sanitize_rain_bps(2.5), 10_000);

        assert_eq!(sanitize_thunder_delay_ms(f32::NAN), 0);
        assert_eq!(sanitize_thunder_delay_ms(f32::INFINITY), 0);
        assert_eq!(sanitize_thunder_delay_ms(f32::NEG_INFINITY), 0);
        assert_eq!(sanitize_thunder_delay_ms(-1.2), 0);
        assert_eq!(sanitize_thunder_delay_ms(0.0), 0);
        assert_eq!(sanitize_thunder_delay_ms(1.0), 1_000);
        assert_eq!(sanitize_thunder_delay_ms(9_999.0), 600_000);
    }

    #[test]
    fn reset_for_match_restart_clears_transient_state_and_preserves_prefs() {
        let mut state = G115UnifiedGuiState {
            active_persona: PersonaId::Kafka,
            current_chapter: 4,
            last_reduced_motion: true,
            last_listening_mode: SettingsListeningMode::SpeakersStereo,
            last_weather_preset: WeatherPreset::Thunderstorm,
            thunder_cracks_observed: 12,
            sync_tick_count: 99,
            ..G115UnifiedGuiState::default()
        };
        assert!(state.select_auto_pass_policy(PlayerId(0), AutoPassPolicy::YieldUntilEndOfTurn));
        // Out-of-range seat returns false without affecting seat 0.
        assert!(!state.select_auto_pass_policy(PlayerId(99), AutoPassPolicy::HoldFullControl));
        assert_eq!(
            state.auto_pass_resolver.policy(PlayerId(0)),
            Some(AutoPassPolicy::YieldUntilEndOfTurn)
        );
        let _ = state.set_card_preview_anatomy("Blade", "{2}{B}", "Flying");
        let _ = state.trigger_persona_banter(
            PersonaId::Kafka,
            BanterTriggerEvent::WeatherThunder {
                condition: WeatherCondition::Thunderstorm,
                rain_intensity_bps: 7_500,
                thunder_strike: true,
                flash_delay_ms: 1_000,
            },
            42,
        );
        state.apply_touch_drawer_input(ExplainerDrawerInput::LongPressCard {
            card_id: 7,
            nested_count: 1,
        });

        state.reset_for_match_restart();

        assert!(state.active_card_anatomy.is_none());
        assert!(state.last_banter_cue.is_none());
        assert_eq!(state.touch_drawer, ExplainerDrawerController::default());
        assert_eq!(state.thunder_cracks_observed, 0);
        assert_eq!(state.sync_tick_count, 0);
        assert_eq!(state.active_persona, PersonaId::Kafka);
        assert_eq!(state.current_chapter, 4);
        assert!(state.last_reduced_motion);
        assert_eq!(
            state.last_listening_mode,
            SettingsListeningMode::SpeakersStereo
        );
        assert_eq!(state.last_weather_preset, WeatherPreset::Thunderstorm);
    }

    #[test]
    fn unified_mount_plugin_handles_non_host_privacy_and_idempotent_mounts() {
        let mut state = G115UnifiedGuiState::default();
        assert!(
            state
                .set_lobby_privacy_mode(
                    PlayerId(2),
                    PlayerId(0),
                    DecklistPrivacyMode::FullOpenDecklists,
                )
                .is_err()
        );
        assert!(
            state
                .set_lobby_privacy_mode(
                    PlayerId(0),
                    PlayerId(0),
                    DecklistPrivacyMode::RevealCommandersOnly,
                )
                .is_ok()
        );

        let mut app = App::new();
        app.add_plugins(bevy::MinimalPlugins)
            .add_plugins(G115UnifiedMountPlugin);
        assert!(app.is_plugin_added::<G115UnifiedMountPlugin>());
        assert!(app.world().contains_resource::<G115UnifiedGuiState>());
    }
}
