//! Integration QA for GemCAD optical ascendancy scaling, permanent lapidary
//! design retention on extraction failure, Ante escrow settlement conservation,
//! and unconditional starter-deck protection in `ef-lapidary-extraction`.

use bevy_gemcut_core::{PresetCut, RaytraceConfig};
use ef_lapidary_extraction::{
    AnteEscrowOutcome, AntePolicy, AssetProtectionClass, BPS_SCALE, BenchCutSource, CardProvenance,
    EscrowGuardError, ExtractionRaidOutcome, ForgedVariantCard, IntaglioEscrowError, IntaglioTier,
    IntaglioUnlockKind, LearnedDesignId, LearnedDesignRecord, MAX_NPC_BROKER_FEE_BPS, MaterialTier,
    MineralGrade, MineralSpecies, OpticalMetricsBps, PlayerVault, RaidLossReason,
    RaiderIntaglioLedger, RoughMineralLot, SettlementOperation, WagerConsentRecord,
    assert_operation_allowed_on_assets, can_forfeit_deck_pure, carat_bonus_bps,
    compute_ascendancy_score, compute_npc_escrow_split, evaluate_cut_optics, lock_ante_escrow_pool,
    normalize_for_format, settle_ante_escrow_pool, validate_ante_negotiation_consensus,
    validate_ante_stake_card, verify_permanence_mask,
};

fn fast_raytrace_config() -> RaytraceConfig {
    RaytraceConfig {
        grid_res: 14,
        max_bounces: 10,
        spectral_samples: 5,
        tilt_angles_deg: vec![0.0, 7.5, 15.0],
    }
}

#[test]
fn optical_grade_and_material_scaling_is_monotonic_and_tournament_normalizable() {
    // Exercise the real GemCAD spectral raytracer on Diamond vs Quartz.
    let cfg = fast_raytrace_config();
    let diamond = evaluate_cut_optics(
        &BenchCutSource::Preset(PresetCut::RoundBrilliant),
        MineralSpecies::Diamond,
        Some(&cfg),
    )
    .expect("diamond optics preview");
    let quartz = evaluate_cut_optics(
        &BenchCutSource::Preset(PresetCut::RoundBrilliant),
        MineralSpecies::Quartz,
        Some(&cfg),
    )
    .expect("quartz optics preview");
    assert!(diamond.rays_traced > 0);
    assert!(quartz.rays_traced > 0);
    assert!(diamond.optics_bps.fire_bps > quartz.optics_bps.fire_bps);

    // Material tier monotonicity across identical carat and optics.
    let tiers = [
        MaterialTier::Common,
        MaterialTier::Uncommon,
        MaterialTier::Rare,
        MaterialTier::Mythic,
        MaterialTier::Relic,
    ];
    let mut prev_bps = 0_u16;
    let mut prev_power = i8::MIN;
    let mut prev_toughness = i8::MIN;
    for tier in tiers {
        let score = compute_ascendancy_score(tier, 250, diamond.optics_bps);
        assert!(score.final_bps <= BPS_SCALE);
        assert!(score.final_bps >= prev_bps);
        assert!(score.bonuses.power_bonus >= prev_power);
        assert!(score.bonuses.toughness_bonus >= prev_toughness);
        prev_bps = score.final_bps;
        prev_power = score.bonuses.power_bonus;
        prev_toughness = score.bonuses.toughness_bonus;
    }

    // Carat bonus and optical-quality monotonicity.
    let mut prev_carat_bps = 0_u16;
    for carat_centi in [25_u32, 100, 250, 450, 700] {
        let bonus = carat_bonus_bps(carat_centi);
        assert!(bonus <= BPS_SCALE);
        assert!(bonus >= prev_carat_bps);
        prev_carat_bps = bonus;
    }

    let low_optics = OpticalMetricsBps::from_unit_f64(0.30, 0.25, 0.10, 0.10, 0.45);
    let mid_optics = OpticalMetricsBps::from_unit_f64(0.65, 0.55, 0.35, 0.35, 0.15);
    let high_optics = OpticalMetricsBps::from_unit_f64(0.92, 0.88, 0.72, 0.68, 0.02);
    let s_low = compute_ascendancy_score(MaterialTier::Rare, 200, low_optics);
    let s_mid = compute_ascendancy_score(MaterialTier::Rare, 200, mid_optics);
    let s_high = compute_ascendancy_score(MaterialTier::Rare, 200, high_optics);
    assert!(s_low.final_bps <= s_mid.final_bps);
    assert!(s_mid.final_bps <= s_high.final_bps);
    assert!(s_low.bonuses.power_bonus <= s_high.bonuses.power_bonus);
    assert!(s_low.bonuses.toughness_bonus <= s_high.bonuses.toughness_bonus);
    assert!(s_low.bonuses.ability_slots <= s_high.bonuses.ability_slots);

    // Format normalization zeroes competitive bonuses while preserving cosmetics.
    let card = ForgedVariantCard::new(
        9001,
        "card:gemcad_champion",
        LearnedDesignId(7),
        MineralSpecies::Diamond,
        MaterialTier::Relic,
        450,
        high_optics,
    );
    let live = normalize_for_format(&card, true);
    let normalized = normalize_for_format(&card, false);
    assert!(live.forged_active);
    assert_eq!(live.power_bonus, card.score.bonuses.power_bonus);
    assert!(!normalized.forged_active);
    assert_eq!(normalized.power_bonus, 0);
    assert_eq!(normalized.toughness_bonus, 0);
    assert_eq!(normalized.ability_slots, 0);
    assert_eq!(normalized.shimmer_tier, live.shimmer_tier);
    assert!(normalized.cosmetic_grade_preserved);
    assert_eq!(normalized.grade, live.grade);
}

