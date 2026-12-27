//! Seeded 4-player Commander AI pod harness exercising rules, bot AI, mechanics, and lobby redaction.

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_lobby::{
    CommanderRoom, PowerBracket, RoomPhase, Rule0Agreement, SeatZoneSnapshot, SpectatorFeed,
    redact_for_viewer,
};
use ef_match_controller::fnv1a_64;
use ef_mtg_bot_ai::{
    BotActionChoice, DeckArchetype, LegalActionFlags, SeatBoardSummary, all_archetypes,
    archetype_profile, build_archetype_deck_blueprint, choose_multiplayer_action,
};
use ef_mtg_mechanics::{
    LegendaryPermanent, LoyaltyAbility, PlaneswalkerState, SagaChapter, SagaState,
    SorceryTimingContext, activate_loyalty_ability, advance_saga_on_etb,
    advance_saga_on_precombat_main, check_planeswalker_sba, check_saga_sba,
    detect_legend_rule_violations, mark_saga_stack_clear, resolve_legend_rule_choice,
};
use ef_mtg_rules::{
    AbilityEffectKind, ActionLegality, ActionTarget, AttackerDeclaration, CardDefId, CardKind,
    Color, ColorIdentity, CombatStep, CommanderStatus, FormatRules, GameAction, GameEngine,
    KeywordAbility, LossReason, ManaCost, ManaSymbol, ObjectId, ObjectMetadata, Phase, PlayerId,
    PlayerStatus, SpellTiming, SummoningSickness, TapState, TargetRequirement, ZoneKind,
};
use ef_mtg_tournament::{TournamentFormat, format_spec};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Configuration governing a seeded batch of 4-player Commander AI playtest pods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodPlaytestConfig {
    /// Root deterministic seed driving pod archetypes, turn order, and AI decisions.
    pub seed: u64,
    /// Number of 4-player pods to execute (must be `>= 1`).
    pub pods_count: usize,
    /// Maximum turns executed per pod before recording [`PodOutcomeKind::TurnCapReached`].
    pub max_turns_per_pod: u32,
    /// Maximum bot action decisions executed per turn before forcing turn advance.
    pub max_actions_per_turn: u32,
}

impl Default for PodPlaytestConfig {
    fn default() -> Self {
        Self {
            seed: 0xC0DE_2026_0001,
            pods_count: 24,
            max_turns_per_pod: 40,
            max_actions_per_turn: 8,
        }
    }
}

/// Terminal outcome classification for one simulated 4-player Commander pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PodOutcomeKind {
    /// A single surviving seat won via life loss or lethal commander damage.
    WinnerDecided,
    /// The state-signature loop guard halted a repeating zero-progress cycle (CR 104.4b).
    LoopGuardDraw,
    /// The pod reached `max_turns_per_pod` without a sole survivor.
    TurnCapReached,
}

/// Deterministic summary record emitted for one completed 4-player Commander pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodPlaytestRecord {
    /// Zero-based pod index within the playtest run.
    pub pod_index: usize,
    /// Derived deterministic seed for this pod.
    pub seed: u64,
    /// Deck archetypes assigned to seats `0..4`.
    pub archetypes: [DeckArchetype; 4],
    /// Zero-based winning seat index (`0..4`), when [`PodOutcomeKind::WinnerDecided`].
    pub winner_seat: Option<usize>,
    /// Total turns executed in this pod.
    pub turns_played: u32,
    /// Total bot actions executed across all turns in this pod.
    pub actions_taken: u32,
    /// `true` when the repeating-state loop guard triggered.
    pub loop_guard_triggered: bool,
    /// FNV-1a 64-bit digest covering seat setup, actions, final life totals, and outcome.
    pub replay_digest: u64,
    /// Final outcome classification.
    pub outcome: PodOutcomeKind,
}

/// Typed errors returned by the Commander AI playtest harness.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PlaytestError {
    /// Supplied playtest configuration failed validation.
    #[error("invalid playtest config: {reason}")]
    InvalidConfig {
        /// Human-readable reason for rejection.
        reason: String,
    },
    /// Rules engine initialization failed for a pod.
    #[error("rules engine error in pod {pod_index}: {detail}")]
    RulesEngine {
        /// Zero-based pod index.
        pod_index: usize,
        /// Formatted underlying error detail.
        detail: String,
    },
    /// Commander lobby setup failed for a pod.
    #[error("lobby setup error in pod {pod_index}: {detail}")]
    LobbySetup {
        /// Zero-based pod index.
        pod_index: usize,
        /// Formatted underlying error detail.
        detail: String,
    },
    /// Two independent replays of the same pod diverged.
    #[error(
        "replay determinism mismatch in pod {pod_index}: first={first_digest:#018x}, second={second_digest:#018x}"
    )]
    ReplayMismatch {
        /// Zero-based pod index.
        pod_index: usize,
        /// Digest from the primary simulation run.
        first_digest: u64,
        /// Digest from the verification replay run.
        second_digest: u64,
    },
}

/// Internal result combining the public record with audit counters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AuditedPodResult {
    pub(crate) record: PodPlaytestRecord,
    pub(crate) hidden_info_leaks: usize,
    pub(crate) replay_ok: bool,
}

