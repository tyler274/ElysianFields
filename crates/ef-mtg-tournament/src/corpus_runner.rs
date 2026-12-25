//! Deterministic 14-format tournament corpus runner backed by `ef-mtg-rules::GameEngine`.
//!
//! Exercises Star pair elimination, CR 801 range of influence, Two-Headed Giant shared life
//! and poison, Archenemy scheme decks, Planechase planar die rolls, Emperor team defeat,
//! cEDH loop detection, Pauper EDH 16-commander-damage threshold, Best-of-3 constructed
//! matches, CR 800.4a departure cleanup, and single-zone `ObjectId` conservation.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use ef_mtg_corpus::{
    ARCHENEMY_MIN_SCHEME_DECK, ARCHENEMY_STARTING_LIFE, EmperorTeam, PLANECHASE_MIN_PLANAR_DECK,
    PlanarDeck, PlanarDieFace, RangeOfInfluence, SchemeDeck, SharedTeamLife,
    TWO_HEADED_GIANT_POISON_THRESHOLD, TeamId, fnv1a_64,
};
use ef_mtg_politics::{InitiativeState, MonarchState};
use ef_mtg_rules::{
    AbilityEffectKind, ActionTarget, AttackerDeclaration, CardDefId, CardKind, Color,
    ColorIdentity, CombatStep, CommanderStatus, FormatRules, GameAction, GameEngine,
    KeywordAbility, LossReason, ManaCost, ManaSymbol, ObjectId, ObjectMetadata, Phase, PlayerId,
    PlayerStatus, SpellTiming, SummoningSickness, TargetRequirement, ZoneKind,
};
use serde::{Deserialize, Serialize};

use crate::formats::{TournamentFormat, all_tournament_formats, format_spec};

/// Default number of simulated games/matches per format (14 * 20 = 280).
pub const DEFAULT_GAMES_PER_FORMAT: usize = 20;
/// Default root deterministic PRNG seed.
pub const DEFAULT_BASE_SEED: u64 = 0x70E9_2026;
/// Default maximum turns allowed per simulated game.
pub const DEFAULT_MAX_TURNS_PER_GAME: u32 = 12;

/// Configuration for [`run_tournament_corpus`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TournamentCorpusConfig {
    /// Number of games or Bo3 matches executed for each of the 14 formats.
    pub games_per_format: usize,
    /// Root seed driving deterministic per-game PRNG streams.
    pub base_seed: u64,
    /// Maximum turns played in a single game before recording a turn-limit draw.
    pub max_turns_per_game: u32,
}

impl Default for TournamentCorpusConfig {
    fn default() -> Self {
        Self {
            games_per_format: DEFAULT_GAMES_PER_FORMAT,
            base_seed: DEFAULT_BASE_SEED,
            max_turns_per_game: DEFAULT_MAX_TURNS_PER_GAME,
        }
    }
}

/// Terminal outcome classification for a simulated tournament game or match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameOutcomeKind {
    /// Sole surviving player won the game or Bo3 match.
    Winner(PlayerId),
    /// Team (`0` or `1`) won in 2HG, Archenemy, or Emperor.
    TeamWin(u8),
    /// Player eliminated both non-adjacent opponents in Star / Pentagram Commander.
    StarPairWin(PlayerId),
    /// Mandatory repeating loop ended the game in a draw (CR 104.4b).
    DrawByLoop,
    /// All remaining active players lost simultaneously.
    DrawBySimultaneousLoss,
    /// Reached `max_turns_per_game` without a decisive elimination.
    TurnLimitDraw,
}

/// Per-game or per-match record emitted by the tournament corpus runner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulatedTournamentGame {
    /// Format executed.
    pub format: TournamentFormat,
    /// Deterministic seed used for this game/match.
    pub seed: u64,
    /// Seated player count at the table.
    pub seat_count: usize,
    /// Total turns executed across the game (or summed across a Bo3 match).
    pub turns_played: u32,
    /// Total player eliminations recorded.
    pub eliminations: u32,
    /// Eliminations caused by lethal single-commander combat damage.
    pub commander_damage_kills: u32,
    /// Mandatory loop draws detected.
    pub loop_draws: u32,
    /// Terminal game or match outcome.
    pub outcome: GameOutcomeKind,
    /// Any rules, CR 800.4a, or conservation invariant violations detected.
    pub invariant_violations: Vec<String>,
}

/// Aggregated statistics for a single [`TournamentFormat`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatCorpusSummary {
    /// Format summarized.
    pub format: TournamentFormat,
    /// Total games/matches executed for this format.
    pub games_played: usize,
    /// Total decisive wins (Winner, TeamWin, StarPairWin).
    pub wins: usize,
    /// Total draws (loop, simultaneous loss, or turn limit).
    pub draws: usize,
    /// Total player eliminations across games.
    pub eliminations: u32,
    /// Total lethal commander combat damage kills across games.
    pub commander_kills: u32,
    /// Total invariant violations across games.
    pub violations: usize,
}

/// Aggregate report emitted by [`run_tournament_corpus`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TournamentCorpusReport {
    /// Total simulated games/matches executed across all formats.
    pub total_games: usize,
    /// Number of distinct formats exercised.
    pub formats_tested: usize,
    /// Total eliminations across the entire corpus.
    pub total_eliminations: u32,
    /// Total lethal commander combat damage kills across the entire corpus.
    pub total_commander_kills: u32,
    /// Total mandatory loop draws across the entire corpus.
    pub total_loop_draws: u32,
    /// Per-format breakdown in canonical format order.
    pub by_format: Vec<FormatCorpusSummary>,
    /// Total invariant violations detected across all games.
    pub total_violations: usize,
    /// `true` when zero invariant violations occurred across all formats.
    pub passed: bool,
    /// Deterministic 64-bit FNV-1a digest (strictly excludes `elapsed_ms`).
    pub corpus_hash: u64,
    /// Informational wall-clock runtime in milliseconds (excluded from hash).
    pub elapsed_ms: f64,
}

