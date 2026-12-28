//! End-to-end integration test uniting:
//! 1. Encounter win loot (Diamond, Ruby, Sapphire + Round Brilliant + Master Intaglio Schematic)
//! 2. Safe-pocket protection (Diamond & Ruby safe, Sapphire unsecured)
//! 3. Trashy Raccoon betrayal dropping ONLY unsecured Sapphire to betrayer
//! 4. Safe extraction after loyalists defeat betrayer and boss
//! 5. Real `bevy-gemcut-core` Lapidary Bench Round Brilliant Diamond minting
//! 6. Persistent checksummed `ExtractionVaultProfileV1` JSON roundtrip

use bevy_gemcut_core::{CarvingFinish, IntaglioMode, PresetCut, RaytraceConfig, ReliefArchetype};
use ef_lapidary_extraction::{
    AscendancyGrade, BenchCutSource, BenchMintRequest, IntaglioRequest, IntaglioTier,
    LearnedDesignId, LearnedDesignRecord, MasterIntaglioSchematicId, MasterIntaglioSchematicRecord,
    MaterialTier, MineralGrade, MineralSpecies, PlayerVault, RoughMineralLot,
    mint_forged_card_from_gemcut,
};
use ef_mtg_rules::PlayerId;
use ef_pvpve_betrayal_engine::{
    BetrayalPlan, DEFAULT_AHA_ANNOUNCEMENT_CUE, DEFAULT_BASE_BOSS_HP, DEFAULT_INITIAL_TEAM_VAULT,
    DEFAULT_SEAT_STARTING_GOLD, PvPvERaidSession, RaidPhase, arm_betrayal_plan,
    derive_secret_token, settle_raid, settle_raid_extractions,
    trigger_raccoon_betrayal_with_satchels,
};
use ef_roguelike_pvpve::{
    BetrayalLobbyRule, DEFAULT_EXTRACTION_STASH_TARGET, EncounterLootBundle,
    ExtractionProfileError, ExtractionVaultProfileV1, PvPvEExtractionBag,
};

