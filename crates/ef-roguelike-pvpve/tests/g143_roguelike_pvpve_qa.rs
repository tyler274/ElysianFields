#![forbid(unsafe_code)]
//! G143.53 QA suite for `ef-roguelike-pvpve`: betrayal window FSM, exact timer and
//! loot-split conservation, starter-deck and learned-design immunity, checksummed
//! extraction vault profiles, and fog-of-war seat redaction.

use ef_lapidary_extraction::{
    AscendancyGrade, LearnedDesignId, LearnedDesignRecord, MasterIntaglioSchematicId,
    MasterIntaglioSchematicRecord, MaterialTier, MineralGrade, MineralSpecies, PlayerVault,
    RaidLossReason, RoughMineralLot,
};
use ef_mtg_rules::PlayerId;
use ef_roguelike_pvpve::{
    BetrayalExtractionState, BetrayalLobbyRule, BetrayalMode, BetrayalWindowError,
    BetrayalWindowPhase, EncounterLootBundle, ExtractionProfileError, ExtractionVaultProfileV1,
    MAX_EXTRACTION_TIMER_SECS, MIN_EXTRACTION_TIMER_SECS, PvPvEError, PvPvEExtractionBag,
    PvPvERaidState, RAID_SEAT_COUNT, RaccoonAction, RaidSafetyError, RaidSeatOutcome,
    RaidSeatVaultState, RedactedAllegianceView, clamp_extraction_timer_secs, redact_pvpve_for_seat,
    settle_four_seat_raid, settle_raider_with_starter_immunity, split_loot_exact_conserved,
    tick_extraction_timer_pure,
};

#[test]
fn betrayal_extraction_fsm_timer_and_loot_split_conserve_exact_totals() {
    assert_eq!(clamp_extraction_timer_secs(0), MIN_EXTRACTION_TIMER_SECS);
    assert_eq!(
        clamp_extraction_timer_secs(u32::MAX),
        MAX_EXTRACTION_TIMER_SECS
    );

    let mut fsm = BetrayalExtractionState::new(10);
    assert_eq!(fsm.total_timer_secs, MIN_EXTRACTION_TIMER_SECS);
    assert!(fsm.is_timer_conserved());
    assert!(matches!(
        fsm.declare_betrayal(0),
        Err(BetrayalWindowError::InvalidPhase {
            phase: BetrayalWindowPhase::LockedCoOp
        })
    ));
    assert!(matches!(
        fsm.start_extraction(),
        Err(BetrayalWindowError::InvalidPhase {
            phase: BetrayalWindowPhase::LockedCoOp
        })
    ));

    fsm.open_betrayal_window().expect("open");
    assert_eq!(
        fsm.declare_betrayal(RAID_SEAT_COUNT as u8),
        Err(BetrayalWindowError::SeatOutOfBounds { seat: 4 })
    );
    fsm.declare_betrayal(1).expect("seat 1 defects");
    assert_eq!(
        fsm.declare_betrayal(1),
        Err(BetrayalWindowError::AlreadyBetrayed { seat: 1 })
    );
    let d_before = fsm.digest_u64();
    fsm.start_extraction().expect("start extraction");
    assert_ne!(fsm.digest_u64(), d_before);

    // Partial + overshoot ticks preserve exact remaining + elapsed conservation.
    fsm.tick_extraction(7).expect("tick 7s");
    assert!(fsm.is_timer_conserved());
    assert_eq!(fsm.phase, BetrayalWindowPhase::ExtractionActive);
    let (rem, el) = tick_extraction_timer_pure(fsm.remaining_secs, fsm.elapsed_secs, u32::MAX);
    assert_eq!(rem, 0);
    assert_eq!(el, fsm.total_timer_secs);
    fsm.tick_extraction(u32::MAX).expect("overshoot resolves");
    assert_eq!(fsm.phase, BetrayalWindowPhase::Resolved);
    assert!(fsm.is_timer_conserved());

    // Exact loot-split conservation across odd primes and u64::MAX.
    assert_eq!(
        split_loot_exact_conserved(100, [0, 0, 0, 0]),
        Err(BetrayalWindowError::ZeroTotalWeights)
    );
    for &(total, weights) in &[
        (1_000_003u64, [1u32, 3, 5, 7]),
        (u64::MAX, [17u32, 19, 23, 29]),
        (5u64, [0u32, 2, 0, 3]),
    ] {
        let shares = split_loot_exact_conserved(total, weights).expect("exact split");
        let sum = shares[0] + shares[1] + shares[2] + shares[3];
        assert_eq!(sum, total);
        for i in 0..RAID_SEAT_COUNT {
            if weights[i] == 0 {
                assert_eq!(shares[i], 0);
            }
        }
    }
}