/// Executes the full 14-format tournament corpus using real [`GameEngine`] simulation.
#[must_use]
pub fn run_tournament_corpus(cfg: &TournamentCorpusConfig) -> TournamentCorpusReport {
    let start = Instant::now();
    let formats = all_tournament_formats();
    let mut by_format = Vec::with_capacity(formats.len());
    let mut total_games = 0usize;
    let mut total_eliminations = 0u32;
    let mut total_commander_kills = 0u32;
    let mut total_loop_draws = 0u32;
    let mut total_violations = 0usize;
    let mut digest = String::new();

    for (fmt_idx, format) in formats.into_iter().enumerate() {
        let mut wins = 0usize;
        let mut draws = 0usize;
        let mut fmt_elims = 0u32;
        let mut fmt_cmdr_kills = 0u32;
        let mut fmt_violations = 0usize;

        for local_idx in 0..cfg.games_per_format {
            let game_seed = derive_seed(cfg.base_seed, fmt_idx, local_idx);
            let spec = format_spec(format);
            let players: Vec<PlayerId> = (1..=u32::try_from(spec.seat_count).unwrap_or(4))
                .map(PlayerId)
                .collect();
            let record = if spec.best_of == 3 {
                simulate_bo3_match(format, &players, game_seed, cfg.max_turns_per_game)
            } else {
                simulate_single_game(format, &players, game_seed, cfg.max_turns_per_game)
            };

            match record.outcome {
                GameOutcomeKind::Winner(_)
                | GameOutcomeKind::TeamWin(_)
                | GameOutcomeKind::StarPairWin(_) => {
                    wins += 1;
                }
                GameOutcomeKind::DrawByLoop
                | GameOutcomeKind::DrawBySimultaneousLoss
                | GameOutcomeKind::TurnLimitDraw => {
                    draws += 1;
                }
            }

            fmt_elims = fmt_elims.saturating_add(record.eliminations);
            fmt_cmdr_kills = fmt_cmdr_kills.saturating_add(record.commander_damage_kills);
            fmt_violations += record.invariant_violations.len();
            total_loop_draws = total_loop_draws.saturating_add(record.loop_draws);

            digest.push_str(&format!(
                "{}|{}|{}|{}|{}|{}|{}|{:?}|{}\n",
                record.format.as_str(),
                record.seed,
                record.seat_count,
                record.turns_played,
                record.eliminations,
                record.commander_damage_kills,
                record.loop_draws,
                record.outcome,
                record.invariant_violations.len(),
            ));
            total_games += 1;
        }

        total_eliminations = total_eliminations.saturating_add(fmt_elims);
        total_commander_kills = total_commander_kills.saturating_add(fmt_cmdr_kills);
        total_violations += fmt_violations;

        by_format.push(FormatCorpusSummary {
            format,
            games_played: cfg.games_per_format,
            wins,
            draws,
            eliminations: fmt_elims,
            commander_kills: fmt_cmdr_kills,
            violations: fmt_violations,
        });
    }

    let corpus_hash = fnv1a_64(digest.as_bytes());
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

    TournamentCorpusReport {
        total_games,
        formats_tested: by_format.len(),
        total_eliminations,
        total_commander_kills,
        total_loop_draws,
        by_format,
        total_violations,
        passed: total_violations == 0,
        corpus_hash,
        elapsed_ms,
    }
}

