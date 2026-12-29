//! Bevy `0.20.1` ECS bridge wiring five G125 board, combat, ruleset, tutorial,
//! and replay modules into `ArenaBevyGuiPlugin`:
//! - `ef_arena_board_presets::commander_weather_and_escrow` (4-seat escrow tray rects, weather presets, bounded token batching)
//! - `ef_combat_choreography_ux::kinetic_combat_juice` (keyword slash curves, hit-stop, 343 m/s lightning sync, finisher VFX)
//! - `ef_format_ruleset_engine::rule0_presets_and_diff` (5 Rule-0 admin presets, override conflict validation, starter legality floor)
//! - `ef_interactive_tutorial_flow::commander_onboarding_lessons` (4-module / 12-step Commander onboarding track)
//! - `ef_replay_match_theater::commander_gauntlet_replay` (deterministic 4-seat gauntlet replay verification and FoW audit)

use bevy::app::{App, Plugin, Update};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Res, ResMut};
use bevy_weather_core::{WeatherDirector, WeatherPreset};
use serde::{Deserialize, Serialize};

use crate::g115_unified_mount::G115UnifiedGuiState;
use ef_arena_board_presets::GroupedTokenStack;
use ef_arena_board_presets::commander_weather_and_escrow::{
    COMMANDER_SEAT_COUNT, CommanderWeatherEscrowBundle, SeatEscrowStatus, TokenBatchConfig,
    WeatherPresetKind, WeatherTabletopPreset, build_commander_weather_escrow_bundle,
};
use ef_arena_deckbuilder_ui::fnv1a_64;
use ef_combat_choreography_ux::kinetic_combat_juice::{
    CombatJuicePlan, CombatJuiceRequest, CombatMotionMode, FinisherTier, build_combat_juice_plan,
};
use ef_combat_choreography_ux::{Keyword, ViewportPoint};
use ef_format_ruleset_engine::DecklistVisibility;
use ef_format_ruleset_engine::rule0_presets_and_diff::{
    HouseOverrideEntry, Rule0AdminPreset, Rule0PresetDiffReport, Rule0PresetError,
    build_rule0_preset_diff,
};
use ef_interactive_tutorial_flow::commander_onboarding_lessons::{
    OnboardingStepOutcome, OnboardingTrackState,
};
use ef_replay_match_theater::ReplayTheaterError;
use ef_replay_match_theater::commander_gauntlet_replay::{
    CommanderGauntletReplay, GauntletMetaEvent, run_and_verify_commander_gauntlet,
};

/// Ordered system sets executed by [`G125BoardCombatTutorialBridgePlugin`] during `Update`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum G125BoardCombatTutorialSystems {
    /// Syncs weather presets, motion mode, escrow layout bundle, and combat juice plan.
    SyncBoardAndCombat,
    /// Evaluates Rule-0 admin preset override diff and onboarding lesson progress.
    SyncRulesetAndTutorial,
    /// Updates optional replay summary metadata, deterministic FNV-1a digest, and tick count.
    SyncReplayAndDigest,
}

/// Consolidated Bevy ECS resource uniting board, combat, ruleset, tutorial, and replay modules.
#[derive(Resource, Debug, Clone)]
pub struct G125BoardCombatTutorialState {
    /// Active board viewer seat (`0..4`).
    pub viewer_seat: u8,
    /// Active tabletop weather visual preset kind.
    pub weather_kind: WeatherPresetKind,
    /// Active motion accessibility flag mirrored from `G115UnifiedGuiState`.
    pub reduced_motion: bool,
    /// Per-seat Ante escrow and raid-satchel status entries.
    pub seat_statuses: [SeatEscrowStatus; COMMANDER_SEAT_COUNT],
    /// Active token stacks batched within bounded draw-call limits.
    pub token_stacks: Vec<GroupedTokenStack>,
    /// Token batching draw-call and instance budget configuration.
    pub token_config: TokenBatchConfig,
    /// Latest validated weather/escrow/token bundle.
    pub board_bundle: Option<CommanderWeatherEscrowBundle>,
    /// Active combat choreography request (slash arcs, hit-stop, thunder cue, finisher VFX).
    pub combat_request: CombatJuiceRequest,
    /// Latest deterministic combat juice plan.
    pub combat_plan: Option<CombatJuicePlan>,
    /// Active Rule-0 lobby admin preset.
    pub rule0_preset: Rule0AdminPreset,
    /// Pending house ban/unban/restrict override entries.
    pub rule0_overrides: Vec<HouseOverrideEntry>,
    /// Protected starter-deck card names checked against house bans.
    pub starter_deck_cards: Vec<String>,
    /// Optional explicit Rule-0 decklist visibility override.
    pub visibility_override: Option<DecklistVisibility>,
    /// Latest validated Rule-0 preset diff report.
    pub rule0_diff: Option<Rule0PresetDiffReport>,
    /// Active 4-module / 12-step Commander onboarding state.
    pub onboarding: OnboardingTrackState,
    /// Most recently verified 4-seat gauntlet replay bundle (built on demand).
    pub last_gauntlet_replay: Option<CommanderGauntletReplay>,
    /// Dirty flag triggering recomputation on the next update tick.
    pub dirty: bool,
    /// Total completed bridge update ticks.
    pub tick_count: u64,
    /// Deterministic FNV-1a 64-bit snapshot digest across all five wired modules.
    pub snapshot_digest: u64,
}

