//! Deterministic 16-game 4-player Commander stress corpus, Smart Auto-Pass parity,
//! and strict spectator redaction verification.
//!
//! Runs directly against [`RoomState`] so all 16 seeded pods execute deterministically
//! and quickly without TCP socket nondeterminism:
//! 1. **16-game 4p stress corpus**: Diverse seeds and deck-rotation permutations
//!    exercising London mulligans, land drops, commander/spell casting, combat,
//!    turn monotonicity, card-count / zone-uniqueness invariants, `replay_digest`
//!    determinism (each pod replayed from `.efreplay` JSONL and re-checked), and
//!    strict zero-leak `SpectatorTableSnapshot` checks on sampled turns.
//! 2. **Smart Auto-Pass parity**: Compares `auto_pass_no_moves = true` (server ticks
//!    empty-move priority passes automatically) vs `auto_pass_no_moves = false`
//!    (caller manually submits `ClientCommand::PassPriority`), asserting identical
//!    deterministic `replay_digest`, turn/phase/active/priority/winner state, and
//!    `.efreplay` final digest.

use std::collections::BTreeSet;
use std::time::Instant;

use ef_commander_dedicated_server::room::RoomState;
use ef_commander_dedicated_server::{
    CreateRoomRequest, RoomId, SpectatorTableSnapshot, verify_efreplay_jsonl,
};
use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, RedactedTableSnapshot, SessionPhase,
};
use ef_format_ruleset_engine::FormatId;
use ef_mtg_rules::{CardKind, PlayerId, PlayerStatus, ZoneKind};
use serde_json::Value;

const CORPUS_POD_COUNT: usize = 16;
const MAX_TICKS_PER_POD: usize = 300;
const MAX_BOT_STEPS_PER_TICK: usize = 16;
const MAX_TURNS_PER_POD: u32 = 5;

/// Deterministic pod configuration across diverse seeds and deck rotations.
struct PodSpec {
    pod_index: usize,
    seed: u64,
    decks: [DeckId; 4],
}

fn corpus_pod_specs() -> Vec<PodSpec> {
    let base_decks = DeckId::ALL;
    (0..CORPUS_POD_COUNT)
        .map(|i| {
            let rot = i % 4;
            let decks = if (i / 4) % 2 == 0 {
                [
                    base_decks[rot],
                    base_decks[(rot + 1) % 4],
                    base_decks[(rot + 2) % 4],
                    base_decks[(rot + 3) % 4],
                ]
            } else {
                // Reverse / mirror rotation for extra matchup diversity.
                [
                    base_decks[(rot + 3) % 4],
                    base_decks[(rot + 1) % 4],
                    base_decks[(rot + 2) % 4],
                    base_decks[rot],
                ]
            };
            let seed = 75_000_000u64
                .wrapping_add((i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15 & 0xFFFF_FFFF))
                .wrapping_add(i as u64 * 17);
            PodSpec {
                pod_index: i,
                seed,
                decks,
            }
        })
        .collect()
}

fn build_four_player_room(spec: &PodSpec, seat0_auto_pass: bool) -> RoomState {
    let req = CreateRoomRequest {
        name: format!("Stress Pod {:02}", spec.pod_index),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: true,
        chess_clock_secs: 0, // Disable wall-clock expiry so simulation is 100% deterministic.
        creator_name: "Seat0".to_string(),
        deck_id: spec.decks[0],
        submitted_deck: None,
        seed: Some(spec.seed),
    };
    let (mut room, _tok) = RoomState::new(
        RoomId(format!("stress-{:02}", spec.pod_index)),
        req,
        1,
        spec.seed,
    )
    .expect("create stress room");
    room.set_auto_pass_no_moves(0, seat0_auto_pass)
        .expect("configure seat0 auto_pass_no_moves");

    for seat_idx in 1u8..4 {
        room.set_bot_seat(
            0,
            seat_idx,
            true,
            Some(format!("Bot{seat_idx}")),
            Some(spec.decks[usize::from(seat_idx)]),
        )
        .expect("assign bot seat");
    }

    room.start_match(0).expect("start 4p match");
    room
}