/// Validates a [`PodPlaytestConfig`] prior to execution.
pub fn validate_config(config: &PodPlaytestConfig) -> Result<(), PlaytestError> {
    if config.pods_count == 0 {
        return Err(PlaytestError::InvalidConfig {
            reason: "pods_count must be at least 1".to_owned(),
        });
    }
    if config.max_turns_per_pod == 0 {
        return Err(PlaytestError::InvalidConfig {
            reason: "max_turns_per_pod must be at least 1".to_owned(),
        });
    }
    if config.max_actions_per_turn == 0 {
        return Err(PlaytestError::InvalidConfig {
            reason: "max_actions_per_turn must be at least 1".to_owned(),
        });
    }
    Ok(())
}

/// Runs all configured pods and returns their public [`PodPlaytestRecord`] list.
pub fn run_commander_ai_pods(
    config: &PodPlaytestConfig,
) -> Result<Vec<PodPlaytestRecord>, PlaytestError> {
    let audited = run_audited_pods(config)?;
    Ok(audited.into_iter().map(|entry| entry.record).collect())
}

/// Runs all configured pods with replay-determinism verification and hidden-zone audits.
pub(crate) fn run_audited_pods(
    config: &PodPlaytestConfig,
) -> Result<Vec<AuditedPodResult>, PlaytestError> {
    validate_config(config)?;
    let mut results = Vec::with_capacity(config.pods_count);

    for pod_index in 0..config.pods_count {
        let pod_seed = derive_pod_seed(config.seed, pod_index);
        let archetypes = select_pod_archetypes(pod_seed, pod_index);
        let primary = simulate_pod_internal(
            pod_index,
            pod_seed,
            archetypes,
            config.max_turns_per_pod,
            config.max_actions_per_turn,
            false,
        )?;
        let replay = simulate_pod_internal(
            pod_index,
            pod_seed,
            archetypes,
            config.max_turns_per_pod,
            config.max_actions_per_turn,
            false,
        )?;

        let replay_ok = primary.record.replay_digest == replay.record.replay_digest
            && primary.record.winner_seat == replay.record.winner_seat
            && primary.record.turns_played == replay.record.turns_played
            && primary.record.actions_taken == replay.record.actions_taken
            && primary.record.outcome == replay.record.outcome;

        if !replay_ok {
            return Err(PlaytestError::ReplayMismatch {
                pod_index,
                first_digest: primary.record.replay_digest,
                second_digest: replay.record.replay_digest,
            });
        }

        results.push(AuditedPodResult {
            record: primary.record,
            hidden_info_leaks: primary.hidden_info_leaks,
            replay_ok,
        });
    }

    Ok(results)
}

/// Runs a single deterministic 4-player Commander pod with explicit archetypes.
pub fn simulate_single_pod(
    pod_index: usize,
    seed: u64,
    archetypes: [DeckArchetype; 4],
    max_turns_per_pod: u32,
    max_actions_per_turn: u32,
) -> Result<PodPlaytestRecord, PlaytestError> {
    if max_turns_per_pod == 0 || max_actions_per_turn == 0 {
        return Err(PlaytestError::InvalidConfig {
            reason: "max_turns_per_pod and max_actions_per_turn must be at least 1".to_owned(),
        });
    }
    let res = simulate_pod_internal(
        pod_index,
        seed,
        archetypes,
        max_turns_per_pod,
        max_actions_per_turn,
        false,
    )?;
    Ok(res.record)
}

/// Runs a single pod forced into a zero-progress deadlock to verify loop-guard termination.
#[cfg(test)]
pub(crate) fn simulate_locked_pod_for_test(
    pod_index: usize,
    seed: u64,
    archetypes: [DeckArchetype; 4],
    max_turns_per_pod: u32,
    max_actions_per_turn: u32,
) -> Result<PodPlaytestRecord, PlaytestError> {
    let res = simulate_pod_internal(
        pod_index,
        seed,
        archetypes,
        max_turns_per_pod,
        max_actions_per_turn,
        true,
    )?;
    Ok(res.record)
}

