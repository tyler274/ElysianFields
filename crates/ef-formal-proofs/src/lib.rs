#![forbid(unsafe_code)]
//! Cross-layer formal proofs and deep integration verification for engine, network, and UI layers.

pub mod dag_save_proofs;
pub mod draft_rating_cloth_proofs;
pub mod engine_proofs;
pub mod net_ui_proofs;
pub mod pod_replay_compiler_proofs;
pub mod render_stream_proofs;
pub mod subgame_betrayal_proofs;

use ef_match_controller::fnv1a_64;
use ef_mtg_rules::LETHAL_COMMANDER_DAMAGE;
use serde::{Deserialize, Serialize};

pub use dag_save_proofs::{
    Cr614ChainState, FourSeatHiddenState, FourSeatRedactedView, ReplacementDagChoice,
    SaveRecoveryError, SaveRecoveryModelOutcome, SaveSlotModel, SaveStoreModel, apply_ds_hs_order,
    model_save_checksum,
};
pub use draft_rating_cloth_proofs::{
    DRAFT_CARDS_PER_PACK, DRAFT_PACKS_PER_SEAT, DRAFT_POD_SEATS, DRAFT_POD_TOTAL_CARDS,
    DraftPodModel, HAIR_MAX_SEG_UM, HAIR_MIN_SEG_UM, KANI_FV4_HARNESS_COUNT, MAX_DAMPING_BPS,
    RATING_CAP, RATING_FLOOR, apply_clamped_rating_transfer, clamp_damping_bps,
    clamp_hair_segment_um, clamp_rating, xpbd_step_vertex_mm,
};
pub use engine_proofs::{
    CANONICAL_ZONE_COUNT, CheckedManaPool, CommanderDamageLedger, EngineProofError, LoopGuardModel,
    MANA_BUCKET_COUNT, ProofZone, SubgameDepthGuard, ZoneLedger,
};
pub use net_ui_proofs::{
    BoundedClientQueue, BoundedUiHistory, ContrastCheckModel, MAX_SCALED_LUMINANCE,
    NetUiProofError, REDACTION_VIEW_BYTES, RedactionViewModel, SpoilerGateModel, UiMode,
};
pub use pod_replay_compiler_proofs::{
    ChaosCommanderDamageModel, ChaosLoopGuardModel, KANI_FV5_HARNESS_COUNT, MAX_AUDIO_GAIN_BPS,
    MAX_POD_CLOCK_MS, POD_SEATS, PodChessClockModel, ReplaySeekModel, apply_spatial_peak_limiter,
    clamp_audio_gain_bps, clamp_replay_keyframe, scale_and_limit_audio_sample,
};
pub use render_stream_proofs::{
    CLUSTER_PAGE_BYTES, DESKTOP_UPLOAD_BUDGET_BYTES, FencePinnedLruModel,
    GPU_ECS_WORKGROUP_SIZE_1D, GpuEcsSwarmCounter, MOBILE_UPLOAD_BUDGET_BYTES, MeshletPagePool,
    RenderProofError, StreamingBudgetLedger, VrptRayBudgetModel, ceil_div_checked,
};
pub use subgame_betrayal_proofs::{
    BETRAYAL_MAX_HEIST_PCT, BETRAYAL_MIN_HEIST_PCT, BetrayalLootModel, BetrayalViewerProjection,
    CW_DEFAULT_INTEREST_CAP, CW_STAR_MERGE_COST, CurrencyWarsLedgerModel, DEFAULT_BASE_SUMMON_MS,
    FV6_POD_SEATS, KANI_FV6_HARNESS_COUNT, MAX_COMBO_SUMMON_MS, MAX_HOLO_HITBOX_MM,
    MAX_SUBGAME_DEPTH, MIN_HOLO_HITBOX_MM, SubgameDepthStackModel, clamp_heist_pct,
    clamp_holo_hitbox_mm, compress_summon_duration_ms, halve_life_rounded_up,
    subgame_life_loss_rounded_up,
};

