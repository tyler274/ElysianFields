use std::collections::BTreeMap;

use ef_lapidary_extraction::{
    AnteError, AnteEscrow, AntePolicy, AnteProposal, AscendancyGrade, BPS_SCALE, CardProvenance,
    EscrowState, ForgeError, ForgedVariantCard, LearnedDesignId, LearnedDesignRecord, MaterialTier,
    MineralGrade, MineralSpecies, OpticalMetricsBps, OwnedCard, PlayerVault, RaidLossReason,
    RoughMineralLot, SatchelError, SettlementReason, WagerEnforcement, WagerEnforcementKind,
    WagerStake, carat_bonus_bps, compute_ascendancy_score, normalize_for_format,
};

fn demo_vault(owner: &str, deck_id: u64, base_id: u64) -> PlayerVault {
    PlayerVault::new_with_starter_deck(
        owner,
        deck_id,
        format!("{owner} Starter"),
        vec![
            (base_id, "card:anchor_one".to_string()),
            (base_id + 1, "card:anchor_two".to_string()),
        ],
    )
}

#[test]
fn full_battle_extraction_betrayal_and_lapidary_forge_loop() {
    let mut vault = demo_vault("trailblazer", 1, 100);
    let design_id = LearnedDesignId(42);
    assert!(vault.learn_design(LearnedDesignRecord::new(
        design_id,
        "Standard Round Brilliant",
        8,
        MaterialTier::Mythic,
        12,
    )));
    // Re-learning the same design is idempotent and does not erase or overwrite.
    assert!(!vault.learn_design(LearnedDesignRecord::new(
        design_id,
        "Attempted Overwrite",
        4,
        MaterialTier::Common,
        99,
    )));
    assert_eq!(
        vault.grimoire().get(design_id).expect("design exists").name,
        "Standard Round Brilliant"
    );

    // Loot 3 rough minerals during a PvPvE raid; protect 2 in the safe pocket.
    vault.satchel.loot_to_satchel(RoughMineralLot::new(
        10,
        MineralSpecies::Diamond,
        MineralGrade::Imperial,
        350,
        "astral_quarry",
    ));
    vault.satchel.loot_to_satchel(RoughMineralLot::new(
        11,
        MineralSpecies::Tanzanite,
        MineralGrade::Specimen,
        210,
        "astral_quarry",
    ));
    vault.satchel.loot_to_satchel(RoughMineralLot::new(
        12,
        MineralSpecies::Quartz,
        MineralGrade::Standard,
        150,
        "astral_quarry",
    ));

    vault
        .satchel
        .move_satchel_to_safe_pocket(10)
        .expect("slot 1");
    vault
        .satchel
        .move_satchel_to_safe_pocket(11)
        .expect("slot 2");
    assert_eq!(
        vault.satchel.move_satchel_to_safe_pocket(12),
        Err(SatchelError::SafePocketFull { capacity: 2 })
    );

    // Unsecured minerals cannot be forged before extraction.
    let diamond_optics = OpticalMetricsBps::from_unit_f64(0.8850, 0.6828, 0.1462, 0.1813, 0.0783);
    assert!(matches!(
        vault.forge_from_secured_mineral("card:solar_blade", 500, design_id, 10, diamond_optics),
        Err(ForgeError::MineralUnavailable(_))
    ));

    // Raccoon betrayal drops ONLY the unsecured quartz (lot 12).
    let wipe = vault.handle_raid_wipe(RaidLossReason::RaccoonBetrayal);
    assert_eq!(wipe.dropped_minerals.len(), 1);
    assert_eq!(wipe.dropped_minerals[0].id, 12);
    assert_eq!(wipe.preserved_safe_pocket_count, 2);
    assert_eq!(wipe.preserved_design_count, 1);
    assert_eq!(wipe.preserved_soulbound_card_count, 2);
    assert!(wipe.legal_starter_deck_count >= 1);

    // Extract surviving safe-pocket lots to secured stash.
    let extracted = vault.satchel.extract();
    assert_eq!(extracted.len(), 2);
    assert_eq!(vault.satchel.secured_stash().len(), 2);
    assert!(vault.satchel.safe_pocket().is_empty());
    assert!(vault.satchel.raid_satchel().is_empty());

    // Forge the extracted diamond using the permanent design.
    let forged = vault
        .forge_from_secured_mineral("card:solar_blade", 500, design_id, 10, diamond_optics)
        .expect("forging succeeds with secured mineral + learned design");
    assert_eq!(forged.provenance, CardProvenance::ForgedVariant);
    assert_eq!(vault.satchel.secured_stash().len(), 1);
    // Learned design remains intact for unlimited reuse.
    assert!(vault.grimoire().contains(design_id));

    let forged_second = vault
        .forge_from_secured_mineral(
            "card:astral_lens",
            501,
            design_id,
            11,
            OpticalMetricsBps::new(9_000, 8_800, 8_200, 8_400, 200),
        )
        .expect("same learned design reused for second mineral");
    assert_eq!(forged_second.design_id, design_id);
    assert!(forged_second.score.final_bps > forged.score.final_bps);
    assert!(vault.satchel.secured_stash().is_empty());
}