impl Default for G125BoardCombatTutorialState {
    fn default() -> Self {
        let mut state = Self {
            viewer_seat: 0,
            weather_kind: WeatherPresetKind::ClearDaylight,
            reduced_motion: false,
            seat_statuses: empty_seat_statuses(),
            token_stacks: Vec::new(),
            token_config: TokenBatchConfig::DEFAULT,
            board_bundle: None,
            combat_request: default_combat_request(false),
            combat_plan: None,
            rule0_preset: Rule0AdminPreset::ClassicCommander,
            rule0_overrides: Vec::new(),
            starter_deck_cards: Vec::new(),
            visibility_override: None,
            rule0_diff: None,
            onboarding: OnboardingTrackState::new(1, 0),
            last_gauntlet_replay: None,
            dirty: true,
            tick_count: 0,
            snapshot_digest: 0,
        };
        let _ = state.recompute_digest();
        state
    }
}

impl G125BoardCombatTutorialState {
    /// Resets per-match live state cleanly while preserving player-level accessibility
    /// (`reduced_motion`), `viewer_seat`, `weather_kind`, `rule0_preset`, `starter_deck_cards`,
    /// and tutorial onboarding progress. Leaves `dirty = true` so the next update rebuilds
    /// fresh derived bundles.
    pub fn reset_for_new_match(&mut self) {
        self.seat_statuses = empty_seat_statuses();
        self.token_stacks.clear();
        self.board_bundle = None;
        self.combat_request = default_combat_request(self.reduced_motion);
        self.combat_plan = None;
        self.rule0_overrides.clear();
        self.visibility_override = None;
        self.rule0_diff = None;
        self.last_gauntlet_replay = None;
        self.tick_count = 0;
        let _ = self.recompute_digest();
        self.dirty = true;
    }

    /// Resets tutorial chapter/module progress while keeping unloseable starter decks and
    /// retained permanent gem designs intact. Leaves `dirty = true` for digest refresh.
    pub fn reset_tutorial_track(&mut self) {
        self.onboarding = OnboardingTrackState::new(
            self.onboarding.starter_decks_intact,
            self.onboarding.learned_designs_retained,
        );
        let _ = self.recompute_digest();
        self.dirty = true;
    }

    /// Submits an onboarding lesson action and marks the bridge dirty for digest refresh.
    pub fn submit_onboarding_action(
        &mut self,
        global_index: usize,
        action_id: &str,
    ) -> OnboardingStepOutcome {
        let outcome = self.onboarding.submit_action(global_index, action_id);
        self.dirty = true;
        outcome
    }

    /// Rebuilds the validated Rule-0 preset override diff against protected starter cards.
    /// Clears any stale cached diff on validation error.
    pub fn refresh_rule0_diff(&mut self) -> Result<&Rule0PresetDiffReport, Rule0PresetError> {
        let starter_refs: Vec<&str> = self.starter_deck_cards.iter().map(String::as_str).collect();
        match build_rule0_preset_diff(
            self.rule0_preset,
            &self.rule0_overrides,
            &starter_refs,
            self.visibility_override,
        ) {
            Ok(report) => {
                self.rule0_diff = Some(report);
                self.dirty = true;
                Ok(self.rule0_diff.as_ref().expect("just inserted"))
            }
            Err(err) => {
                self.rule0_diff = None;
                self.dirty = true;
                Err(err)
            }
        }
    }

    /// Runs and independently verifies a deterministic 4-seat Commander gauntlet replay
    /// including Fog-of-War zero-leak auditing.
    pub fn run_gauntlet_verification(
        &mut self,
        seed: u64,
        room_id: &str,
        max_steps: usize,
        meta_events: &[GauntletMetaEvent],
        fog_audit_stride: usize,
    ) -> Result<&CommanderGauntletReplay, ReplayTheaterError> {
        let replay = run_and_verify_commander_gauntlet(
            seed,
            room_id,
            max_steps,
            meta_events,
            fog_audit_stride,
        )?;
        self.last_gauntlet_replay = Some(replay);
        self.dirty = true;
        Ok(self.last_gauntlet_replay.as_ref().expect("just inserted"))
    }