/// Total number of bounded `#[kani::proof]` harnesses defined in this crate.
pub const KANI_HARNESS_COUNT: usize = 19;

/// Result entry for a single modeled invariant exercised in [`run_formal_proofs_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvariantCheckResult {
    /// Stable snake-case invariant identifier.
    pub name: String,
    /// Layer owning the invariant (`"engine"` or `"net_ui"`).
    pub layer: String,
    /// Whether the deterministic witness check satisfied the invariant.
    pub passed: bool,
}

/// Deterministic summary returned by [`run_formal_proofs_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormalProofSuiteReport {
    /// Individual modeled invariant checks executed across engine, network, and UI layers.
    pub invariants: Vec<InvariantCheckResult>,
    /// Number of invariants that passed.
    pub passed_count: usize,
    /// Total number of modeled invariants evaluated.
    pub total_count: usize,
    /// Total count of `#[cfg(kani)]` harnesses proving these models formally.
    pub kani_harness_count: usize,
    /// `true` iff every single modeled invariant passed.
    pub all_models_verified: bool,
    /// Deterministic FNV-1a 64-bit digest over the report payload.
    pub report_digest: u64,
}

fn check_zone_conservation() -> bool {
    let mut ledger: ZoneLedger<8> = ZoneLedger::new();
    let inserted = ledger.insert(1, ProofZone::Library).is_ok()
        && ledger.insert(2, ProofZone::Hand).is_ok()
        && ledger.insert(3, ProofZone::Command).is_ok()
        && ledger.insert(4, ProofZone::Battlefield).is_ok();
    let dup_rejected = ledger.insert(2, ProofZone::Exile).is_err();
    let moved = ledger.move_object(1, ProofZone::Hand).is_ok()
        && ledger.move_object(2, ProofZone::Stack).is_ok()
        && ledger.move_object(2, ProofZone::Graveyard).is_ok()
        && ledger.move_object(3, ProofZone::Battlefield).is_ok();
    inserted && dup_rejected && moved && ledger.is_conserved(4)
}

fn check_mana_pool_safety() -> bool {
    let mut pool = CheckedManaPool::from_amounts([2, 1, 0, 1, 0, 2]);
    let ok_pay = pool.pay_cost([1, 0, 0, 1, 0, 0], 3).is_ok();
    let remaining_ok = pool.total() == Some(1);
    let snapshot = pool;
    let overpay_rejected = pool.pay_cost([2, 0, 0, 0, 0, 0], 0).is_err() && pool == snapshot;
    let overflow_rejected = {
        let mut maxed = CheckedManaPool::from_amounts([u32::MAX, 0, 0, 0, 0, 0]);
        maxed.add(0, 1).is_err() && maxed.buckets()[0] == u32::MAX
    };
    ok_pay && remaining_ok && overpay_rejected && overflow_rejected
}

fn check_commander_damage() -> bool {
    let mut ledger: CommanderDamageLedger<4, 4> = CommanderDamageLedger::new();
    let step1 = ledger.deal_combat_damage(1, 0, 10).unwrap_or(0);
    let snap = ledger;
    let step2 = ledger.deal_combat_damage(1, 0, 10).unwrap_or(0);
    let not_lethal_at_20 = !ledger.is_lethal(1, 0);
    let step3 = ledger.deal_combat_damage(1, 0, 1).unwrap_or(0);
    let lethal_at_21 = ledger.is_lethal(1, 0) && step3 == LETHAL_COMMANDER_DAMAGE;
    let saturated = ledger.deal_combat_damage(1, 0, u32::MAX).unwrap_or(0) == u32::MAX;
    step1 == 10
        && step2 == 20
        && ledger.is_monotonically_at_least(&snap)
        && not_lethal_at_20
        && lethal_at_21
        && saturated
}