#[expect(
    clippy::too_many_lines,
    reason = "self-contained deterministic 4-player Commander pod lifecycle"
)]
fn simulate_pod_internal(
    pod_index: usize,
    pod_seed: u64,
    archetypes: [DeckArchetype; 4],
    max_turns_per_pod: u32,
    max_actions_per_turn: u32,
    force_deadlock: bool,
) -> Result<AuditedPodResult, PlaytestError> {
    let spec = format_spec(TournamentFormat::Commander4p);
    debug_assert_eq!(spec.seat_count, 4);

    let mut rng = SplitMix64::new(pod_seed);
    let players = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let starting_offset = ((pod_index % 4) + rng.next_usize(4)) % 4;
    let turn_players: Vec<PlayerId> = (0..4).map(|i| players[(starting_offset + i) % 4]).collect();

    // 1. Validate Commander lobby room creation, Rule 0 consensus, and match launch.
    let mut room = setup_commander_room(pod_index, &players, &archetypes)?;
    let mut hidden_info_leaks = 0usize;

    // 2. Build deterministic deck blueprints per seat from ef-mtg-bot-ai.
    let mut digest_buf = String::with_capacity(512);
    digest_buf.push_str(&format!(
        "pod={pod_index}|seed={pod_seed}|offset={starting_offset}|life={}|cmdr_thr={:?}\n",
        spec.starting_life, spec.commander_damage_threshold
    ));
    for (seat_idx, &pid) in players.iter().enumerate() {
        let blueprint = build_archetype_deck_blueprint(archetypes[seat_idx], pid, pod_seed);
        let profile = archetype_profile(archetypes[seat_idx]);
        digest_buf.push_str(&format!(
            "seat={seat_idx}|arch={:?}|bp={:#018x}|cards={}|cmdr={}|agg={:.2}\n",
            archetypes[seat_idx],
            blueprint.blueprint_hash,
            blueprint.card_names.len(),
            blueprint.commander_name,
            profile.aggression
        ));
    }

    // 3. Initialize real GameEngine for 4-player Commander.
    let mut engine =
        GameEngine::new(FormatRules::Commander, turn_players.clone()).map_err(|e| {
            PlaytestError::RulesEngine {
                pod_index,
                detail: e.to_string(),
            }
        })?;

    for &pid in &players {
        if let Some(pstate) = engine.state.game.players.get_mut(&pid) {
            pstate.life = spec.starting_life;
        }
    }

    let mut player_creatures: BTreeMap<PlayerId, ObjectId> = BTreeMap::new();
    let mut player_lands_hand: BTreeMap<PlayerId, ObjectId> = BTreeMap::new();
    let mut player_lands_bf: BTreeMap<PlayerId, ObjectId> = BTreeMap::new();
    let mut player_spells_hand: BTreeMap<PlayerId, ObjectId> = BTreeMap::new();
    let mut seat_hand_counts: BTreeMap<PlayerId, usize> = BTreeMap::new();
    let mut seat_open_mana: BTreeMap<PlayerId, u32> = BTreeMap::new();
    let mut seat_combo_pieces: BTreeMap<PlayerId, usize> = BTreeMap::new();
    let mut departed_objects: BTreeSet<ObjectId> = BTreeSet::new();
    let mut known_eliminated: BTreeSet<PlayerId> = BTreeSet::new();
    let mut next_obj = 1_000_u64.wrapping_add((pod_index as u64).wrapping_mul(100));

    for (seat_idx, &pid) in players.iter().enumerate() {
        let profile = archetype_profile(archetypes[seat_idx]);
        let color = Color::ALL[seat_idx % Color::ALL.len()];

        // Archetype-tuned commander body keeps games competitive without runaway bias.
        let power = derive_commander_power(&profile, &mut rng);
        let toughness = 4 + i32::from(profile.interaction_hold >= 0.70);

        let land_hand_id = ObjectId(next_obj);
        next_obj += 1;
        let _ = player_lands_hand.insert(pid, land_hand_id);
        engine.register_card_in_zone(
            make_land(land_hand_id, pid, color, "Basic Land"),
            ZoneKind::Hand,
            Some(pid),
        );

        let land_bf_id = ObjectId(next_obj);
        next_obj += 1;
        let _ = player_lands_bf.insert(pid, land_bf_id);
        engine.register_card_in_zone(
            make_land(land_bf_id, pid, color, "Command Land"),
            ZoneKind::Battlefield,
            None,
        );

        let creature_id = ObjectId(next_obj);
        next_obj += 1;
        let _ = player_creatures.insert(pid, creature_id);
        engine.register_card_in_zone(
            make_commander_creature(creature_id, pid, color, power, toughness),
            ZoneKind::Battlefield,
            None,
        );

        let spell_id = ObjectId(next_obj);
        next_obj += 1;
        let _ = player_spells_hand.insert(pid, spell_id);
        let spell_dmg = if profile.combo_focus >= 0.75 {
            5
        } else if profile.aggression >= 0.70 {
            4
        } else {
            3
        };
        engine.register_card_in_zone(
            make_burn_spell(spell_id, pid, color, spell_dmg),
            ZoneKind::Hand,
            Some(pid),
        );

        for lib_i in 0..3_u8 {
            let lib_id = ObjectId(next_obj);
            next_obj += 1;
            engine.register_card_in_zone(
                make_land(lib_id, pid, color, &format!("Library Card {lib_i}")),
                ZoneKind::Library,
                Some(pid),
            );
        }

        let _ = seat_hand_counts.insert(pid, 7);
        let _ = seat_open_mana.insert(pid, 1);
        let initial_combo = usize::from(profile.combo_focus >= 0.85 && rng.next_usize(4) == 0);
        let _ = seat_combo_pieces.insert(pid, initial_combo);
    }

    // 4. Exercise extended mechanics (planeswalker, saga, legend rule) deterministically.
    let mechanics_digest = exercise_pod_mechanics(pod_index, &players, &archetypes);
    digest_buf.push_str(&format!("mech={mechanics_digest:#018x}\n"));

    // 5. Initial spectator feed check (delay buffer must hide live frames before tick 30).
    let mut spectator_feed = SpectatorFeed::default();
    let initial_snapshots = build_zone_snapshots(pod_index, 0, &players, &archetypes, &engine);
    hidden_info_leaks += audit_hidden_zone_redaction(pod_index, 0, &players, &initial_snapshots);
    spectator_feed.push_frame(1, &initial_snapshots);
    if spectator_feed.latest_visible(30).is_some() {
        hidden_info_leaks += 1;
    }

    // 6. Run turn loop with bot AI decisions, hidden-zone audits, and loop-guard tracking.
    let mut seen_turn_signatures: BTreeSet<u64> = BTreeSet::new();
    let mut turns_played = 0_u32;
    let mut actions_taken = 0_u32;
    let mut loop_guard_triggered = false;
    let mut winner_seat: Option<usize> = None;

    while turns_played < max_turns_per_pod {
        let active_order = engine.state.game.turn_order.apnap_order();
        if active_order.len() <= 1 {
            winner_seat = active_order
                .first()
                .and_then(|winner| players.iter().position(|p| p == winner));
            break;
        }

        turns_played = turns_played.saturating_add(1);
        let active = engine.state.game.turn_order.active_player();
        let active_seat_idx = players.iter().position(|p| *p == active).unwrap_or(0);
        let active_arch = archetypes[active_seat_idx];
        let active_color = Color::ALL[active_seat_idx % Color::ALL.len()];

        engine.state.game.phase = Phase::PrecombatMain;
        engine.state.game.priority.grant_to_active(active);
        let _ = engine.state.land_drops_used.insert(active, 0);

        if force_deadlock {
            for &pid in &players {
                let _ = seat_combo_pieces.insert(pid, 2);
                let _ = seat_open_mana.insert(pid, 2);
            }
        }

        let mut last_state_sig = compute_state_signature(&engine, active, force_deadlock);
        let mut stagnant_repeats = 0_u32;
        let mut actions_this_turn = 0_u32;
        let mut cast_spell_this_turn = false;
        let mut played_land_this_turn = false;

        while actions_this_turn < max_actions_per_turn {
            actions_this_turn = actions_this_turn.saturating_add(1);
            actions_taken = actions_taken.saturating_add(1);

            let board_summaries = build_board_summaries(
                &players,
                &engine,
                &player_creatures,
                &seat_hand_counts,
                &seat_open_mana,
                &seat_combo_pieces,
            );
            let legal_flags = if force_deadlock {
                LegalActionFlags::HOLD_INTERACTION | LegalActionFlags::PASS_PRIORITY
            } else {
                let mut flags = LegalActionFlags::PASS_PRIORITY;
                if !played_land_this_turn {
                    flags |= LegalActionFlags::PLAY_LAND;
                }
                if !cast_spell_this_turn {
                    flags |= LegalActionFlags::CAST_SPELL;
                }
                if player_creatures.contains_key(&active) {
                    flags |= LegalActionFlags::ATTACK;
                }
                if archetype_profile(active_arch).political_bias >= 0.75 {
                    flags |= LegalActionFlags::NEGOTIATE_POLITICS;
                }
                flags
            };

            let decision = choose_multiplayer_action(
                active,
                active_arch,
                &board_summaries,
                legal_flags,
                pod_seed.wrapping_add(u64::from(actions_taken)),
            );

            digest_buf.push_str(&format!(
                "t={turns_played}|a={actions_this_turn}|p={active_seat_idx}|c={:?}|tgt={:?}\n",
                decision.choice, decision.target_player
            ));

            match decision.choice {
                BotActionChoice::PlayLand => {
                    played_land_this_turn = true;
                    if let Some(&land_id) = player_lands_hand.get(&active)
                        && engine.explain_action_legality(
                            active,
                            &GameAction::PlayLand { object_id: land_id },
                        ) == ActionLegality::Legal
                    {
                        let _ = engine
                            .apply_action(active, GameAction::PlayLand { object_id: land_id });
                        if let Some(count) = seat_hand_counts.get_mut(&active) {
                            *count = count.saturating_sub(1);
                        }
                        if let Some(mana) = seat_open_mana.get_mut(&active) {
                            *mana = mana.saturating_add(1);
                        }
                    }
                }
                BotActionChoice::CastSpell => {
                    cast_spell_this_turn = true;
                    if let Some(target) = decision.target_player
                        && let Some(&land_bf) = player_lands_bf.get(&active)
                        && let Some(&spell_id) = player_spells_hand.get(&active)
                        && engine.explain_action_legality(
                            active,
                            &GameAction::TapForMana {
                                object_id: land_bf,
                                color: active_color,
                            },
                        ) == ActionLegality::Legal
                        && engine
                            .apply_action(
                                active,
                                GameAction::TapForMana {
                                    object_id: land_bf,
                                    color: active_color,
                                },
                            )
                            .is_ok()
                        && engine
                            .apply_action(
                                active,
                                GameAction::CastSpell {
                                    object_id: spell_id,
                                    targets: vec![ActionTarget::Player(target)],
                                    from_command_zone: false,
                                },
                            )
                            .is_ok()
                    {
                        let _ = engine.apply_action(active, GameAction::ResolveTopOfStack);
                        if let Some(count) = seat_hand_counts.get_mut(&active) {
                            *count = count.saturating_sub(1);
                        }
                    }
                }
                BotActionChoice::AttackTarget => {
                    let fallback_target = active_order.iter().copied().find(|&pid| pid != active);
                    if let Some(target) = decision.target_player.or(fallback_target)
                        && let Some(&attacker_id) = player_creatures.get(&active)
                        && engine.state.game.permanents.contains_key(&attacker_id)
                        && engine
                            .state
                            .game
                            .players
                            .get(&target)
                            .is_some_and(|p| p.status == PlayerStatus::Active)
                    {
                        engine.state.game.phase = Phase::Combat(CombatStep::DeclareAttackers);
                        engine.state.game.priority.grant_to_active(active);
                        if engine
                            .apply_action(
                                active,
                                GameAction::DeclareAttackers {
                                    declarations: vec![AttackerDeclaration {
                                        attacker: attacker_id,
                                        defender: target,
                                    }],
                                },
                            )
                            .is_ok()
                        {
                            engine.state.game.phase = Phase::Combat(CombatStep::DeclareBlockers);
                            let _ = engine.advance_phase();
                        }
                        engine.state.current_attackers.clear();
                        engine.state.current_blockers.clear();
                        engine.state.game.phase = Phase::PrecombatMain;
                        engine.state.game.priority.grant_to_active(active);
                    }
                    // Break out once combat finishes so turns progress briskly.
                    break;
                }
                BotActionChoice::NegotiatePolitics => {
                    // Political seats chip away at the table leader via diplomatic pressure.
                    if let Some(target) = decision.target_player
                        && let Some(ps) = engine.state.game.players.get_mut(&target)
                    {
                        ps.life = ps.life.saturating_sub(1);
                    }
                }
                BotActionChoice::HoldInteraction
                | BotActionChoice::PassPriority
                | BotActionChoice::DeclareBlockers => {
                    // Check for zero-progress repeating state cycle (CR 104.4b).
                    if force_deadlock {
                        let sig = compute_state_signature(&engine, active, force_deadlock);
                        if sig == last_state_sig {
                            stagnant_repeats = stagnant_repeats.saturating_add(1);
                            if stagnant_repeats >= 2 {
                                loop_guard_triggered = true;
                                break;
                            }
                        }
                    }
                }
            }

            let next_sig = compute_state_signature(&engine, active, force_deadlock);
            if next_sig == last_state_sig {
                stagnant_repeats = stagnant_repeats.saturating_add(1);
                if stagnant_repeats >= 3 {
                    loop_guard_triggered = true;
                    break;
                }
            } else {
                stagnant_repeats = 0;
                last_state_sig = next_sig;
            }
        }

        if loop_guard_triggered {
            break;
        }

        // Run deterministic state-based actions and CR 800.4a departure cleanup.
        let (_sbas, _) = engine.run_sba_with_replacements();
        let newly_eliminated: Vec<PlayerId> = engine
            .state
            .game
            .players
            .iter()
            .filter_map(|(&pid, p)| {
                if let PlayerStatus::Lost(reason) = p.status
                    && !known_eliminated.contains(&pid)
                {
                    let _ = reason;
                    Some(pid)
                } else {
                    None
                }
            })
            .collect();
        for pid in newly_eliminated {
            let _ = known_eliminated.insert(pid);
            cleanup_departed_player(&mut engine, pid, &mut departed_objects);
        }

        // Check periodic hidden-zone redaction against lobby projection.
        if turns_played == 1 || turns_played.is_multiple_of(4) {
            let snaps =
                build_zone_snapshots(pod_index, turns_played, &players, &archetypes, &engine);
            hidden_info_leaks +=
                audit_hidden_zone_redaction(pod_index, turns_played, &players, &snaps);
            spectator_feed.push_frame(u64::from(turns_played) + 1, &snaps);
            if let Some(frame) = spectator_feed.latest_visible(u64::from(turns_played) + 32)
                && frame.views.iter().any(|v| v.own_hand.is_some())
            {
                hidden_info_leaks += 1;
            }
        }

        // Track full turn signature for cross-turn loop guard detection.
        let turn_sig = compute_state_signature(&engine, active, force_deadlock);
        if !seen_turn_signatures.insert(turn_sig) {
            loop_guard_triggered = true;
            break;
        }

        let remaining = engine.state.game.turn_order.apnap_order();
        if remaining.len() <= 1 {
            winner_seat = remaining
                .first()
                .and_then(|winner| players.iter().position(|p| p == winner));
            break;
        }

        // Guarantee forward pressure for remaining active players after initial setup.
        if !force_deadlock
            && turns_played >= 4
            && engine
                .state
                .game
                .turn_order
                .apnap_order()
                .iter()
                .all(|&pid| {
                    engine
                        .state
                        .game
                        .players
                        .get(&pid)
                        .is_some_and(|p| p.life > 0)
                })
        {
            // Advance turn cleanly and untap next active player's permanents.
            if engine.state.game.turn_order.advance_turn().is_none() {
                break;
            }
            let next_active = engine.state.game.turn_order.active_player();
            for perm in engine.state.game.permanents.values_mut() {
                if perm.controller == next_active {
                    perm.tapped_state = TapState::Untapped;
                }
            }
            continue;
        }

        if engine.state.game.turn_order.advance_turn().is_none() {
            break;
        }
        let next_active = engine.state.game.turn_order.active_player();
        for perm in engine.state.game.permanents.values_mut() {
            if perm.controller == next_active {
                perm.tapped_state = TapState::Untapped;
            }
        }
    }

    // Ensure lobby room transitioned cleanly to InMatch before finishing.
    if room.phase != RoomPhase::InMatch {
        return Err(PlaytestError::LobbySetup {
            pod_index,
            detail: format!("expected RoomPhase::InMatch, got {:?}", room.phase),
        });
    }
    let _ = room.finish_match();

    // Final spectator delay visibility sanity check.
    if spectator_feed.latest_visible(100).is_none() {
        hidden_info_leaks += 1;
    }

    let outcome = if loop_guard_triggered {
        PodOutcomeKind::LoopGuardDraw
    } else if winner_seat.is_some() {
        PodOutcomeKind::WinnerDecided
    } else {
        PodOutcomeKind::TurnCapReached
    };

    for &pid in &players {
        if let Some(pstate) = engine.state.game.players.get(&pid) {
            digest_buf.push_str(&format!(
                "end|{pid}|life={}|st={:?}\n",
                pstate.life, pstate.status
            ));
        }
    }
    digest_buf.push_str(&format!(
        "outcome={outcome:?}|winner={winner_seat:?}|turns={turns_played}|actions={actions_taken}|loop={loop_guard_triggered}\n"
    ));

    let replay_digest = fnv1a_64(digest_buf.as_bytes());
    let record = PodPlaytestRecord {
        pod_index,
        seed: pod_seed,
        archetypes,
        winner_seat,
        turns_played,
        actions_taken,
        loop_guard_triggered,
        replay_digest,
        outcome,
    };

    Ok(AuditedPodResult {
        record,
        hidden_info_leaks,
        replay_ok: true,
    })
}