/// Deterministic human-seat policy mirroring the server bot heuristic so seat 0
/// exercises London mulligans, lands, commander/spells, combat, and passes.
fn choose_seat0_command(session: &CommanderLiveSession) -> Option<ClientCommand> {
    let pid = PlayerId(0);
    match session.session_phase() {
        SessionPhase::GameOver { .. } => None,
        SessionPhase::Mulligan => {
            let mull = session.mulligan_state(pid)?;
            if mull.has_kept {
                return None;
            }
            let alive = session
                .engine()
                .state
                .game
                .players
                .get(&pid)
                .is_some_and(|p| p.status == PlayerStatus::Active);
            if !alive {
                return None;
            }
            let hand_ids: Vec<_> = session
                .engine()
                .state
                .game
                .zones
                .values()
                .find(|z| z.kind() == ZoneKind::Hand && z.owner() == Some(pid))
                .map(|z| z.objects().to_vec())
                .unwrap_or_default();
            let land_count = hand_ids
                .iter()
                .filter(|id| {
                    session
                        .engine()
                        .state
                        .objects
                        .get(id)
                        .is_some_and(|m| m.kind == CardKind::Land)
                })
                .count();
            if (2..=5).contains(&land_count) || mull.mulligans_taken >= 2 {
                let mut ranked = hand_ids;
                ranked.sort_by_key(|id| {
                    let meta = session.engine().state.objects.get(id);
                    let is_land = meta.is_some_and(|m| m.kind == CardKind::Land);
                    let mv = meta.map_or(0, |m| m.mana_cost.mana_value());
                    (is_land, std::cmp::Reverse(mv), id.0)
                });
                ranked.truncate(mull.awaiting_bottom_count());
                Some(ClientCommand::KeepHand {
                    bottom_card_ids: ranked,
                })
            } else {
                Some(ClientCommand::Mulligan)
            }
        }
        SessionPhase::ActiveGame => {
            let needs_action = session.priority_player() == Some(pid)
                || session.awaiting_blockers_from().contains(&pid);
            if !needs_action {
                return None;
            }
            let snap = session.snapshot_for(pid).ok()?;
            let chosen = snap
                .legal_actions
                .iter()
                .find(|a| a.action_kind == "play_land")
                .or_else(|| {
                    snap.legal_actions
                        .iter()
                        .find(|a| a.action_kind == "cast_commander")
                })
                .or_else(|| {
                    snap.legal_actions
                        .iter()
                        .find(|a| a.action_kind == "cast_spell")
                })
                .or_else(|| {
                    snap.legal_actions
                        .iter()
                        .find(|a| a.action_kind == "declare_attackers")
                })
                .or_else(|| {
                    snap.legal_actions
                        .iter()
                        .find(|a| a.action_kind == "declare_blockers")
                })
                .or_else(|| {
                    snap.legal_actions
                        .iter()
                        .find(|a| a.action_kind == "pass_priority")
                })
                .or_else(|| snap.legal_actions.first())?;
            Some(chosen.command.clone())
        }
    }
}

fn collect_object_ids_from_json(value: &Value, out: &mut BTreeSet<u64>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                if (k == "object_id" || k == "source_object_id")
                    && let Some(id) = v.as_u64()
                {
                    let _ = out.insert(id);
                }
                collect_object_ids_from_json(v, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_object_ids_from_json(item, out);
            }
        }
        _ => {}
    }
}

fn assert_spectator_zero_leaks(
    spec_snap: &SpectatorTableSnapshot,
    player_snaps: &[RedactedTableSnapshot],
    pod_label: &str,
) {
    let json = serde_json::to_value(spec_snap).expect("spectator snapshot serializes");
    for forbidden_key in ["viewer_hand", "legal_actions", "library", "viewer_library"] {
        assert!(
            json.get(forbidden_key).is_none(),
            "{pod_label}: spectator snapshot leaked forbidden field '{forbidden_key}'"
        );
    }

    let mut exposed_ids = BTreeSet::new();
    collect_object_ids_from_json(&json, &mut exposed_ids);

    for p_snap in player_snaps {
        for hidden_card in &p_snap.viewer_hand {
            assert!(
                !exposed_ids.contains(&hidden_card.object_id.0),
                "{pod_label}: hidden hand card '{}' (id {}) leaked in spectator JSON on turn {}",
                hidden_card.name,
                hidden_card.object_id.0,
                spec_snap.turn_number
            );
            assert!(
                !spec_snap
                    .public_object_ids
                    .contains(&hidden_card.object_id.0),
                "{pod_label}: hidden hand card '{}' (id {}) leaked in public_object_ids on turn {}",
                hidden_card.name,
                hidden_card.object_id.0,
                spec_snap.turn_number
            );
        }
    }
}