fn check_loop_guard() -> bool {
    let mut guard = LoopGuardModel::new(3);
    let ok_steps = guard.step().is_ok() && guard.step().is_ok() && guard.step().is_ok();
    let tripped = matches!(
        guard.step(),
        Err(EngineProofError::LoopLimitReached { max_iterations: 3 })
    ) && guard.draw_declared()
        && guard.iterations() == 3;
    ok_steps && tripped
}

fn check_subgame_depth() -> bool {
    let mut guard = SubgameDepthGuard::new(2);
    let entered = guard.enter_subgame() == Ok(1) && guard.enter_subgame() == Ok(2);
    let blocked =
        guard.enter_subgame() == Err(EngineProofError::SubgameDepthLimitReached { max_depth: 2 });
    let exited =
        guard.exit_subgame() == 1 && guard.exit_subgame() == 0 && guard.exit_subgame() == 0;
    entered && blocked && exited
}

fn check_bounded_client_queue() -> bool {
    let mut q: BoundedClientQueue<3> = BoundedClientQueue::new();
    let pushed = q.enqueue(10) && q.enqueue(20) && q.enqueue(30) && !q.enqueue(40);
    let fifo = q.dequeue() == Some(10) && q.len() == 2;
    q.disconnect_and_clear();
    let clean_drop = q.is_empty() && !q.is_connected() && q.dropped_count() == 3 && !q.enqueue(50);
    pushed && fifo && clean_drop
}

fn check_redaction_non_interference() -> bool {
    let base = RedactionViewModel {
        public_life: [40, 39, 37, 40],
        battlefield_count: [2, 3, 1, 2],
        hand_count: [7, 6, 7, 5],
        library_count: [91, 90, 91, 92],
        own_hand_ids: [[11, 12], [21, 22], [31, 32], [41, 42]],
        library_ids: [[100, 101], [200, 201], [300, 301], [400, 401]],
    };
    let mut altered = base;
    altered.own_hand_ids[1] = [991, 992];
    altered.own_hand_ids[2] = [993, 994];
    altered.own_hand_ids[3] = [995, 996];
    altered.library_ids = [[777, 778]; 4];

    let seat0_equal =
        base.project_bytes_for_viewer(Some(0)) == altered.project_bytes_for_viewer(Some(0));
    let mut spec_altered = altered;
    spec_altered.own_hand_ids[0] = [888, 889];
    let spectator_equal =
        base.project_bytes_for_viewer(None) == spec_altered.project_bytes_for_viewer(None);
    let seat0_sees_own_hand =
        base.project_bytes_for_viewer(Some(0)) != spec_altered.project_bytes_for_viewer(Some(0));
    seat0_equal && spectator_equal && seat0_sees_own_hand
}

fn check_ui_history_fsm() -> bool {
    let mut ui: BoundedUiHistory<3> = BoundedUiHistory::new();
    let pushed = ui.push_screen(1).is_ok()
        && ui.push_screen(2).is_ok()
        && ui.push_screen(3).is_ok()
        && ui.push_screen(4).is_ok()
        && ui.len() == 3
        && ui.latest_screen() == Some(4);
    let stepped = ui.step_frame(16) == Ok(16) && ui.step_frame(0).is_err();
    let paused = ui.pause().is_ok() && ui.step_frame(16).is_err() && ui.push_screen(5).is_err();
    let disconnected = ui.disconnect().is_ok()
        && ui.pause().is_err()
        && ui.resume().is_err()
        && ui.reconnect().is_ok();
    let resumed = ui.step_frame(8) == Ok(24);
    pushed && stepped && paused && disconnected && resumed
}

fn check_spoiler_gate() -> bool {
    let gate = SpoilerGateModel::new(2);
    gate.can_access(Some(1))
        && gate.can_access(Some(2))
        && !gate.can_access(Some(3))
        && !gate.can_access(Some(0))
        && !gate.can_access(None)
}