#[test]
fn optical_ascendancy_grades_and_format_normalization() {
    assert_eq!(carat_bonus_bps(0), 0);
    assert_eq!(carat_bonus_bps(100), 3_000);
    assert_eq!(carat_bonus_bps(300), 7_000);
    assert_eq!(carat_bonus_bps(600), 10_000);
    assert_eq!(carat_bonus_bps(2_500), 10_000);

    // Extreme values cover Raw through Flawless cleanly.
    let raw = compute_ascendancy_score(
        MaterialTier::Common,
        10,
        OpticalMetricsBps::new(500, 500, 0, 0, 9_000),
    );
    assert_eq!(raw.grade, AscendancyGrade::Raw);
    assert_eq!(raw.final_bps, 0);

    let flawless = compute_ascendancy_score(
        MaterialTier::Relic,
        650,
        OpticalMetricsBps::new(9_900, 9_800, 9_500, 9_600, 0),
    );
    assert_eq!(flawless.grade, AscendancyGrade::Flawless);
    assert!(flawless.final_bps <= BPS_SCALE);
    assert_eq!(flawless.bonuses.ability_slots, 2);

    let card = ForgedVariantCard::new(
        700,
        "card:prism_warden",
        LearnedDesignId(1),
        MineralSpecies::Diamond,
        MaterialTier::Relic,
        650,
        OpticalMetricsBps::new(9_900, 9_800, 9_500, 9_600, 0),
    );

    let forged_view = normalize_for_format(&card, true);
    assert!(forged_view.forged_active);
    assert_eq!(forged_view.power_bonus, 2);
    assert_eq!(forged_view.toughness_bonus, 2);
    assert_eq!(forged_view.ability_slots, 2);
    assert_eq!(forged_view.shimmer_tier, 5);

    let tournament_view = normalize_for_format(&card, false);
    assert!(!tournament_view.forged_active);
    assert_eq!(tournament_view.power_bonus, 0);
    assert_eq!(tournament_view.toughness_bonus, 0);
    assert_eq!(tournament_view.ability_slots, 0);
    assert!(tournament_view.cosmetic_grade_preserved);
    assert_eq!(tournament_view.shimmer_tier, 5);
    assert_eq!(tournament_view.grade, AscendancyGrade::Flawless);

    // Untrusted JSON with out-of-range BPS values is still clamped defensively.
    let untrusted: OpticalMetricsBps = serde_json::from_str(
        r#"{"iso_bps":65000,"cos_bps":60000,"fire_bps":50000,"scintillation_bps":50000,"windowing_penalty_bps":0}"#,
    )
    .expect("deserialize untrusted metrics");
    let clamped_score = compute_ascendancy_score(MaterialTier::Relic, 900, untrusted);
    assert_eq!(clamped_score.final_bps, BPS_SCALE);
}

#[test]
fn ante_defaults_disabled_and_enforces_all_modes_atomically() {
    let default_policy = AntePolicy::default();
    assert!(!default_policy.enabled);
    assert!(!default_policy.allows(WagerEnforcementKind::PlayerNegotiated));

    let mut stakes = BTreeMap::new();
    let _ = stakes.insert(
        0,
        WagerStake::new(
            0,
            vec![OwnedCard::earned_tradable(10, "card:a")],
            vec![RoughMineralLot::new(
                1,
                MineralSpecies::Garnet,
                MineralGrade::Fine,
                180,
                "mine",
            )],
            true,
        ),
    );
    let _ = stakes.insert(
        1,
        WagerStake::new(
            1,
            vec![OwnedCard::earned_tradable(11, "card:b")],
            vec![],
            true,
        ),
    );

    let mut floors = BTreeMap::new();
    let _ = floors.insert(0, 1);
    let _ = floors.insert(1, 1);

    // Disabled policy rejects lock.
    let disabled_prop = AnteProposal {
        proposal_id: 1,
        enforcement: WagerEnforcement::PlayerNegotiated,
        policy: default_policy,
        stakes: stakes.clone(),
        min_wagering_seats: 2,
    };
    assert_eq!(
        AnteEscrow::lock(disabled_prop, &floors),
        Err(AnteError::AnteDisabled)
    );

    // NPC-enforced broker wager locks and settles atomically once.
    let npc_policy = AntePolicy::enabled_with(vec![WagerEnforcementKind::NpcEnforced], 1);
    let npc_prop = AnteProposal {
        proposal_id: 2,
        enforcement: WagerEnforcement::NpcEnforced {
            broker_id: "ipc_factor_07".to_string(),
            fee_bps: 250,
        },
        policy: npc_policy,
        stakes: stakes.clone(),
        min_wagering_seats: 2,
    };
    let mut escrow = AnteEscrow::lock(npc_prop, &floors).expect("valid npc escrow");
    assert_eq!(escrow.state(), EscrowState::Locked);

    let ledger = escrow
        .settle_to_winner(1)
        .expect("atomic winner settlement");
    assert_eq!(escrow.state(), EscrowState::Settled);
    assert_eq!(ledger.broker_fee_bps, 250);
    assert_eq!(ledger.reason, SettlementReason::WinnerClaimed { winner: 1 });
    assert_eq!(ledger.total_cards_transferred, 1);
    assert_eq!(ledger.total_minerals_transferred, 1);
    assert_eq!(ledger.transfers[0].from_seat, 0);
    assert_eq!(ledger.transfers[0].to_seat, Some(1));

    // Double settlement fails closed.
    assert_eq!(
        escrow.settle_to_winner(0),
        Err(AnteError::AlreadySettled { proposal_id: 2 })
    );

    // Environmental toll works with a single opted-in seat.
    let mut env_stakes = BTreeMap::new();
    let _ = env_stakes.insert(
        0,
        WagerStake::new(
            0,
            vec![],
            vec![RoughMineralLot::new(
                9,
                MineralSpecies::Sphene,
                MineralGrade::Fine,
                90,
                "rift",
            )],
            true,
        ),
    );
    let env_prop = AnteProposal {
        proposal_id: 3,
        enforcement: WagerEnforcement::EnvironmentalEnforced {
            hazard_id: "stellaron_rift".to_string(),
            toll_label: "Anomaly Passage Toll".to_string(),
        },
        policy: AntePolicy::enabled_with(vec![WagerEnforcementKind::EnvironmentalEnforced], 1),
        stakes: env_stakes,
        min_wagering_seats: 1,
    };
    let mut env_escrow = AnteEscrow::lock(env_prop, &floors).expect("valid env toll");
    let env_ledger = env_escrow
        .settle_environmental_toll()
        .expect("env toll settles");
    assert_eq!(env_ledger.total_minerals_transferred, 1);
    assert_eq!(env_ledger.transfers[0].to_seat, None);
    assert_eq!(
        env_ledger.reason,
        SettlementReason::EnvironmentalTollCollected {
            hazard_id: "stellaron_rift".to_string()
        }
    );
}

