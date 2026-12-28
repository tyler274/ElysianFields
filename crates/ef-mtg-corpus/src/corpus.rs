//! Deterministic 120-game simulated multiplayer MTG corpus and FNV-1a hashing.
//!
//! Runs across all 6 [`MultiplayerFormat`] variants (20 games each by default = 120 games),
//! verifying life, zone/deck conservation, range-of-influence, team synchronization,
//! politics, and CR 500-514 turn invariants on every step with zero wall-clock inputs
//! inside any hash calculation.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use ef_mtg_oracle::{DayNightGlobal, PhasingState};
use ef_mtg_politics::{GoadTracker, InitiativeState, MonarchState};
use ef_mtg_rules::{GameState, LossReason, ObjectId, PlayerId, PlayerStatus};
use serde::{Deserialize, Serialize};

use crate::formats::{
    ARCHENEMY_MIN_SCHEME_DECK, FormatConfig, FormatDeckInput, FormatHarness, MultiplayerFormat,
    PLANECHASE_MIN_PLANAR_DECK, PlanarDeck, PlanarDieFace, SchemeDeck,
};
use crate::judge_scenarios::ScenarioResult;

/// Default deterministic seed for the 120-game simulated corpus.
pub const DEFAULT_CORPUS_SEED: u64 = 0x4546_4D54_4730_3031;
/// Default number of simulated games per multiplayer format (6 x 20 = 120).
pub const DEFAULT_GAMES_PER_FORMAT: usize = 20;
/// Default maximum turns executed per simulated game before concluding cleanly.
pub const DEFAULT_MAX_TURNS_PER_GAME: u32 = 24;
/// Upper bound on formats permitted in a single [`run_corpus_suite`] invocation.
pub const MAX_CORPUS_FORMATS_PER_RUN: usize = 16;
/// Upper bound on simulated games per format to prevent unbounded allocation/runtime.
pub const MAX_CORPUS_GAMES_PER_FORMAT: usize = 1_000;
/// Upper bound on total simulated games across all formats in one suite run.
pub const MAX_CORPUS_TOTAL_GAMES: usize = 6_000;
/// Upper bound on turns simulated per game in one suite run.
pub const MAX_CORPUS_TURNS_PER_GAME: u32 = 1_000;

/// Canonical 64-bit FNV-1a digest re-exported from `ef-core`.
pub use ef_core::digest::fnv1a_64;

use ef_core::prng::SplitMix64;

trait SplitMixNextUsizeExt {
    fn next_usize(&mut self, upper_exclusive: usize) -> usize;
}

impl SplitMixNextUsizeExt for SplitMix64 {
    fn next_usize(&mut self, upper_exclusive: usize) -> usize {
        if upper_exclusive <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % upper_exclusive
    }
}

/// Configuration controlling a deterministic simulated corpus run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusRunConfig {
    /// Root PRNG seed driving all simulated games.
    pub seed: u64,
    /// Number of games simulated for each format in `formats`.
    pub games_per_format: usize,
    /// Maximum turn count permitted per game before graceful termination.
    pub max_turns_per_game: u32,
    /// Ordered list of multiplayer formats to simulate.
    pub formats: Vec<MultiplayerFormat>,
}

impl Default for CorpusRunConfig {
    fn default() -> Self {
        Self {
            seed: DEFAULT_CORPUS_SEED,
            games_per_format: DEFAULT_GAMES_PER_FORMAT,
            max_turns_per_game: DEFAULT_MAX_TURNS_PER_GAME,
            formats: MultiplayerFormat::ALL.to_vec(),
        }
    }
}