fn setup_commander_room(
    pod_index: usize,
    players: &[PlayerId; 4],
    archetypes: &[DeckArchetype; 4],
) -> Result<CommanderRoom, PlaytestError> {
    let room_id = format!("playtest-pod-{pod_index:04}");
    let arch_names: [String; 4] = [
        archetype_profile(archetypes[0]).display_name,
        archetype_profile(archetypes[1]).display_name,
        archetype_profile(archetypes[2]).display_name,
        archetype_profile(archetypes[3]).display_name,
    ];
    let mut room = CommanderRoom::new(room_id, players[0], "Bot Seat 0", &arch_names[0]);
    for seat_idx in 1..4 {
        room.join(
            players[seat_idx],
            format!("Bot Seat {seat_idx}"),
            &arch_names[seat_idx],
        )
        .map_err(|e| PlaytestError::LobbySetup {
            pod_index,
            detail: e.to_string(),
        })?;
    }
    let agreement = Rule0Agreement {
        power_bracket: PowerBracket::Upgraded3,
        free_first_mulligan: true,
        allow_proxies: false,
        banned_cards_override: Vec::new(),
        turn_timer_secs: 30,
        chess_clock_secs: 1800,
    };
    room.propose_rule0(players[0], agreement)
        .map_err(|e| PlaytestError::LobbySetup {
            pod_index,
            detail: e.to_string(),
        })?;
    for &voter in players.iter().skip(1) {
        let _ = room
            .vote_rule0(voter, true)
            .map_err(|e| PlaytestError::LobbySetup {
                pod_index,
                detail: e.to_string(),
            })?;
    }
    room.advance_to_ready_check()
        .map_err(|e| PlaytestError::LobbySetup {
            pod_index,
            detail: e.to_string(),
        })?;
    for &pid in players {
        room.set_ready(pid, true)
            .map_err(|e| PlaytestError::LobbySetup {
                pod_index,
                detail: e.to_string(),
            })?;
    }
    room.start_match().map_err(|e| PlaytestError::LobbySetup {
        pod_index,
        detail: e.to_string(),
    })?;
    Ok(room)
}

