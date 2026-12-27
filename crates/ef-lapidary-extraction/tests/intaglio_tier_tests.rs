//! Offline integration tests for Peak `IntaglioTier` mapping and append-only
//! Master Intaglio Schematics inside `LapidaryGrimoire`.

use ef_lapidary_extraction::{
    AscendancyGrade, ForgedVariantCard, IntaglioTier, LapidaryGrimoire, LearnedDesignId,
    LearnedDesignRecord, MasterIntaglioSchematicId, MasterIntaglioSchematicRecord, MaterialTier,
    MineralGrade, MineralSpecies, OpticalMetricsBps, PlayerVault, RaidLossReason, RoughMineralLot,
};

#[test]
fn intaglio_tier_maps_ascendancy_grades_and_optics_deterministically() {
    let peak_optics = OpticalMetricsBps::new(9_500, 9_400, 9_200, 9_300, 200);
    let mid_optics = OpticalMetricsBps::new(8_800, 8_700, 8_400, 8_500, 400);
    let leaky_optics = OpticalMetricsBps::new(9_600, 9_500, 9_400, 9_500, 900);

    for grade in [
        AscendancyGrade::Raw,
        AscendancyGrade::Cut,
        AscendancyGrade::Faceted,
        AscendancyGrade::Radiant,
    ] {
        assert_eq!(
            IntaglioTier::from_ascendancy(grade, true, peak_optics),
            IntaglioTier::None
        );
        assert_eq!(
            IntaglioTier::from_ascendancy(grade, false, peak_optics).rank(),
            0
        );
    }

    assert_eq!(
        IntaglioTier::from_ascendancy(AscendancyGrade::Prismatic, false, mid_optics),
        IntaglioTier::FrontSignetIntaglio
    );
    assert_eq!(
        IntaglioTier::from_ascendancy(AscendancyGrade::Prismatic, true, peak_optics),
        IntaglioTier::FrontSignetIntaglio
    );

    // Flawless without master schematic yields ReverseCharacterIntaglio.
    assert_eq!(
        IntaglioTier::from_ascendancy(AscendancyGrade::Flawless, false, peak_optics),
        IntaglioTier::ReverseCharacterIntaglio
    );
    // Flawless with schematic but sub-threshold optics stays ReverseCharacterIntaglio.
    assert_eq!(
        IntaglioTier::from_ascendancy(AscendancyGrade::Flawless, true, mid_optics),
        IntaglioTier::ReverseCharacterIntaglio
    );
    // Flawless with schematic and excessive windowing stays ReverseCharacterIntaglio.
    assert_eq!(
        IntaglioTier::from_ascendancy(AscendancyGrade::Flawless, true, leaky_optics),
        IntaglioTier::ReverseCharacterIntaglio
    );
    // Flawless + master schematic + peak optics unlocks EssexCrystalMasterwork.
    let essex = IntaglioTier::from_ascendancy(AscendancyGrade::Flawless, true, peak_optics);
    assert_eq!(essex, IntaglioTier::EssexCrystalMasterwork);
    assert!(essex.is_reverse_carved());
    assert!(essex.requires_master_schematic());
    assert_eq!(essex.rank(), 3);
    assert_eq!(essex.slug(), "essex_crystal_masterwork");
}

#[test]
fn forged_variant_card_resolves_intaglio_tier() {
    let peak_optics = OpticalMetricsBps::new(9_800, 9_700, 9_500, 9_600, 100);
    let card = ForgedVariantCard::new(
        77,
        "card:crown-relic",
        LearnedDesignId(1),
        MineralSpecies::Diamond,
        MaterialTier::Relic,
        650,
        peak_optics,
    );
    assert_eq!(card.score.grade, AscendancyGrade::Flawless);
    assert_eq!(
        card.intaglio_tier(false),
        IntaglioTier::ReverseCharacterIntaglio
    );
    assert_eq!(
        card.intaglio_tier(true),
        IntaglioTier::EssexCrystalMasterwork
    );
}

#[test]
fn grimoire_intaglio_schematics_are_append_only_and_survive_raid_wipes() {
    let mut vault = PlayerVault::new_with_starter_deck(
        "player-1",
        10,
        "Starter",
        vec![(101, "starter:basic".to_owned())],
    );
    let mut grimoire = LapidaryGrimoire::new();
    let sid = MasterIntaglioSchematicId(42);
    let rec = MasterIntaglioSchematicRecord::new(
        sid,
        "Sovereign Dome Bust",
        "sovereign_bust",
        AscendancyGrade::Flawless,
        true,
        1_000,
    );
    assert!(grimoire.learn_intaglio_schematic(rec.clone()));
    assert!(
        !grimoire.learn_intaglio_schematic(MasterIntaglioSchematicRecord::new(
            sid,
            "Overwrite Attempt",
            "other",
            AscendancyGrade::Raw,
            false,
            2_000,
        ))
    );
    assert_eq!(grimoire.intaglio_schematic_len(), 1);
    assert!(grimoire.contains_intaglio_schematic(sid));
    assert!(grimoire.has_essex_capable_schematic());
    assert_eq!(
        grimoire
            .get_intaglio_schematic(sid)
            .expect("schematic exists")
            .name,
        "Sovereign Dome Bust"
    );

    // Monotonic superset check across snapshots.
    let earlier = grimoire.clone();
    assert!(grimoire.learn(LearnedDesignRecord::new(
        LearnedDesignId(7),
        "Imperial Brilliant",
        8,
        MaterialTier::Relic,
        1_100,
    )));
    assert!(grimoire.is_superset_of(&earlier));
    assert!(!earlier.is_superset_of(&grimoire));

    // Legacy JSON without `intaglio_schematics` deserializes cleanly.
    let legacy_json = r#"{"designs":{}}"#;
    let parsed: LapidaryGrimoire =
        serde_json::from_str(legacy_json).expect("legacy grimoire json parses");
    assert_eq!(parsed.intaglio_schematic_len(), 0);
    assert!(!parsed.has_essex_capable_schematic());

    // Survives every raid wipe reason while dropping only unsecured satchel lots.
    vault.satchel.loot_to_satchel(RoughMineralLot::new(
        500,
        MineralSpecies::Quartz,
        MineralGrade::Low,
        120,
        "quarry",
    ));
    let _ = vault.handle_raid_wipe(RaidLossReason::Defeat);
    let _ = vault.handle_raid_wipe(RaidLossReason::RaccoonBetrayal);
    let _ = vault.handle_raid_wipe(RaidLossReason::ExtractionTimeout);
    assert!(grimoire.contains_intaglio_schematic(sid));
    assert_eq!(grimoire.intaglio_schematic_ids(), vec![sid]);
    assert_eq!(grimoire.intaglio_schematics().count(), 1);
}
