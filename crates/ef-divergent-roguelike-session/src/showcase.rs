//! Deterministic MCP/CLI showcase runner for the Divergent Universe roguelike engine.

use ef_commander_live_session::DeckId;
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::economy::WalletMode;
use crate::session::{DivergentRunSession, RunConfig, RunPhase};

/// Canonical deterministic seed for [`showcase_divergent_roguelike`].
pub const SHOWCASE_SEED: u64 = 0xD1AE_6060_2026_0001;

/// Serializable summary report emitted by [`showcase_divergent_roguelike`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DivergentRoguelikeShowcase {
    /// Root seed driving the run.
    pub seed: u64,
    /// Number of acts completed or reached (`1..=3`).
    pub final_act: u8,
    /// Final lifecycle phase (`victory` expected on showcase).
    pub final_phase: RunPhase,
    /// Total nodes cleared across all acts.
    pub nodes_cleared: usize,
    /// Total live Commander duels won.
    pub duels_won: usize,
    /// Total blessings collected by the lead seat.
    pub blessings_collected: usize,
    /// Names of unlocked Path Resonances.
    pub active_resonances: Vec<String>,
    /// Names of activated Dual-Path Divergent Equations.
    pub active_equations: Vec<String>,
    /// Final Cosmic Fragment balance.
    pub fragments_remaining: u64,
    /// Whether ledger conservation and DAG invariants passed.
    pub invariants_verified: bool,
    /// Deterministic FNV-1a replay digest.
    pub replay_digest: u64,
}

/// Runs a deterministic full 3-act solo Divergent Universe showcase from start to Act 3 boss.
#[must_use]
pub fn showcase_divergent_roguelike() -> DivergentRoguelikeShowcase {
    let mut run = DivergentRunSession::new(RunConfig {
        seed: SHOWCASE_SEED,
        players: vec![(
            PlayerId(1),
            "Astral Trailblazer".to_owned(),
            DeckId::AstralExpress,
        )],
        wallet_mode: WalletMode::SharedPool,
        regular_floors_per_act: 6,
        starting_fragments: 180,
        starting_hp: 60,
    })
    .expect("showcase config must be valid");

    let lead = PlayerId(1);
    for _ in 0..80 {
        match run.phase().clone() {
            RunPhase::MapSelection => {
                let next = run.reachable_next_nodes();
                let Some(target) = next.first().copied() else {
                    break;
                };
                run.move_to_node(target).expect("reachable move");
            }
            RunPhase::InCombat { .. } => {
                run.resolve_node_duel(24).expect("node duel");
            }
            RunPhase::BlessingDraft { .. } => {
                run.pick_blessing(lead, 0).expect("blessing pick");
            }
            RunPhase::OccurrenceChoice { .. } => {
                run.choose_occurrence_option(lead, 0)
                    .expect("occurrence choice");
            }
            RunPhase::Shop { .. } => {
                run.leave_shop().expect("leave shop");
            }
            RunPhase::Respite { .. } => {
                run.respite_heal(lead, 8).expect("respite heal");
                run.leave_respite().expect("leave respite");
            }
            RunPhase::RewardVault { .. } => {
                run.claim_reward_vault(lead).expect("claim vault");
            }
            RunPhase::Victory | RunPhase::Defeat => break,
        }
    }

    let invariants_verified = run.verify_invariants().is_ok();
    let active_resonances = run
        .active_resonances(lead)
        .into_iter()
        .map(|r| r.name)
        .collect();
    let active_equations = run
        .active_equations(lead)
        .into_iter()
        .map(|e| e.name)
        .collect();
    let blessings_collected = run.player(lead).map_or(0, |p| p.blessings.len());

    DivergentRoguelikeShowcase {
        seed: SHOWCASE_SEED,
        final_act: run.current_act(),
        final_phase: run.phase().clone(),
        nodes_cleared: run.nodes_cleared(),
        duels_won: run.duels_won(),
        blessings_collected,
        active_resonances,
        active_equations,
        fragments_remaining: run.ledger().balance_for(lead),
        invariants_verified,
        replay_digest: run.replay_digest(),
    }
}

/// Returns [`showcase_divergent_roguelike`] serialized as pretty JSON.
#[must_use]
pub fn showcase_divergent_roguelike_json() -> String {
    serde_json::to_string_pretty(&showcase_divergent_roguelike())
        .expect("showcase summary must serialize to JSON")
}
