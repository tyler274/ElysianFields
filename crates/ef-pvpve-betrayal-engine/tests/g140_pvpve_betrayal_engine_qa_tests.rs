//! Integration QA tests for `ef-pvpve-betrayal-engine` covering the unanimous
//! ante opt-in gate, escrow slot conservation, starter-deck immunity across all
//! terminal branches, reputation penalties, and deterministic settlement digests.

#![forbid(unsafe_code)]

use ef_pvpve_betrayal_engine::{
    BETRAYAL_REPUTATION_PENALTY, DEFAULT_STARTING_REPUTATION, ESCROW_SEAT_COUNT,
    EscrowSettlementError, EscrowSlotClass, PodEscrowSettlementReceipt, PvPvEBatrayalReport,
    RaidPhase, SeatEscrowLedger, check_unanimous_ante_gate, compute_escrow_settlement_digest,
    count_ante_opt_ins, resolve_loot_attempt_pure, settle_pod_betrayal_escrow,
    simulate_pvpve_raccoon_betrayal,
};

fn build_pod(opt_in_mask: u8) -> [SeatEscrowLedger; ESCROW_SEAT_COUNT] {
    [0_u8, 1, 2, 3].map(|idx| SeatEscrowLedger {
        seat_index: idx,
        ante_opt_in: (opt_in_mask & (1_u8 << idx)) != 0,
        starter_cards_count: 100,
        banked_stash_units: 400 + u32::from(idx) * 25,
        learned_designs_count: 10 + u32::from(idx),
        pending_satchel_units: 60 + u32::from(idx) * 10,
        reputation_score: DEFAULT_STARTING_REPUTATION,
    })
}

#[test]
fn unanimous_ante_gate_and_protected_slot_conservation_hold() {
    for mask in 0_u8..=0b1111 {
        let pod = build_pod(mask);
        let expected_opt_ins = u8::try_from(mask.count_ones()).expect("fits in u8");
        assert_eq!(count_ante_opt_ins(&pod), expected_opt_ins);
        assert_eq!(check_unanimous_ante_gate(&pod), mask == 0b1111);
    }

    // Any missing opt-in fails closed when ante_requested is true.
    let partial = build_pod(0b0111);
    assert_eq!(
        settle_pod_betrayal_escrow("qa-ante-partial", true, None, 0, partial),
        Err(EscrowSettlementError::NonUnanimousAnteOptIn {
            opted_in_seats: 3,
            required_seats: 4,
        })
    );

    // Out-of-range betrayer seat fails closed.
    let full = build_pod(0b1111);
    assert_eq!(
        settle_pod_betrayal_escrow("qa-bad-seat", true, Some(4), 0, full),
        Err(EscrowSettlementError::BetrayerOutOfRange { seat_index: 4 })
    );

    // Protected slots strictly block all looting attempts; only RaidSatchelPending transfers.
    for slot in [
        EscrowSlotClass::StarterDeckProtected,
        EscrowSlotClass::BankedStashProtected,
        EscrowSlotClass::LearnedDesignProtected,
    ] {
        let outcome = resolve_loot_attempt_pure(slot, 150, 999);
        assert!(outcome.blocked_by_protection);
        assert_eq!(outcome.units_looted, 0);
    }
    let pending = resolve_loot_attempt_pure(EscrowSlotClass::RaidSatchelPending, 90, 50);
    assert!(!pending.blocked_by_protection);
    assert_eq!(pending.units_looted, 50);
}

#[test]
fn betrayal_settlement_conserves_loot_and_preserves_starter_immunity() {
    // Cover all three terminal branches: SurvivorsWin (0), ArchRaccoonWins (1), BossWins (2).
    let mut phases_seen = Vec::new();
    for branch in 0_u64..3 {
        let seed = (branch << 8) | 2;
        let report = simulate_pvpve_raccoon_betrayal(seed);
        assert_eq!(report.player_count, ESCROW_SEAT_COUNT);
        assert!(report.economy_conserved);
        assert!(report.session_id.is_ascii());
        for cue in &report.emitted_cues {
            assert!(cue.is_ascii());
        }
        assert!(report.final_phase.is_terminal());
        phases_seen.push(report.final_phase);
    }
    assert!(phases_seen.contains(&RaidPhase::SurvivorsWin));
    assert!(phases_seen.contains(&RaidPhase::ArchRaccoonWins));
    assert!(phases_seen.contains(&RaidPhase::BossWins));

    // Escrow settlement conserves all pending units and never touches starters/stash/designs.
    let pod = build_pod(0b1111);
    let receipt = settle_pod_betrayal_escrow("qa-escrow-full", true, Some(1), 0b0100, pod)
        .expect("valid settlement");
    assert!(receipt.loot_conserved);
    assert_eq!(receipt.total_starter_cards_lost, 0);
    assert_eq!(receipt.total_banked_stash_lost, 0);
    assert_eq!(receipt.total_learned_designs_lost, 0);
    assert_eq!(
        receipt.betrayer_reputation_penalty_applied,
        BETRAYAL_REPUTATION_PENALTY
    );
    assert_eq!(
        receipt.post_seats[1].reputation_score,
        DEFAULT_STARTING_REPUTATION - BETRAYAL_REPUTATION_PENALTY
    );
    assert_eq!(
        receipt.post_seats[0].reputation_score,
        DEFAULT_STARTING_REPUTATION
    );
}

#[test]
fn escrow_digest_determinism_sensitivity_and_json_roundtrip() {
    let pod = build_pod(0b1111);
    let d1 = compute_escrow_settlement_digest("qa-det", true, Some(0), &pod);
    let d2 = compute_escrow_settlement_digest("qa-det", true, Some(0), &pod);
    let d3 = compute_escrow_settlement_digest("qa-det", true, Some(1), &pod);
    let d4 = compute_escrow_settlement_digest("qa-det", false, Some(0), &pod);
    assert_eq!(d1, d2);
    assert_ne!(d1, d3);
    assert_ne!(d1, d4);

    let receipt =
        settle_pod_betrayal_escrow("qa-json", true, Some(3), 0b0001, pod).expect("receipt");
    let receipt_json = serde_json::to_string(&receipt).expect("serialize receipt");
    assert!(receipt_json.is_ascii());
    let receipt_decoded: PodEscrowSettlementReceipt =
        serde_json::from_str(&receipt_json).expect("deserialize receipt");
    assert_eq!(receipt_decoded, receipt);

    let sim_a = simulate_pvpve_raccoon_betrayal(0x5EED_0001);
    let sim_b = simulate_pvpve_raccoon_betrayal(0x5EED_0001);
    assert_eq!(sim_a, sim_b);
    let sim_json = serde_json::to_string(&sim_a).expect("serialize report");
    assert!(sim_json.is_ascii());
    let sim_decoded: PvPvEBatrayalReport =
        serde_json::from_str(&sim_json).expect("deserialize report");
    assert_eq!(sim_decoded, sim_a);
}