#[test]
fn learned_designs_and_starter_decks_survive_extraction_failures_and_wipes() {
    let mut vault = PlayerVault::new_with_starter_deck(
        "lapidary-qa",
        1,
        "Starter Anchor Deck",
        vec![
            (10, "starter:anchor_one".to_owned()),
            (11, "starter:anchor_two".to_owned()),
        ],
    );
    let design_id = LearnedDesignId(42);
    assert!(vault.learn_design(LearnedDesignRecord::new(
        design_id,
        "Royal Round Brilliant",
        8,
        MaterialTier::Mythic,
        12,
    )));
    // Re-learning is idempotent and cannot overwrite an existing permanent design.
    assert!(!vault.learn_design(LearnedDesignRecord::new(
        design_id,
        "Attempted Downgrade",
        4,
        MaterialTier::Common,
        1,
    )));
    assert_eq!(
        vault.grimoire().get(design_id).expect("design exists").name,
        "Royal Round Brilliant"
    );

    // Loot 3 rough minerals; safeguard 2 in safe pocket and leave 1 unsecured.
    vault.satchel.loot_to_satchel(RoughMineralLot::new(
        1,
        MineralSpecies::Diamond,
        MineralGrade::Imperial,
        400,
        "prism-mine",
    ));
    vault.satchel.loot_to_satchel(RoughMineralLot::new(
        2,
        MineralSpecies::Tanzanite,
        MineralGrade::Specimen,
        250,
        "prism-mine",
    ));
    vault.satchel.loot_to_satchel(RoughMineralLot::new(
        3,
        MineralSpecies::Quartz,
        MineralGrade::Standard,
        150,
        "prism-mine",
    ));
    vault
        .satchel
        .move_satchel_to_safe_pocket(1)
        .expect("safe pocket slot 1");
    vault
        .satchel
        .move_satchel_to_safe_pocket(2)
        .expect("safe pocket slot 2");

    // Failed extraction/wipe drops only unsecured satchel lots.
    let wipe = vault.handle_raid_wipe(RaidLossReason::RaccoonBetrayal);
    assert_eq!(wipe.dropped_minerals.len(), 1);
    assert_eq!(wipe.dropped_minerals[0].id, 3);
    assert_eq!(wipe.preserved_safe_pocket_count, 2);
    assert_eq!(wipe.preserved_design_count, 1);
    assert_eq!(wipe.preserved_soulbound_card_count, 2);
    assert!(wipe.legal_starter_deck_count >= 1);
    assert!(vault.grimoire().contains(design_id));

    // Intaglio design mask is monotonic and survives failed extractions.
    let mut ledger = RaiderIntaglioLedger::new(300);
    assert_eq!(
        ledger.learn_design(
            4,
            IntaglioUnlockKind::StandardIntaglio,
            IntaglioTier::FrontSignetIntaglio
        ),
        Ok(true)
    );
    assert_eq!(
        ledger.learn_design(
            9,
            IntaglioUnlockKind::ReverseIntaglio,
            IntaglioTier::ReverseCharacterIntaglio
        ),
        Ok(true)
    );
    let mask_before = ledger.unlocked_design_mask;
    ledger.load_backpack(150);
    ledger
        .settle_extraction(ExtractionRaidOutcome::FailedExtraction)
        .expect("failed extraction settles cleanly");
    assert_eq!(ledger.forfeited_backpack_materials, 150);
    assert_eq!(ledger.backpack_materials, 0);
    assert_eq!(ledger.banked_materials, 300);
    assert!(verify_permanence_mask(mask_before, ledger.unlocked_design_mask).is_ok());
    // Lower tier cannot downgrade an unlocked slot.
    assert_eq!(
        ledger.learn_design(
            9,
            IntaglioUnlockKind::ReverseIntaglio,
            IntaglioTier::FrontSignetIntaglio
        ),
        Ok(false)
    );
    assert_eq!(
        ledger.records[&9].tier,
        IntaglioTier::ReverseCharacterIntaglio
    );
}

