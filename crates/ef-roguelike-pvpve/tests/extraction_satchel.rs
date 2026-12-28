//! Tests for PvPvE extraction satchels, safe-pocket protection, betrayal drops,
//! and checksummed `ExtractionVaultProfileV1` JSON persistence.

use ef_lapidary_extraction::{
    AscendancyGrade, LearnedDesignId, LearnedDesignRecord, MasterIntaglioSchematicId,
    MasterIntaglioSchematicRecord, MaterialTier, MineralGrade, MineralSpecies, PlayerVault,
    RaidLossReason, RoughMineralLot,
};
use ef_mtg_rules::PlayerId;
use ef_roguelike_pvpve::{
    EXTRACTION_PROFILE_SCHEMA_V1, EncounterLootBundle, ExtractionProfileError,
    ExtractionVaultProfileV1, PvPvEExtractionBag,
};

fn make_vault(owner: &str, deck_id: u64) -> PlayerVault {
    PlayerVault::new_with_starter_deck(
        owner,
        deck_id,
        "Starter",
        vec![(deck_id * 100 + 1, "starter:basic".to_owned())],
    )
}

#[test]
fn encounter_loot_safe_pocket_betrayal_drop_and_extraction_work_cleanly() {
    let loyalist = PlayerId(1);
    let betrayer = PlayerId(2);
    let mut bag = PvPvEExtractionBag::new();
    bag.register_vault(loyalist, make_vault("loyalist", 1));
    bag.register_vault(betrayer, make_vault("betrayer", 2));

    let design_id = LearnedDesignId(11);
    let schematic_id = MasterIntaglioSchematicId(22);
    let loot = bag
        .award_encounter_loot(
            loyalist,
            EncounterLootBundle {
                rough_minerals: vec![
                    RoughMineralLot::new(
                        1,
                        MineralSpecies::Diamond,
                        MineralGrade::Imperial,
                        500,
                        "vault",
                    ),
                    RoughMineralLot::new(
                        2,
                        MineralSpecies::Corundum,
                        MineralGrade::Specimen,
                        300,
                        "vault",
                    ),
                    RoughMineralLot::new(
                        3,
                        MineralSpecies::Quartz,
                        MineralGrade::Standard,
                        150,
                        "vault",
                    ),
                ],
                learned_designs: vec![LearnedDesignRecord::new(
                    design_id,
                    "Round Brilliant",
                    8,
                    MaterialTier::Relic,
                    10,
                )],
                intaglio_schematics: vec![MasterIntaglioSchematicRecord::new(
                    schematic_id,
                    "Starborn Relief",
                    "starborn",
                    AscendancyGrade::Flawless,
                    true,
                    11,
                )],
            },
        )
        .expect("award loot");
    assert_eq!(loot.looted_mineral_ids, vec![1, 2, 3]);
    assert_eq!(loot.newly_learned_designs, vec![design_id]);
    assert_eq!(loot.newly_learned_schematics, vec![schematic_id]);

    bag.move_to_safe_pocket(loyalist, 1)
        .expect("pocket diamond");
    bag.move_to_safe_pocket(loyalist, 2).expect("pocket ruby");

    let drop = bag
        .resolve_raid_wipe(loyalist, RaidLossReason::RaccoonBetrayal, Some(betrayer))
        .expect("resolve betrayal wipe");
    assert_eq!(drop.transferred_to_betrayer.len(), 1);
    assert_eq!(drop.transferred_to_betrayer[0].id, 3);
    assert!(drop.dropped_to_pool.is_empty());

    let lv = bag.vault(loyalist).expect("loyalist vault");
    assert_eq!(lv.satchel.raid_satchel().len(), 0);
    assert_eq!(lv.satchel.safe_pocket().len(), 2);
    assert!(lv.grimoire().contains(design_id));
    assert!(lv.grimoire().contains_intaglio_schematic(schematic_id));
    assert!(lv.validate_invariants());

    let bv = bag.vault(betrayer).expect("betrayer vault");
    assert_eq!(bv.satchel.raid_satchel().len(), 1);
    assert_eq!(bv.satchel.raid_satchel()[0].id, 3);

    let extracted = bag.extract_safely(loyalist).expect("extract safe pocket");
    assert_eq!(extracted.extracted_minerals.len(), 2);
    assert_eq!(extracted.secured_stash_len, 2);
}

#[test]
fn wipe_without_betrayer_deposits_unsecured_lots_to_open_pool() {
    let solo = PlayerId(1);
    let mut bag = PvPvEExtractionBag::new();
    bag.register_vault(solo, make_vault("solo", 10));
    let _ = bag
        .award_encounter_loot(
            solo,
            EncounterLootBundle {
                rough_minerals: vec![RoughMineralLot::new(
                    99,
                    MineralSpecies::Emerald,
                    MineralGrade::Fine,
                    220,
                    "ruins",
                )],
                learned_designs: Vec::new(),
                intaglio_schematics: Vec::new(),
            },
        )
        .expect("loot emerald");

    let drop = bag
        .resolve_raid_wipe(solo, RaidLossReason::Defeat, None)
        .expect("wipe to pool");
    assert!(drop.transferred_to_betrayer.is_empty());
    assert_eq!(drop.dropped_to_pool.len(), 1);
    assert_eq!(bag.dropped_loot_pool().len(), 1);
    assert_eq!(bag.dropped_loot_pool()[0].id, 99);
}

#[test]
fn extraction_vault_profile_json_roundtrip_and_tamper_detection() {
    let mut vault = make_vault("trailblazer-42", 42);
    vault.satchel.deposit_secured(RoughMineralLot::new(
        7,
        MineralSpecies::Diamond,
        MineralGrade::Imperial,
        450,
        "astral-mine",
    ));
    let profile = ExtractionVaultProfileV1::new("trailblazer-42", 3, vault).expect("new profile");
    assert_eq!(profile.schema_version, EXTRACTION_PROFILE_SCHEMA_V1);

    let json = profile.to_json().expect("serialize");
    let loaded = ExtractionVaultProfileV1::from_json(&json).expect("deserialize");
    assert_eq!(loaded, profile);

    // Tampering with revision invalidates checksum.
    let tampered = json.replace("\"revision\":3", "\"revision\":4");
    let err = ExtractionVaultProfileV1::from_json(&tampered).expect_err("tamper must fail");
    assert!(matches!(
        err,
        ExtractionProfileError::ChecksumMismatch { .. }
    ));

    // Wrong schema version fails closed.
    let bad_schema = json.replace("\"schema_version\":1", "\"schema_version\":99");
    let err = ExtractionVaultProfileV1::from_json(&bad_schema).expect_err("bad schema must fail");
    assert_eq!(err, ExtractionProfileError::UnsupportedSchema { found: 99 });
}
