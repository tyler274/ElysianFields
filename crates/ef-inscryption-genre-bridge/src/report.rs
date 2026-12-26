//! Deterministic showcase report unifying the Inscryption-style genre bridge and all five
//! bridged subsystems.

use ef_interactive_duel::run_interactive_duel_showcase;
use ef_playable_shell::run_playable_shell_showcase;
use ef_pvpve_betrayal_engine::simulate_pvpve_raccoon_betrayal;
use ef_roguelike_run_engine::simulate_roguelike_run;
use ef_stage3d_theater_player::run_stage3d_theater_showcase;
use serde::{Deserialize, Serialize};

use crate::error::GenreBridgeError;
use crate::router::{
    DEFAULT_BRIDGE_SEED, DormantIsolationAudit, FNV1A_64_OFFSET_BASIS, GenreNode, GenreRouter,
    fnv1a_str, fnv1a_u8, fnv1a_u64, transition_matrix,
};

/// Consolidated verification report emitted by [`run_inscryption_genre_bridge_showcase`].
#[expect(
    clippy::struct_excessive_bools,
    reason = "showcase report exposes independent readiness booleans for bridge verification gates"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InscryptionGenreBridgeReport {
    /// Deterministic root seed driving the showcase.
    pub seed: u64,
    /// Total genre nodes modeled by [`GenreNode`] (`6`).
    pub total_genre_nodes: usize,
    /// Live (non-dormant) genre nodes (`5`).
    pub live_genre_nodes: usize,
    /// Count of legal directed edges inside the 6×6 transition matrix.
    pub legal_transition_edges: usize,
    /// Count of blocked directed edges inside the 6×6 transition matrix.
    pub blocked_transition_edges: usize,
    /// Ordered sequence of genre transitions exercised during the showcase tour.
    pub visited_nodes: Vec<GenreNode>,
    /// Number of committed transitions executed during the showcase tour.
    pub transitions_committed: usize,
    /// Whether the `0 ms` instant-skip transition flag was verified end-to-end.
    pub zero_ms_skip_verified: bool,
    /// Whether cross-genre [`crate::RunContext`] state persisted intact across transitions.
    pub context_preserved_verified: bool,
    /// Whether an interrupted transition rolled back atomically to its pre-transition digest.
    pub rollback_verified: bool,
    /// Whether explicit snapshot capture + restore verified cleanly.
    pub snapshot_restore_verified: bool,
    /// Dormant `ClinicMinigame` isolation audit result.
    pub dormant_clinic_audit: DormantIsolationAudit,
    /// Count of launcher modes verified by `ef-playable-shell`.
    pub shell_modes_launched: usize,
    /// Whether `ef-roguelike-run-engine` cleared its apex boss in simulation.
    pub roguelike_boss_defeated: bool,
    /// Nodes cleared in the simulated roguelike run.
    pub roguelike_nodes_cleared: usize,
    /// Whether `ef-pvpve-betrayal-engine` conserved gold/shards across settlement.
    pub pvpve_economy_conserved: bool,
    /// Seat count inside the simulated PvPvE betrayal raid.
    pub pvpve_player_count: usize,
    /// Compiled cue frame count reported by `ef-stage3d-theater-player`.
    pub stage3d_frame_count: usize,
    /// Blocking duration in ms under `SkipInstant` inside `ef-stage3d-theater-player`.
    pub stage3d_skip_blocking_ms: u64,
    /// Play modes verified by `ef-interactive-duel`.
    pub duel_modes_verified: usize,
    /// `true` iff every bridge invariant and bridged subsystem check passed.
    pub all_checks_passed: bool,
    /// Deterministic FNV-1a 64-bit digest sealing the showcase report.
    pub report_digest: u64,
}