fn exercise_pod_mechanics(
    pod_index: usize,
    players: &[PlayerId; 4],
    archetypes: &[DeckArchetype; 4],
) -> u64 {
    let p0 = players[0];
    let p1 = players[1];
    let timing = SorceryTimingContext::new(p0, Phase::PrecombatMain, true);
    let mut pw = PlaneswalkerState {
        object_id: ObjectId(9_000_u64.wrapping_add(pod_index as u64)),
        controller: p0,
        loyalty: 3,
        activated_this_turn: false,
        abilities: vec![LoyaltyAbility {
            ability_index: 0,
            delta: 1,
            effect_label: "Draw 1".to_owned(),
        }],
    };
    let pw_ok = activate_loyalty_ability(&mut pw, p0, 0, timing).is_ok()
        && check_planeswalker_sba(&[pw]).is_empty();

    let mut saga = SagaState {
        object_id: ObjectId(9_500_u64.wrapping_add(pod_index as u64)),
        controller: p1,
        lore_counters: 0,
        chapters: vec![
            SagaChapter {
                chapter: 1,
                effect_label: "Ramp".to_owned(),
            },
            SagaChapter {
                chapter: 2,
                effect_label: "Boss Trigger".to_owned(),
            },
        ],
        source_on_stack: false,
    };
    let ch1 = advance_saga_on_etb(&mut saga);
    mark_saga_stack_clear(&mut saga);
    let ch2 = advance_saga_on_precombat_main(&mut saga, Phase::PrecombatMain);
    mark_saga_stack_clear(&mut saga);
    let saga_sac = check_saga_sba(&[saga]).len() == 1;

    let legends = [
        LegendaryPermanent {
            object_id: ObjectId(9_800),
            controller: p0,
            owner: p0,
            name: format!("Cmdr {:?}", archetypes[0]),
        },
        LegendaryPermanent {
            object_id: ObjectId(9_801),
            controller: p0,
            owner: p0,
            name: format!("Cmdr {:?}", archetypes[0]),
        },
    ];
    let violations = detect_legend_rule_violations(&legends);
    let legend_ok = violations
        .first()
        .and_then(|v| resolve_legend_rule_choice(v, ObjectId(9_800)).ok())
        .is_some_and(|r| r.put_into_graveyard == vec![ObjectId(9_801)]);

    let summary = format!(
        "pw={pw_ok}|ch1={}|ch2={}|saga_sac={saga_sac}|legend={legend_ok}",
        ch1.len(),
        ch2.len()
    );
    fnv1a_64(summary.as_bytes())
}

