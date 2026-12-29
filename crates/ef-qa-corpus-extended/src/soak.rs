//! Deterministic 11-axis cross-subsystem end-to-end QA soak harness.

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_table_ux::{
    ArenaTableLayoutFrame, ArrowFilterMode, Board3dBudget, CameraFocusTarget, CombatRole,
    DEFAULT_ARROW_AUTO_FILTER_THRESHOLD, FullControlMode, HandFanLayout, ManaPoolSummary,
    PeripheralCastDock, PermanentVisualSnapshot, SeatSnapshotInput, StackOverlayLayout,
    TacticalClarityMode, build_arrow_set, build_battlefield_layout, build_phase_strip,
    cluster_permanents,
};
use ef_audio_director::{MusicState, step_audio_director_showcase};
use ef_bevy_table_3d::{
    BudgetTelemetryResource, ClarityTransitionState, PendingTableFrame, TabletopClusterIndex,
    build_headless_tabletop_3d_app,
};
use ef_commander_lobby::{
    RoomPhase, SeatZoneSnapshot, redact_for_viewer, simulate_commander_lobby_session,
};
use ef_match_controller::evaluate_arena_parity_matrix;
use ef_meta_progression::{
    MetaProfile, MetaProgressionError, RankTier, SAVE_SCHEMA_VERSION_V2,
    decode_and_verify_meta_save, encode_meta_save, evaluate_meta_progression_showcase,
};
use ef_mtg_card_factory::{
    MechanicBindingKind, check_engine_binding_health, compile_universal_card_batch_showcase,
    prioritize_outliers,
};
use ef_mtg_mechanics::run_mechanics_parity_suite;
use ef_mtg_rules::{
    CardDefId, FormatRules, GameEngine, ObjectId, Phase, PlayerId, SummoningSickness, TapState,
};
use ef_mtg_tournament::{
    SwissTournamentConfig, TournamentCorpusConfig, TournamentFormat, all_tournament_formats,
    run_swiss_tournament, run_tournament_corpus,
};
use ef_pvpve_betrayal_engine::{
    MAX_LOOT_HEIST_PCT, MIN_LOOT_HEIST_PCT, simulate_pvpve_raccoon_betrayal,
};
use ef_render_viewport_plan::plan_all_platform_viewports_showcase;
use ef_roguelike_run_engine::{
    ChallengeAction, ChallengeKind, DEFAULT_SIMULATION_LAYERS, derive_challenge_seed,
    simulate_roguelike_run, verify_daily_challenge_seed,
};
use ef_story_campaign_ux::run_story_campaign_showcase;
use serde::{Deserialize, Serialize};

/// Games simulated per format during the tournament soak axis.
const SOAK_GAMES_PER_FORMAT: usize = 2;
/// Maximum turns allowed per simulated tournament game.
const SOAK_MAX_TURNS_PER_GAME: u32 = 10;
/// Base number of identical goblin tokens spawned in the 3D swarm axis.
const BASE_SWARM_GOBLINS: usize = 1_000;
/// Distinct soldier tokens spawned on seat 1 in the 3D swarm axis.
const SWARM_SOLDIERS: usize = 200;
/// Unique non-token creatures spawned to pressure the 3D hero budget cap.
const SWARM_UNIQUE_HEROES: usize = 40;
/// Maximum full 3D hero rigs allowed during the swarm stress check.
const SWARM_MAX_HERO_BUDGET: usize = 8;
/// Maximum total elevated 3D entities allowed during the swarm stress check.
const SWARM_MAX_TOTAL_BUDGET: usize = 20;
/// Number of 60 Hz ticks executed to settle a 150 ms clarity transition (`10/60s > 0.15s`).
const CLARITY_SETTLE_TICKS: usize = 10;

/// The 11 cross-subsystem QA soak axes executed by [`run_extended_qa_soak`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoakAxisKind {
    /// 14-format tournament corpus plus 2-player Bo3 and 4-player Commander Swiss engines.
    TournamentMultiFormat,
    /// Seven extended MTG mechanics modules plus core `GameEngine` rules sanity checks.
    ExtendedMechanics,
    /// Headless Bevy 3D runtime with 1,000+ token swarm, budget caps, clarity toggle, and despawn hygiene.
    Bevy3dSwarm1000Tokens,
    /// 4-player Commander lobby lifecycle, Rule 0 consensus, timers, reconnect, and hidden-zone redaction.
    CommanderLobbyRedaction,
    /// Five-world guided story campaign with Boss Phase 2 transitions and reward unlocks.
    StoryCampaign5Worlds,
    /// Adaptive combat music state machine, ducking recovery, and fail-closed commercial voice gate.
    AudioCommercialGate,
    /// Branching roguelike run simulation and daily challenge seed/causal verification.
    RoguelikeRunAndDaily,
    /// 4-player co-op raid with Trashy Raccoon betrayal and economy-conserving settlement.
    PvPvERaccoonBetrayal,
    /// Ranked ladder progression, Ascension unlocks, cosmetics, and tamper-evident v2 save envelopes.
    MetaProgressionAndSave,
    /// Universal card compiler covering all 12 mechanic families and prioritized outlier worklist.
    CardFactory12Families,
    /// Multi-platform Desktop RT, Mobile hybrid RT, and WebGPU PBR viewport render-graph planning.
    RenderViewportMultiPlatform,
}