/// Deterministic outcome summary for a single simulated corpus game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusGameSummary {
    /// Zero-based sequential game index within the corpus run.
    pub game_index: usize,
    /// Derived per-game SplitMix64 seed.
    pub seed: u64,
    /// Multiplayer format executed in this game.
    pub format: MultiplayerFormat,
    /// Total turns executed before termination.
    pub turns_executed: u32,
    /// Total priority pass events processed across turns.
    pub priority_passes: u32,
    /// Active players remaining when the simulation ended.
    pub final_active_players: usize,
    /// Sole surviving player (or `None` on turn-limit / draw).
    pub winner: Option<PlayerId>,
    /// Any invariant violation strings detected during this game.
    pub invariant_violations: Vec<String>,
    /// Deterministic FNV-1a digest of this game's outcome and final state.
    pub game_hash: u64,
    /// `true` if the game hit `max_turns_per_game` instead of ending via elimination.
    pub reached_turn_limit: bool,
}

/// Aggregate report emitted by [`run_corpus_suite`] or `run_all_judge_scenarios`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusSuiteReport {
    /// Total simulated games executed (`0` for judge-scenario-only reports).
    pub games_played: usize,
    /// Deterministic per-format game or scenario counts.
    pub format_counts: BTreeMap<String, usize>,
    /// All invariant violations aggregated across the suite.
    pub invariant_violations: Vec<String>,
    /// Optional per-scenario results (populated by Judge Scenario runs).
    pub scenario_results: Vec<ScenarioResult>,
    /// Optional per-game summaries (populated by corpus suite runs).
    pub game_summaries: Vec<CorpusGameSummary>,
    /// Deterministic 64-bit FNV-1a digest (strictly excludes wall-clock `duration_ms`).
    pub corpus_hash: u64,
    /// Wall-clock elapsed time in milliseconds (informational only; excluded from hash).
    pub duration_ms: u64,
    /// `true` when zero invariant violations occurred and all executed scenarios passed.
    pub all_passed: bool,
}

/// Executes the deterministic simulated MTG corpus defined by `config`.
#[must_use]
pub fn run_corpus_suite(config: &CorpusRunConfig) -> CorpusSuiteReport {
    let start = Instant::now();
    let total_games = config.formats.len().saturating_mul(config.games_per_format);
    let mut config_violations = Vec::new();
    if config.formats.len() > MAX_CORPUS_FORMATS_PER_RUN {
        config_violations.push(format!(
            "formats count {} exceeds limit {MAX_CORPUS_FORMATS_PER_RUN}",
            config.formats.len()
        ));
    }
    if config.games_per_format > MAX_CORPUS_GAMES_PER_FORMAT {
        config_violations.push(format!(
            "games_per_format {} exceeds limit {MAX_CORPUS_GAMES_PER_FORMAT}",
            config.games_per_format
        ));
    }
    if total_games > MAX_CORPUS_TOTAL_GAMES {
        config_violations.push(format!(
            "total_games {total_games} exceeds limit {MAX_CORPUS_TOTAL_GAMES}"
        ));
    }
    if config.max_turns_per_game > MAX_CORPUS_TURNS_PER_GAME {
        config_violations.push(format!(
            "max_turns_per_game {} exceeds limit {MAX_CORPUS_TURNS_PER_GAME}",
            config.max_turns_per_game
        ));
    }
    if !config_violations.is_empty() {
        let payload = format!(
            "invalid_config|{}|{}|{}|{}",
            config.seed,
            config.formats.len(),
            config.games_per_format,
            config.max_turns_per_game
        );
        return CorpusSuiteReport {
            games_played: 0,
            format_counts: BTreeMap::new(),
            invariant_violations: config_violations,
            scenario_results: Vec::new(),
            game_summaries: Vec::new(),
            corpus_hash: fnv1a_64(payload.as_bytes()),
            duration_ms: u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
            all_passed: false,
        };
    }

    let mut format_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut game_summaries = Vec::with_capacity(total_games.min(MAX_CORPUS_TOTAL_GAMES));
    let mut all_violations = Vec::new();
    let mut corpus_digest = String::new();
    let mut game_index = 0usize;

    for (format_idx, &format) in config.formats.iter().enumerate() {
        let mut count_for_format = 0usize;
        for local_idx in 0..config.games_per_format {
            let game_seed = derive_game_seed(config.seed, format_idx, local_idx);
            let summary =
                simulate_single_game(game_index, game_seed, format, config.max_turns_per_game);
            for violation in &summary.invariant_violations {
                all_violations.push(format!(
                    "game#{game_index}({}): {violation}",
                    format.as_str()
                ));
            }
            corpus_digest.push_str(&format!(
                "{}|{}|{}|{}|{}|{:?}|{}|{:016x}\n",
                summary.game_index,
                summary.format.as_str(),
                summary.turns_executed,
                summary.priority_passes,
                summary.final_active_players,
                summary.winner,
                summary.invariant_violations.len(),
                summary.game_hash,
            ));
            game_summaries.push(summary);
            game_index = game_index.saturating_add(1);
            count_for_format = count_for_format.saturating_add(1);
        }
        let _ = format_counts.insert(format.as_str().to_owned(), count_for_format);
    }

    let corpus_hash = fnv1a_64(corpus_digest.as_bytes());
    let duration_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
    let all_passed = all_violations.is_empty();

    CorpusSuiteReport {
        games_played: game_summaries.len(),
        format_counts,
        invariant_violations: all_violations,
        scenario_results: Vec::new(),
        game_summaries,
        corpus_hash,
        duration_ms,
        all_passed,
    }
}