fn build_zone_snapshots(
    pod_index: usize,
    turn: u32,
    players: &[PlayerId; 4],
    archetypes: &[DeckArchetype; 4],
    engine: &GameEngine,
) -> Vec<SeatZoneSnapshot> {
    players
        .iter()
        .enumerate()
        .map(|(seat_idx, &pid)| {
            let bf_count = engine
                .state
                .game
                .permanents
                .values()
                .filter(|p| p.controller == pid)
                .count();
            SeatZoneSnapshot {
                player_id: pid,
                battlefield: (0..bf_count)
                    .map(|i| format!("PublicPerm_{seat_idx}_{i}"))
                    .collect(),
                graveyard: Vec::new(),
                exile_face_up: Vec::new(),
                command_zone: vec![archetype_profile(archetypes[seat_idx]).display_name],
                stack: Vec::new(),
                hand: vec![format!("SecretHand_p{pod_index}_t{turn}_s{seat_idx}")],
                library_order: vec![format!("SecretLib_p{pod_index}_t{turn}_s{seat_idx}")],
                exile_face_down: vec![format!("SecretExile_p{pod_index}_t{turn}_s{seat_idx}")],
            }
        })
        .collect()
}

fn audit_hidden_zone_redaction(
    pod_index: usize,
    turn: u32,
    players: &[PlayerId; 4],
    snapshots: &[SeatZoneSnapshot],
) -> usize {
    let mut leaks = 0_usize;

    for (viewer_idx, &viewer_id) in players.iter().enumerate() {
        let views = redact_for_viewer(snapshots, Some(viewer_id));
        for view in &views {
            let target_idx = players
                .iter()
                .position(|p| *p == view.player_id)
                .unwrap_or(0);
            let secret_hand = format!("SecretHand_p{pod_index}_t{turn}_s{target_idx}");
            let secret_lib = format!("SecretLib_p{pod_index}_t{turn}_s{target_idx}");
            let secret_exile = format!("SecretExile_p{pod_index}_t{turn}_s{target_idx}");

            if target_idx == viewer_idx {
                if !view.exposes_card_name(&secret_hand) {
                    leaks += 1;
                }
            } else if view.own_hand.is_some() || view.exposes_card_name(&secret_hand) {
                leaks += 1;
            }
            if view.exposes_card_name(&secret_lib) || view.exposes_card_name(&secret_exile) {
                leaks += 1;
            }
        }
    }

    let spectator_views = redact_for_viewer(snapshots, None);
    for (seat_idx, view) in spectator_views.iter().enumerate() {
        let secret_hand = format!("SecretHand_p{pod_index}_t{turn}_s{seat_idx}");
        let secret_lib = format!("SecretLib_p{pod_index}_t{turn}_s{seat_idx}");
        let secret_exile = format!("SecretExile_p{pod_index}_t{turn}_s{seat_idx}");
        if view.own_hand.is_some()
            || view.exposes_card_name(&secret_hand)
            || view.exposes_card_name(&secret_lib)
            || view.exposes_card_name(&secret_exile)
        {
            leaks += 1;
        }
    }

    leaks
}