/// Runs the full offline deterministic showcase exercising all 6 genre nodes, transition
/// legality, dormant `ClinicMinigame` isolation, cross-genre [`crate::RunContext`]
/// preservation, `0 ms` instant-skip transitions, atomic rollback, snapshot restore, and
/// all five bridged crate showcases.
pub fn run_inscryption_genre_bridge_showcase()
-> Result<InscryptionGenreBridgeReport, GenreBridgeError> {
    let seed = DEFAULT_BRIDGE_SEED;
    let matrix = transition_matrix();
    let legal_transition_edges = matrix.iter().filter(|r| r.allowed).count();
    let blocked_transition_edges = matrix.len() - legal_transition_edges;

    let mut router = GenreRouter::new("stelle-bridge", seed, GenreNode::TutorialCoach)?;
    let _ = router
        .context_mut()
        .curio_tags
        .insert("curio-amber-talisman".to_owned());
    let _ = router.execute_active_mode_script()?;

    let mut visited_nodes = vec![router.active_node()];

    // Step through every live node with instant-skip disabled first, then enabled.
    let r1 = router.transition_to(GenreNode::TabletopMtgDuel)?;
    visited_nodes.push(r1.to);

    router.set_skip_transitions(true);
    let r_stage = router.transition_to(GenreNode::Stage3dActedPlay)?;
    let r_rogue = router.transition_to(GenreNode::RoguelikeStsMap)?;
    let r_pvpve = router.transition_to(GenreNode::PvPvEBetrayalLobby)?;
    visited_nodes.push(r_stage.to);
    visited_nodes.push(r_rogue.to);
    visited_nodes.push(r_pvpve.to);

    let zero_ms_skip_verified =
        r_stage.latency_ms == 0 && r_rogue.latency_ms == 0 && r_pvpve.latency_ms == 0;

    // Cross-genre RunContext preserved tutorial lesson, curio tag, roguelike progress, and PvPvE phase.
    let ctx = router.context();
    let context_preserved_verified = ctx.curio_tags.contains("curio-amber-talisman")
        && ctx.completed_lessons.contains("mana-and-casting")
        && ctx.roguelike_boss_cleared
        && ctx.last_pvpve_phase.is_some()
        && ctx.last_stage3d_act_id.is_some()
        && ctx.transition_count == 4;

    // Snapshot & atomic rollback verification.
    let pre_fault_snapshot = router.capture_snapshot();
    let pre_fault_digest = router.context().digest();
    let fault_err = router.transition_with_fault(GenreNode::TabletopMtgDuel, "stage_curtain_sync");
    let rollback_verified = matches!(
        fault_err,
        Err(GenreBridgeError::TransitionInterrupted {
            from: GenreNode::PvPvEBetrayalLobby,
            to: GenreNode::TabletopMtgDuel,
            rolled_back: true,
            ..
        })
    ) && router.active_node() == GenreNode::PvPvEBetrayalLobby
        && router.context().digest() == pre_fault_digest
        && router.rollback_count() == 1;

    // Return to TabletopMtgDuel then restore earlier snapshot cleanly.
    let _ = router.transition_to(GenreNode::TabletopMtgDuel)?;
    router.restore_snapshot(&pre_fault_snapshot)?;
    let snapshot_restore_verified = router.active_node() == GenreNode::PvPvEBetrayalLobby
        && router.context().digest() == pre_fault_digest;

    let dormant_clinic_audit = router.audit_dormant_clinic_isolation();

    // Cross-check all five bridged crate showcases deterministically.
    let shell_report =
        run_playable_shell_showcase().map_err(|err| GenreBridgeError::Shell(err.to_string()))?;
    let roguelike_report = simulate_roguelike_run(seed);
    let pvpve_report = simulate_pvpve_raccoon_betrayal(seed);
    let stage3d_report = run_stage3d_theater_showcase();
    let duel_report = run_interactive_duel_showcase();

    let all_checks_passed = zero_ms_skip_verified
        && context_preserved_verified
        && rollback_verified
        && snapshot_restore_verified
        && dormant_clinic_audit.isolated
        && shell_report.all_checks_passed
        && roguelike_report.boss_defeated
        && pvpve_report.economy_conserved
        && stage3d_report.skip_blocking_ms == 0
        && duel_report.all_passed;

    let mut report_digest = FNV1A_64_OFFSET_BASIS;
    fnv1a_u64(&mut report_digest, seed);
    fnv1a_u64(&mut report_digest, GenreNode::ALL.len() as u64);
    fnv1a_u64(&mut report_digest, legal_transition_edges as u64);
    fnv1a_u64(&mut report_digest, blocked_transition_edges as u64);
    for &node in &visited_nodes {
        fnv1a_str(&mut report_digest, node.slug());
    }
    fnv1a_u64(&mut report_digest, pre_fault_digest);
    fnv1a_u64(&mut report_digest, shell_report.report_digest);
    fnv1a_u64(&mut report_digest, roguelike_report.replay_digest);
    fnv1a_u64(&mut report_digest, stage3d_report.skip_digest);
    fnv1a_u8(&mut report_digest, u8::from(all_checks_passed));

    Ok(InscryptionGenreBridgeReport {
        seed,
        total_genre_nodes: GenreNode::ALL.len(),
        live_genre_nodes: GenreNode::LIVE.len(),
        legal_transition_edges,
        blocked_transition_edges,
        visited_nodes,
        transitions_committed: router.history().len(),
        zero_ms_skip_verified,
        context_preserved_verified,
        rollback_verified,
        snapshot_restore_verified,
        dormant_clinic_audit,
        shell_modes_launched: shell_report.launched_modes.len(),
        roguelike_boss_defeated: roguelike_report.boss_defeated,
        roguelike_nodes_cleared: roguelike_report.nodes_cleared,
        pvpve_economy_conserved: pvpve_report.economy_conserved,
        pvpve_player_count: pvpve_report.player_count,
        stage3d_frame_count: stage3d_report.frame_count,
        stage3d_skip_blocking_ms: stage3d_report.skip_blocking_ms,
        duel_modes_verified: duel_report.modes_exercised,
        all_checks_passed,
        report_digest,
    })
}

/// Serializes [`run_inscryption_genre_bridge_showcase`] as pretty-printed JSON.
pub fn run_inscryption_genre_bridge_showcase_json() -> Result<String, GenreBridgeError> {
    let report = run_inscryption_genre_bridge_showcase()?;
    serde_json::to_string_pretty(&report)
        .map_err(|err| GenreBridgeError::Serialization(err.to_string()))
}
