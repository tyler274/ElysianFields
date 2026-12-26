//! Deterministic showcase runner and JSON report bridging all G39.1 dependencies.

use ef_commander_ai_playtest::{PodPlaytestConfig, run_commander_ai_playtest};
use ef_interactive_duel::{InteractiveSession, PlayMode};
use ef_mtg_bot_ai::{BotActionChoice, LegalActionFlags, SeatBoardSummary};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::explain::{DecisionTrace, build_decision_trace};
use crate::profiles::DifficultyTier;
use crate::search::{
    BoardSnapshot, CandidateAction, choose_action_for_session, fnv1a_64, search_best_action,
};

/// Canonical deterministic seed for [`run_live_ai_director_showcase`].
pub const SHOWCASE_SEED: u64 = 0xA1D1_2026_1507;

/// Per-tier summary captured in [`LiveAiDirectorReport`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TierShowcaseEntry {
    /// Evaluated difficulty tier.
    pub tier: DifficultyTier,
    /// Action identifier chosen by this tier.
    pub selected_action_id: String,
    /// High-level bot action classification.
    pub selected_choice: BotActionChoice,
    /// Actual bounded nodes expanded.
    pub nodes_expanded: usize,
    /// Hard node expansion budget.
    pub max_nodes_budget: usize,
    /// Bounded rollout depth executed.
    pub depth_reached: u8,
    /// Whether lethal was found on the board.
    pub lethal_found: bool,
    /// Whether blunder variance selected a suboptimal line.
    pub blunder_triggered: bool,
    /// Highest-threat opponent identified by `ef-mtg-bot-ai`.
    pub top_threat: Option<PlayerId>,
    /// Score separation between rank #1 and rank #2 lines.
    pub score_gap_to_second: f64,
    /// Number of actionable counterplay tips emitted.
    pub counterplay_tip_count: usize,
    /// Deterministic search digest for this tier.
    pub search_digest: u64,
}

/// Aggregated verification and showcase report for `ef-live-ai-director`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveAiDirectorReport {
    /// Root deterministic seed used for the showcase.
    pub seed: u64,
    /// Number of difficulty tiers evaluated (all 5).
    pub tiers_evaluated: usize,
    /// Ordered summaries for all 5 difficulty tiers.
    pub tier_entries: Vec<TierShowcaseEntry>,
    /// Top threat identified in the 4-player political Commander scenario.
    pub commander_4p_top_threat: Option<PlayerId>,
    /// Action selected by [`DifficultyTier::CommanderPolitician`] in the 4p scenario.
    pub commander_4p_politician_action: String,
    /// Mode slug driven via `ef-interactive-duel::InteractiveSession`.
    pub interactive_session_mode: String,
    /// Number of legal actions picked and applied to the live `InteractiveSession`.
    pub interactive_actions_applied: usize,
    /// Final state digest of the driven `InteractiveSession`.
    pub interactive_final_digest: u64,
    /// Number of 4-player pods verified via `ef-commander-ai-playtest`.
    pub playtest_pods_played: usize,
    /// Digest returned by `ef-commander-ai-playtest`.
    pub playtest_report_digest: u64,
    /// Combined gate status (budgets respected, lethal detected, determinism verified, playtest green).
    pub all_checks_passed: bool,
    /// Total search nodes expanded across all 5 difficulty tiers.
    pub total_nodes_expanded: usize,
    /// Sample full explainable decision trace from the `Mythic` tier.
    pub sample_trace: DecisionTrace,
    /// Deterministic FNV-1a 64-bit digest covering the complete report payload.
    pub report_digest: u64,
}