impl SoakAxisKind {
    /// Canonical ordered list of all 11 soak axes.
    pub const ALL: [Self; 11] = [
        Self::TournamentMultiFormat,
        Self::ExtendedMechanics,
        Self::Bevy3dSwarm1000Tokens,
        Self::CommanderLobbyRedaction,
        Self::StoryCampaign5Worlds,
        Self::AudioCommercialGate,
        Self::RoguelikeRunAndDaily,
        Self::PvPvERaccoonBetrayal,
        Self::MetaProgressionAndSave,
        Self::CardFactory12Families,
        Self::RenderViewportMultiPlatform,
    ];

    /// Stable snake_case identifier for reports and digests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TournamentMultiFormat => "tournament_multi_format",
            Self::ExtendedMechanics => "extended_mechanics",
            Self::Bevy3dSwarm1000Tokens => "bevy_3d_swarm_1000_tokens",
            Self::CommanderLobbyRedaction => "commander_lobby_redaction",
            Self::StoryCampaign5Worlds => "story_campaign_5_worlds",
            Self::AudioCommercialGate => "audio_commercial_gate",
            Self::RoguelikeRunAndDaily => "roguelike_run_and_daily",
            Self::PvPvERaccoonBetrayal => "pvpve_raccoon_betrayal",
            Self::MetaProgressionAndSave => "meta_progression_and_save",
            Self::CardFactory12Families => "card_factory_12_families",
            Self::RenderViewportMultiPlatform => "render_viewport_multi_platform",
        }
    }
}

/// Verification result for a single cross-subsystem soak axis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoakAxisResult {
    /// Soak axis identifier.
    pub axis: SoakAxisKind,
    /// `true` when every check succeeded with zero violations.
    pub passed: bool,
    /// Total assertions/checks executed for this axis.
    pub checks_run: usize,
    /// Total invariant violations detected for this axis.
    pub violations: usize,
    /// Concise deterministic evidence summary.
    pub detail: String,
    /// Deterministic 64-bit FNV-1a digest of the axis outputs.
    pub digest: u64,
}

/// Aggregate report emitted by [`run_extended_qa_soak`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtendedQaSoakReport {
    /// Total soak axes executed (`11`).
    pub total_axes: usize,
    /// Number of soak axes that passed with zero violations.
    pub passed_axes: usize,
    /// Sum of invariant violations across all executed axes.
    pub total_violations: usize,
    /// `true` only when every axis passed with zero violations.
    pub all_passed: bool,
    /// Ordered per-axis soak results.
    pub results: Vec<SoakAxisResult>,
    /// Deterministic 64-bit FNV-1a digest combining all axis digests and seed.
    pub soak_digest: u64,
}

/// Executes all 11 cross-subsystem end-to-end QA soak axes deterministically for `seed`.
#[must_use]
pub fn run_extended_qa_soak(seed: u64) -> ExtendedQaSoakReport {
    let results = vec![
        soak_tournament_multi_format(mix_seed(seed, 1)),
        soak_extended_mechanics(mix_seed(seed, 2)),
        soak_bevy_3d_swarm(mix_seed(seed, 3)),
        soak_commander_lobby_redaction(mix_seed(seed, 4)),
        soak_story_campaign_5_worlds(mix_seed(seed, 5)),
        soak_audio_commercial_gate(mix_seed(seed, 6)),
        soak_roguelike_run_and_daily(mix_seed(seed, 7)),
        soak_pvpve_raccoon_betrayal(mix_seed(seed, 8)),
        soak_meta_progression_and_save(mix_seed(seed, 9)),
        soak_card_factory_12_families(mix_seed(seed, 10)),
        soak_render_viewport_multi_platform(mix_seed(seed, 11)),
    ];

    let total_axes = results.len();
    let passed_axes = results
        .iter()
        .filter(|r| r.passed && r.violations == 0)
        .count();
    let total_violations = results
        .iter()
        .map(|r| r.violations)
        .fold(0usize, usize::saturating_add);
    let all_passed =
        total_axes == SoakAxisKind::ALL.len() && passed_axes == total_axes && total_violations == 0;

    let mut hasher = Fnv1a::new(seed);
    hasher.write_usize(total_axes);
    hasher.write_usize(passed_axes);
    hasher.write_usize(total_violations);
    for result in &results {
        hasher.write_str(result.axis.as_str());
        hasher.write_u8(u8::from(result.passed));
        hasher.write_usize(result.checks_run);
        hasher.write_usize(result.violations);
        hasher.write_u64(result.digest);
    }

    ExtendedQaSoakReport {
        total_axes,
        passed_axes,
        total_violations,
        all_passed,
        results,
        soak_digest: hasher.finish(),
    }
}