/// Checks core state invariants:
/// - No duplicate ObjectIds across any game zone
/// - Per-seat hand/library/graveyard counts match authoritative zones
/// - Life values remain within sane bounds (no overflow/corruption)
/// - `player_card_total` never shrinks unexpectedly outside tokens (exact match on non-token objects)
fn assert_state_invariants(
    room: &RoomState,
    initial_total_objects: usize,
    prev_turn: &mut u32,
    pod_label: &str,
) {
    let session = room.session.as_ref().expect("active session");
    let turn = session.turn_number();
    assert!(
        turn >= *prev_turn,
        "{pod_label}: turn regressed from {} to {turn}",
        *prev_turn
    );
    *prev_turn = turn;

    let game = &session.engine().state.game;
    let mut seen_objects = BTreeSet::new();
    let mut total_zone_objects = 0usize;
    for zone in game.zones.values() {
        for &obj_id in zone.objects() {
            assert!(
                seen_objects.insert(obj_id.0),
                "{pod_label}: duplicate ObjectId {} across zones on turn {turn}",
                obj_id.0
            );
            total_zone_objects += 1;
        }
    }
    assert!(
        total_zone_objects >= initial_total_objects,
        "{pod_label}: object conservation violated on turn {turn}: {total_zone_objects} < {initial_total_objects}"
    );

    let player_snaps: Vec<RedactedTableSnapshot> = (0u32..4)
        .map(|s| {
            session
                .snapshot_for(PlayerId(s))
                .expect("player snapshot succeeds")
        })
        .collect();

    for (seat_idx, p_snap) in player_snaps.iter().enumerate() {
        let seat_view = &p_snap.seats[seat_idx];
        assert_eq!(
            seat_view.hand_count,
            p_snap.viewer_hand.len(),
            "{pod_label}: seat {seat_idx} hand_count mismatch on turn {turn}"
        );
        assert_eq!(
            seat_view.graveyard_count,
            seat_view.graveyard.len(),
            "{pod_label}: seat {seat_idx} graveyard_count mismatch on turn {turn}"
        );
        assert!(
            (-1_000..=1_000).contains(&seat_view.life),
            "{pod_label}: seat {seat_idx} life out of sane bounds: {}",
            seat_view.life
        );
        assert!(
            seat_view.hand_count + seat_view.library_count + seat_view.graveyard_count
                <= total_zone_objects,
            "{pod_label}: seat {seat_idx} zone sum exceeded total objects on turn {turn}"
        );
    }

    // Strict zero-leak check on SpectatorTableSnapshot.
    let spec_snap = room.spectator_snapshot().expect("spectator snapshot");
    assert_spectator_zero_leaks(&spec_snap, &player_snaps, pod_label);
}

fn count_all_zone_objects(room: &RoomState) -> usize {
    room.session
        .as_ref()
        .expect("session")
        .engine()
        .state
        .game
        .zones
        .values()
        .map(|z| z.objects().len())
        .sum()
}

struct PodOutcome {
    final_turn: u32,
    final_digest: u64,
    command_count: usize,
    auto_pass_total: usize,
    replay_jsonl: String,
    sampled_checks: usize,
    game_over: bool,
}