fn check_contrast_threshold() -> bool {
    let bw = ContrastCheckModel::integer_contrast_ratio_x100(MAX_SCALED_LUMINANCE, 0);
    let same = ContrastCheckModel::integer_contrast_ratio_x100(2_500, 2_500);
    bw == Some(2_100)
        && same == Some(100)
        && ContrastCheckModel::passes_aa(450)
        && !ContrastCheckModel::passes_aa(449)
        && ContrastCheckModel::passes_aaa(700)
        && !ContrastCheckModel::passes_aaa(699)
}

/// Runs deterministic witness checks for all 10 formal engine, network, and UI models.
#[must_use]
pub fn run_formal_proofs_showcase() -> FormalProofSuiteReport {
    let invariants = vec![
        InvariantCheckResult {
            name: "zone_ledger_conservation".to_owned(),
            layer: "engine".to_owned(),
            passed: check_zone_conservation(),
        },
        InvariantCheckResult {
            name: "checked_mana_pool_safety".to_owned(),
            layer: "engine".to_owned(),
            passed: check_mana_pool_safety(),
        },
        InvariantCheckResult {
            name: "commander_damage_monotonic_lethal".to_owned(),
            layer: "engine".to_owned(),
            passed: check_commander_damage(),
        },
        InvariantCheckResult {
            name: "loop_guard_bounded_termination".to_owned(),
            layer: "engine".to_owned(),
            passed: check_loop_guard(),
        },
        InvariantCheckResult {
            name: "subgame_depth_bounded".to_owned(),
            layer: "engine".to_owned(),
            passed: check_subgame_depth(),
        },
        InvariantCheckResult {
            name: "bounded_client_queue_fifo_drop".to_owned(),
            layer: "net_ui".to_owned(),
            passed: check_bounded_client_queue(),
        },
        InvariantCheckResult {
            name: "redaction_non_interference".to_owned(),
            layer: "net_ui".to_owned(),
            passed: check_redaction_non_interference(),
        },
        InvariantCheckResult {
            name: "bounded_ui_history_fsm".to_owned(),
            layer: "net_ui".to_owned(),
            passed: check_ui_history_fsm(),
        },
        InvariantCheckResult {
            name: "spoiler_gate_fail_closed".to_owned(),
            layer: "net_ui".to_owned(),
            passed: check_spoiler_gate(),
        },
        InvariantCheckResult {
            name: "contrast_wcag_integer_threshold".to_owned(),
            layer: "net_ui".to_owned(),
            passed: check_contrast_threshold(),
        },
    ];

    let total_count = invariants.len();
    let passed_count = invariants.iter().filter(|item| item.passed).count();
    let all_models_verified = passed_count == total_count;

    let mut hash_input = Vec::new();
    for item in &invariants {
        hash_input.extend_from_slice(item.layer.as_bytes());
        hash_input.push(b':');
        hash_input.extend_from_slice(item.name.as_bytes());
        hash_input.push(u8::from(item.passed));
        hash_input.push(b';');
    }
    hash_input.extend_from_slice(&KANI_HARNESS_COUNT.to_le_bytes());
    let report_digest = fnv1a_64(&hash_input);

    FormalProofSuiteReport {
        invariants,
        passed_count,
        total_count,
        kani_harness_count: KANI_HARNESS_COUNT,
        all_models_verified,
        report_digest,
    }
}

#[cfg(test)]
mod tests {
    use ef_mtg_rules::ZoneKind;

    use super::*;

    #[test]
    fn proof_zone_round_trips_with_rules_zone_kind() {
        for zone in ProofZone::ALL {
            let round = ProofZone::from_zone_kind(zone.to_zone_kind());
            assert_eq!(round, zone);
            assert_eq!(ProofZone::from_index(zone.as_index()), Some(zone));
        }
        assert_eq!(ProofZone::from_index(CANONICAL_ZONE_COUNT), None);
        assert_eq!(
            ProofZone::from_zone_kind(ZoneKind::Command),
            ProofZone::Command
        );
    }