fn soak_tournament_multi_format(axis_seed: u64) -> SoakAxisResult {
    let expected_formats = all_tournament_formats().len();
    let corpus = run_tournament_corpus(&TournamentCorpusConfig {
        games_per_format: SOAK_GAMES_PER_FORMAT,
        base_seed: axis_seed,
        max_turns_per_game: SOAK_MAX_TURNS_PER_GAME,
    });

    let swiss_bo3 = run_swiss_tournament(&SwissTournamentConfig {
        player_count: 4,
        rounds: 2,
        format: TournamentFormat::ConstructedBo3,
        seed: mix_seed(axis_seed, 101),
    });
    let swiss_commander = run_swiss_tournament(&SwissTournamentConfig {
        player_count: 4,
        rounds: 2,
        format: TournamentFormat::Commander4p,
        seed: mix_seed(axis_seed, 202),
    });

    let mut checks = 0usize;
    let mut violations = 0usize;

    record_check(
        &mut checks,
        &mut violations,
        corpus.formats_tested == expected_formats,
    );
    record_check(&mut checks, &mut violations, corpus.passed);
    record_check(&mut checks, &mut violations, corpus.total_violations == 0);
    record_check(
        &mut checks,
        &mut violations,
        corpus.total_games == expected_formats * SOAK_GAMES_PER_FORMAT,
    );

    let (bo3_ok, bo3_hash, bo3_matches) = match &swiss_bo3 {
        Ok(report) => (
            report.passed && report.invariant_violations.is_empty() && report.rounds_completed == 2,
            report.tournament_hash,
            report.total_matches,
        ),
        Err(_) => (false, 0, 0),
    };
    record_check(&mut checks, &mut violations, bo3_ok);

    let (cmd_ok, cmd_hash, cmd_matches) = match &swiss_commander {
        Ok(report) => (
            report.passed && report.invariant_violations.is_empty() && report.rounds_completed == 2,
            report.tournament_hash,
            report.total_matches,
        ),
        Err(_) => (false, 0, 0),
    };
    record_check(&mut checks, &mut violations, cmd_ok);

    let mut hasher = Fnv1a::new(axis_seed);
    hasher.write_usize(corpus.formats_tested);
    hasher.write_usize(corpus.total_games);
    hasher.write_u32(corpus.total_eliminations);
    hasher.write_u64(corpus.corpus_hash);
    hasher.write_u64(bo3_hash);
    hasher.write_u64(cmd_hash);

    SoakAxisResult {
        axis: SoakAxisKind::TournamentMultiFormat,
        passed: violations == 0,
        checks_run: checks,
        violations,
        detail: format!(
            "formats={}/{expected_formats}, games={}, corpus_violations={}, bo3_matches={bo3_matches}, cmd_matches={cmd_matches}",
            corpus.formats_tested, corpus.total_games, corpus.total_violations
        ),
        digest: hasher.finish(),
    }
}

fn soak_extended_mechanics(axis_seed: u64) -> SoakAxisResult {
    let suite = run_mechanics_parity_suite();
    let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let engine_ok = GameEngine::new(FormatRules::Commander, seats.clone()).is_ok_and(|engine| {
        engine.state.game.turn_order.seat_order() == seats.as_slice()
            && engine.state.game.players.len() == 4
            && engine.state.game.stack.is_empty()
    });

    let mut checks = 0usize;
    let mut violations = 0usize;
    record_check(&mut checks, &mut violations, suite.total == 7);
    record_check(&mut checks, &mut violations, suite.all_passed);
    record_check(&mut checks, &mut violations, suite.passed == suite.total);
    record_check(&mut checks, &mut violations, engine_ok);

    let mut hasher = Fnv1a::new(axis_seed);
    hasher.write_usize(suite.total);
    hasher.write_usize(suite.passed);
    hasher.write_u8(u8::from(engine_ok));
    for check in &suite.checks {
        hasher.write_str(&check.module);
        hasher.write_str(&check.rule);
        hasher.write_u8(u8::from(check.passed));
        hasher.write_str(&check.detail);
    }

    SoakAxisResult {
        axis: SoakAxisKind::ExtendedMechanics,
        passed: violations == 0,
        checks_run: checks,
        violations,
        detail: format!(
            "mechanics={}/{}, rules_engine_ok={engine_ok}",
            suite.passed, suite.total
        ),
        digest: hasher.finish(),
    }
}