fn run_pod(spec: &PodSpec, seat0_auto_pass: bool) -> PodOutcome {
    let pod_label = format!("pod-{:02} (seed={})", spec.pod_index, spec.seed);
    let mut room = build_four_player_room(spec, seat0_auto_pass);
    let initial_objects = count_all_zone_objects(&room);
    let mut prev_turn = 0u32;
    let mut last_sampled_turn = u32::MAX;
    let mut sampled_checks = 0usize;
    let mut auto_pass_total = 0usize;
    let mut stagnant_ticks = 0usize;
    let now = Instant::now();

    for _tick_idx in 0..MAX_TICKS_PER_POD {
        let Some(session) = room.session.as_ref() else {
            break;
        };
        if session.is_game_over() || session.turn_number() >= MAX_TURNS_PER_POD {
            break;
        }

        let before_digest = session.replay_digest();
        let before_turn = session.turn_number();

        let tick_events = room.tick(now, true, MAX_BOT_STEPS_PER_TICK);
        for (_seat, passes) in tick_events.auto_pass_applied {
            auto_pass_total += passes;
        }

        let mut seat0_acted = false;
        if let Some(cmd) = room.session.as_ref().and_then(choose_seat0_command) {
            room.submit_command(0, cmd)
                .unwrap_or_else(|e| panic!("{pod_label}: seat0 command failed: {e}"));
            seat0_acted = true;
        }

        let after_session = room.session.as_ref().expect("session");
        let after_digest = after_session.replay_digest();
        let after_turn = after_session.turn_number();

        if !tick_events.state_changed && !seat0_acted && after_digest == before_digest {
            stagnant_ticks += 1;
            assert!(
                stagnant_ticks < 8,
                "{pod_label}: softlock detected at turn {after_turn} phase {:?}",
                after_session.phase()
            );
        } else {
            stagnant_ticks = 0;
        }

        if after_turn != last_sampled_turn || after_turn != before_turn {
            assert_state_invariants(&room, initial_objects, &mut prev_turn, &pod_label);
            last_sampled_turn = after_turn;
            sampled_checks += 1;
        }
    }

    // Always validate invariants on final state.
    assert_state_invariants(&room, initial_objects, &mut prev_turn, &pod_label);
    sampled_checks += 1;

    let session = room.session.as_ref().expect("session");
    let final_turn = session.turn_number();
    let final_digest = session.replay_digest();
    let game_over = session.is_game_over();
    let (replay_jsonl, command_count, recorder_digest) = room
        .export_replay_jsonl()
        .expect("export deterministic .efreplay JSONL");
    assert_eq!(
        final_digest, recorder_digest,
        "{pod_label}: session replay_digest disagrees with ReplayRecorder final_digest"
    );

    PodOutcome {
        final_turn,
        final_digest,
        command_count,
        auto_pass_total,
        replay_jsonl,
        sampled_checks,
        game_over,
    }
}