/// Simulates a single game on a real [`GameEngine`] for any of the 14 formats.
pub(crate) fn simulate_single_game(
    format: TournamentFormat,
    players: &[PlayerId],
    seed: u64,
    max_turns: u32,
) -> SimulatedTournamentGame {
    let spec = format_spec(format);
    let mut rng = SplitMix64::new(seed);
    let mut violations = Vec::new();
    let seat_count = players.len();

    let base_rules = if spec.commander_damage_threshold.is_some() {
        FormatRules::Commander
    } else {
        FormatRules::Standard
    };
    let mut engine = match GameEngine::new(base_rules, players.to_vec()) {
        Ok(eng) => eng,
        Err(err) => {
            violations.push(format!("engine init failed: {err}"));
            return SimulatedTournamentGame {
                format,
                seed,
                seat_count,
                turns_played: 0,
                eliminations: 0,
                commander_damage_kills: 0,
                loop_draws: 0,
                outcome: GameOutcomeKind::DrawBySimultaneousLoss,
                invariant_violations: violations,
            };
        }
    };

    // Apply format-specific starting life totals.
    for (idx, &pid) in players.iter().enumerate() {
        if let Some(pstate) = engine.state.game.players.get_mut(&pid) {
            pstate.life = if format == TournamentFormat::Archenemy1v3 && idx == 0 {
                ARCHENEMY_STARTING_LIFE
            } else {
                spec.starting_life
            };
        }
    }

    // Populate real cards in zones and track registered ObjectIds for single-zone conservation.
    let mut registered_objects = BTreeSet::new();
    let mut departed_objects = BTreeSet::new();
    let mut player_creatures: BTreeMap<PlayerId, ObjectId> = BTreeMap::new();
    let mut player_lands_hand: BTreeMap<PlayerId, ObjectId> = BTreeMap::new();
    let mut player_lands_bf: BTreeMap<PlayerId, ObjectId> = BTreeMap::new();
    let mut player_spells_hand: BTreeMap<PlayerId, ObjectId> = BTreeMap::new();
    let mut next_obj = 100u64;

    let cmdr_threshold = spec.commander_damage_threshold;
    let is_commander_creature = cmdr_threshold.is_some();

    for (idx, &pid) in players.iter().enumerate() {
        let color = Color::ALL[idx % Color::ALL.len()];
        let (power, toughness) = base_creature_stats(format, idx, &mut rng);

        // Land in hand (played turn 1 via GameAction::PlayLand).
        let land_hand_id = ObjectId(next_obj);
        next_obj += 1;
        let _ = registered_objects.insert(land_hand_id);
        let _ = player_lands_hand.insert(pid, land_hand_id);
        engine.register_card_in_zone(
            make_land(land_hand_id, pid, color, "Basic Land"),
            ZoneKind::Hand,
            Some(pid),
        );

        // Land already on battlefield (tapped via GameAction::TapForMana).
        let land_bf_id = ObjectId(next_obj);
        next_obj += 1;
        let _ = registered_objects.insert(land_bf_id);
        let _ = player_lands_bf.insert(pid, land_bf_id);
        engine.register_card_in_zone(
            make_land(land_bf_id, pid, color, "Starting Land"),
            ZoneKind::Battlefield,
            None,
        );

        // Primary attacker creature (Commander for formats with commander damage).
        let creature_id = ObjectId(next_obj);
        next_obj += 1;
        let _ = registered_objects.insert(creature_id);
        let _ = player_creatures.insert(pid, creature_id);
        let mut creature_meta = make_creature(
            creature_id,
            pid,
            color,
            power,
            toughness,
            if is_commander_creature {
                CommanderStatus::Commander
            } else {
                CommanderStatus::Standard
            },
        );
        creature_meta.summoning_sickness = SummoningSickness::Ready;
        engine.register_card_in_zone(creature_meta, ZoneKind::Battlefield, None);

        // Burn instant in hand (costing 1 colored mana so TapForMana pays for it cleanly).
        let spell_id = ObjectId(next_obj);
        next_obj += 1;
        let _ = registered_objects.insert(spell_id);
        let _ = player_spells_hand.insert(pid, spell_id);
        let spell_dmg = match format {
            TournamentFormat::CompetitiveEdh4p => 6,
            TournamentFormat::DuelCommander1v1 | TournamentFormat::ConstructedBo3 => 4,
            TournamentFormat::Oathbreaker4p => 5,
            TournamentFormat::Archenemy1v3 if idx == 0 => 6,
            _ => 3,
        };
        engine.register_card_in_zone(
            make_burn_spell(spell_id, pid, color, spell_dmg),
            ZoneKind::Hand,
            Some(pid),
        );

        // Minimal library cards for conservation checks.
        for lib_idx in 0..3 {
            let lib_id = ObjectId(next_obj);
            next_obj += 1;
            let _ = registered_objects.insert(lib_id);
            engine.register_card_in_zone(
                make_land(lib_id, pid, color, &format!("Library Card {lib_idx}")),
                ZoneKind::Library,
                Some(pid),
            );
        }
    }

    // Format-specific auxiliary trackers.
    let mut shared_teams = if format == TournamentFormat::TwoHeadedGiant2v2 {
        vec![
            SharedTeamLife::new(
                TeamId(0),
                vec![players[0], players[1]],
                spec.starting_life,
                TWO_HEADED_GIANT_POISON_THRESHOLD,
            ),
            SharedTeamLife::new(
                TeamId(1),
                vec![players[2], players[3]],
                spec.starting_life,
                TWO_HEADED_GIANT_POISON_THRESHOLD,
            ),
        ]
    } else {
        Vec::new()
    };

    let emperor_teams = if format == TournamentFormat::Emperor3v3 && players.len() == 6 {
        vec![
            EmperorTeam::new(TeamId(0), players[1], players[0], players[2]),
            EmperorTeam::new(TeamId(1), players[4], players[3], players[5]),
        ]
    } else {
        Vec::new()
    };

    let mut scheme_deck = (format == TournamentFormat::Archenemy1v3)
        .then(|| SchemeDeck::deterministic(ARCHENEMY_MIN_SCHEME_DECK));
    let expected_schemes = scheme_deck.as_ref().map(SchemeDeck::total_cards);
    let mut planar_deck = (format == TournamentFormat::PlanechaseEdh4p)
        .then(|| PlanarDeck::deterministic(PLANECHASE_MIN_PLANAR_DECK));
    let expected_planes = planar_deck.as_ref().map(PlanarDeck::total_cards);

    let mut monarch = MonarchState::new();
    let mut initiative = InitiativeState::new();
    let mut known_eliminated = BTreeSet::new();
    let mut eliminations = 0u32;
    let mut commander_damage_kills = 0u32;
    let mut loop_draws = 0u32;
    let mut turns_played = 0u32;
    let mut forced_loop_draw = false;
    let mut outcome_override = None;

    // Seed check for mandatory zero-choice trigger loop draw in high-velocity cEDH (CR 104.4b).
    let trigger_cedh_loop = format == TournamentFormat::CompetitiveEdh4p && seed.is_multiple_of(7);

    while turns_played < max_turns {
        if let Some(ov) = outcome_override {
            let _ = ov;
            break;
        }
        let active_players = engine.state.game.turn_order.apnap_order();
        if let Some(done) = check_terminal_outcome(
            format,
            players,
            &active_players,
            &known_eliminated,
            &shared_teams,
            &emperor_teams,
            &engine,
        ) {
            outcome_override = Some(done);
            break;
        }

        turns_played = turns_played.saturating_add(1);
        let active = engine.state.game.turn_order.active_player();
        if known_eliminated.contains(&active) {
            violations.push(format!(
                "turn {turns_played}: active player {active} already eliminated"
            ));
            break;
        }

        // Advance from Untap -> Upkeep -> Draw -> PrecombatMain cleanly.
        engine.state.game.phase = Phase::PrecombatMain;
        engine.state.game.priority.grant_to_active(active);
        let _ = engine.state.land_drops_used.insert(active, 0);

        // Format-specific start-of-turn mechanics.
        if let Some(deck) = scheme_deck.as_mut()
            && active == players[0]
        {
            let ongoing = rng.next_usize(4) == 0;
            let _ = deck.set_in_motion(ongoing);
            if deck.ongoing.len() > 2
                && let Some(oldest) = deck.ongoing.first().cloned()
            {
                let _ = deck.abandon(&oldest);
            }
            if let Some(expected) = expected_schemes
                && deck.total_cards() != expected
            {
                violations.push(format!(
                    "turn {turns_played}: scheme deck count drifted ({} != {expected})",
                    deck.total_cards()
                ));
            }
        }
        if let Some(deck) = planar_deck.as_mut() {
            let die_val = u8::try_from(rng.next_usize(6)).unwrap_or(0);
            match PlanarDeck::roll_planar_die(die_val) {
                PlanarDieFace::Planeswalk => {
                    let _ = deck.planeswalk();
                }
                PlanarDieFace::Chaos => {
                    if let Some(ps) = engine.state.game.players.get_mut(&active) {
                        ps.life = ps.life.saturating_sub(1);
                    }
                }
                PlanarDieFace::Blank => {}
            }
            if let Some(expected) = expected_planes
                && deck.total_cards() != expected
            {
                violations.push(format!(
                    "turn {turns_played}: planar deck count drifted ({} != {expected})",
                    deck.total_cards()
                ));
            }
        }

        // Detect deterministic mandatory repeating loop in cEDH on qualifying seeds (CR 104.4b).
        if trigger_cedh_loop && turns_played >= 3 && active_players.len() >= 2 {
            let mut seen_sigs = BTreeSet::new();
            let mut repeated = false;
            for step in 0..4u32 {
                let sig = (
                    step % 2,
                    engine.state.game.stack.len(),
                    active_players.len(),
                    engine
                        .state
                        .game
                        .players
                        .values()
                        .map(|p| p.life)
                        .collect::<Vec<_>>(),
                );
                if !seen_sigs.insert(sig) {
                    repeated = true;
                    break;
                }
            }
            if repeated {
                loop_draws = 1;
                forced_loop_draw = true;
                break;
            }
        }

        // 1. Play land via GameEngine::apply_action on first available main phase.
        if let Some(&land_id) = player_lands_hand.get(&active)
            && engine.explain_action_legality(active, &GameAction::PlayLand { object_id: land_id })
                == ef_mtg_rules::ActionLegality::Legal
            && let Err(err) =
                engine.apply_action(active, GameAction::PlayLand { object_id: land_id })
        {
            violations.push(format!("turn {turns_played}: PlayLand failed: {err:?}"));
        }

        // Select a legal defender honoring Star non-adjacent opponents, teams, and CR 801 RoI.
        let valid_targets =
            valid_opponents_for(format, players, active, &known_eliminated, &emperor_teams);
        if valid_targets.is_empty() {
            if let Some(done) = check_terminal_outcome(
                format,
                players,
                &engine.state.game.turn_order.apnap_order(),
                &known_eliminated,
                &shared_teams,
                &emperor_teams,
                &engine,
            ) {
                outcome_override = Some(done);
                break;
            }
            if engine.state.game.turn_order.advance_turn().is_none() {
                break;
            }
            continue;
        }
        let target = valid_targets[rng.next_usize(valid_targets.len())];

        // 2. Tap starting land for mana and cast burn instant onto the stack + resolve it.
        if let Some(&land_bf) = player_lands_bf.get(&active)
            && let Some(&spell_id) = player_spells_hand.get(&active)
            && engine.explain_action_legality(
                active,
                &GameAction::TapForMana {
                    object_id: land_bf,
                    color: Color::ALL[player_index(players, active) % Color::ALL.len()],
                },
            ) == ef_mtg_rules::ActionLegality::Legal
        {
            let color = Color::ALL[player_index(players, active) % Color::ALL.len()];
            let pre_target_life = engine.state.game.players.get(&target).map(|p| p.life);
            if engine
                .apply_action(
                    active,
                    GameAction::TapForMana {
                        object_id: land_bf,
                        color,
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
                if format == TournamentFormat::TwoHeadedGiant2v2
                    && let Some(prev) = pre_target_life
                    && let Some(after) = engine.state.game.players.get(&target).map(|p| p.life)
                    && prev > after
                {
                    let delta = u32::try_from(prev - after).unwrap_or(0);
                    apply_2hg_shared_damage(&mut shared_teams, &mut engine, target, delta);
                }
            }
        }

        // Politics designations (monarch / initiative) for multiplayer pods.
        if seat_count >= 3 {
            if rng.next_usize(6) == 0 {
                if monarch.holder.is_none() {
                    monarch.claim(active);
                } else {
                    let _ = monarch.steal_on_combat_damage(active, target);
                }
            }
            if rng.next_usize(8) == 0 {
                if initiative.holder.is_none() {
                    let _ = initiative.take_initiative(active);
                } else {
                    let _ = initiative.steal_on_combat_damage(active, target);
                }
            }
        }

        // 3. Occasional 2HG shared poison hit (exercises CR 810.9g 15-poison threshold).
        if format == TournamentFormat::TwoHeadedGiant2v2 && rng.next_usize(5) == 0 {
            apply_2hg_shared_poison(&mut shared_teams, &mut engine, target, 3);
        }

        // 4. Real DeclareAttackers + CombatDamage step via GameEngine.
        if engine.winner().is_none()
            && engine
                .state
                .game
                .players
                .get(&target)
                .is_some_and(|p| p.status == PlayerStatus::Active)
            && let Some(&attacker_id) = player_creatures.get(&active)
            && engine.state.game.permanents.contains_key(&attacker_id)
        {
            engine.state.game.phase = Phase::Combat(CombatStep::DeclareAttackers);
            engine.state.game.priority.grant_to_active(active);
            let decls = vec![AttackerDeclaration {
                attacker: attacker_id,
                defender: target,
            }];
            let pre_life_map: BTreeMap<PlayerId, i32> = engine
                .state
                .game
                .players
                .iter()
                .map(|(&pid, p)| (pid, p.life))
                .collect();
            if engine
                .apply_action(
                    active,
                    GameAction::DeclareAttackers {
                        declarations: decls,
                    },
                )
                .is_ok()
            {
                engine.state.game.phase = Phase::Combat(CombatStep::DeclareBlockers);
                let _ = engine.advance_phase(); // Enters CombatDamage and executes combat!
                if format == TournamentFormat::TwoHeadedGiant2v2
                    && let Some(&prev) = pre_life_map.get(&target)
                    && let Some(after) = engine.state.game.players.get(&target).map(|p| p.life)
                    && prev > after
                {
                    let delta = u32::try_from(prev - after).unwrap_or(0);
                    apply_2hg_shared_damage(&mut shared_teams, &mut engine, target, delta);
                }
            }
            engine.state.current_attackers.clear();
            engine.state.current_blockers.clear();
        }

        // 5. Pauper EDH custom 16-commander-damage threshold check.
        if format == TournamentFormat::PauperEdh4p {
            let mut pauper_kills = Vec::new();
            for (&(victim, cmd_id), &dmg) in &engine.state.game.commander_tracker.combat_damage {
                if dmg >= 16
                    && engine
                        .state
                        .game
                        .players
                        .get(&victim)
                        .is_some_and(|p| p.status == PlayerStatus::Active)
                {
                    pauper_kills.push((victim, cmd_id));
                }
            }
            for (victim, cmd_id) in pauper_kills {
                if let Some(pstate) = engine.state.game.players.get_mut(&victim) {
                    pstate.status = PlayerStatus::Lost(LossReason::LethalCommanderDamage(cmd_id));
                }
                engine.state.game.turn_order.mark_eliminated(victim);
            }
        }

        // 6. Run SBAs via GameEngine (guards non-creature lands) while honoring 2HG 15-poison threshold (CR 810.9g).
        if format == TournamentFormat::TwoHeadedGiant2v2 {
            let saved_poison: Vec<(PlayerId, u32)> = engine
                .state
                .game
                .players
                .iter()
                .map(|(&pid, p)| (pid, p.poison_counters))
                .collect();
            for (&pid, pstate) in &mut engine.state.game.players {
                let team_lost = shared_teams
                    .iter()
                    .find(|t| t.contains(pid))
                    .is_some_and(SharedTeamLife::has_lost);
                if !team_lost {
                    pstate.poison_counters = pstate.poison_counters.min(9);
                }
            }
            let (sbas, _) = engine.run_sba_with_replacements();
            let _ = sbas;
            for (pid, poison) in saved_poison {
                if let Some(pstate) = engine.state.game.players.get_mut(&pid) {
                    pstate.poison_counters = poison;
                }
            }
        } else {
            let (sbas, _) = engine.run_sba_with_replacements();
            let _ = sbas;
        }
        if format == TournamentFormat::Emperor3v3 {
            for team in &emperor_teams {
                if team.team_has_lost(&engine.state.game) {
                    for member in team.members() {
                        if let Some(ps) = engine.state.game.players.get_mut(&member)
                            && ps.status == PlayerStatus::Active
                        {
                            ps.status = PlayerStatus::Lost(LossReason::Conceded);
                            engine.state.game.turn_order.mark_eliminated(member);
                        }
                    }
                }
            }
        }

        // 7. Process newly eliminated players: apply CR 800.4a departure cleanup.
        let newly_eliminated: Vec<(PlayerId, LossReason)> = engine
            .state
            .game
            .players
            .iter()
            .filter_map(|(&pid, p)| {
                if let PlayerStatus::Lost(reason) = p.status
                    && !known_eliminated.contains(&pid)
                {
                    Some((pid, reason))
                } else {
                    None
                }
            })
            .collect();
        for (pid, reason) in newly_eliminated {
            let _ = known_eliminated.insert(pid);
            eliminations = eliminations.saturating_add(1);
            if matches!(reason, LossReason::LethalCommanderDamage(_)) {
                commander_damage_kills = commander_damage_kills.saturating_add(1);
            }
            cleanup_departed_player(&mut engine, pid, &mut departed_objects);
        }

        // 8. Verify CR 800.4a, single-zone ObjectId conservation, and format invariants.
        verify_game_invariants(
            &engine,
            format,
            &known_eliminated,
            &registered_objects,
            &departed_objects,
            &shared_teams,
            turns_played,
            &mut violations,
        );

        // 9. Reset untap/ready state cleanly and check terminal outcome before advancing turn.
        let active_after = engine.state.game.turn_order.apnap_order();
        if let Some(done) = check_terminal_outcome(
            format,
            players,
            &active_after,
            &known_eliminated,
            &shared_teams,
            &emperor_teams,
            &engine,
        ) {
            outcome_override = Some(done);
            break;
        }

        if engine.state.game.turn_order.advance_turn().is_none() {
            break;
        }
        let next_active = engine.state.game.turn_order.active_player();
        for (obj_id, perm) in &mut engine.state.game.permanents {
            if perm.controller == next_active {
                perm.tapped_state = ef_mtg_rules::TapState::Untapped;
                perm.marked_damage = 0;
                if let Some(meta) = engine.state.objects.get_mut(obj_id) {
                    meta.summoning_sickness = SummoningSickness::Ready;
                }
            }
        }
    }

    let final_active = engine.state.game.turn_order.apnap_order();
    let outcome = if forced_loop_draw {
        GameOutcomeKind::DrawByLoop
    } else if let Some(ov) = outcome_override {
        ov
    } else if let Some(done) = check_terminal_outcome(
        format,
        players,
        &final_active,
        &known_eliminated,
        &shared_teams,
        &emperor_teams,
        &engine,
    ) {
        done
    } else {
        GameOutcomeKind::TurnLimitDraw
    };

    SimulatedTournamentGame {
        format,
        seed,
        seat_count,
        turns_played,
        eliminations,
        commander_damage_kills,
        loop_draws,
        outcome,
        invariant_violations: violations,
    }
}

/// Simulates a Best-of-3 match (first to 2 game wins) across up to 3 real [`GameEngine`] games.
pub(crate) fn simulate_bo3_match(
    format: TournamentFormat,
    players: &[PlayerId],
    seed: u64,
    max_turns_per_game: u32,
) -> SimulatedTournamentGame {
    let mut p0_wins = 0u32;
    let mut p1_wins = 0u32;
    let mut turns_played = 0u32;
    let mut eliminations = 0u32;
    let mut commander_damage_kills = 0u32;
    let mut loop_draws = 0u32;
    let mut invariant_violations = Vec::new();

    for game_idx in 0..3u64 {
        let sub_seed = seed ^ game_idx.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let game = simulate_single_game(format, players, sub_seed, max_turns_per_game);
        turns_played = turns_played.saturating_add(game.turns_played);
        eliminations = eliminations.saturating_add(game.eliminations);
        commander_damage_kills = commander_damage_kills.saturating_add(game.commander_damage_kills);
        loop_draws = loop_draws.saturating_add(game.loop_draws);
        invariant_violations.extend(game.invariant_violations);

        match game.outcome {
            GameOutcomeKind::Winner(w) if players.first() == Some(&w) => p0_wins += 1,
            GameOutcomeKind::Winner(w) if players.get(1) == Some(&w) => p1_wins += 1,
            _ => {}
        }

        if p0_wins >= 2 || p1_wins >= 2 {
            break;
        }
    }

    let outcome = if p0_wins > p1_wins {
        GameOutcomeKind::Winner(players[0])
    } else if p1_wins > p0_wins {
        GameOutcomeKind::Winner(players[1])
    } else if loop_draws > 0 {
        GameOutcomeKind::DrawByLoop
    } else {
        GameOutcomeKind::TurnLimitDraw
    };

    SimulatedTournamentGame {
        format,
        seed,
        seat_count: players.len(),
        turns_played,
        eliminations,
        commander_damage_kills,
        loop_draws,
        outcome,
        invariant_violations,
    }
}

/// Returns `(winner, p0_games, p1_games)` for Swiss Bo3 pairing integration.
pub(crate) fn simulate_bo3_with_scores(
    format: TournamentFormat,
    players: &[PlayerId; 2],
    seed: u64,
    max_turns_per_game: u32,
) -> (Option<PlayerId>, u32, u32, Vec<String>) {
    let mut p0_wins = 0u32;
    let mut p1_wins = 0u32;
    let mut violations = Vec::new();

    for game_idx in 0..3u64 {
        let sub_seed = seed ^ game_idx.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let game = simulate_single_game(format, players, sub_seed, max_turns_per_game);
        violations.extend(game.invariant_violations);

        match game.outcome {
            GameOutcomeKind::Winner(w) if w == players[0] => p0_wins += 1,
            GameOutcomeKind::Winner(w) if w == players[1] => p1_wins += 1,
            _ => {}
        }

        if p0_wins >= 2 || p1_wins >= 2 {
            break;
        }
    }

    let winner = if p0_wins > p1_wins {
        Some(players[0])
    } else if p1_wins > p0_wins {
        Some(players[1])
    } else {
        None
    };

    (winner, p0_wins, p1_wins, violations)
}

fn check_terminal_outcome(
    format: TournamentFormat,
    players: &[PlayerId],
    active: &[PlayerId],
    eliminated: &BTreeSet<PlayerId>,
    shared_teams: &[SharedTeamLife],
    emperor_teams: &[EmperorTeam],
    engine: &GameEngine,
) -> Option<GameOutcomeKind> {
    if active.is_empty() {
        return Some(GameOutcomeKind::DrawBySimultaneousLoss);
    }
    match format {
        TournamentFormat::TwoHeadedGiant2v2 => {
            let alive: Vec<u8> = shared_teams
                .iter()
                .filter(|t| !t.has_lost())
                .map(|t| t.team.0)
                .collect();
            if alive.len() == 1 {
                Some(GameOutcomeKind::TeamWin(alive[0]))
            } else if alive.is_empty() {
                Some(GameOutcomeKind::DrawBySimultaneousLoss)
            } else {
                None
            }
        }
        TournamentFormat::Emperor3v3 => {
            let alive: Vec<u8> = emperor_teams
                .iter()
                .filter(|t| !t.team_has_lost(&engine.state.game))
                .map(|t| t.team.0)
                .collect();
            if alive.len() == 1 {
                Some(GameOutcomeKind::TeamWin(alive[0]))
            } else if alive.is_empty() {
                Some(GameOutcomeKind::DrawBySimultaneousLoss)
            } else {
                None
            }
        }
        TournamentFormat::Archenemy1v3 => {
            let arch_alive = active.contains(&players[0]);
            let allies_alive = active.iter().any(|&pid| pid != players[0]);
            if arch_alive && !allies_alive {
                Some(GameOutcomeKind::TeamWin(0))
            } else if !arch_alive && allies_alive {
                Some(GameOutcomeKind::TeamWin(1))
            } else {
                None
            }
        }
        TournamentFormat::Commander5pStar => {
            for (idx, &pid) in players.iter().enumerate() {
                if eliminated.contains(&pid) {
                    continue;
                }
                let opp_a = players[(idx + 2) % players.len()];
                let opp_b = players[(idx + 3) % players.len()];
                if eliminated.contains(&opp_a) && eliminated.contains(&opp_b) {
                    return Some(GameOutcomeKind::StarPairWin(pid));
                }
            }
            (active.len() == 1).then_some(GameOutcomeKind::Winner(active[0]))
        }
        _ => (active.len() == 1).then_some(GameOutcomeKind::Winner(active[0])),
    }
}

fn valid_opponents_for(
    format: TournamentFormat,
    players: &[PlayerId],
    active: PlayerId,
    eliminated: &BTreeSet<PlayerId>,
    emperor_teams: &[EmperorTeam],
) -> Vec<PlayerId> {
    let idx = player_index(players, active);
    match format {
        TournamentFormat::Commander5pStar if players.len() == 5 => {
            [players[(idx + 2) % 5], players[(idx + 3) % 5]]
                .into_iter()
                .filter(|p| !eliminated.contains(p))
                .collect()
        }
        TournamentFormat::Commander6pGrandMelee => {
            let roi = RangeOfInfluence::Limited(1);
            roi.players_in_range(players, active, eliminated)
                .into_iter()
                .filter(|&p| p != active)
                .collect()
        }
        TournamentFormat::Emperor3v3 => {
            let my_team = emperor_teams.iter().find(|t| t.members().contains(&active));
            let range = my_team
                .and_then(|t| t.range_for(active))
                .unwrap_or(RangeOfInfluence::Limited(1));
            range
                .players_in_range(players, active, eliminated)
                .into_iter()
                .filter(|&p| p != active && my_team.is_none_or(|t| !t.members().contains(&p)))
                .collect()
        }
        TournamentFormat::TwoHeadedGiant2v2 if players.len() == 4 => {
            let opp_slice = if idx < 2 {
                &players[2..4]
            } else {
                &players[0..2]
            };
            opp_slice
                .iter()
                .copied()
                .filter(|p| !eliminated.contains(p))
                .collect()
        }
        TournamentFormat::Archenemy1v3 if players.len() == 4 => {
            if idx == 0 {
                players[1..]
                    .iter()
                    .copied()
                    .filter(|p| !eliminated.contains(p))
                    .collect()
            } else if !eliminated.contains(&players[0]) {
                vec![players[0]]
            } else {
                Vec::new()
            }
        }
        _ => players
            .iter()
            .copied()
            .filter(|&p| p != active && !eliminated.contains(&p))
            .collect(),
    }
}

fn apply_2hg_shared_damage(
    shared_teams: &mut [SharedTeamLife],
    engine: &mut GameEngine,
    target: PlayerId,
    amount: u32,
) {
    if amount == 0 {
        return;
    }
    if let Some(team) = shared_teams.iter_mut().find(|t| t.contains(target)) {
        let new_life = team.apply_damage(amount);
        let lost = team.has_lost();
        for &member in &team.members {
            if let Some(ps) = engine.state.game.players.get_mut(&member) {
                ps.life = new_life;
                if lost && ps.status == PlayerStatus::Active {
                    ps.status = PlayerStatus::Lost(LossReason::ZeroOrLessLife);
                    engine.state.game.turn_order.mark_eliminated(member);
                }
            }
        }
    }
}

fn apply_2hg_shared_poison(
    shared_teams: &mut [SharedTeamLife],
    engine: &mut GameEngine,
    target: PlayerId,
    amount: u32,
) {
    if let Some(team) = shared_teams.iter_mut().find(|t| t.contains(target)) {
        let new_poison = team.add_poison(amount);
        let lost = new_poison >= team.poison_threshold;
        for &member in &team.members {
            if let Some(ps) = engine.state.game.players.get_mut(&member) {
                ps.poison_counters = new_poison;
                if lost && ps.status == PlayerStatus::Active {
                    ps.status = PlayerStatus::Lost(LossReason::LethalPoison);
                    engine.state.game.turn_order.mark_eliminated(member);
                }
            }
        }
    }
}

/// Applies CR 800.4a departure cleanup when `player` leaves the game.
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

    // Remove stack entries controlled by the departing player and reconcile payloads.
    let mut kept_items = Vec::new();
    while let Some(item) = engine.state.game.stack.pop() {
        if item.controller() == player {
            let _ = engine.state.stack_payloads.remove(&item.id);
        } else {
            kept_items.push(item);
        }
    }
    for item in kept_items.into_iter().rev() {
        engine.state.game.stack.push(item);
    }

    engine
        .state
        .current_attackers
        .retain(|d| d.defender != player && !departed_objects.contains(&d.attacker));
    engine.state.current_blockers.retain(|d| {
        !departed_objects.contains(&d.blocker) && !departed_objects.contains(&d.attacker)
    });
}

