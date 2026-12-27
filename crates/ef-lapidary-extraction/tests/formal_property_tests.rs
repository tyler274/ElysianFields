use std::collections::BTreeMap;

use ef_lapidary_extraction::formal_proofs::{
    LAPIDARY_KANI_HARNESS_COUNT, model_action_from_tag, model_card_transfer_allowed,
    model_collection_floor_after_ops, model_grimoire_wipe_preserves_designs,
    model_optical_ascendancy_score_bps, model_provenance_from_tag, model_unanimous_ante_gate,
};
use ef_lapidary_extraction::{
    AnteError, AnteEscrow, AntePolicy, AnteProposal, BPS_SCALE, CardProvenance, LapidaryGrimoire,
    LearnedDesignId, LearnedDesignRecord, MaterialTier, MineralGrade, MineralSpecies,
    OpticalMetricsBps, OwnedCard, PlayerVault, RaidLossReason, RoughMineralLot, TransferAction,
    WagerEnforcement, WagerEnforcementKind, WagerStake, compute_ascendancy_score,
};

#[test]
fn kani_harness_count_matches_contract() {
    assert_eq!(LAPIDARY_KANI_HARNESS_COUNT, 5);
}

#[test]
fn property_grimoire_design_permanence_on_wipe() {
    for initial in [0u16, 1, 0b1010_0101, 0x0FFF, u16::MAX] {
        for learned in [0u16, 0b0101_0010, 0xF000, u16::MAX] {
            for wipe_tag in 0u8..=4 {
                let after = model_grimoire_wipe_preserves_designs(initial, learned, wipe_tag);
                assert_eq!(after & initial, initial);
                assert_eq!(after & learned, learned);
                assert!(after.count_ones() >= initial.count_ones());
            }
        }
    }

    let mut vault = PlayerVault::new_with_starter_deck(
        "player_a",
        100,
        "Iron Starter",
        vec![(1, "card:alpha".to_string()), (2, "card:beta".to_string())],
    );
    let mut snapshot = LapidaryGrimoire::new();
    for id in 1u64..=5 {
        let rec = LearnedDesignRecord::new(
            LearnedDesignId(id),
            format!("Cut #{id}"),
            8,
            MaterialTier::Rare,
            id,
        );
        assert!(vault.learn_design(rec.clone()));
        assert!(snapshot.learn(rec));
    }
    vault.satchel.loot_to_satchel(RoughMineralLot::new(
        77,
        MineralSpecies::Quartz,
        MineralGrade::Low,
        120,
        "rift",
    ));
    let _wipe = vault.handle_raid_wipe(RaidLossReason::RaccoonBetrayal);
    assert!(vault.grimoire().is_superset_of(&snapshot));
    assert_eq!(vault.grimoire().len(), 5);
}

#[test]
fn property_soulbound_starter_immunity() {
    for prov_tag in 0u8..3 {
        let prov = model_provenance_from_tag(prov_tag);
        for action_tag in 0u8..6 {
            let action = model_action_from_tag(action_tag);
            let allowed = model_card_transfer_allowed(prov_tag, action_tag);
            assert_eq!(allowed, prov.allows_action(action));
            if prov == CardProvenance::SoulboundStarter {
                assert!(!allowed);
            }
        }
    }

    let mut vault = PlayerVault::new_with_starter_deck(
        "player_b",
        10,
        "Starter Floor",
        vec![(101, "card:core".to_string())],
    );
    for action in [
        TransferAction::AnteWager,
        TransferAction::Trade,
        TransferAction::Theft,
        TransferAction::BetrayalDrop,
        TransferAction::RaidWipeDrop,
        TransferAction::Sacrifice,
    ] {
        let err = vault
            .remove_transferable_card(101, action)
            .expect_err("soulbound card must always reject removal");
        assert!(matches!(err, AnteError::SoulboundCardRejected { .. }));
    }
}

#[test]
fn property_collection_floor_never_empty() {
    for starters in [0u8, 1, 2, 5] {
        for removable in [0u8, 1, 4, 20] {
            for loss in [0u8, 1, 5, 255] {
                let (after_starters, after_removable) =
                    model_collection_floor_after_ops(starters, removable, loss);
                assert!(after_starters >= 1);
                assert!(after_removable <= removable);
            }
        }
    }

    // Even empty starter input provisions a legal anchor card automatically.
    let mut vault = PlayerVault::new_with_starter_deck("player_c", 7, "Fallback", Vec::new());
    assert!(vault.legal_starter_deck_count() >= 1);
    let _wipe = vault.handle_raid_wipe(RaidLossReason::Defeat);
    assert!(vault.validate_invariants());
    assert!(vault.legal_starter_deck_count() >= 1);
}