    #[test]
    fn zone_ledger_enforces_capacity_uniqueness_and_conservation() {
        let mut ledger: ZoneLedger<3> = ZoneLedger::new();
        ledger.insert(10, ProofZone::Library).expect("insert 1");
        ledger.insert(20, ProofZone::Hand).expect("insert 2");
        ledger.insert(30, ProofZone::Command).expect("insert 3");
        assert_eq!(
            ledger.insert(40, ProofZone::Exile),
            Err(EngineProofError::LedgerFull { capacity: 3 })
        );
        assert_eq!(
            ledger.insert(20, ProofZone::Graveyard),
            Err(EngineProofError::DuplicateObject { object_id: 20 })
        );
        assert_eq!(
            ledger.move_object(20, ProofZone::Battlefield),
            Ok(ProofZone::Hand)
        );
        assert_eq!(
            ledger.move_object(99, ProofZone::Exile),
            Err(EngineProofError::ObjectNotFound { object_id: 99 })
        );
        assert!(ledger.is_conserved(3));
        assert_eq!(ledger.count_in_zone(ProofZone::Battlefield), 1);
        assert_eq!(ledger.count_in_zone(ProofZone::Hand), 0);
    }

    #[test]
    fn checked_mana_pool_is_atomic_and_rejects_overflow_or_invalid_bucket() {
        let mut pool = CheckedManaPool::from_amounts([1, 2, 0, 0, 1, 1]);
        assert_eq!(
            pool.add(MANA_BUCKET_COUNT, 1),
            Err(EngineProofError::InvalidManaBucket {
                bucket: MANA_BUCKET_COUNT
            })
        );
        assert_eq!(
            pool.spend_unit(0, 2),
            Err(EngineProofError::InsufficientMana)
        );
        // Pay {W}{U} + {2} generic -> consumes C first, then remaining U.
        pool.pay_cost([1, 1, 0, 0, 0, 0], 2).expect("pay cost");
        assert_eq!(pool.total(), Some(1));
        assert_eq!(pool.buckets()[5], 0);
        assert_eq!(pool.buckets()[4], 1);

        let before = pool;
        assert_eq!(
            pool.pay_cost([0, 0, 0, 0, 0, 0], 2),
            Err(EngineProofError::InsufficientMana)
        );
        assert_eq!(pool, before);
    }

    #[test]
    fn commander_damage_ledger_tracks_bounds_monotonicity_and_lethal() {
        let mut ledger: CommanderDamageLedger<4, 2> = CommanderDamageLedger::new();
        assert_eq!(
            ledger.deal_combat_damage(4, 0, 5),
            Err(EngineProofError::IndexOutOfBounds {
                player: 4,
                commander: 0
            })
        );
        assert_eq!(ledger.deal_combat_damage(2, 1, 20), Ok(20));
        assert!(!ledger.has_any_lethal(2));
        let prev = ledger;
        assert_eq!(ledger.deal_combat_damage(2, 1, 1), Ok(21));
        assert!(ledger.is_lethal(2, 1));
        assert!(ledger.has_any_lethal(2));
        assert!(ledger.is_monotonically_at_least(&prev));
        assert!(!prev.is_monotonically_at_least(&ledger));
    }

    #[test]
    fn loop_guard_and_subgame_depth_terminate_strictly_at_bounds() {
        let mut loop_guard = LoopGuardModel::new(2);
        assert_eq!(loop_guard.step(), Ok(1));
        assert_eq!(loop_guard.step(), Ok(2));
        assert_eq!(
            loop_guard.step(),
            Err(EngineProofError::LoopLimitReached { max_iterations: 2 })
        );
        assert!(loop_guard.draw_declared());
        loop_guard.reset();
        assert!(!loop_guard.draw_declared());
        assert_eq!(loop_guard.iterations(), 0);

        let mut depth_guard = SubgameDepthGuard::new(1);
        assert_eq!(depth_guard.enter_subgame(), Ok(1));
        assert_eq!(
            depth_guard.enter_subgame(),
            Err(EngineProofError::SubgameDepthLimitReached { max_depth: 1 })
        );
        assert_eq!(depth_guard.exit_subgame(), 0);
        assert_eq!(depth_guard.exit_subgame(), 0);
    }