fn soak_bevy_3d_swarm(axis_seed: u64) -> SoakAxisResult {
    let extra_goblins = usize::try_from(axis_seed % 64).unwrap_or(0);
    let goblin_count = BASE_SWARM_GOBLINS + extra_goblins;
    let total_expected_tokens = goblin_count + SWARM_SOLDIERS + 1 + SWARM_UNIQUE_HEROES;

    let budget = Board3dBudget {
        max_hero_3d_models: SWARM_MAX_HERO_BUDGET,
        max_total_3d_entities: SWARM_MAX_TOTAL_BUDGET,
    };

    let mut snaps = Vec::with_capacity(total_expected_tokens);
    snaps.push(make_swarm_snapshot(
        1,
        0,
        "cmd_astral_lead",
        "Astral Vanguard",
        SwarmFixtureKind::Commander,
        CombatRole::Idle,
        Some("preservation"),
    ));
    let mut next_id = 2_u64;
    for _ in 0..goblin_count {
        snaps.push(make_swarm_snapshot(
            next_id,
            0,
            "tok_goblin",
            "Goblin",
            SwarmFixtureKind::TokenCreature,
            CombatRole::Idle,
            Some("destruction"),
        ));
        next_id += 1;
    }
    for _ in 0..SWARM_SOLDIERS {
        snaps.push(make_swarm_snapshot(
            next_id,
            1,
            "tok_soldier",
            "Soldier",
            SwarmFixtureKind::TokenCreature,
            CombatRole::Idle,
            None,
        ));
        next_id += 1;
    }
    for idx in 0..SWARM_UNIQUE_HEROES {
        let seat = u32::try_from(idx % 4).unwrap_or(0);
        snaps.push(make_swarm_snapshot(
            next_id,
            seat,
            &format!("unique_hero_{idx}"),
            &format!("Hero {idx}"),
            SwarmFixtureKind::Creature,
            CombatRole::Idle,
            Some("hunt"),
        ));
        next_id += 1;
    }

    let seats = sample_commander_seats();
    let clusters = cluster_permanents(&snaps, &budget, TacticalClarityMode::Cinematic3d);
    let mut frame = build_table_frame(
        PlayerId(0),
        &seats,
        clusters,
        budget,
        TacticalClarityMode::Cinematic3d,
    );

    let mut app = build_headless_tabletop_3d_app();
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame.clone());
    app.update();

    let (active_entities, hero_3d_count, total_3d_count, tokens_represented, budget_ok) = {
        let telemetry = app.world().resource::<BudgetTelemetryResource>();
        (
            telemetry.active_entities,
            telemetry.hero_3d_count,
            telemetry.total_3d_count,
            telemetry.total_tokens_represented,
            telemetry.budget_ok,
        )
    };

    // Toggle clarity mode twice to reach TacticalFlatOverlay and settle over 150 ms.
    frame.toggle_clarity_mode();
    frame.toggle_clarity_mode();
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame);
    for _ in 0..CLARITY_SETTLE_TICKS {
        app.update();
    }
    let clarity_settled = {
        let clarity = app.world().resource::<ClarityTransitionState>();
        clarity.active_mode == TacticalClarityMode::TacticalFlatOverlay && clarity.progress >= 1.0
    };

    // Despawn all clusters and verify zero orphan ECS entities remain.
    let empty_frame = build_table_frame(
        PlayerId(0),
        &seats,
        Vec::new(),
        budget,
        TacticalClarityMode::TacticalFlatOverlay,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(empty_frame);
    app.update();

    let (post_despawn_entities, post_despawn_tokens, index_empty) = {
        let telemetry = app.world().resource::<BudgetTelemetryResource>();
        let index = app.world().resource::<TabletopClusterIndex>();
        (
            telemetry.active_entities,
            telemetry.total_tokens_represented,
            index.entries.is_empty(),
        )
    };
    let orphans = post_despawn_entities
        .max(usize::from(!index_empty))
        .max(usize::try_from(post_despawn_tokens).unwrap_or(usize::MAX));

    let parity = evaluate_arena_parity_matrix();

    let mut checks = 0usize;
    let mut violations = 0usize;
    record_check(&mut checks, &mut violations, budget_ok);
    record_check(
        &mut checks,
        &mut violations,
        hero_3d_count <= SWARM_MAX_HERO_BUDGET,
    );
    record_check(
        &mut checks,
        &mut violations,
        total_3d_count <= SWARM_MAX_TOTAL_BUDGET,
    );
    record_check(
        &mut checks,
        &mut violations,
        tokens_represented == total_expected_tokens as u64,
    );
    record_check(&mut checks, &mut violations, clarity_settled);
    record_check(&mut checks, &mut violations, orphans == 0);
    record_check(&mut checks, &mut violations, parity.passed);

    let mut hasher = Fnv1a::new(axis_seed);
    hasher.write_usize(active_entities);
    hasher.write_usize(hero_3d_count);
    hasher.write_usize(total_3d_count);
    hasher.write_u64(tokens_represented);
    hasher.write_usize(orphans);
    hasher.write_u8(u8::from(clarity_settled));
    hasher.write_u8(u8::from(parity.passed));
    hasher.write_usize(parity.axes.len());

    SoakAxisResult {
        axis: SoakAxisKind::Bevy3dSwarm1000Tokens,
        passed: violations == 0,
        checks_run: checks,
        violations,
        detail: format!(
            "tokens={tokens_represented}, clusters={active_entities}, hero3d={hero_3d_count}/{SWARM_MAX_HERO_BUDGET}, total3d={total_3d_count}/{SWARM_MAX_TOTAL_BUDGET}, orphans={orphans}, parity_ok={}",
            parity.passed
        ),
        digest: hasher.finish(),
    }
}