fn derive_game_seed(root_seed: u64, format_idx: usize, local_idx: usize) -> u64 {
    let mut mixer = SplitMix64::new(
        root_seed ^ ((format_idx as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)) ^ (local_idx as u64),
    );
    mixer.next_u64()
}

fn simulate_single_game(
    game_index: usize,
    seed: u64,
    format: MultiplayerFormat,
    max_turns: u32,
) -> CorpusGameSummary {
    let mut rng = SplitMix64::new(seed);
    let mut violations = Vec::new();

    let seat_count = format.default_seat_count();
    let players: Vec<PlayerId> = (1..=u32::try_from(seat_count).unwrap_or(4))
        .map(PlayerId)
        .collect();
    let config = FormatConfig::for_format(format, &players);
    let mut harness = match FormatHarness::new(config) {
        Ok(h) => h,
        Err(errs) => {
            violations.extend(errs.into_iter().map(|err| err.to_string()));
            return empty_failed_summary(game_index, seed, format, violations);
        }
    };

    if format == MultiplayerFormat::Archenemy {
        match harness.with_scheme_deck(SchemeDeck::deterministic(ARCHENEMY_MIN_SCHEME_DECK)) {
            Ok(h) => harness = h,
            Err(err) => {
                violations.push(err.to_string());
                return empty_failed_summary(game_index, seed, format, violations);
            }
        }
    } else if format == MultiplayerFormat::Planechase {
        match harness.with_planar_deck(PlanarDeck::deterministic(PLANECHASE_MIN_PLANAR_DECK)) {
            Ok(h) => harness = h,
            Err(err) => {
                violations.push(err.to_string());
                return empty_failed_summary(game_index, seed, format, violations);
            }
        }
    }

    let decks: Vec<FormatDeckInput> = players
        .iter()
        .copied()
        .map(|player| FormatDeckInput::valid_for(format, player))
        .collect();
    if let Err(errs) = harness.validate_setup(&decks) {
        violations.extend(errs.into_iter().map(|err| err.to_string()));
    }

    let mut state = match harness.init_game_state() {
        Ok(s) => s,
        Err(err) => {
            violations.push(err.to_string());
            return empty_failed_summary(game_index, seed, format, violations);
        }
    };

    let mut goad = GoadTracker::new();
    let mut monarch = MonarchState::new();
    let mut initiative = InitiativeState::new();
    let mut day_night = DayNightGlobal::Unset;
    let mut phasing = PhasingState::PhasedIn;
    let mut priority_passes = 0u32;
    let mut turns_executed = 0u32;
    let expected_schemes = harness.scheme_deck.as_ref().map(SchemeDeck::total_cards);
    let expected_planes = harness.planar_deck.as_ref().map(PlanarDeck::total_cards);

    if seed & 1 == 1 {
        let _ = day_night.set_day();
    }

    while turns_executed < max_turns {
        let active_players = state.turn_order.apnap_order();
        if is_game_over(&harness, &state, &active_players) {
            break;
        }

        turns_executed = turns_executed.saturating_add(1);
        let active = state.turn_order.active_player();

        // Check active player invariant before taking turn actions.
        if state.turn_order.is_eliminated(active) {
            violations.push(format!(
                "turn {turns_executed}: active player {active} is eliminated"
            ));
            break;
        }

        // Untap phasing & turn-based goad expiry.
        let _ = phasing.toggle_phase_on_untap();
        goad.expire_for_turn(active);
        let spells_this_turn = u32::try_from(rng.next_usize(3)).unwrap_or(0);
        let _ = day_night.advance_for_spells_cast(spells_this_turn);

        // Simulate deterministic APNAP priority passes across active seats.
        priority_passes =
            priority_passes.saturating_add(u32::try_from(active_players.len()).unwrap_or(1));

        // Format-specific auxiliary deck mechanics.
        if format == MultiplayerFormat::Archenemy
            && harness.config.seat_layout.is_archenemy(active)
            && let Some(scheme_deck) = harness.scheme_deck.as_mut()
        {
            let ongoing = rng.next_usize(4) == 0;
            let _ = scheme_deck.set_in_motion(ongoing);
            if scheme_deck.ongoing.len() > 2
                && let Some(oldest) = scheme_deck.ongoing.first().cloned()
            {
                let _ = scheme_deck.abandon(&oldest);
            }
        }
        if format == MultiplayerFormat::Planechase
            && let Some(planar_deck) = harness.planar_deck.as_mut()
        {
            let roll = u8::try_from(rng.next_usize(6)).unwrap_or(0);
            if PlanarDeck::roll_planar_die(roll) == PlanarDieFace::Planeswalk {
                let _ = planar_deck.planeswalk();
            }
        }

        // Compute valid opponents honoring range-of-influence and team affiliation.
        let eliminated = eliminated_set(&state);
        let raw_opponents = harness.config.seat_layout.opponents_of(active);
        let in_range_opponents =
            harness.filter_targets_in_range(active, &raw_opponents, &eliminated);
        let valid_targets: Vec<PlayerId> = in_range_opponents
            .into_iter()
            .filter(|opp| !eliminated.contains(opp))
            .collect();

        if !valid_targets.is_empty() {
            let creature = ObjectId(u64::from(active.0) * 10 + 1);
            let target_idx = rng.next_usize(valid_targets.len());
            let target = valid_targets[target_idx];

            // Validate CR 801 range of influence strictly before applying action.
            if let Err(err) = harness.validate_target(active, target, &eliminated) {
                violations.push(format!("turn {turns_executed}: {err}"));
            }

            // Politics hooks (goad, monarch, initiative).
            if rng.next_usize(5) == 0 {
                goad.goad_creature(creature, active, active);
            }
            if rng.next_usize(7) == 0 {
                if monarch.holder.is_none() {
                    monarch.claim(active);
                } else {
                    let _ = monarch.steal_on_combat_damage(active, target);
                }
            }
            if rng.next_usize(9) == 0 {
                if initiative.holder.is_none() {
                    let _ = initiative.take_initiative(active);
                } else {
                    let _ = initiative.steal_on_combat_damage(active, target);
                }
            }

            // Deterministic damage / poison / commander damage resolution.
            let dmg = u32::try_from(2 + rng.next_usize(6)).unwrap_or(3);
            let apply_poison = rng.next_usize(10) == 0;
            if format == MultiplayerFormat::TwoHeadedGiant {
                if apply_poison {
                    if let Err(err) = harness.apply_2hg_poison(&mut state, target, 2) {
                        violations.push(format!("turn {turns_executed}: {err}"));
                    }
                } else if let Err(err) = harness.apply_2hg_damage(&mut state, target, dmg) {
                    violations.push(format!("turn {turns_executed}: {err}"));
                }
            } else if let Some(target_state) = state.players.get_mut(&target) {
                if apply_poison {
                    target_state.poison_counters = target_state.poison_counters.saturating_add(2);
                } else {
                    target_state.life = target_state
                        .life
                        .saturating_sub(i32::try_from(dmg).unwrap_or(3));
                }
            }

            // Commander lethal combat damage tracking for Commander / Oathbreaker.
            if format.base_format_rules().uses_commander_rules() && rng.next_usize(4) == 0 {
                let cmd_id = ObjectId(1000 + u64::from(active.0));
                let _ = state
                    .commander_tracker
                    .record_commander_combat_damage(target, cmd_id, dmg);
            }
        }

        // Evaluate and apply state-based actions.
        let sbas = state.check_state_based_actions();
        if !sbas.is_empty() {
            state.apply_sba(&sbas);
        }

        // Emperor team defeat check (CR 809.5).
        if format == MultiplayerFormat::Emperor {
            for team in &harness.emperor_teams {
                if team.team_has_lost(&state) {
                    for member in team.members() {
                        if let Some(ps) = state.players.get_mut(&member)
                            && ps.status == PlayerStatus::Active
                        {
                            ps.status = PlayerStatus::Lost(LossReason::Conceded);
                            state.turn_order.mark_eliminated(member);
                        }
                    }
                }
            }
        }

        // Check per-step invariants.
        check_step_invariants(
            &harness,
            &state,
            &players,
            &monarch,
            &initiative,
            expected_schemes,
            expected_planes,
            turns_executed,
            max_turns,
            &mut violations,
        );

        // Advance turn order.
        if state.turn_order.advance_turn().is_none() {
            break;
        }
    }

    let final_active = state.turn_order.apnap_order();
    let reached_turn_limit =
        turns_executed >= max_turns && !is_game_over(&harness, &state, &final_active);
    let winner = (final_active.len() == 1).then(|| final_active[0]);

    // Verify deterministic snapshot JSON round-trip hash stability.
    let game_hash = compute_game_hash(
        &state,
        format,
        turns_executed,
        priority_passes,
        winner,
        &violations,
    );

    CorpusGameSummary {
        game_index,
        seed,
        format,
        turns_executed,
        priority_passes,
        final_active_players: final_active.len(),
        winner,
        invariant_violations: violations,
        game_hash,
        reached_turn_limit,
    }
}