    #[test]
    fn bounded_client_queue_preserves_fifo_caps_memory_and_clears_on_disconnect() {
        let mut q: BoundedClientQueue<3> = BoundedClientQueue::new();
        assert!(q.enqueue(101));
        assert!(q.enqueue(102));
        assert!(q.enqueue(103));
        assert!(!q.enqueue(104));
        assert_eq!(q.capacity(), 3);
        assert_eq!(q.len(), 3);
        assert_eq!(q.dropped_count(), 1);
        assert_eq!(q.dequeue(), Some(101));
        assert!(q.enqueue(105));
        assert_eq!(q.dequeue(), Some(102));
        q.disconnect_and_clear();
        assert!(q.is_empty());
        assert!(!q.is_connected());
        assert_eq!(q.dropped_count(), 3);
        q.reconnect();
        assert!(q.is_connected());
        assert!(q.enqueue(200));
        assert_eq!(q.dequeue(), Some(200));
    }

    #[test]
    fn redaction_model_satisfies_non_interference_and_self_visibility() {
        let model_a = RedactionViewModel {
            public_life: [40, 40, 40, 40],
            battlefield_count: [1, 1, 1, 1],
            hand_count: [7, 7, 7, 7],
            library_count: [92, 92, 92, 92],
            own_hand_ids: [[1, 2], [3, 4], [5, 6], [7, 8]],
            library_ids: [[10, 11], [12, 13], [14, 15], [16, 17]],
        };
        let model_b = RedactionViewModel {
            public_life: model_a.public_life,
            battlefield_count: model_a.battlefield_count,
            hand_count: model_a.hand_count,
            library_count: model_a.library_count,
            own_hand_ids: [[1, 2], [30, 40], [50, 60], [70, 80]],
            library_ids: [[99, 98]; 4],
        };
        assert_eq!(
            model_a.project_bytes_for_viewer(Some(0)),
            model_b.project_bytes_for_viewer(Some(0))
        );
        assert_ne!(
            model_a.project_bytes_for_viewer(Some(1)),
            model_b.project_bytes_for_viewer(Some(1))
        );
        assert_eq!(
            model_a.project_bytes_for_viewer(None),
            model_b.project_bytes_for_viewer(None)
        );
    }

    #[test]
    fn spoiler_gate_and_contrast_model_fail_closed() {
        let gate = SpoilerGateModel::new(3);
        assert_eq!(gate.max_unlocked_book(), 3);
        assert_eq!(gate.require_access(Some(2)), Ok(2));
        assert!(matches!(
            gate.require_access(Some(4)),
            Err(NetUiProofError::SpoilerBlocked { .. })
        ));
        assert!(matches!(
            gate.require_access(None),
            Err(NetUiProofError::SpoilerBlocked { .. })
        ));

        assert_eq!(
            ContrastCheckModel::integer_contrast_ratio_x100(MAX_SCALED_LUMINANCE + 1, 0),
            None
        );
        assert_eq!(ContrastCheckModel::require_aa(450), Ok(450));
        assert_eq!(
            ContrastCheckModel::require_aa(449),
            Err(NetUiProofError::ContrastTooLow {
                ratio_x100: 449,
                min_x100: 450
            })
        );
    }

    #[test]
    fn showcase_report_verifies_all_models_is_deterministic_and_serde_round_trips() {
        let first = run_formal_proofs_showcase();
        let second = run_formal_proofs_showcase();
        assert_eq!(first, second);
        assert!(first.all_models_verified);
        assert_eq!(first.passed_count, 10);
        assert_eq!(first.total_count, 10);
        assert_eq!(first.kani_harness_count, KANI_HARNESS_COUNT);
        assert_ne!(first.report_digest, 0);

        let json = serde_json::to_string(&first).expect("serialize report");
        let decoded: FormalProofSuiteReport =
            serde_json::from_str(&json).expect("deserialize report");
        assert_eq!(decoded, first);
    }
}