fn soak_commander_lobby_redaction(axis_seed: u64) -> SoakAxisResult {
    let summary = simulate_commander_lobby_session();

    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p1_hand_secret = format!("SecretHand-{axis_seed:016x}");
    let p1_top_secret = format!("SecretTop-{axis_seed:016x}");
    let p1_facedown_secret = format!("SecretFaceDown-{axis_seed:016x}");
    let p2_hand_secret = format!("OpponentHand-{axis_seed:016x}");
    let seats = vec![
        SeatZoneSnapshot {
            player_id: p1,
            battlefield: vec!["Sol Ring".to_owned()],
            graveyard: Vec::new(),
            exile_face_up: Vec::new(),
            command_zone: vec!["Stelle, Trailblazer".to_owned()],
            stack: Vec::new(),
            hand: vec![p1_hand_secret.clone()],
            library_order: vec![p1_top_secret.clone()],
            exile_face_down: vec![p1_facedown_secret.clone()],
        },
        SeatZoneSnapshot {
            player_id: p2,
            battlefield: Vec::new(),
            graveyard: Vec::new(),
            exile_face_up: Vec::new(),
            command_zone: vec!["Dan Heng, Hunt".to_owned()],
            stack: Vec::new(),
            hand: vec![p2_hand_secret.clone()],
            library_order: Vec::new(),
            exile_face_down: Vec::new(),
        },
    ];

    let opp_view = redact_for_viewer(&seats, Some(p2));
    let spectator_view = redact_for_viewer(&seats, None);

    let opp_leaks = opp_view
        .iter()
        .filter(|v| v.player_id == p1)
        .filter(|v| {
            v.own_hand.is_some()
                || v.exposes_card_name(&p1_hand_secret)
                || v.exposes_card_name(&p1_top_secret)
                || v.exposes_card_name(&p1_facedown_secret)
        })
        .count();
    let spectator_leaks = spectator_view
        .iter()
        .filter(|v| {
            v.own_hand.is_some()
                || v.exposes_card_name(&p1_hand_secret)
                || v.exposes_card_name(&p1_top_secret)
                || v.exposes_card_name(&p1_facedown_secret)
                || v.exposes_card_name(&p2_hand_secret)
        })
        .count();
    let owner_can_see_hand = opp_view
        .iter()
        .find(|v| v.player_id == p2)
        .is_some_and(|v| v.exposes_card_name(&p2_hand_secret));

    let mut checks = 0usize;
    let mut violations = 0usize;
    record_check(&mut checks, &mut violations, summary.player_count == 4);
    record_check(
        &mut checks,
        &mut violations,
        summary.final_phase == RoomPhase::InMatch,
    );
    record_check(&mut checks, &mut violations, summary.rule0_consensus);
    record_check(&mut checks, &mut violations, summary.redaction_verified);
    record_check(
        &mut checks,
        &mut violations,
        summary.spectator_delay.hidden_before_delay && summary.spectator_delay.visible_at_delay,
    );
    record_check(&mut checks, &mut violations, summary.emote_deliveries == 2);
    record_check(
        &mut checks,
        &mut violations,
        summary.reconnect_missed_events > 0,
    );
    record_check(&mut checks, &mut violations, opp_leaks == 0);
    record_check(&mut checks, &mut violations, spectator_leaks == 0);
    record_check(&mut checks, &mut violations, owner_can_see_hand);

    let mut hasher = Fnv1a::new(axis_seed);
    hasher.write_str(&summary.room_id);
    hasher.write_usize(summary.player_count);
    hasher.write_usize(summary.emote_deliveries);
    hasher.write_usize(summary.reconnect_missed_events);
    hasher.write_usize(opp_leaks + spectator_leaks);

    SoakAxisResult {
        axis: SoakAxisKind::CommanderLobbyRedaction,
        passed: violations == 0,
        checks_run: checks,
        violations,
        detail: format!(
            "players={}, rule0={}, opp_leaks={opp_leaks}, spectator_leaks={spectator_leaks}, reconnect_events={}",
            summary.player_count, summary.rule0_consensus, summary.reconnect_missed_events
        ),
        digest: hasher.finish(),
    }
}

fn soak_story_campaign_5_worlds(axis_seed: u64) -> SoakAxisResult {
    let report = run_story_campaign_showcase();

    let mut checks = 0usize;
    let mut violations = 0usize;
    record_check(
        &mut checks,
        &mut violations,
        report.encounters_completed == 5,
    );
    record_check(
        &mut checks,
        &mut violations,
        report.worlds_covered.len() == 5,
    );
    record_check(
        &mut checks,
        &mut violations,
        report.boss_phase2_triggers == 5,
    );
    record_check(&mut checks, &mut violations, report.total_xp_awarded > 0);
    record_check(
        &mut checks,
        &mut violations,
        report.total_cards_unlocked > 0,
    );
    record_check(&mut checks, &mut violations, report.outcomes.len() == 5);

    let mut hasher = Fnv1a::new(axis_seed);
    hasher.write_usize(report.encounters_completed);
    hasher.write_usize(report.boss_phase2_triggers);
    hasher.write_u32(report.total_xp_awarded);
    hasher.write_usize(report.total_cards_unlocked);
    hasher.write_u32(report.total_tips_shown);
    hasher.write_u32(report.total_undo_offers_made);

    SoakAxisResult {
        axis: SoakAxisKind::StoryCampaign5Worlds,
        passed: violations == 0,
        checks_run: checks,
        violations,
        detail: format!(
            "encounters={}/5, boss_phase2={}/5, xp={}, cards_unlocked={}",
            report.encounters_completed,
            report.boss_phase2_triggers,
            report.total_xp_awarded,
            report.total_cards_unlocked
        ),
        digest: hasher.finish(),
    }
}