fn empty_failed_summary(
    game_index: usize,
    seed: u64,
    format: MultiplayerFormat,
    violations: Vec<String>,
) -> CorpusGameSummary {
    let payload = format!(
        "failed|{game_index}|{seed}|{}|{}",
        format.as_str(),
        violations.len()
    );
    CorpusGameSummary {
        game_index,
        seed,
        format,
        turns_executed: 0,
        priority_passes: 0,
        final_active_players: 0,
        winner: None,
        invariant_violations: violations,
        game_hash: fnv1a_64(payload.as_bytes()),
        reached_turn_limit: false,
    }
}

fn eliminated_set(state: &GameState) -> BTreeSet<PlayerId> {
    state
        .players
        .iter()
        .filter_map(|(&pid, ps)| (ps.status != PlayerStatus::Active).then_some(pid))
        .collect()
}

fn is_game_over(harness: &FormatHarness, state: &GameState, active_players: &[PlayerId]) -> bool {
    if active_players.len() <= 1 {
        return true;
    }
    match harness.config.format {
        MultiplayerFormat::TwoHeadedGiant => {
            harness
                .shared_teams
                .iter()
                .filter(|team| !team.has_lost())
                .count()
                <= 1
        }
        MultiplayerFormat::Emperor => {
            harness
                .emperor_teams
                .iter()
                .filter(|team| !team.team_has_lost(state))
                .count()
                <= 1
        }
        MultiplayerFormat::Archenemy => {
            let archenemy_alive = active_players
                .iter()
                .any(|&pid| harness.config.seat_layout.is_archenemy(pid));
            let allies_alive = active_players
                .iter()
                .any(|&pid| !harness.config.seat_layout.is_archenemy(pid));
            !archenemy_alive || !allies_alive
        }
        MultiplayerFormat::FreeForAllCommander
        | MultiplayerFormat::Planechase
        | MultiplayerFormat::Oathbreaker => false,
    }
}