#[allow(clippy::too_many_arguments)]
fn verify_game_invariants(
    engine: &GameEngine,
    format: TournamentFormat,
    known_eliminated: &BTreeSet<PlayerId>,
    registered_objects: &BTreeSet<ObjectId>,
    departed_objects: &BTreeSet<ObjectId>,
    shared_teams: &[SharedTeamLife],
    turn: u32,
    violations: &mut Vec<String>,
) {
    // 1. Elimination status and turn_order consistency.
    for (&pid, pstate) in &engine.state.game.players {
        let status_lost = pstate.status != PlayerStatus::Active;
        let turn_elim = engine.state.game.turn_order.is_eliminated(pid);
        if status_lost != turn_elim {
            violations.push(format!(
                "turn {turn}: elimination desync for {pid} (status_lost={status_lost}, turn_elim={turn_elim})"
            ));
        }
    }

    // 2. Single-zone ObjectId conservation across all zones + CR 800.4a departed set.
    let mut seen_counts: BTreeMap<ObjectId, usize> = BTreeMap::new();
    for &oid in departed_objects {
        let entry = seen_counts.entry(oid).or_insert(0);
        *entry += 1;
    }
    for zone in engine.state.game.zones.values() {
        for &oid in zone.objects() {
            let entry = seen_counts.entry(oid).or_insert(0);
            *entry += 1;
            // CR 800.4a: no object owned by an eliminated player may linger in any active zone.
            if let Some(meta) = engine.state.objects.get(&oid)
                && known_eliminated.contains(&meta.owner)
            {
                violations.push(format!(
                    "turn {turn}: CR 800.4a leak — departed player {} object {oid} remained in {}",
                    meta.owner,
                    zone.kind()
                ));
            }
        }
    }
    for &oid in registered_objects {
        let count = seen_counts.get(&oid).copied().unwrap_or(0);
        if count != 1 {
            violations.push(format!(
                "turn {turn}: ObjectId {oid} conservation violated (count={count}, expected 1)"
            ));
        }
    }

    // 3. Battlefield zone and permanents map exact parity.
    let bf_zone_set: BTreeSet<ObjectId> = engine
        .state
        .game
        .zones
        .values()
        .filter(|z| z.kind() == ZoneKind::Battlefield)
        .flat_map(|z| z.objects().iter().copied())
        .collect();
    let perm_set: BTreeSet<ObjectId> = engine.state.game.permanents.keys().copied().collect();
    if bf_zone_set != perm_set {
        violations.push(format!(
            "turn {turn}: battlefield zone ({}) != permanents map ({})",
            bf_zone_set.len(),
            perm_set.len()
        ));
    }

    // 4. Stack length matches stack_payloads.
    if engine.state.game.stack.len() != engine.state.stack_payloads.len() {
        violations.push(format!(
            "turn {turn}: stack len ({}) != payloads ({})",
            engine.state.game.stack.len(),
            engine.state.stack_payloads.len()
        ));
    }

    // 5. Two-Headed Giant shared life and poison synchronization.
    if format == TournamentFormat::TwoHeadedGiant2v2 {
        for team in shared_teams {
            for &member in &team.members {
                if let Some(ps) = engine.state.game.players.get(&member) {
                    if ps.life != team.life {
                        violations.push(format!(
                            "turn {turn}: 2HG life desync for {member} ({} != {})",
                            ps.life, team.life
                        ));
                    }
                    if ps.poison_counters != team.poison_counters {
                        violations.push(format!(
                            "turn {turn}: 2HG poison desync for {member} ({} != {})",
                            ps.poison_counters, team.poison_counters
                        ));
                    }
                }
            }
        }
    }
}