fn soak_audio_commercial_gate(axis_seed: u64) -> SoakAxisResult {
    let report = step_audio_director_showcase();

    let ducking_ok = report.ducked_music_gain_db <= -5.9;
    let recovery_ok = report.recovered_music_gain_db.abs() <= 0.01;
    let commercial_blocked_ok = !report.commercial_blocked_report.passed
        && !report.commercial_blocked_report.blocked_assets.is_empty();
    let commercial_resolved_ok = report.commercial_resolved_report.passed
        && report.commercial_resolved_report.blocked_assets.is_empty()
        && report.commercial_resolved_report.substituted_count >= 1;
    let non_commercial_ok = report.non_commercial_report.passed
        && report.non_commercial_report.blocked_assets.is_empty()
        && report.non_commercial_report.attribution_required_count >= 1;

    let mut checks = 0usize;
    let mut violations = 0usize;
    record_check(
        &mut checks,
        &mut violations,
        report.final_music_state == MusicState::VictoryFanfare,
    );
    record_check(
        &mut checks,
        &mut violations,
        !report.emitted_cue_events.is_empty(),
    );
    record_check(&mut checks, &mut violations, ducking_ok);
    record_check(&mut checks, &mut violations, recovery_ok);
    record_check(&mut checks, &mut violations, commercial_blocked_ok);
    record_check(&mut checks, &mut violations, commercial_resolved_ok);
    record_check(&mut checks, &mut violations, non_commercial_ok);

    let mut hasher = Fnv1a::new(axis_seed);
    hasher.write_str(&report.world_key);
    hasher.write_usize(report.emitted_cue_events.len());
    hasher.write_u32(report.ducked_music_gain_db.to_bits());
    hasher.write_u32(report.recovered_music_gain_db.to_bits());
    hasher.write_usize(report.commercial_blocked_report.blocked_assets.len());
    hasher.write_usize(report.commercial_resolved_report.substituted_count);
    hasher.write_usize(report.non_commercial_report.attribution_required_count);

    SoakAxisResult {
        axis: SoakAxisKind::AudioCommercialGate,
        passed: violations == 0,
        checks_run: checks,
        violations,
        detail: format!(
            "world={}, duck_db={:.1}, recover_db={:.1}, commercial_blocked={}, commercial_resolved_blocked={}",
            report.world_key,
            report.ducked_music_gain_db,
            report.recovered_music_gain_db,
            report.commercial_blocked_report.blocked_assets.len(),
            report.commercial_resolved_report.blocked_assets.len()
        ),
        digest: hasher.finish(),
    }
}

fn soak_roguelike_run_and_daily(axis_seed: u64) -> SoakAxisResult {
    let run = simulate_roguelike_run(axis_seed);
    let key = format!("daily:soak-{axis_seed:016x}");
    let daily_a = derive_challenge_seed(ChallengeKind::Daily, &key);
    let daily_b = derive_challenge_seed(ChallengeKind::Daily, &key);
    let invalid_daily = verify_daily_challenge_seed(
        &key,
        &[ChallengeAction::ClearNode {
            node_id: 99,
            turns_taken: 1,
            life_remaining: 40,
        }],
    );

    let mut checks = 0usize;
    let mut violations = 0usize;
    record_check(&mut checks, &mut violations, run.boss_defeated);
    record_check(
        &mut checks,
        &mut violations,
        run.total_layers == DEFAULT_SIMULATION_LAYERS,
    );
    record_check(
        &mut checks,
        &mut violations,
        run.nodes_visited == DEFAULT_SIMULATION_LAYERS,
    );
    record_check(
        &mut checks,
        &mut violations,
        run.nodes_cleared == run.nodes_visited,
    );
    record_check(&mut checks, &mut violations, run.score > 0);
    record_check(&mut checks, &mut violations, run.final_deck_size >= 6);
    record_check(&mut checks, &mut violations, daily_a == daily_b);
    record_check(&mut checks, &mut violations, !invalid_daily.verified);

    let mut hasher = Fnv1a::new(axis_seed);
    hasher.write_u64(run.replay_digest);
    hasher.write_u64(run.score);
    hasher.write_usize(run.final_deck_size);
    hasher.write_usize(run.curios_collected);
    hasher.write_usize(run.active_equations);
    hasher.write_u64(daily_a.seed);

    SoakAxisResult {
        axis: SoakAxisKind::RoguelikeRunAndDaily,
        passed: violations == 0,
        checks_run: checks,
        violations,
        detail: format!(
            "boss_defeated={}, nodes={}/{}, score={}, deck={}",
            run.boss_defeated, run.nodes_cleared, run.total_layers, run.score, run.final_deck_size
        ),
        digest: hasher.finish(),
    }
}

fn soak_pvpve_raccoon_betrayal(axis_seed: u64) -> SoakAxisResult {
    let report = simulate_pvpve_raccoon_betrayal(axis_seed);

    let heist_pct = report.betrayal_event.loot_heist_pct;
    let heist_valid = (MIN_LOOT_HEIST_PCT..=MAX_LOOT_HEIST_PCT).contains(&heist_pct);

    let mut checks = 0usize;
    let mut violations = 0usize;
    record_check(&mut checks, &mut violations, report.player_count == 4);
    record_check(&mut checks, &mut violations, report.economy_conserved);
    record_check(
        &mut checks,
        &mut violations,
        report.payout_report.economy_conserved,
    );
    record_check(&mut checks, &mut violations, heist_valid);
    record_check(
        &mut checks,
        &mut violations,
        report.final_phase.is_terminal(),
    );
    record_check(
        &mut checks,
        &mut violations,
        !report.emitted_cues.is_empty(),
    );

    let mut hasher = Fnv1a::new(axis_seed);
    hasher.write_str(&report.session_id);
    hasher.write_u8(heist_pct);
    hasher.write_u32(report.betrayal_event.gold_stolen);
    hasher.write_usize(report.emitted_cues.len());
    hasher.write_u8(u8::from(report.economy_conserved));

    SoakAxisResult {
        axis: SoakAxisKind::PvPvERaccoonBetrayal,
        passed: violations == 0,
        checks_run: checks,
        violations,
        detail: format!(
            "phase={:?}, heist_pct={heist_pct}, stolen={}, economy_conserved={}",
            report.final_phase, report.betrayal_event.gold_stolen, report.economy_conserved
        ),
        digest: hasher.finish(),
    }
}