#[test]
fn e2e_loot_betrayal_extract_gemcut_bench_and_profile_roundtrip() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);
    let seats = vec![p1, p2, p3, p4];
    let session_id = "e2e-pvpve-bench-001".to_owned();

    let mut session = PvPvERaidSession::new(
        session_id.clone(),
        seats.clone(),
        BetrayalLobbyRule::PvPvEBetrayalEnabled {
            extraction_stash_target: DEFAULT_EXTRACTION_STASH_TARGET,
            max_syndicate_size: 2,
        },
        "Vault Warden",
        DEFAULT_BASE_BOSS_HP,
        DEFAULT_SEAT_STARTING_GOLD,
        DEFAULT_INITIAL_TEAM_VAULT,
    )
    .expect("create raid session");
    let _ = session.start_boss_fight().expect("start boss fight");

    let mut bag = PvPvEExtractionBag::new();
    for (idx, &seat) in seats.iter().enumerate() {
        let deck_id = (idx as u64) + 1;
        bag.register_vault(
            seat,
            PlayerVault::new_with_starter_deck(
                format!("player-{}", seat.0),
                deck_id,
                "Astral Starter",
                vec![(deck_id * 1000 + 1, "starter:trailblazer".to_owned())],
            ),
        );
    }

    // Step 1: Win encounter -> loot Diamond + Ruby + Sapphire rough,
    // learn Round Brilliant design and Essex-capable Master Intaglio Schematic.
    let round_brilliant_id = LearnedDesignId(101);
    let master_intaglio_id = MasterIntaglioSchematicId(202);
    let diamond_lot_id = 10_001;
    let ruby_lot_id = 10_002;
    let sapphire_lot_id = 10_003;

    let loot_report = bag
        .award_encounter_loot(
            p1,
            EncounterLootBundle {
                rough_minerals: vec![
                    RoughMineralLot::new(
                        diamond_lot_id,
                        MineralSpecies::Diamond,
                        MineralGrade::Imperial,
                        550,
                        "divergent-sanctum",
                    ),
                    RoughMineralLot::new(
                        ruby_lot_id,
                        MineralSpecies::Corundum,
                        MineralGrade::Specimen,
                        320,
                        "divergent-sanctum",
                    ),
                    RoughMineralLot::new(
                        sapphire_lot_id,
                        MineralSpecies::Corundum,
                        MineralGrade::Fine,
                        210,
                        "divergent-sanctum",
                    ),
                ],
                learned_designs: vec![LearnedDesignRecord::new(
                    round_brilliant_id,
                    "Round Brilliant",
                    8,
                    MaterialTier::Relic,
                    1_000,
                )],
                intaglio_schematics: vec![MasterIntaglioSchematicRecord::new(
                    master_intaglio_id,
                    "Sovereign Essex Dome",
                    "sovereign_dome",
                    AscendancyGrade::Flawless,
                    true,
                    1_001,
                )],
            },
        )
        .expect("award encounter loot");
    assert_eq!(loot_report.looted_mineral_ids.len(), 3);
    assert_eq!(loot_report.newly_learned_designs, vec![round_brilliant_id]);
    assert_eq!(
        loot_report.newly_learned_schematics,
        vec![master_intaglio_id]
    );

    // Step 2: Put Diamond & Ruby in safe pocket (2-slot default cap); leave Sapphire unsecured.
    bag.move_to_safe_pocket(p1, diamond_lot_id)
        .expect("diamond into safe pocket");
    bag.move_to_safe_pocket(p1, ruby_lot_id)
        .expect("ruby into safe pocket");

    // Step 3: Seat 2 triggers Raccoon Betrayal -> drops ONLY Sapphire!
    let token = derive_secret_token(&session_id, p2, 777);
    let plan = BetrayalPlan::new(p2, 50, DEFAULT_AHA_ANNOUNCEMENT_CUE).expect("valid plan");
    arm_betrayal_plan(&mut session, plan, token.clone()).expect("arm betrayal");

    let (betrayal_event, satchel_transfer) =
        trigger_raccoon_betrayal_with_satchels(&mut session, &mut bag, p2, &token)
            .expect("trigger betrayal with satchel drops");
    assert_eq!(betrayal_event.betrayer, p2);
    assert_eq!(betrayal_event.new_phase, RaidPhase::BetrayalRevealed1v3);
    assert_eq!(satchel_transfer.total_unsecured_dropped, 1);
    assert_eq!(satchel_transfer.total_safe_pocket_preserved, 2);
    assert_eq!(satchel_transfer.total_designs_preserved, 1);
    assert_eq!(satchel_transfer.total_schematics_preserved, 1);

    let p1_after_betrayal = bag.vault(p1).expect("p1 vault");
    assert!(p1_after_betrayal.satchel.raid_satchel().is_empty());
    let safe_ids: Vec<u64> = p1_after_betrayal
        .satchel
        .safe_pocket()
        .iter()
        .map(|l| l.id)
        .collect();
    assert_eq!(safe_ids, vec![diamond_lot_id, ruby_lot_id]);
    assert!(p1_after_betrayal.grimoire().contains(round_brilliant_id));
    assert!(
        p1_after_betrayal
            .grimoire()
            .contains_intaglio_schematic(master_intaglio_id)
    );
    assert!(p1_after_betrayal.validate_invariants());

    let p2_after_betrayal = bag.vault(p2).expect("p2 vault");
    let stolen_ids: Vec<u64> = p2_after_betrayal
        .satchel
        .raid_satchel()
        .iter()
        .map(|l| l.id)
        .collect();
    assert_eq!(stolen_ids, vec![sapphire_lot_id]);

    // Step 4: Survivors eliminate betrayer and defeat the boss -> safe extraction!
    let _ = session.attack_seat(p1, p2, 50).expect("ko betrayer");
    let remaining_boss_hp = u32::try_from(session.boss_hp.max(1)).unwrap_or(1);
    let _ = session
        .attack_boss(p3, remaining_boss_hp)
        .expect("slay boss");
    assert_eq!(session.phase, RaidPhase::SurvivorsWin);

    let payout = settle_raid(&session).expect("economy settles");
    assert!(payout.economy_conserved);

    let extractions = settle_raid_extractions(&session, &mut bag).expect("extract survivors");
    assert_eq!(extractions.len(), 3);
    assert!(
        bag.vault(p1)
            .expect("p1 vault")
            .satchel
            .secured_stash()
            .iter()
            .any(|l| l.id == diamond_lot_id)
    );
    // Betrayer did NOT win, so betrayer's satchel was NOT extracted.
    assert!(
        bag.vault(p2)
            .expect("p2 vault")
            .satchel
            .secured_stash()
            .is_empty()
    );

    // Step 5: Forge real `bevy-gemcut-core` Round Brilliant Diamond at Lapidary Bench.
    let p1_vault = bag.vault_mut(p1).expect("p1 vault mut");
    let ray_cfg = RaytraceConfig {
        grid_res: 18,
        max_bounces: 12,
        spectral_samples: 5,
        tilt_angles_deg: vec![0.0, 5.0, 10.0, 15.0],
    };
    let receipt = mint_forged_card_from_gemcut(
        p1_vault,
        &BenchMintRequest {
            base_card_id: "card:astral-sovereign".to_owned(),
            forged_instance_id: 77_001,
            design_id: round_brilliant_id,
            secured_lot_id: diamond_lot_id,
            cut: BenchCutSource::Preset(PresetCut::RoundBrilliant),
            raytrace_config: Some(ray_cfg),
            intaglio: Some(IntaglioRequest {
                mode: IntaglioMode::EssexDomeReverseIntaglio,
                finish: CarvingFinish::GildedEnamel,
                archetype: ReliefArchetype::CrownedSilhouette,
                master_schematic_id: Some(master_intaglio_id),
            }),
        },
    )
    .expect("mint round brilliant diamond");

    assert!(receipt.mineral_consumed);
    assert!(receipt.design_preserved);
    assert!(receipt.optics_bps.fire_bps > 0);
    assert!(receipt.card.score.grade >= AscendancyGrade::Faceted);
    assert_ne!(
        receipt.intaglio_tier,
        IntaglioTier::FrontSignetIntaglio,
        "diamond essex request should not downgrade to front signet when flawless"
    );
    assert!(p1_vault.grimoire().contains(round_brilliant_id));
    assert!(
        p1_vault
            .grimoire()
            .contains_intaglio_schematic(master_intaglio_id)
    );
    assert!(
        p1_vault
            .satchel
            .secured_stash()
            .iter()
            .any(|l| l.id == ruby_lot_id),
        "unconsumed ruby stays in secured stash"
    );
    assert!(p1_vault.forged_cards().contains_key(&77_001));

    // Step 6: Persistent JSON roundtrip preserves vault cleanly and rejects tampering.
    let profile = bag.snapshot_profile(p1, 1).expect("snapshot profile");
    let json = profile.to_json().expect("encode json");
    let reloaded = ExtractionVaultProfileV1::from_json(&json).expect("decode json");
    assert_eq!(reloaded, profile);
    assert!(reloaded.vault.forged_cards().contains_key(&77_001));
    assert!(reloaded.vault.grimoire().contains(round_brilliant_id));
    assert!(
        reloaded
            .vault
            .grimoire()
            .contains_intaglio_schematic(master_intaglio_id)
    );
    assert!(reloaded.vault.validate_invariants());

    let tampered = json.replace("\"revision\":1", "\"revision\":2");
    assert!(matches!(
        ExtractionVaultProfileV1::from_json(&tampered),
        Err(ExtractionProfileError::ChecksumMismatch { .. })
    ));

    println!(
        "E2E_DIAMOND score_bps={} grade={:?} intaglio_tier={:?} iso={} cos={} fire={} scint={} win={}",
        receipt.card.score.final_bps,
        receipt.card.score.grade,
        receipt.intaglio_tier,
        receipt.optics_bps.iso_bps,
        receipt.optics_bps.cos_bps,
        receipt.optics_bps.fire_bps,
        receipt.optics_bps.scintillation_bps,
        receipt.optics_bps.windowing_penalty_bps,
    );
}