#[test]
fn ante_escrow_settlement_and_starter_protection_fail_closed() {
    // Ante is strictly disabled by default.
    assert!(!AntePolicy::default().enabled);

    let terms = 0xDEAD_BEEF_1234_5678;
    let sigs = [0xAA_u64, 0xBB, 0xCC];
    let seats = [
        WagerConsentRecord {
            seat_id: 0,
            opted_in: true,
            agreed_terms_hash: terms,
            signature_tag: sigs[0],
        },
        WagerConsentRecord {
            seat_id: 1,
            opted_in: true,
            agreed_terms_hash: terms,
            signature_tag: sigs[1],
        },
        WagerConsentRecord {
            seat_id: 2,
            opted_in: true,
            agreed_terms_hash: terms,
            signature_tag: sigs[2],
        },
    ];
    assert_eq!(
        validate_ante_negotiation_consensus(true, terms, &seats, &sigs),
        Ok(())
    );
    assert_eq!(
        validate_ante_negotiation_consensus(false, terms, &seats, &sigs),
        Err(EscrowGuardError::AnteDisabled)
    );

    let mut non_unanimous = seats;
    non_unanimous[1].opted_in = false;
    assert_eq!(
        validate_ante_negotiation_consensus(true, terms, &non_unanimous, &sigs),
        Err(EscrowGuardError::NonUnanimousConsent { seat_id: 1 })
    );

    // NPC broker split conserves gross pool and enforces fee cap.
    let split = compute_npc_escrow_split(2_501, 750).expect("valid fee split");
    assert_eq!(split.broker_fee + split.winner_payout, split.gross_pool);
    assert_eq!(
        compute_npc_escrow_split(2_501, MAX_NPC_BROKER_FEE_BPS + 1),
        Err(EscrowGuardError::BrokerFeeTooHigh {
            fee_bps: MAX_NPC_BROKER_FEE_BPS + 1,
        })
    );

    // Multi-party escrow conservation across winner, tie, and abort.
    let entries = [(0_u8, 600_u64, 100), (1, 400, 100), (2, 500, 50)];
    let mut win_pool = lock_ante_escrow_pool(&entries).expect("lock winner pool");
    let win = settle_ante_escrow_pool(&mut win_pool, AnteEscrowOutcome::Winner(2))
        .expect("settle winner");
    assert!(win.conserved);
    assert_eq!(win.pre_total_balance, 1_500);
    assert_eq!(win.post_total_balance, 1_500);
    assert_eq!(win.final_balances[..3], [500, 300, 700]);
    assert_eq!(
        settle_ante_escrow_pool(&mut win_pool, AnteEscrowOutcome::TieRefund),
        Err(IntaglioEscrowError::EscrowAlreadySettled)
    );

    let mut tie_pool = lock_ante_escrow_pool(&entries).expect("lock tie pool");
    let tie = settle_ante_escrow_pool(&mut tie_pool, AnteEscrowOutcome::TieRefund)
        .expect("settle tie refund");
    assert!(tie.conserved);
    assert_eq!(tie.final_balances[..3], [600, 400, 500]);

    let mut abort_pool = lock_ante_escrow_pool(&entries).expect("lock abort pool");
    let abort = settle_ante_escrow_pool(&mut abort_pool, AnteEscrowOutcome::AbortRefund)
        .expect("settle abort refund");
    assert!(abort.conserved);
    assert_eq!(abort.final_balances[..3], [600, 400, 500]);

    // Starter decks and learned designs remain unconditionally protected.
    assert_eq!(
        validate_ante_stake_card(99, CardProvenance::SoulboundStarter, 2),
        Err(IntaglioEscrowError::StarterCardProtected { card_id: 99 })
    );
    assert_eq!(
        validate_ante_stake_card(100, CardProvenance::EarnedTradable, 0),
        Err(IntaglioEscrowError::StarterDeckFloorBreached { remaining_decks: 0 })
    );
    assert!(!can_forfeit_deck_pure(true, 5));
    assert!(!can_forfeit_deck_pure(false, 0));
    assert!(can_forfeit_deck_pure(false, 1));

    for op in [
        SettlementOperation::AnteWager,
        SettlementOperation::ExtractionForfeit,
        SettlementOperation::PlayerTransfer,
        SettlementOperation::NpcFeeSeizure,
        SettlementOperation::RaidWipeLoss,
    ] {
        assert!(
            assert_operation_allowed_on_assets(&[AssetProtectionClass::SoulboundStarterCard], op)
                .is_err()
        );
        assert!(
            assert_operation_allowed_on_assets(&[AssetProtectionClass::PermanentLearnedDesign], op)
                .is_err()
        );
    }
}