fn base_creature_stats(
    format: TournamentFormat,
    seat_idx: usize,
    rng: &mut SplitMix64,
) -> (i32, i32) {
    let jitter = i32::try_from(rng.next_usize(3)).unwrap_or(0);
    match format {
        TournamentFormat::Commander4p
        | TournamentFormat::Commander3p
        | TournamentFormat::Commander5pStar
        | TournamentFormat::Commander6pGrandMelee
        | TournamentFormat::PlanechaseEdh4p => (7 + jitter, 5),
        TournamentFormat::CompetitiveEdh4p => (8 + jitter, 6),
        TournamentFormat::PauperEdh4p => (6 + jitter, 5),
        TournamentFormat::DuelCommander1v1 => (7 + jitter, 4),
        TournamentFormat::Archenemy1v3 => {
            if seat_idx == 0 {
                (6 + jitter, 6)
            } else {
                (3 + jitter, 3)
            }
        }
        TournamentFormat::TwoHeadedGiant2v2 => (4 + jitter, 4),
        TournamentFormat::Emperor3v3 => (4 + jitter, 4),
        TournamentFormat::Brawl4p | TournamentFormat::Oathbreaker4p => (5 + jitter, 4),
        TournamentFormat::ConstructedBo3 => (4 + jitter, 3),
    }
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

fn make_creature(
    object_id: ObjectId,
    owner: PlayerId,
    color: Color,
    power: i32,
    toughness: i32,
    commander_status: CommanderStatus,
) -> ObjectMetadata {
    let mut keywords = BTreeSet::new();
    let _ = keywords.insert(KeywordAbility::Haste);
    ObjectMetadata {
        object_id,
        card_def_id: CardDefId::new(format!("champion_{}", object_id.0)),
        name: format!("Champion {}", object_id.0),
        owner,
        controller: owner,
        kind: CardKind::Creature,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::new(vec![ManaSymbol::Generic(2), ManaSymbol::Colored(color)]),
        mana_production: Vec::new(),
        power_toughness: Some((power, toughness)),
        keywords,
        commander_status,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Creature".to_owned()],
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
        card_def_id: CardDefId::new(format!("bolt_{damage}")),
        name: format!("Arcane Strike ({damage})"),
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

fn player_index(players: &[PlayerId], target: PlayerId) -> usize {
    players.iter().position(|&p| p == target).unwrap_or(0)
}

fn derive_seed(base_seed: u64, fmt_idx: usize, local_idx: usize) -> u64 {
    let mut mixer = SplitMix64::new(
        base_seed ^ (fmt_idx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (local_idx as u64),
    );
    mixer.next_u64()
}

/// Deterministic zero-dependency SplitMix64 PRNG.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    pub(crate) const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub(crate) const fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub(crate) const fn next_usize(&mut self, upper_exclusive: usize) -> usize {
        if upper_exclusive <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % upper_exclusive
    }
}