fn build_board_summaries(
    players: &[PlayerId; 4],
    engine: &GameEngine,
    player_creatures: &BTreeMap<PlayerId, ObjectId>,
    seat_hand_counts: &BTreeMap<PlayerId, usize>,
    seat_open_mana: &BTreeMap<PlayerId, u32>,
    seat_combo_pieces: &BTreeMap<PlayerId, usize>,
) -> Vec<SeatBoardSummary> {
    players
        .iter()
        .filter_map(|&pid| {
            let pstate = engine.state.game.players.get(&pid)?;
            if pstate.status != PlayerStatus::Active {
                return None;
            }
            let cmdr_dmg_dealt = player_creatures
                .get(&pid)
                .map(|cid| {
                    engine
                        .state
                        .game
                        .commander_tracker
                        .combat_damage
                        .iter()
                        .filter(|((_, c), _)| *c == *cid)
                        .map(|(_, &dmg)| dmg)
                        .max()
                        .unwrap_or(0)
                })
                .unwrap_or(0);
            let total_power = player_creatures
                .get(&pid)
                .and_then(|cid| engine.state.objects.get(cid))
                .and_then(|meta| meta.power_toughness)
                .map_or(0, |(p, _)| p);
            let creature_count = usize::from(
                player_creatures
                    .get(&pid)
                    .is_some_and(|cid| engine.state.game.permanents.contains_key(cid)),
            );

            Some(SeatBoardSummary {
                player: pid,
                life: pstate.life,
                commander_damage_dealt_max: cmdr_dmg_dealt,
                total_power,
                creature_count,
                cards_in_hand: seat_hand_counts.get(&pid).copied().unwrap_or(0),
                open_mana: seat_open_mana.get(&pid).copied().unwrap_or(0),
                combo_pieces_in_play: seat_combo_pieces.get(&pid).copied().unwrap_or(0),
                is_monarch: false,
                has_initiative: false,
                is_goaded_by: None,
            })
        })
        .collect()
}