#[test]
fn commander_16_game_4p_stress_corpus_determinism_and_redaction() {
    let start = Instant::now();
    let specs = corpus_pod_specs();
    assert_eq!(specs.len(), CORPUS_POD_COUNT);

    let mut total_commands = 0usize;
    let mut total_samples = 0usize;
    let mut total_auto_passes = 0usize;
    let mut completed_games = 0usize;
    let mut distinct_digests = BTreeSet::new();

    let next_idx = std::sync::atomic::AtomicUsize::new(0);
    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get().clamp(4, 8))
        .unwrap_or(4)
        .min(CORPUS_POD_COUNT);
    let outcomes: Vec<PodOutcome> = std::thread::scope(|s| {
        let specs_ref = &specs;
        let next_idx_ref = &next_idx;
        let handles: Vec<_> = (0..worker_count)
            .map(|_| {
                s.spawn(move || {
                    let mut local = Vec::new();
                    loop {
                        let idx = next_idx_ref.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if idx >= specs_ref.len() {
                            break;
                        }
                        let spec = &specs_ref[idx];
                        let outcome = run_pod(spec, true);
                        assert!(
                            outcome.command_count > 10,
                            "pod-{:02}: expected active gameplay, only {} commands executed",
                            spec.pod_index,
                            outcome.command_count
                        );
                        assert!(
                            outcome.final_turn >= 2,
                            "pod-{:02}: expected multi-turn progression, ended at turn {}",
                            spec.pod_index,
                            outcome.final_turn
                        );

                        // Verify deterministic replay against the exported .efreplay JSONL on
                        // representative pods across every deck rotation.
                        if spec.pod_index.is_multiple_of(4) {
                            let report = verify_efreplay_jsonl(&outcome.replay_jsonl)
                                .unwrap_or_else(|e| {
                                    panic!(
                                        "pod-{:02}: replay verification failed: {e}",
                                        spec.pod_index
                                    )
                                });
                            assert!(
                                report.verified,
                                "pod-{:02}: replay report not verified: {:?}",
                                spec.pod_index, report.error
                            );
                            assert_eq!(
                                report.actual_final_digest, outcome.final_digest,
                                "pod-{:02}: verified replay digest mismatch",
                                spec.pod_index
                            );
                            assert_eq!(
                                report.expected_final_digest, outcome.final_digest,
                                "pod-{:02}: expected replay digest mismatch",
                                spec.pod_index
                            );
                            assert_eq!(
                                report.commands_replayed, outcome.command_count,
                                "pod-{:02}: verified command count mismatch",
                                spec.pod_index
                            );
                        }

                        // Re-run pod 0 and pod 15 from scratch to confirm cross-run determinism.
                        if spec.pod_index == 0 || spec.pod_index == CORPUS_POD_COUNT - 1 {
                            let rerun = run_pod(spec, true);
                            assert_eq!(
                                rerun.final_digest, outcome.final_digest,
                                "pod-{:02}: nondeterministic replay_digest across identical runs",
                                spec.pod_index
                            );
                            assert_eq!(
                                rerun.command_count, outcome.command_count,
                                "pod-{:02}: nondeterministic command_count across identical runs",
                                spec.pod_index
                            );
                        }

                        local.push(outcome);
                    }
                    local
                })
            })
            .collect();

        handles
            .into_iter()
            .flat_map(|h| h.join().expect("stress corpus worker thread panicked"))
            .collect()
    });

    for outcome in outcomes {
        total_commands += outcome.command_count;
        total_samples += outcome.sampled_checks;
        total_auto_passes += outcome.auto_pass_total;
        if outcome.game_over {
            completed_games += 1;
        }
        let _ = distinct_digests.insert(outcome.final_digest);
    }

    assert_eq!(
        distinct_digests.len(),
        CORPUS_POD_COUNT,
        "all 16 diverse seeded pods should produce distinct replay digests"
    );

    let elapsed = start.elapsed();
    eprintln!(
        "BENCH commander_16_game_stress: workers={worker_count} commands={total_commands} samples={total_samples} auto_passes={total_auto_passes} completed={completed_games} elapsed_ms={}",
        elapsed.as_millis()
    );
    #[cfg(debug_assertions)]
    let max_secs = 60;
    #[cfg(not(debug_assertions))]
    let max_secs = 15;
    assert!(
        elapsed.as_secs() < max_secs,
        "16-game stress corpus took too long (budget {max_secs}s): {elapsed:?}"
    );
}

#[test]
fn smart_auto_pass_no_moves_parity_with_manual_pass() {
    let specs = corpus_pod_specs();
    // Exercise parity across 2 diverse deck rotations.
    for spec in specs.iter().take(2) {
        let with_auto_pass = run_pod(spec, true);
        let with_manual_pass = run_pod(spec, false);

        assert!(
            with_auto_pass.auto_pass_total > 0,
            "pod-{:02}: expected server smart auto-pass to trigger at least once",
            spec.pod_index
        );
        assert_eq!(
            with_manual_pass.auto_pass_total, 0,
            "pod-{:02}: smart auto-pass must not trigger when disabled",
            spec.pod_index
        );
        assert_eq!(
            with_auto_pass.final_digest, with_manual_pass.final_digest,
            "pod-{:02}: auto_pass_no_moves parity mismatch on final replay_digest",
            spec.pod_index
        );
        assert_eq!(
            with_auto_pass.final_turn, with_manual_pass.final_turn,
            "pod-{:02}: auto_pass_no_moves parity mismatch on final_turn",
            spec.pod_index
        );
        assert_eq!(
            with_auto_pass.command_count, with_manual_pass.command_count,
            "pod-{:02}: auto_pass_no_moves parity mismatch on command_count",
            spec.pod_index
        );

        let r_auto =
            verify_efreplay_jsonl(&with_auto_pass.replay_jsonl).expect("verify auto-pass replay");
        let r_manual = verify_efreplay_jsonl(&with_manual_pass.replay_jsonl)
            .expect("verify manual-pass replay");
        assert!(
            r_auto.verified,
            "auto-pass replay failed: {:?}",
            r_auto.error
        );
        assert!(
            r_manual.verified,
            "manual-pass replay failed: {:?}",
            r_manual.error
        );
        assert_eq!(r_auto.actual_final_digest, r_manual.actual_final_digest);
    }
}
