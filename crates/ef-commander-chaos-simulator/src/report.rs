//! Aggregate reporting and cross-crate bridge verification for `ef-commander-chaos-simulator`.
//!
//! Bridges all five workspace dependencies:
//! - `ef-mtg-tournament` (14-format corpus specs and tournament parity check)
//! - `ef-mtg-full-rules-audit` (CR 104.4b loop guard and CR 727 subgames audit)
//! - `ef-commander-ai-playtest` (4-player seeded AI fairness and basis-point conservation)
//! - `ef-mtg-politics` (CR 724 Monarch, CR 701.15 Goad, CR 725 Initiative/Undercity)
//! - `ef-mtg-subgames` (CR 727 depth cap, `SubgameError::MaxDepthExceeded`, `compute_life_loss`)

use ef_commander_ai_playtest::{PodPlaytestConfig, TOTAL_BASIS_POINTS, run_commander_ai_playtest};
use ef_mtg_full_rules_audit::{DEFAULT_AUDIT_MAX_DEPTH, run_subgames_audit};
use ef_mtg_politics::{GoadTracker, InitiativeState, MonarchState, UndercityRoom};
use ef_mtg_subgames::{SubgameLossPenalty, SubgameSession, compute_life_loss};
use ef_mtg_tournament::{TournamentCorpusConfig, run_tournament_corpus};
use serde::{Deserialize, Serialize};

use crate::error::ChaosSimError;
use crate::sim::{ChaosBatchMetrics, ChaosSimConfig, fnv1a_64, run_chaos_simulation};

/// Verification snapshot confirming all five bridged workspace crates stayed healthy and aligned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "explicit per-bridge pass/fail flags preserve flat JSON report schema"
)]
pub struct BridgedCratesSummary {
    /// Distinct tournament formats verified via `ef-mtg-tournament`.
    pub tournament_formats_verified: usize,
    /// Total tournament corpus games verified with zero violations.
    pub tournament_corpus_games: usize,
    /// Zero invariant violations flag from `ef-mtg-tournament`.
    pub tournament_corpus_passed: bool,
    /// Subgame & loop-guard audit cases passed in `ef-mtg-full-rules-audit`.
    pub rules_audit_subgame_cases_passed: usize,
    /// Deterministic checksum from `ef-mtg-full-rules-audit::run_subgames_audit`.
    pub rules_audit_subgame_checksum: u64,
    /// Seeded 4p AI playtest pods verified via `ef-commander-ai-playtest`.
    pub ai_playtest_pods: usize,
    /// Replay determinism & zero-leak check status from `ef-commander-ai-playtest`.
    pub ai_playtest_all_checks_passed: bool,
    /// Basis-point sum observed from `ef-commander-ai-playtest` (`0` or `TOTAL_BASIS_POINTS`).
    pub ai_playtest_bps_sum: u32,
    /// `ef-mtg-politics` Monarch, Goad, and Undercity verification passed.
    pub politics_bridge_ok: bool,
    /// `ef-mtg-subgames` life-loss penalty and session depth verification passed.
    pub subgames_bridge_ok: bool,
    /// Combined boolean confirming every bridged crate check succeeded.
    pub all_bridges_ok: bool,
}

/// Complete deterministic report emitted by [`run_commander_chaos_sim_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderChaosSimReport {
    /// Configuration executed for the chaos simulation batch.
    pub config: ChaosSimConfig,
    /// Aggregate metrics across all simulated multiplayer Commander pods.
    pub metrics: ChaosBatchMetrics,
    /// Cross-crate verification summary across all 5 bridged dependencies.
    pub bridges: BridgedCratesSummary,
    /// `true` when zero invariant violations occurred and all bridged checks passed.
    pub all_checks_passed: bool,
    /// Platform-independent FNV-1a 64-bit digest over config, metrics, and bridges.
    pub report_digest: u64,
}