#[test]
fn property_optical_ascendancy_bounded_and_monotonic() {
    let bps_samples = [0u16, 1_500, 3_500, 6_000, 8_500, 10_000, 25_000];
    let carat_samples = [0u16, 50, 100, 250, 450, 600, 900];

    for tier_idx in 0u8..5 {
        for &carat in &carat_samples {
            for &iso in &bps_samples {
                for &win in &bps_samples {
                    let s = model_optical_ascendancy_score_bps(
                        tier_idx, carat, iso, 5_000, 4_000, 4_000, win,
                    );
                    assert!(s <= BPS_SCALE);
                }
            }
        }
    }

    // Check monotonic non-decreasing in positive optical metrics and non-increasing in windowing.
    let base = compute_ascendancy_score(
        MaterialTier::Rare,
        200,
        OpticalMetricsBps::new(5_000, 5_000, 5_000, 5_000, 2_000),
    );
    let higher_iso = compute_ascendancy_score(
        MaterialTier::Rare,
        200,
        OpticalMetricsBps::new(7_500, 5_000, 5_000, 5_000, 2_000),
    );
    let higher_cos = compute_ascendancy_score(
        MaterialTier::Rare,
        200,
        OpticalMetricsBps::new(5_000, 7_500, 5_000, 5_000, 2_000),
    );
    let higher_fire = compute_ascendancy_score(
        MaterialTier::Rare,
        200,
        OpticalMetricsBps::new(5_000, 5_000, 7_500, 5_000, 2_000),
    );
    let higher_scint = compute_ascendancy_score(
        MaterialTier::Rare,
        200,
        OpticalMetricsBps::new(5_000, 5_000, 5_000, 7_500, 2_000),
    );
    let higher_win = compute_ascendancy_score(
        MaterialTier::Rare,
        200,
        OpticalMetricsBps::new(5_000, 5_000, 5_000, 5_000, 6_000),
    );

    assert!(higher_iso.final_bps >= base.final_bps);
    assert!(higher_cos.final_bps >= base.final_bps);
    assert!(higher_fire.final_bps >= base.final_bps);
    assert!(higher_scint.final_bps >= base.final_bps);
    assert!(higher_win.final_bps <= base.final_bps);
}

#[test]
fn property_unanimous_ante_consent_required() {
    for seat_count in 0u8..=8 {
        for opt_in_mask in 0u8..=255 {
            assert!(!model_unanimous_ante_gate(false, seat_count, opt_in_mask));
            let allowed = model_unanimous_ante_gate(true, seat_count, opt_in_mask);
            if seat_count == 0 {
                assert!(!allowed);
            } else {
                let required = if seat_count == 8 {
                    u8::MAX
                } else {
                    (1u8 << seat_count) - 1
                };
                assert_eq!(allowed, (opt_in_mask & required) == required);
            }
        }
    }

    let policy = AntePolicy::enabled_with(vec![WagerEnforcementKind::PlayerNegotiated], 2);
    let mut stakes = BTreeMap::new();
    let _ = stakes.insert(
        0,
        WagerStake::new(
            0,
            vec![OwnedCard::earned_tradable(1, "card:a")],
            vec![],
            true,
        ),
    );
    let _ = stakes.insert(
        1,
        WagerStake::new(
            1,
            vec![OwnedCard::earned_tradable(2, "card:b")],
            vec![],
            false,
        ),
    );
    let proposal = AnteProposal {
        proposal_id: 99,
        enforcement: WagerEnforcement::PlayerNegotiated,
        policy,
        stakes,
        min_wagering_seats: 2,
    };
    let mut floors = BTreeMap::new();
    let _ = floors.insert(0, 1);
    let _ = floors.insert(1, 1);
    let err = AnteEscrow::lock(proposal, &floors).expect_err("non-unanimous must fail closed");
    assert_eq!(err, AnteError::NonUnanimousConsent { seat: 1 });
}