/// Builds the canonical 4-player Commander board snapshot used by the showcase.
fn showcase_4p_snapshot() -> BoardSnapshot {
    let seats = vec![
        SeatBoardSummary {
            player: PlayerId(0),
            life: 34,
            commander_damage_dealt_max: 8,
            total_power: 10,
            creature_count: 3,
            cards_in_hand: 5,
            open_mana: 5,
            combo_pieces_in_play: 0,
            is_monarch: false,
            has_initiative: false,
            is_goaded_by: None,
        },
        SeatBoardSummary {
            player: PlayerId(1),
            life: 28,
            commander_damage_dealt_max: 6,
            total_power: 8,
            creature_count: 2,
            cards_in_hand: 7,
            open_mana: 4,
            combo_pieces_in_play: 2,
            is_monarch: true,
            has_initiative: false,
            is_goaded_by: None,
        },
        SeatBoardSummary {
            player: PlayerId(2),
            life: 40,
            commander_damage_dealt_max: 12,
            total_power: 12,
            creature_count: 3,
            cards_in_hand: 4,
            open_mana: 2,
            combo_pieces_in_play: 0,
            is_monarch: false,
            has_initiative: true,
            is_goaded_by: None,
        },
        SeatBoardSummary {
            player: PlayerId(3),
            life: 22,
            commander_damage_dealt_max: 0,
            total_power: 4,
            creature_count: 2,
            cards_in_hand: 3,
            open_mana: 1,
            combo_pieces_in_play: 0,
            is_monarch: false,
            has_initiative: false,
            is_goaded_by: None,
        },
    ];
    let flags = LegalActionFlags::ATTACK
        | LegalActionFlags::CAST_SPELL
        | LegalActionFlags::HOLD_INTERACTION
        | LegalActionFlags::NEGOTIATE_POLITICS
        | LegalActionFlags::PLAY_LAND
        | LegalActionFlags::PASS_PRIORITY;
    let mut snapshot = BoardSnapshot::from_seats(PlayerId(0), 6, seats, flags);
    snapshot.commander_casts_from_zone.insert(PlayerId(0), 1);
    snapshot.commander_damage_taken.insert(PlayerId(1), 11);
    snapshot.max_mana = 6;
    snapshot.available_mana = 5;
    snapshot.has_instant_interaction = true;
    snapshot
}