/// Verifies all five bridged crates using deterministic lightweight checks.
pub fn verify_bridged_crates(seed: u64) -> Result<BridgedCratesSummary, ChaosSimError> {
    // 1. ef-mtg-tournament: run 1 game per format across all 14 formats.
    let corpus = run_tournament_corpus(&TournamentCorpusConfig {
        games_per_format: 1,
        base_seed: seed,
        max_turns_per_game: 6,
    });

    // 2. ef-mtg-full-rules-audit: verify CR 727 recursive subgames & CR 104.4b loop guard audit.
    let subgame_audit = run_subgames_audit()?;

    // 3. ef-commander-ai-playtest: verify 4 seeded 4-player Commander AI pods.
    let playtest = run_commander_ai_playtest(&PodPlaytestConfig {
        seed,
        pods_count: 4,
        max_turns_per_pod: 20,
        max_actions_per_turn: 6,
    })?;
    let ai_playtest_bps_sum: u32 = playtest
        .seat_stats
        .iter()
        .map(|s| s.win_rate_bps)
        .fold(0_u32, u32::saturating_add);
    let bps_ok = if playtest.winners_decided > 0 {
        ai_playtest_bps_sum == TOTAL_BASIS_POINTS
    } else {
        ai_playtest_bps_sum == 0
    };

    // 4. ef-mtg-politics: exercise Monarch, Goad, and Initiative/Undercity live state machines.
    let politics_bridge_ok = verify_politics_bridge()?;

    // 5. ef-mtg-subgames: verify empty session depth & CR 727.4 life-loss math.
    let session = SubgameSession::new();
    let halve_odd = compute_life_loss(19, SubgameLossPenalty::HalveLifeRoundedUp);
    let halve_even = compute_life_loss(40, SubgameLossPenalty::HalveLifeRoundedUp);
    let fixed_loss = compute_life_loss(20, SubgameLossPenalty::FixedLifeLoss(5));
    let no_loss = compute_life_loss(20, SubgameLossPenalty::None);
    let subgames_bridge_ok = session.current_depth() == 0
        && DEFAULT_AUDIT_MAX_DEPTH == 3
        && halve_odd == 10
        && halve_even == 20
        && fixed_loss == 5
        && no_loss == 0;

    let all_bridges_ok = corpus.passed
        && subgame_audit.all_passed
        && playtest.all_checks_passed
        && bps_ok
        && politics_bridge_ok
        && subgames_bridge_ok;

    Ok(BridgedCratesSummary {
        tournament_formats_verified: corpus.formats_tested,
        tournament_corpus_games: corpus.total_games,
        tournament_corpus_passed: corpus.passed,
        rules_audit_subgame_cases_passed: subgame_audit.passed_count,
        rules_audit_subgame_checksum: subgame_audit.checksum,
        ai_playtest_pods: playtest.pods_played,
        ai_playtest_all_checks_passed: playtest.all_checks_passed && bps_ok,
        ai_playtest_bps_sum,
        politics_bridge_ok,
        subgames_bridge_ok,
        all_bridges_ok,
    })
}

fn verify_politics_bridge() -> Result<bool, ChaosSimError> {
    // Construct live ef-mtg-politics states via their serde schema so PlayerId/ObjectId
    // remain strictly encapsulated without adding unnecessary direct crate dependencies.
    let mut monarch: MonarchState = serde_json::from_str(r#"{"holder":1}"#)?;
    let p2_monarch: MonarchState = serde_json::from_str(r#"{"holder":2}"#)?;
    let Some(p1) = monarch.holder else {
        return Err(ChaosSimError::PoliticsBridge {
            detail: "monarch holder p1 deserialized as None".to_owned(),
        });
    };
    let Some(p2) = p2_monarch.holder else {
        return Err(ChaosSimError::PoliticsBridge {
            detail: "monarch holder p2 deserialized as None".to_owned(),
        });
    };

    let stolen = monarch.steal_on_combat_damage(p2, p1);
    let end_step_draw = monarch.draws_on_end_step(p2);

    let mut goad: GoadTracker = serde_json::from_str(
        r#"{"entries":[{"target_creature":7001,"goaded_by":1,"expires_before_turn_of":1}]}"#,
    )?;
    let entry_ok = goad.entries().len() == 1;
    if let Some(first) = goad.entries().first().copied() {
        let must_attack = goad.must_attack(first.target_creature, p2);
        let valid_targets = goad.valid_attack_targets(first.target_creature, p2, &[p1, p2]);
        if !must_attack || valid_targets != vec![p1] {
            return Err(ChaosSimError::PoliticsBridge {
                detail: "goad fallback targeting mismatch".to_owned(),
            });
        }
    }
    goad.expire_for_turn(p1);

    let mut initiative = InitiativeState::new();
    let entered = initiative.take_initiative(p1);
    let next = initiative.venture_into_undercity(p1);

    Ok(stolen
        && end_step_draw
        && entry_ok
        && goad.entries().is_empty()
        && entered == UndercityRoom::SecretEntrance
        && next == UndercityRoom::Forge)
}

/// Executes the canonical deterministic 1,000-pod Commander chaos simulator showcase.
pub fn run_commander_chaos_sim_showcase() -> Result<CommanderChaosSimReport, ChaosSimError> {
    let config = ChaosSimConfig::default();
    let metrics = run_chaos_simulation(&config)?;
    let bridges = verify_bridged_crates(config.seed)?;
    let all_checks_passed = metrics.invariants.is_clean() && bridges.all_bridges_ok;

    let digest_payload = format!(
        "seed={}|pods={}|batch={:016x}|tour={}:{}|aud={}:{:016x}|ai={}:{}|pol={}|sub={}|ok={all_checks_passed}",
        config.seed,
        config.total_pods,
        metrics.batch_digest,
        bridges.tournament_formats_verified,
        bridges.tournament_corpus_passed,
        bridges.rules_audit_subgame_cases_passed,
        bridges.rules_audit_subgame_checksum,
        bridges.ai_playtest_pods,
        bridges.ai_playtest_all_checks_passed,
        bridges.politics_bridge_ok,
        bridges.subgames_bridge_ok,
    );

    Ok(CommanderChaosSimReport {
        config,
        metrics,
        bridges,
        all_checks_passed,
        report_digest: fnv1a_64(digest_payload.as_bytes()),
    })
}

/// Executes [`run_commander_chaos_sim_showcase`] and serializes the report as pretty JSON.
pub fn run_commander_chaos_sim_showcase_json() -> Result<String, ChaosSimError> {
    let report = run_commander_chaos_sim_showcase()?;
    Ok(serde_json::to_string_pretty(&report)?)
}