fn soak_meta_progression_and_save(axis_seed: u64) -> SoakAxisResult {
    let showcase = evaluate_meta_progression_showcase();

    let profile = MetaProfile::with_starting_shards(format!("soak-{axis_seed:016x}"), 350);
    let tamper_rejected = match encode_meta_save(&profile) {
        Ok(mut envelope) => {
            let clean_ok = decode_and_verify_meta_save(&envelope).is_ok_and(|p| p == profile);
            envelope.payload_json = envelope
                .payload_json
                .replace("\"shards\":350", "\"shards\":99999");
            let tampered_err = matches!(
                decode_and_verify_meta_save(&envelope),
                Err(MetaProgressionError::SaveDigestMismatch { .. })
            );
            clean_ok && tampered_err
        }
        Err(_) => false,
    };

    let mut checks = 0usize;
    let mut violations = 0usize;
    record_check(
        &mut checks,
        &mut violations,
        showcase.final_ladder.tier == RankTier::Mythic,
    );
    record_check(
        &mut checks,
        &mut violations,
        showcase.save_roundtrip_verified,
    );
    record_check(
        &mut checks,
        &mut violations,
        showcase.save_schema_version == SAVE_SCHEMA_VERSION_V2,
    );
    record_check(
        &mut checks,
        &mut violations,
        showcase.unlocked_cosmetics_count >= 1,
    );
    record_check(&mut checks, &mut violations, showcase.wildcard_total > 0);
    record_check(&mut checks, &mut violations, tamper_rejected);

    let mut hasher = Fnv1a::new(axis_seed);
    hasher.write_u64(showcase.save_digest);
    hasher.write_u32(showcase.matches_played);
    hasher.write_u8(showcase.max_ascension_unlocked);
    hasher.write_u32(showcase.wildcard_total);
    hasher.write_u8(u8::from(tamper_rejected));

    SoakAxisResult {
        axis: SoakAxisKind::MetaProgressionAndSave,
        passed: violations == 0,
        checks_run: checks,
        violations,
        detail: format!(
            "tier={:?}, schema=v{}, roundtrip={}, tamper_rejected={tamper_rejected}",
            showcase.final_ladder.tier,
            showcase.save_schema_version,
            showcase.save_roundtrip_verified
        ),
        digest: hasher.finish(),
    }
}

fn soak_card_factory_12_families(axis_seed: u64) -> SoakAxisResult {
    let report = compile_universal_card_batch_showcase();
    let health = check_engine_binding_health();
    let outliers = prioritize_outliers(&report);
    let outliers_sorted = outliers.windows(2).all(|w| {
        (w[0].priority, w[0].card_name.as_str()) <= (w[1].priority, w[1].card_name.as_str())
    });

    let mut checks = 0usize;
    let mut violations = 0usize;
    record_check(
        &mut checks,
        &mut violations,
        report.covered_mechanic_families.len() == MechanicBindingKind::ALL.len(),
    );
    record_check(&mut checks, &mut violations, report.total_cards == 12);
    record_check(
        &mut checks,
        &mut violations,
        health.mechanics_all_passed && health.subgame_bridge_ready,
    );
    record_check(&mut checks, &mut violations, !outliers.is_empty());
    record_check(&mut checks, &mut violations, outliers_sorted);

    let mut hasher = Fnv1a::new(axis_seed);
    hasher.write_u64(report.report_hash);
    hasher.write_usize(report.covered_mechanic_families.len());
    hasher.write_usize(outliers.len());
    hasher.write_u8(u8::from(health.mechanics_all_passed));

    SoakAxisResult {
        axis: SoakAxisKind::CardFactory12Families,
        passed: violations == 0,
        checks_run: checks,
        violations,
        detail: format!(
            "families={}/{}, cards={}, outliers={}, health_ok={}",
            report.covered_mechanic_families.len(),
            MechanicBindingKind::ALL.len(),
            report.total_cards,
            outliers.len(),
            health.mechanics_all_passed && health.subgame_bridge_ready
        ),
        digest: hasher.finish(),
    }
}