    /// Computes and stores a deterministic FNV-1a 64-bit snapshot digest across all five modules
    /// by reusing `ef_arena_deckbuilder_ui::fnv1a_64` (`ef_core::digest::fnv1a_64`).
    pub fn recompute_digest(&mut self) -> u64 {
        let mut buf = Vec::with_capacity(256);
        buf.push(self.viewer_seat);
        buf.extend_from_slice(self.weather_kind.id_slug().as_bytes());
        buf.push(u8::from(self.reduced_motion));
        if let Some(ref bundle) = self.board_bundle {
            buf.extend_from_slice(&bundle.digest_fnv1a.to_le_bytes());
        }
        if let Some(ref plan) = self.combat_plan {
            buf.extend_from_slice(&plan.lightning_cue.thunder_delay_ms.to_le_bytes());
            buf.extend_from_slice(&plan.lightning_cue.flash_intensity_bps.to_le_bytes());
            buf.extend_from_slice(&plan.hit_stop.total_frames_60hz.to_le_bytes());
        }
        if let Some(ref diff) = self.rule0_diff {
            buf.extend_from_slice(&diff.compatibility_hash_u64.to_le_bytes());
        }
        buf.extend_from_slice(self.onboarding.digest_hex().as_bytes());
        if let Some(ref replay) = self.last_gauntlet_replay {
            buf.extend_from_slice(&replay.integrity.jsonl_fnv1a_digest.to_le_bytes());
            buf.extend_from_slice(&(replay.highlights.len() as u64).to_le_bytes());
        }
        let digest = fnv1a_64(&buf);
        self.snapshot_digest = digest;
        self.dirty = false;
        digest
    }

    /// Returns a compact serializable summary snapshot of the live bridge state.
    #[must_use]
    pub fn summary(&self) -> G125BoardCombatTutorialSummary {
        G125BoardCombatTutorialSummary {
            has_board_bundle: self.board_bundle.is_some(),
            reduced_motion: self.reduced_motion,
            thunder_delay_ms: self
                .combat_plan
                .as_ref()
                .map(|p| p.lightning_cue.thunder_delay_ms),
            rule0_compatibility_hash: self.rule0_diff.as_ref().map(|d| d.compatibility_hash_u64),
            onboarding_completed_steps: self.onboarding.completed_count(),
            gauntlet_replay_verified: self.last_gauntlet_replay.as_ref().is_some_and(|r| {
                r.integrity.matches_bit_identically && r.fog_of_war_audit.is_clean()
            }),
            snapshot_digest: self.snapshot_digest,
        }
    }
}

/// Pure serializable summary snapshot exported for telemetry and QA assertions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct G125BoardCombatTutorialSummary {
    pub has_board_bundle: bool,
    pub reduced_motion: bool,
    pub thunder_delay_ms: Option<u32>,
    pub rule0_compatibility_hash: Option<u64>,
    pub onboarding_completed_steps: usize,
    pub gauntlet_replay_verified: bool,
    pub snapshot_digest: u64,
}

/// Idempotent Bevy `0.20.1` plugin wiring board, combat, ruleset, tutorial, and replay modules.
#[derive(Debug, Clone, Copy, Default)]
pub struct G125BoardCombatTutorialBridgePlugin;

impl Plugin for G125BoardCombatTutorialBridgePlugin {
    fn build(&self, app: &mut App) {
        if !app
            .world()
            .contains_resource::<G125BoardCombatTutorialState>()
        {
            app.init_resource::<G125BoardCombatTutorialState>();
        }

        app.configure_sets(
            Update,
            (
                G125BoardCombatTutorialSystems::SyncBoardAndCombat,
                G125BoardCombatTutorialSystems::SyncRulesetAndTutorial,
                G125BoardCombatTutorialSystems::SyncReplayAndDigest,
            )
                .chain(),
        )
        .add_systems(
            Update,
            sync_g125_board_and_combat_system
                .in_set(G125BoardCombatTutorialSystems::SyncBoardAndCombat),
        )
        .add_systems(
            Update,
            sync_g125_ruleset_and_tutorial_system
                .in_set(G125BoardCombatTutorialSystems::SyncRulesetAndTutorial),
        )
        .add_systems(
            Update,
            sync_g125_replay_and_digest_system
                .in_set(G125BoardCombatTutorialSystems::SyncReplayAndDigest),
        );
    }
}

