//! Deterministic multi-game 4-player Commander pod and fog-of-war redaction soak harness.

use std::panic::{AssertUnwindSafe, catch_unwind};

use ef_mtg_politics::{RedactedZoneView, redact_for_seat};
use ef_mtg_rules::{
    FormatRules, GameState, ObjectId, PlayerId, PlayerStatus, ZoneContents, ZoneId, ZoneKind,
};
use ef_story_duel::{BotPersona, StoryEncounterSpec, find_encounter, run_pod_turn_loop};
use serde::{Deserialize, Serialize};

use crate::{Fnv1a, MAX_SOAK_TICKS, mix_seed};

const COMMANDER_POD_ID: &str = "parlor-pod-01-astral-express";
const COMMANDER_SEAT_COUNT: usize = 4;
const COMMANDER_STARTING_LIFE: i32 = 40;

/// Maximum permitted games in a single [`run_commander_soak`] call.
pub const MAX_COMMANDER_SOAK_GAMES: usize = 10_000;

const BOT_ROTATION: [BotPersona; 3] = [
    BotPersona::Aggressive,
    BotPersona::Control,
    BotPersona::PoliticalCommander,
];

/// Configuration controlling a deterministic Commander pod soak run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderSoakConfig {
    /// Number of 4-player Commander pod games to simulate.
    pub games: usize,
    /// Maximum turns executed per game simulation.
    pub turns_per_game: u32,
    /// Root deterministic seed used to derive per-game seeds and persona rotations.
    pub base_seed: u64,
}

/// Summary report emitted by [`run_commander_soak`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderSoakReport {
    /// Number of pod games that ran to completion without panicking.
    pub games_completed: usize,
    /// Cumulative turns executed across all completed games.
    pub total_turns: u64,
    /// Cumulative priority passes processed across all completed games.
    pub total_priority_passes: u64,
    /// Number of per-seat fog-of-war redaction projections validated.
    pub redaction_checks_passed: usize,
    /// Ordered list of invariant violation descriptions (empty when healthy).
    pub invariant_violations: Vec<String>,
    /// Deterministic FNV-1a fingerprint of the soak pass outcomes.
    pub determinism_hash: u64,
}

/// Executes `config.games` deterministic 4-player Commander pod simulations while checking
/// 40-life invariants and strict opponent hand/library fog-of-war redaction.
#[must_use]
pub fn run_commander_soak(config: &CommanderSoakConfig) -> CommanderSoakReport {
    let mut hasher = Fnv1a::new(config.base_seed);
    hasher.write_usize(config.games);
    hasher.write_u32(config.turns_per_game);

    let mut report = CommanderSoakReport {
        games_completed: 0,
        total_turns: 0,
        total_priority_passes: 0,
        redaction_checks_passed: 0,
        invariant_violations: Vec::new(),
        determinism_hash: 0,
    };

    if config.games > MAX_COMMANDER_SOAK_GAMES {
        report.invariant_violations.push(format!(
            "commander soak games {} exceeds limit {MAX_COMMANDER_SOAK_GAMES}",
            config.games
        ));
    }
    if config.turns_per_game > MAX_SOAK_TICKS {
        report.invariant_violations.push(format!(
            "commander soak turns_per_game {} exceeds limit {MAX_SOAK_TICKS}",
            config.turns_per_game
        ));
    }
    if !report.invariant_violations.is_empty() {
        report.determinism_hash = hasher.finish();
        return report;
    }

    if FormatRules::Commander.starting_life() != COMMANDER_STARTING_LIFE {
        report.invariant_violations.push(format!(
            "commander starting life expected {COMMANDER_STARTING_LIFE}, got {}",
            FormatRules::Commander.starting_life()
        ));
    }

    let Some(base_spec) = find_encounter(COMMANDER_POD_ID) else {
        report
            .invariant_violations
            .push(format!("missing Commander pod spec `{COMMANDER_POD_ID}`"));
        report.determinism_hash = hasher.finish();
        return report;
    };

    for game_idx in 0..config.games {
        let game_seed = mix_seed(config.base_seed, game_idx as u64);
        let spec = build_seeded_pod_spec(&base_spec, game_seed);

        let loop_result = catch_unwind(AssertUnwindSafe(|| {
            run_pod_turn_loop(&spec, config.turns_per_game)
        }));

        match loop_result {
            Ok(Ok(sim)) => {
                report.games_completed = report.games_completed.saturating_add(1);
                report.total_turns = report
                    .total_turns
                    .saturating_add(u64::from(sim.total_turns));
                report.total_priority_passes = report
                    .total_priority_passes
                    .saturating_add(u64::from(sim.total_priority_passes));

                if sim.total_turns == 0 {
                    report
                        .invariant_violations
                        .push(format!("game {game_idx}: recorded zero turns"));
                }
                if sim.total_priority_passes == 0 {
                    report
                        .invariant_violations
                        .push(format!("game {game_idx}: recorded zero priority passes"));
                }
                if sim.final_active_players == 0 || sim.final_active_players > COMMANDER_SEAT_COUNT
                {
                    report.invariant_violations.push(format!(
                        "game {game_idx}: invalid final_active_players {}",
                        sim.final_active_players
                    ));
                }

                hasher.write_u64(game_seed);
                hasher.write_u32(sim.total_turns);
                hasher.write_u32(sim.total_priority_passes);
                hasher.write_usize(sim.final_active_players);
                hasher.write_u8(u8::from(sim.reached_turn_limit));
                hasher.write_usize(sim.fired_cue_hooks.len());
                for cue in &sim.fired_cue_hooks {
                    hasher.write_str(cue);
                }
            }
            Ok(Err(err)) => {
                report
                    .invariant_violations
                    .push(format!("game {game_idx}: pod simulation error: {err}"));
            }
            Err(_) => {
                report
                    .invariant_violations
                    .push(format!("game {game_idx}: pod simulation panicked"));
            }
        }

        // Sample fog-of-war redaction and exact 40-life invariants on every game.
        verify_pod_redaction_sample(game_idx, game_seed, &mut report, &mut hasher);
    }

    report.determinism_hash = hasher.finish();
    report
}