#[test]
fn four_seat_raid_settlement_and_vault_wipe_preserve_starters_and_designs() {
    let base_seats = [
        RaidSeatVaultState {
            seat_index: 0,
            starter_decks_count: 4,
            learned_design_mask: 0b1011,
            banked_materials: 200,
            pending_raid_materials: 75,
            forfeited_raid_materials: 10,
        },
        RaidSeatVaultState::new(1, 4)
            .with_learned_design(5)
            .with_learned_design(64), // out-of-range ignored safely
        RaidSeatVaultState {
            seat_index: 2,
            starter_decks_count: 3,
            learned_design_mask: 0b100,
            banked_materials: 50,
            pending_raid_materials: 40,
            forfeited_raid_materials: 0,
        },
        RaidSeatVaultState {
            seat_index: 3,
            starter_decks_count: 5,
            learned_design_mask: 0b1,
            banked_materials: 90,
            pending_raid_materials: 60,
            forfeited_raid_materials: 0,
        },
    ];
    assert_eq!(base_seats[1].learned_design_count(), 1);
    assert!(matches!(
        base_seats[1].try_with_learned_design(64),
        Err(RaidSafetyError::DesignSlotOutOfRange { slot: 64 })
    ));

    let outcomes = [
        RaidSeatOutcome::Extracted,
        RaidSeatOutcome::Eliminated,
        RaidSeatOutcome::Betrayed,
        RaidSeatOutcome::Extracted,
    ];
    let r_a = settle_four_seat_raid(base_seats, outcomes).expect("settle a");
    let r_b = settle_four_seat_raid(base_seats, outcomes).expect("settle b");
    assert_eq!(r_a.settlement_digest_hex, r_b.settlement_digest_hex);
    assert_eq!(r_a.starters_lost, 0);
    assert_eq!(r_a.learned_designs_lost, 0);
    assert_eq!(r_a.total_materials_banked, 135);
    assert_eq!(r_a.total_materials_forfeited, 40);
    for (before, (after, &out)) in base_seats.iter().zip(r_a.seats.iter().zip(outcomes.iter())) {
        let (check, immune) = settle_raider_with_starter_immunity(*before, out);
        assert!(immune);
        assert_eq!(*after, check);
    }

    // Duplicate & out-of-range seat indices fail closed.
    let mut dup_seats = base_seats;
    dup_seats[1].seat_index = 0;
    assert_eq!(
        settle_four_seat_raid(dup_seats, outcomes),
        Err(RaidSafetyError::DuplicateSeatIndex { seat_index: 0 })
    );
    let mut oob_seats = base_seats;
    oob_seats[3].seat_index = 4;
    assert_eq!(
        settle_four_seat_raid(oob_seats, outcomes),
        Err(RaidSafetyError::SeatIndexOutOfRange { seat_index: 4 })
    );

    // Vault betrayal wipe drops ONLY unsecured raid_satchel lots while keeping safe pocket,
    // learned designs, and schematics untouched; profile JSON verifies checksum & rejects tamper.
    let mut bag = PvPvEExtractionBag::new();
    let victim = PlayerId(0);
    let betrayer = PlayerId(1);
    let make_vault = |owner: &str, deck_id: u64| {
        PlayerVault::new_with_starter_deck(
            owner,
            deck_id,
            "Starter",
            vec![(deck_id * 100 + 1, "starter:basic".to_owned())],
        )
    };
    let design_id = LearnedDesignId(1);
    let schematic_id = MasterIntaglioSchematicId(7);
    bag.register_vault(victim, make_vault("stelle", 1));
    bag.register_vault(betrayer, make_vault("sampo", 2));
    bag.award_encounter_loot(
        victim,
        EncounterLootBundle {
            rough_minerals: vec![
                RoughMineralLot::new(
                    101,
                    MineralSpecies::Corundum,
                    MineralGrade::Fine,
                    20,
                    "vault",
                ),
                RoughMineralLot::new(
                    102,
                    MineralSpecies::Diamond,
                    MineralGrade::Imperial,
                    50,
                    "vault",
                ),
            ],
            learned_designs: vec![LearnedDesignRecord::new(
                design_id,
                "Radiant Cut",
                8,
                MaterialTier::Relic,
                10,
            )],
            intaglio_schematics: vec![MasterIntaglioSchematicRecord::new(
                schematic_id,
                "Astral Seal",
                "astral",
                AscendancyGrade::Flawless,
                true,
                11,
            )],
        },
    )
    .expect("award loot");
    bag.move_to_safe_pocket(victim, 102)
        .expect("protect lot 102");

    let drop = bag
        .resolve_raid_wipe(victim, RaidLossReason::RaccoonBetrayal, Some(betrayer))
        .expect("resolve wipe");
    assert_eq!(drop.transferred_to_betrayer.len(), 1);
    assert_eq!(drop.transferred_to_betrayer[0].id, 101);
    let victim_vault = bag.vault(victim).expect("victim vault");
    assert_eq!(victim_vault.satchel.safe_pocket().len(), 1);
    assert_eq!(victim_vault.satchel.safe_pocket()[0].id, 102);
    assert!(victim_vault.grimoire().contains(design_id));
    assert!(
        victim_vault
            .grimoire()
            .contains_intaglio_schematic(schematic_id)
    );
    assert!(victim_vault.validate_invariants());

    let profile = bag.snapshot_profile(victim, 1).expect("snapshot");
    let json = profile.to_json().expect("to json");
    assert!(ExtractionVaultProfileV1::from_json(&json).is_ok());

    let mut tampered = profile.clone();
    tampered.revision = 99;
    assert!(matches!(
        tampered.verify(),
        Err(ExtractionProfileError::ChecksumMismatch { .. })
    ));
    let mut bad_schema = profile;
    bad_schema.schema_version = 999;
    assert!(matches!(
        bad_schema.verify(),
        Err(ExtractionProfileError::UnsupportedSchema { found: 999 })
    ));
    assert!(ExtractionVaultProfileV1::new("  ", 1, make_vault("x", 99)).is_err());
    assert!(ExtractionVaultProfileV1::new("bad\0id", 1, make_vault("x", 99)).is_err());
}