fn soak_render_viewport_multi_platform(axis_seed: u64) -> SoakAxisResult {
    let report = plan_all_platform_viewports_showcase();

    let mut checks = 0usize;
    let mut violations = 0usize;
    record_check(&mut checks, &mut violations, report.all_budgets_ok);
    record_check(&mut checks, &mut violations, report.hosiery_shader_valid);
    record_check(
        &mut checks,
        &mut violations,
        report.desktop.frame_budget_ok && report.desktop.vram_budget_ok,
    );
    record_check(
        &mut checks,
        &mut violations,
        report.mobile.frame_budget_ok && report.mobile.vram_budget_ok,
    );
    record_check(
        &mut checks,
        &mut violations,
        report.webgpu.frame_budget_ok && report.webgpu.vram_budget_ok,
    );
    record_check(
        &mut checks,
        &mut violations,
        report.canonical_diff_scenes >= 4,
    );
    record_check(&mut checks, &mut violations, report.rig_capsule_count > 0);
    record_check(
        &mut checks,
        &mut violations,
        report.clarity_transition_secs > 0.0,
    );

    let mut hasher = Fnv1a::new(axis_seed);
    hasher.write_u64(report.plans_digest);
    hasher.write_u8(u8::from(report.all_budgets_ok));
    hasher.write_u8(u8::from(report.hosiery_shader_valid));
    hasher.write_usize(report.canonical_diff_scenes);
    hasher.write_usize(report.rig_capsule_count);

    SoakAxisResult {
        axis: SoakAxisKind::RenderViewportMultiPlatform,
        passed: violations == 0,
        checks_run: checks,
        violations,
        detail: format!(
            "budgets_ok={}, hosiery_ok={}, diff_scenes={}, capsules={}",
            report.all_budgets_ok,
            report.hosiery_shader_valid,
            report.canonical_diff_scenes,
            report.rig_capsule_count
        ),
        digest: hasher.finish(),
    }
}

fn record_check(checks: &mut usize, violations: &mut usize, ok: bool) {
    *checks = checks.saturating_add(1);
    if !ok {
        *violations = violations.saturating_add(1);
    }
}

#[derive(Clone, Copy)]
enum SwarmFixtureKind {
    Commander,
    Creature,
    TokenCreature,
}

fn make_swarm_snapshot(
    object_id: u64,
    owner: u32,
    card_def: &str,
    name: &str,
    kind: SwarmFixtureKind,
    combat_role: CombatRole,
    path_aura_id: Option<&str>,
) -> PermanentVisualSnapshot {
    let is_token = matches!(kind, SwarmFixtureKind::TokenCreature);
    let is_commander = matches!(kind, SwarmFixtureKind::Commander);
    PermanentVisualSnapshot {
        object_id: ObjectId(object_id),
        owner: PlayerId(owner),
        controller: PlayerId(owner),
        card_def_id: CardDefId::new(card_def),
        name: name.to_owned(),
        is_token,
        is_commander,
        is_mythic: is_commander,
        is_land: false,
        is_creature: true,
        tapped_state: TapState::Untapped,
        summoning_sickness: SummoningSickness::Ready,
        base_power: Some(2),
        base_toughness: Some(2),
        effective_power: Some(2),
        effective_toughness: Some(2),
        marked_damage: 0,
        counters: BTreeMap::new(),
        keywords: BTreeSet::new(),
        attachment_signature: Vec::new(),
        combat_role,
        path_aura_id: path_aura_id.map(str::to_owned),
    }
}

fn sample_commander_seats() -> Vec<SeatSnapshotInput> {
    (0..4_u32)
        .map(|idx| SeatSnapshotInput {
            player_id: PlayerId(idx),
            display_name: format!("Seat {idx}"),
            life: 40,
            commander_damage_received: BTreeMap::new(),
            hand_count: 7,
            library_count: 92,
            graveyard_count: 0,
            mana_pool: ManaPoolSummary::default(),
            static_badges: Vec::new(),
            seat_color_hex: "#4488ff".to_owned(),
            is_active_turn: idx == 0,
            has_priority: idx == 0,
        })
        .collect()
}

fn build_table_frame(
    local_player: PlayerId,
    seats: &[SeatSnapshotInput],
    clusters: Vec<ef_arena_table_ux::PermanentCluster>,
    budget: Board3dBudget,
    clarity_mode: TacticalClarityMode,
) -> ArenaTableLayoutFrame {
    let battlefield =
        build_battlefield_layout(local_player, seats, &clusters, CameraFocusTarget::Overview);
    let phase_strip = build_phase_strip(
        Phase::PrecombatMain,
        local_player,
        &[],
        FullControlMode::Off,
        Vec::new(),
        Vec::new(),
    );
    let arrows = build_arrow_set(
        &[],
        ArrowFilterMode::AllActive,
        DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
        None,
    );
    ArenaTableLayoutFrame {
        clarity_mode,
        budget,
        clusters,
        stack_overlay: StackOverlayLayout::default(),
        battlefield,
        hand_fan: HandFanLayout::default(),
        peripheral_dock: PeripheralCastDock::default(),
        phase_strip,
        arrows,
        hover_inspector: None,
        active_sfx_cues: Vec::new(),
    }
}

/// Deterministic 64-bit FNV-1a hasher used to fingerprint soak outcomes.
#[derive(Debug, Clone, Copy)]
struct Fnv1a(u64);

impl Fnv1a {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    fn new(seed: u64) -> Self {
        let mut hasher = Self(Self::OFFSET_BASIS);
        hasher.write_u64(seed);
        hasher
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
    }

    fn write_u8(&mut self, value: u8) {
        self.write_bytes(&[value]);
    }

    fn write_u32(&mut self, value: u32) {
        self.write_bytes(&value.to_le_bytes());
    }

    fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    fn write_str(&mut self, value: &str) {
        self.write_usize(value.len());
        self.write_bytes(value.as_bytes());
    }

    const fn finish(self) -> u64 {
        self.0
    }
}

/// Deterministic SplitMix64 mixing helper for deriving independent per-axis seeds.
const fn mix_seed(base_seed: u64, index: u64) -> u64 {
    let mut z = base_seed.wrapping_add(index.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