/// Runs the deterministic G39.1 live AI director showcase across all 5 difficulty tiers,
/// a lethal-detection check, an `InteractiveSession` Commander loop, and an
/// `ef-commander-ai-playtest` pod verification batch.
#[must_use]
pub fn run_live_ai_director_showcase() -> LiveAiDirectorReport {
    let snapshot = showcase_4p_snapshot();
    let mut tier_entries = Vec::with_capacity(DifficultyTier::ALL.len());
    let mut total_nodes_expanded = 0_usize;
    let mut all_budgets_respected = true;
    let mut determinism_ok = true;
    let mut sample_trace: Option<DecisionTrace> = None;
    let mut politician_action = String::new();
    let mut top_threat = None;

    for tier in DifficultyTier::ALL {
        let profile = tier.default_profile(SHOWCASE_SEED);
        let first = match search_best_action(&snapshot, &profile) {
            Ok(res) => res,
            Err(_) => {
                all_budgets_respected = false;
                continue;
            }
        };
        let second = match search_best_action(&snapshot, &profile) {
            Ok(res) => res,
            Err(_) => {
                determinism_ok = false;
                continue;
            }
        };
        determinism_ok &= first.search_digest == second.search_digest;
        all_budgets_respected &= first.nodes_expanded <= first.max_nodes_budget;
        total_nodes_expanded = total_nodes_expanded.saturating_add(first.nodes_expanded);
        top_threat = top_threat.or(first.threat_report.highest_threat);

        let trace = build_decision_trace(&snapshot, &first, tier, 4);
        if tier == DifficultyTier::CommanderPolitician {
            politician_action = first.chosen_action.action_id.clone();
        }
        if tier == DifficultyTier::Mythic {
            sample_trace = Some(trace.clone());
        }
        tier_entries.push(TierShowcaseEntry {
            tier,
            selected_action_id: first.chosen_action.action_id,
            selected_choice: first.chosen_action.choice,
            nodes_expanded: first.nodes_expanded,
            max_nodes_budget: first.max_nodes_budget,
            depth_reached: first.depth_reached,
            lethal_found: first.lethal_found,
            blunder_triggered: first.blunder_triggered,
            top_threat: first.threat_report.highest_threat,
            score_gap_to_second: trace.score_gap_to_second,
            counterplay_tip_count: trace.counterplay_tips.len(),
            search_digest: first.search_digest,
        });
    }

    // Lethal detection check on a dedicated board snapshot.
    let mut lethal_snapshot = showcase_4p_snapshot();
    lethal_snapshot.candidate_actions = vec![
        CandidateAction {
            action_id: "lethal_finisher".to_owned(),
            choice: BotActionChoice::AttackTarget,
            target_player: Some(PlayerId(3)),
            mana_cost: 0,
            card_delta: 0,
            damage_to_target: 22,
            commander_damage_to_target: 0,
            life_delta_self: 0,
            disrupts_combo: false,
            casts_commander: false,
            political_favor_delta: -2,
            label: "Lethal Combat Swing".to_owned(),
        },
        CandidateAction::simple(
            "pass_priority",
            BotActionChoice::PassPriority,
            None,
            "Pass Priority",
        ),
    ];
    let mythic = DifficultyTier::Mythic.default_profile(SHOWCASE_SEED);
    let lethal_ok = search_best_action(&lethal_snapshot, &mythic)
        .is_ok_and(|res| res.lethal_found && res.chosen_action.action_id == "lethal_finisher");

    // Drive a live `ef-interactive-duel` Commander session using the AI director.
    let mut interactive_applied = 0_usize;
    let mut interactive_digest = 0_u64;
    let interactive_mode = PlayMode::Commander.slug().to_owned();
    if let Ok(mut session) = InteractiveSession::new(PlayMode::Commander, SHOWCASE_SEED) {
        let spike = DifficultyTier::Spike.default_profile(SHOWCASE_SEED);
        for _step in 0..3 {
            if session.is_complete() {
                break;
            }
            if let Ok((action_id, _res)) = choose_action_for_session(&session, &spike)
                && session.apply_action(&action_id).is_ok()
            {
                interactive_applied = interactive_applied.saturating_add(1);
            } else {
                break;
            }
        }
        interactive_digest = session.state_digest();
    }

    // Bridge `ef-commander-ai-playtest` with a fast 4-pod deterministic fairness check.
    let playtest_cfg = PodPlaytestConfig {
        seed: SHOWCASE_SEED,
        pods_count: 4,
        max_turns_per_pod: 24,
        max_actions_per_turn: 6,
    };
    let (playtest_pods_played, playtest_ok, playtest_report_digest) =
        match run_commander_ai_playtest(&playtest_cfg) {
            Ok(rep) => (rep.pods_played, rep.all_checks_passed, rep.report_digest),
            Err(_) => (0, false, 0),
        };

    let all_checks_passed = tier_entries.len() == DifficultyTier::ALL.len()
        && all_budgets_respected
        && determinism_ok
        && lethal_ok
        && interactive_applied > 0
        && playtest_ok;

    let sample_trace = sample_trace.unwrap_or_else(|| DecisionTrace {
        tier: DifficultyTier::Mythic,
        evaluator: PlayerId(0),
        turn_number: 6,
        selected_action_id: String::new(),
        selected_label: String::new(),
        selected_rank: 0,
        selected_score: 0.0,
        score_gap_to_second: 0.0,
        lethal_detected: false,
        blunder_applied: false,
        top_k_lines: Vec::new(),
        threat_attributions: Vec::new(),
        counterplay_tips: Vec::new(),
        narrative: String::new(),
        trace_digest: 0,
    });

    let mut digest_buf = Vec::with_capacity(256);
    digest_buf.extend_from_slice(&SHOWCASE_SEED.to_le_bytes());
    digest_buf.extend_from_slice(&(tier_entries.len() as u64).to_le_bytes());
    for entry in &tier_entries {
        digest_buf.extend_from_slice(&entry.search_digest.to_le_bytes());
    }
    digest_buf.extend_from_slice(&interactive_digest.to_le_bytes());
    digest_buf.extend_from_slice(&playtest_report_digest.to_le_bytes());
    digest_buf.push(u8::from(all_checks_passed));
    let report_digest = fnv1a_64(&digest_buf);

    LiveAiDirectorReport {
        seed: SHOWCASE_SEED,
        tiers_evaluated: tier_entries.len(),
        tier_entries,
        commander_4p_top_threat: top_threat,
        commander_4p_politician_action: politician_action,
        interactive_session_mode: interactive_mode,
        interactive_actions_applied: interactive_applied,
        interactive_final_digest: interactive_digest,
        playtest_pods_played,
        playtest_report_digest,
        all_checks_passed,
        total_nodes_expanded,
        sample_trace,
        report_digest,
    }
}

/// Runs [`run_live_ai_director_showcase`] and serializes it as pretty-printed JSON.
pub fn run_live_ai_director_showcase_json() -> Result<String> {
    let report = run_live_ai_director_showcase();
    Ok(serde_json::to_string_pretty(&report)?)
}