#[test]
fn ante_rejects_soulbound_floor_breach_and_duplicates() {
    let policy = AntePolicy::enabled_with(vec![WagerEnforcementKind::PlayerNegotiated], 2);
    let mut floors = BTreeMap::new();
    let _ = floors.insert(0, 1);
    let _ = floors.insert(1, 1);

    // Soulbound card rejected.
    let mut soulbound_stakes = BTreeMap::new();
    let _ = soulbound_stakes.insert(
        0,
        WagerStake::new(
            0,
            vec![OwnedCard::soulbound_starter(50, "card:starter", 1)],
            vec![],
            true,
        ),
    );
    let _ = soulbound_stakes.insert(
        1,
        WagerStake::new(
            1,
            vec![OwnedCard::earned_tradable(51, "card:fair")],
            vec![],
            true,
        ),
    );
    let prop = AnteProposal {
        proposal_id: 10,
        enforcement: WagerEnforcement::PlayerNegotiated,
        policy: policy.clone(),
        stakes: soulbound_stakes,
        min_wagering_seats: 2,
    };
    assert_eq!(
        AnteEscrow::lock(prop, &floors),
        Err(AnteError::SoulboundCardRejected {
            seat: 0,
            card_instance_id: 50,
        })
    );

    // Collection floor breach rejected.
    let mut bad_floors = BTreeMap::new();
    let _ = bad_floors.insert(0, 0);
    let _ = bad_floors.insert(1, 1);
    let mut valid_stakes = BTreeMap::new();
    let _ = valid_stakes.insert(
        0,
        WagerStake::new(
            0,
            vec![OwnedCard::earned_tradable(60, "card:a")],
            vec![],
            true,
        ),
    );
    let _ = valid_stakes.insert(
        1,
        WagerStake::new(
            1,
            vec![OwnedCard::earned_tradable(61, "card:b")],
            vec![],
            true,
        ),
    );
    let prop_floor = AnteProposal {
        proposal_id: 11,
        enforcement: WagerEnforcement::PlayerNegotiated,
        policy: policy.clone(),
        stakes: valid_stakes,
        min_wagering_seats: 2,
    };
    assert_eq!(
        AnteEscrow::lock(prop_floor, &bad_floors),
        Err(AnteError::CollectionFloorViolation { seat: 0 })
    );

    // Duplicate card instance across seats rejected.
    let mut dup_stakes = BTreeMap::new();
    let _ = dup_stakes.insert(
        0,
        WagerStake::new(
            0,
            vec![OwnedCard::earned_tradable(88, "card:dup")],
            vec![],
            true,
        ),
    );
    let _ = dup_stakes.insert(
        1,
        WagerStake::new(
            1,
            vec![OwnedCard::earned_tradable(88, "card:dup")],
            vec![],
            true,
        ),
    );
    let prop_dup = AnteProposal {
        proposal_id: 12,
        enforcement: WagerEnforcement::PlayerNegotiated,
        policy,
        stakes: dup_stakes,
        min_wagering_seats: 2,
    };
    assert_eq!(
        AnteEscrow::lock(prop_dup, &floors),
        Err(AnteError::DuplicateCardInstance {
            card_instance_id: 88
        })
    );
}