fn build_seeded_pod_spec(base: &StoryEncounterSpec, game_seed: u64) -> StoryEncounterSpec {
    let mut spec = base.clone();
    if !spec.seats.is_empty() {
        let seat_shift = (game_seed as usize) % spec.seats.len();
        spec.seats.rotate_left(seat_shift);
    }

    for (idx, seat) in spec.seats.iter_mut().enumerate() {
        let persona_idx = ((game_seed >> ((idx * 8) & 63)) as usize + idx) % BOT_ROTATION.len();
        seat.bot_persona = Some(BOT_ROTATION[persona_idx]);
    }
    spec
}

fn verify_pod_redaction_sample(
    game_idx: usize,
    game_seed: u64,
    report: &mut CommanderSoakReport,
    hasher: &mut Fnv1a,
) {
    let player_ids = vec![PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)];
    let Ok(mut state) = GameState::new_game(FormatRules::Commander, player_ids.clone()) else {
        report
            .invariant_violations
            .push(format!("game {game_idx}: failed to initialize GameState"));
        return;
    };

    for &pid in &player_ids {
        let Some(player) = state.players.get(&pid) else {
            report
                .invariant_violations
                .push(format!("game {game_idx}: missing seat {pid}"));
            return;
        };
        if player.life != COMMANDER_STARTING_LIFE {
            report.invariant_violations.push(format!(
                "game {game_idx}: seat {pid} life expected {COMMANDER_STARTING_LIFE}, got {}",
                player.life
            ));
        }
        if player.status != PlayerStatus::Active {
            report.invariant_violations.push(format!(
                "game {game_idx}: seat {pid} expected active status at start"
            ));
        }
    }

    let mut next_obj = 100u64.saturating_add((game_idx as u64).saturating_mul(100));
    let mut next_zone = 1u64;
    let mut expected_hands: [Vec<ObjectId>; COMMANDER_SEAT_COUNT] = Default::default();
    let mut expected_lib_lens: [usize; COMMANDER_SEAT_COUNT] = [0; COMMANDER_SEAT_COUNT];

    for (seat_idx, &pid) in player_ids.iter().enumerate() {
        let hand_count = 3 + ((game_seed >> (seat_idx * 4)) as usize % 5);
        let mut hand_zone = ZoneContents::new(ZoneId(next_zone), ZoneKind::Hand, Some(pid));
        next_zone = next_zone.saturating_add(1);
        for _ in 0..hand_count {
            let oid = ObjectId(next_obj);
            next_obj = next_obj.saturating_add(1);
            hand_zone.push_top(oid);
            expected_hands[seat_idx].push(oid);
        }
        let _ = state.zones.insert(hand_zone.id(), hand_zone);

        let lib_count = 10 + ((game_seed >> (16 + seat_idx * 4)) as usize % 15);
        let mut lib_zone = ZoneContents::new(ZoneId(next_zone), ZoneKind::Library, Some(pid));
        next_zone = next_zone.saturating_add(1);
        for _ in 0..lib_count {
            let oid = ObjectId(next_obj);
            next_obj = next_obj.saturating_add(1);
            lib_zone.push_top(oid);
        }
        expected_lib_lens[seat_idx] = lib_count;
        let _ = state.zones.insert(lib_zone.id(), lib_zone);

        let mut command_zone = ZoneContents::new(ZoneId(next_zone), ZoneKind::Command, Some(pid));
        next_zone = next_zone.saturating_add(1);
        command_zone.push_top(ObjectId(next_obj));
        next_obj = next_obj.saturating_add(1);
        let _ = state.zones.insert(command_zone.id(), command_zone);

        let grave_zone = ZoneContents::new(ZoneId(next_zone), ZoneKind::Graveyard, Some(pid));
        next_zone = next_zone.saturating_add(1);
        let _ = state.zones.insert(grave_zone.id(), grave_zone);
    }

    let viewer = player_ids[(game_seed as usize) % player_ids.len()];
    let view = redact_for_seat(&state, viewer);

    let mut check_ok = view.viewer == viewer && view.players.len() == COMMANDER_SEAT_COUNT;
    if !check_ok {
        report.invariant_violations.push(format!(
            "game {game_idx}: malformed redacted view for viewer {viewer}"
        ));
    }

    for player_view in &view.players {
        let seat_idx = player_view.player.0 as usize;
        if seat_idx >= COMMANDER_SEAT_COUNT {
            report.invariant_violations.push(format!(
                "game {game_idx}: out-of-bounds seat index {}",
                player_view.player
            ));
            check_ok = false;
            continue;
        }
        if player_view.life != COMMANDER_STARTING_LIFE {
            report.invariant_violations.push(format!(
                "game {game_idx}: redacted life mismatch for {}: got {}",
                player_view.player, player_view.life
            ));
            check_ok = false;
        }

        match &player_view.library {
            RedactedZoneView::HiddenCount(count) if *count == expected_lib_lens[seat_idx] => {}
            other => {
                report.invariant_violations.push(format!(
                    "game {game_idx}: library leak or mismatch for {}: {other:?}",
                    player_view.player
                ));
                check_ok = false;
            }
        }

        if player_view.player == viewer {
            match &player_view.hand {
                RedactedZoneView::Public(ids) if ids == &expected_hands[seat_idx] => {}
                other => {
                    report.invariant_violations.push(format!(
                        "game {game_idx}: viewer own hand mismatch for {viewer}: {other:?}"
                    ));
                    check_ok = false;
                }
            }
        } else {
            match &player_view.hand {
                RedactedZoneView::HiddenCount(count)
                    if *count == expected_hands[seat_idx].len() => {}
                other => {
                    report.invariant_violations.push(format!(
                        "game {game_idx}: opponent hand leak for {}: {other:?}",
                        player_view.player
                    ));
                    check_ok = false;
                }
            }
        }

        if !matches!(player_view.graveyard, RedactedZoneView::Public(_))
            || !matches!(player_view.exile, RedactedZoneView::Public(_))
            || !matches!(player_view.command, RedactedZoneView::Public(_))
        {
            report.invariant_violations.push(format!(
                "game {game_idx}: public zone unexpectedly redacted for {}",
                player_view.player
            ));
            check_ok = false;
        }

        hasher.write_u32(player_view.player.0);
        hasher.write_usize(expected_hands[seat_idx].len());
        hasher.write_usize(expected_lib_lens[seat_idx]);
    }

    if check_ok {
        report.redaction_checks_passed = report.redaction_checks_passed.saturating_add(1);
    }
}