/// Mirrors `reduced_motion` from `G115UnifiedGuiState` and weather from `WeatherDirector`,
/// then rebuilds the validated weather/escrow bundle and combat juice plan.
pub fn sync_g125_board_and_combat_system(
    unified: Option<Res<G115UnifiedGuiState>>,
    weather: Option<Res<WeatherDirector>>,
    mut state: ResMut<G125BoardCombatTutorialState>,
) {
    if let Some(g115) = unified
        && state.reduced_motion != g115.last_reduced_motion
    {
        state.reduced_motion = g115.last_reduced_motion;
        state.combat_request.motion_mode = if g115.last_reduced_motion {
            CombatMotionMode::ReducedMotion
        } else {
            CombatMotionMode::Standard
        };
        state.dirty = true;
    }

    if let Some(director) = weather {
        let mapped = map_weather_preset_kind(director.active_preset);
        let rain_bps = sanitize_rain_intensity_bps(director.current.rain_intensity);
        if state.weather_kind != mapped || state.combat_request.rain_intensity_bps != rain_bps {
            state.weather_kind = mapped;
            state.combat_request.rain_intensity_bps = rain_bps;
            state.dirty = true;
        }
    }

    if !state.dirty {
        return;
    }

    let mut preset = WeatherTabletopPreset::from_kind(state.weather_kind);
    if state.reduced_motion {
        preset = preset.apply_reduced_motion();
    }
    state.board_bundle = build_commander_weather_escrow_bundle(
        preset,
        state.viewer_seat,
        state.seat_statuses,
        &state.token_stacks,
        state.token_config,
    )
    .ok();
    state.combat_plan = Some(build_combat_juice_plan(&state.combat_request));
}

/// Refreshes the Rule-0 admin preset override diff whenever `dirty` is set.
pub fn sync_g125_ruleset_and_tutorial_system(mut state: ResMut<G125BoardCombatTutorialState>) {
    if !state.dirty {
        return;
    }
    let _ = state.refresh_rule0_diff();
}

/// Recomputes deterministic FNV-1a snapshot digest and increments `tick_count`.
pub fn sync_g125_replay_and_digest_system(mut state: ResMut<G125BoardCombatTutorialState>) {
    if state.dirty {
        let _ = state.recompute_digest();
    }
    state.tick_count = state.tick_count.wrapping_add(1);
}

/// Converts a normalized rain intensity in `[0.0, 1.0]` into basis points (`0..=10_000`).
/// Rejects non-finite (`NaN`, `+Inf`, `-Inf`) and negative inputs by returning `0`.
#[must_use]
pub fn sanitize_rain_intensity_bps(rain_intensity: f32) -> u16 {
    if !rain_intensity.is_finite() || rain_intensity <= 0.0 {
        return 0;
    }
    (rain_intensity.min(1.0) * 10_000.0).round() as u16
}

fn empty_seat_statuses() -> [SeatEscrowStatus; COMMANDER_SEAT_COUNT] {
    [
        SeatEscrowStatus::empty(0),
        SeatEscrowStatus::empty(1),
        SeatEscrowStatus::empty(2),
        SeatEscrowStatus::empty(3),
    ]
}

fn default_combat_request(reduced_motion: bool) -> CombatJuiceRequest {
    CombatJuiceRequest {
        attacker_pos: ViewportPoint {
            x_bps: 3_000,
            y_bps: 7_000,
        },
        target_positions: vec![ViewportPoint {
            x_bps: 7_000,
            y_bps: 3_000,
        }],
        keywords: vec![Keyword::Trample],
        impact_damage: 4,
        is_commander_lethal: false,
        rain_intensity_bps: 0,
        thunder_distance_m: 343,
        finisher_tier: FinisherTier::None,
        motion_mode: if reduced_motion {
            CombatMotionMode::ReducedMotion
        } else {
            CombatMotionMode::Standard
        },
    }
}

#[inline]
const fn map_weather_preset_kind(preset: WeatherPreset) -> WeatherPresetKind {
    match preset {
        WeatherPreset::Clear => WeatherPresetKind::ClearDaylight,
        WeatherPreset::Overcast | WeatherPreset::Drizzle => WeatherPresetKind::OvercastDrizzle,
        WeatherPreset::Downpour => WeatherPresetKind::MonsoonStorm,
        WeatherPreset::Thunderstorm => WeatherPresetKind::LightningSquall,
        WeatherPreset::DenseFog | WeatherPreset::Blizzard => WeatherPresetKind::DenseSeaFog,
        WeatherPreset::AshStorm => WeatherPresetKind::TwilightEmbers,
    }
}