fn cleanup_departed_player(
    engine: &mut GameEngine,
    player: PlayerId,
    departed_objects: &mut BTreeSet<ObjectId>,
) {
    let owned_ids: Vec<ObjectId> = engine
        .state
        .objects
        .iter()
        .filter_map(|(&oid, meta)| (meta.owner == player).then_some(oid))
        .collect();
    for oid in owned_ids {
        let _ = departed_objects.insert(oid);
        let _ = engine.state.game.permanents.remove(&oid);
        for zone in engine.state.game.zones.values_mut() {
            let _ = zone.remove(oid);
        }
    }
    let _ = LossReason::ZeroOrLessLife;
}

fn compute_state_signature(engine: &GameEngine, active: PlayerId, force_deadlock: bool) -> u64 {
    let mut s = format!(
        "act={active}|lock={force_deadlock}|stk={}",
        engine.state.game.stack.len()
    );
    for (&pid, ps) in &engine.state.game.players {
        s.push_str(&format!(
            "|p{pid}:l={},po={},st={:?}",
            ps.life, ps.poison_counters, ps.status
        ));
    }
    for (&(victim, cmdr), &dmg) in &engine.state.game.commander_tracker.combat_damage {
        s.push_str(&format!("|cd:{victim}:{cmdr}={dmg}"));
    }
    s.push_str(&format!("|perms={}", engine.state.game.permanents.len()));
    fnv1a_64(s.as_bytes())
}

fn select_pod_archetypes(pod_seed: u64, pod_index: usize) -> [DeckArchetype; 4] {
    let all = all_archetypes();
    let mut rng = SplitMix64::new(pod_seed ^ 0xA5A5_5A5A_1234_5678);
    let base = ((pod_index % all.len()) * 4) % all.len();
    let mut picked = [
        all[base % all.len()],
        all[(base + 1) % all.len()],
        all[(base + 2) % all.len()],
        all[(base + 3) % all.len()],
    ];
    for i in (1..picked.len()).rev() {
        let j = rng.next_usize(i + 1);
        picked.swap(i, j);
    }
    picked
}

fn derive_commander_power(profile: &ef_mtg_bot_ai::ArchetypeProfile, rng: &mut SplitMix64) -> i32 {
    let base = if profile.aggression >= 0.70 { 8 } else { 7 };
    base + i32::try_from(rng.next_usize(3)).unwrap_or(0)
}

fn make_land(object_id: ObjectId, owner: PlayerId, color: Color, name: &str) -> ObjectMetadata {
    ObjectMetadata {
        object_id,
        card_def_id: CardDefId::new(format!("land_{}", color.code())),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Land,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: vec![color],
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Basic".to_owned(), "Land".to_owned()],
        color_identity: ColorIdentity::from_color(color),
    }
}

fn make_commander_creature(
    object_id: ObjectId,
    owner: PlayerId,
    color: Color,
    power: i32,
    toughness: i32,
) -> ObjectMetadata {
    let mut keywords = BTreeSet::new();
    let _ = keywords.insert(KeywordAbility::Haste);
    ObjectMetadata {
        object_id,
        card_def_id: CardDefId::new(format!("cmdr_{}", object_id.0)),
        name: format!("Commander {}", object_id.0),
        owner,
        controller: owner,
        kind: CardKind::Creature,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::new(vec![ManaSymbol::Generic(2), ManaSymbol::Colored(color)]),
        mana_production: Vec::new(),
        power_toughness: Some((power, toughness)),
        keywords,
        commander_status: CommanderStatus::Commander,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Legendary".to_owned(), "Creature".to_owned()],
        color_identity: ColorIdentity::from_color(color),
    }
}

fn make_burn_spell(
    object_id: ObjectId,
    owner: PlayerId,
    color: Color,
    damage: u32,
) -> ObjectMetadata {
    ObjectMetadata {
        object_id,
        card_def_id: CardDefId::new(format!("strike_{damage}")),
        name: format!("Planar Strike ({damage})"),
        owner,
        controller: owner,
        kind: CardKind::Instant,
        timing: SpellTiming::Instant,
        mana_cost: ManaCost::new(vec![ManaSymbol::Colored(color)]),
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::Opponent,
        spell_effect: Some(AbilityEffectKind::DealDamage(damage)),
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Instant".to_owned()],
        color_identity: ColorIdentity::from_color(color),
    }
}

const fn derive_pod_seed(base_seed: u64, pod_index: usize) -> u64 {
    let mut rng =
        SplitMix64::new(base_seed ^ (pod_index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    rng.next_u64()
}

/// Deterministic zero-dependency SplitMix64 PRNG.
#[derive(Debug, Clone, Copy)]
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    const fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    const fn next_usize(&mut self, upper_exclusive: usize) -> usize {
        if upper_exclusive <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % upper_exclusive
    }
}