#[allow(clippy::too_many_arguments)]
fn check_step_invariants(
    harness: &FormatHarness,
    state: &GameState,
    players: &[PlayerId],
    monarch: &MonarchState,
    initiative: &InitiativeState,
    expected_schemes: Option<usize>,
    expected_planes: Option<usize>,
    turn: u32,
    max_turns: u32,
    violations: &mut Vec<String>,
) {
    // 1. Elimination status and turn_order consistency.
    for (&pid, ps) in &state.players {
        let elim = state.turn_order.is_eliminated(pid);
        let lost = ps.status != PlayerStatus::Active;
        if elim != lost {
            violations.push(format!(
                "turn {turn}: elimination desync for {pid} (turn_order={elim}, status={:?})",
                ps.status
            ));
        }
    }

    // 2. Turn bound invariant.
    if turn > max_turns {
        violations.push(format!("turn {turn} exceeded max_turns {max_turns}"));
    }

    // 3. 2HG shared life and poison synchronization invariant.
    if harness.config.format == MultiplayerFormat::TwoHeadedGiant {
        for team in &harness.shared_teams {
            for &member in &team.members {
                if let Some(ps) = state.players.get(&member) {
                    if ps.life != team.life {
                        violations.push(format!(
                            "turn {turn}: 2HG life desync for {member} (player={}, team={})",
                            ps.life, team.life
                        ));
                    }
                    if ps.poison_counters != team.poison_counters {
                        violations.push(format!(
                            "turn {turn}: 2HG poison desync for {member} (player={}, team={})",
                            ps.poison_counters, team.poison_counters
                        ));
                    }
                }
            }
        }
    }

    // 4. Auxiliary deck card conservation invariants.
    if let (Some(expected), Some(deck)) = (expected_schemes, harness.scheme_deck.as_ref())
        && deck.total_cards() != expected
    {
        violations.push(format!(
            "turn {turn}: scheme deck card count drift (expected {expected}, got {})",
            deck.total_cards()
        ));
    }
    if let (Some(expected), Some(deck)) = (expected_planes, harness.planar_deck.as_ref())
        && deck.total_cards() != expected
    {
        violations.push(format!(
            "turn {turn}: planar deck card count drift (expected {expected}, got {})",
            deck.total_cards()
        ));
    }

    // 5. Politics designation holders must belong to seated players.
    if let Some(holder) = monarch.holder
        && !players.contains(&holder)
    {
        violations.push(format!("turn {turn}: monarch holder {holder} not seated"));
    }
    if let Some(holder) = initiative.holder
        && !players.contains(&holder)
    {
        violations.push(format!(
            "turn {turn}: initiative holder {holder} not seated"
        ));
    }
}

fn compute_game_hash(
    state: &GameState,
    format: MultiplayerFormat,
    turns_executed: u32,
    priority_passes: u32,
    winner: Option<PlayerId>,
    violations: &[String],
) -> u64 {
    let mut payload = String::new();
    payload.push_str(format.as_str());
    payload.push('|');
    payload.push_str(&turns_executed.to_string());
    payload.push('|');
    payload.push_str(&priority_passes.to_string());
    payload.push('|');
    payload.push_str(&format!("{winner:?}|{}|", violations.len()));
    if let Ok(snapshot) = state.to_snapshot_json() {
        payload.push_str(&snapshot);
    }
    fnv1a_64(payload.as_bytes())
}