#[test]
fn pvpve_state_machine_redaction_curio_guards_and_single_extraction() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut coop = PvPvERaidState::new(BetrayalLobbyRule::PureCoOpOnly, [p0, p1, p2], 100, 80);
    assert_eq!(
        coop.apply_action(p0, RaccoonAction::EnterCovertRaccoon),
        Err(PvPvEError::BetrayalDisabled)
    );

    let mut raid = PvPvERaidState::new(
        BetrayalLobbyRule::PvPvEBetrayalEnabled {
            extraction_stash_target: 40,
            max_syndicate_size: 2,
        },
        [p0, p1, p2],
        100,
        80,
    );
    raid.apply_action(p0, RaccoonAction::EnterCovertRaccoon)
        .expect("p0 covert");
    raid.apply_action(p0, RaccoonAction::SkimSharedLoot { amount: 50 })
        .expect("skim 50");
    assert_eq!(raid.shared_loot_gold, 50);

    // Fog-of-war hides covert status, exact suspicion, and stolen gold from other seats.
    let view_other = redact_pvpve_for_seat(&raid, p1);
    assert!(matches!(
        view_other.seats.get(&p0),
        Some(RedactedAllegianceView::LoyalistOrUnproven { .. })
    ));
    let view_self = redact_pvpve_for_seat(&raid, p0);
    assert!(matches!(
        view_self.seats.get(&p0),
        Some(RedactedAllegianceView::SelfCovertRaccoon {
            stolen_gold: 50,
            ..
        })
    ));

    // Reject empty and control-character curio IDs.
    assert!(matches!(
        raid.apply_action(
            p0,
            RaccoonAction::SlipNegativeCurio {
                victim: p1,
                curio_id: "   ".to_owned(),
            }
        ),
        Err(PvPvEError::InvalidTransition { .. })
    ));
    assert!(matches!(
        raid.apply_action(
            p0,
            RaccoonAction::SlipNegativeCurio {
                victim: p1,
                curio_id: "bad\ncurio".to_owned(),
            }
        ),
        Err(PvPvEError::InvalidTransition { .. })
    ));

    // Valid curio only leaks to the victim's redacted view.
    raid.apply_action(
        p0,
        RaccoonAction::SlipNegativeCurio {
            victim: p1,
            curio_id: "rusted-trash-lid".to_owned(),
        },
    )
    .expect("slip curio");
    assert_eq!(
        redact_pvpve_for_seat(&raid, p1).own_planted_curios,
        vec!["rusted-trash-lid".to_owned()]
    );
    assert!(
        redact_pvpve_for_seat(&raid, p2)
            .own_planted_curios
            .is_empty()
    );

    // Loyalists/covert cannot PvP-target each other until overt betrayal.
    assert!(!raid.can_target_pvp(p0, p1));
    raid.apply_action(
        p0,
        RaccoonAction::TriggerOvertBetrayal {
            mode: BetrayalMode::SoloHeist,
        },
    )
    .expect("go overt");
    assert!(raid.can_target_pvp(p0, p1));
    assert!(raid.can_target_pvp(p1, p0));

    // First extraction succeeds; second attempt fails closed.
    raid.apply_action(p0, RaccoonAction::AttemptDumpsterExtraction)
        .expect("extract");
    assert!(matches!(
        raid.apply_action(p0, RaccoonAction::AttemptDumpsterExtraction),
        Err(PvPvEError::InvalidTransition { .. })
    ));
}
