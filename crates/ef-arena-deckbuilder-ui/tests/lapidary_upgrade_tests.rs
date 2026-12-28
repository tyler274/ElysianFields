//! Integration tests for lapidary gem slotting, intaglio upgrade preview,
//! starter-deck lock badges, learned-design picker, and live deck summary integration.

use ef_arena_deckbuilder_ui::{
    CardProvenance, DeckCardUpgradeSlot, DeckLapidarySummary, DeckPaneSection, DeckbuilderInput,
    DeckbuilderState, DestructiveCardAction, FormatId, FormatLegalityMode, GemCutQuality,
    IntaglioTier, LapidaryPickerView, LapidaryUpgradeError, LearnedDesignEntry, LobbyRole,
    MAX_ROGUELIKE_BONUS_BPS, MaterialStorageZone, OpticalMetricsBps, RawMaterialLot,
    StarterDeckLockBadge, UpgradeSlotRequest, build_deck_lapidary_summary,
    compute_card_variant_bonus_bps, resolve_intaglio_tier, sample_deckbuilder_catalog,
};

fn flawless_essex_optics() -> OpticalMetricsBps {
    OpticalMetricsBps {
        iso_bps: 9_400,
        cos_bps: 9_300,
        fire_bps: 8_900,
        scintillation_bps: 8_800,
        windowing_penalty_bps: 250,
    }
}

fn secured_sapphire() -> RawMaterialLot {
    RawMaterialLot {
        lot_id: "lot-sapphire-01".to_owned(),
        mineral_name: "Sapphire".to_owned(),
        quantity: 2,
        storage_zone: MaterialStorageZone::SecuredVault,
    }
}

#[test]
fn intaglio_tier_resolution_and_competitive_vs_roguelike_bonus_bounds() {
    let peak = flawless_essex_optics();
    assert!(peak.meets_essex_optics());
    assert!(peak.composite_score_bps() >= 8_500);

    assert_eq!(
        resolve_intaglio_tier(GemCutQuality::Radiant, peak, true),
        IntaglioTier::None
    );
    assert_eq!(
        resolve_intaglio_tier(GemCutQuality::Prismatic, peak, false),
        IntaglioTier::FrontSignet
    );
    assert_eq!(
        resolve_intaglio_tier(GemCutQuality::Flawless, peak, false),
        IntaglioTier::ReversePavilion
    );
    assert_eq!(
        resolve_intaglio_tier(GemCutQuality::Flawless, peak, true),
        IntaglioTier::EssexCrystalMasterwork
    );

    // Under CompetitiveStrict, bonus is strictly 0 even for Essex masterwork optics.
    assert_eq!(
        compute_card_variant_bonus_bps(
            FormatLegalityMode::CompetitiveStrict,
            GemCutQuality::Flawless,
            IntaglioTier::EssexCrystalMasterwork,
            peak.composite_score_bps(),
        ),
        0
    );

    // Under RoguelikeExtraction, bonus scales monotonically and caps at MAX_ROGUELIKE_BONUS_BPS.
    let low = compute_card_variant_bonus_bps(
        FormatLegalityMode::RoguelikeExtraction,
        GemCutQuality::Standard,
        IntaglioTier::None,
        4_000,
    );
    let high = compute_card_variant_bonus_bps(
        FormatLegalityMode::RoguelikeExtraction,
        GemCutQuality::Flawless,
        IntaglioTier::EssexCrystalMasterwork,
        10_000,
    );
    assert!(low > 0);
    assert!(high > low);
    assert!(high <= MAX_ROGUELIKE_BONUS_BPS);
}

#[test]
fn picker_separates_permanent_designs_and_fails_closed_on_invalid_slots() {
    let designs = vec![
        LearnedDesignEntry::permanent("cut-oval", "Oval Signet", false),
        LearnedDesignEntry {
            design_id: "cut-essex".to_owned(),
            name: "Master Essex Dome".to_owned(),
            is_master_intaglio_schematic: true,
            // Picker enforces permanent = true even if caller supplies false.
            is_permanent: false,
        },
    ];
    let materials = vec![
        secured_sapphire(),
        RawMaterialLot {
            lot_id: "lot-raid-01".to_owned(),
            mineral_name: "Ruby".to_owned(),
            quantity: 1,
            storage_zone: MaterialStorageZone::RaidSatchel,
        },
        RawMaterialLot {
            lot_id: "lot-empty-01".to_owned(),
            mineral_name: "Quartz".to_owned(),
            quantity: 0,
            storage_zone: MaterialStorageZone::SecuredVault,
        },
    ];

    let picker = LapidaryPickerView::from_inventory(&designs, &materials);
    assert_eq!(picker.permanent_designs.len(), 2);
    assert!(picker.permanent_designs.iter().all(|d| d.is_permanent));
    assert!(picker.has_master_intaglio_schematic());
    assert_eq!(picker.usable_materials.len(), 1);
    assert_eq!(picker.locked_materials.len(), 2);

    // Reject unlearned design.
    let err_design = DeckCardUpgradeSlot::build_validated(
        UpgradeSlotRequest {
            card_name: "Sol Ring",
            provenance: CardProvenance::Standard,
            legal_starter_deck_count: 1,
            design_id: "cut-unknown",
            material: &materials[0],
            cut_quality: GemCutQuality::Fine,
            optics: flawless_essex_optics(),
            requested_essex: false,
            legality_mode: FormatLegalityMode::RoguelikeExtraction,
        },
        &picker,
    )
    .unwrap_err();
    assert!(matches!(
        err_design,
        LapidaryUpgradeError::UnlearnedDesign { .. }
    ));

    // Reject unsecured raid satchel lot.
    let err_unsecured = DeckCardUpgradeSlot::build_validated(
        UpgradeSlotRequest {
            card_name: "Sol Ring",
            provenance: CardProvenance::Standard,
            legal_starter_deck_count: 1,
            design_id: "cut-oval",
            material: &materials[1],
            cut_quality: GemCutQuality::Fine,
            optics: flawless_essex_optics(),
            requested_essex: false,
            legality_mode: FormatLegalityMode::RoguelikeExtraction,
        },
        &picker,
    )
    .unwrap_err();
    assert!(matches!(
        err_unsecured,
        LapidaryUpgradeError::UnsecuredMaterial { .. }
    ));

    // Reject depleted lot.
    let err_empty = DeckCardUpgradeSlot::build_validated(
        UpgradeSlotRequest {
            card_name: "Sol Ring",
            provenance: CardProvenance::Standard,
            legal_starter_deck_count: 1,
            design_id: "cut-oval",
            material: &materials[2],
            cut_quality: GemCutQuality::Fine,
            optics: flawless_essex_optics(),
            requested_essex: false,
            legality_mode: FormatLegalityMode::RoguelikeExtraction,
        },
        &picker,
    )
    .unwrap_err();
    assert!(matches!(
        err_empty,
        LapidaryUpgradeError::DepletedMaterial { .. }
    ));

    // Reject Essex request when player lacks master schematic.
    let no_master_picker = LapidaryPickerView::from_inventory(&designs[..1], &materials);
    let err_master = DeckCardUpgradeSlot::build_validated(
        UpgradeSlotRequest {
            card_name: "Sol Ring",
            provenance: CardProvenance::Standard,
            legal_starter_deck_count: 1,
            design_id: "cut-oval",
            material: &materials[0],
            cut_quality: GemCutQuality::Flawless,
            optics: flawless_essex_optics(),
            requested_essex: true,
            legality_mode: FormatLegalityMode::RoguelikeExtraction,
        },
        &no_master_picker,
    )
    .unwrap_err();
    assert_eq!(err_master, LapidaryUpgradeError::MissingMasterSchematic);
}

#[test]
fn starter_deck_lock_blocks_all_destructive_actions() {
    let badge = StarterDeckLockBadge::for_card(CardProvenance::SoulboundStarter, 1);
    assert!(badge.is_locked);
    assert!(badge.legal_starter_floor_ok);
    assert_eq!(badge.badge_label, "SOULBOUND STARTER");

    let actions = [
        DestructiveCardAction::AnteWager,
        DestructiveCardAction::Salvage,
        DestructiveCardAction::RaidDrop,
        DestructiveCardAction::ReplaceWithUnsecured,
    ];
    for action in actions {
        assert!(!badge.allows_action(action));
    }

    let picker = LapidaryPickerView::from_inventory(
        &[LearnedDesignEntry::permanent(
            "cut-oval",
            "Oval Signet",
            false,
        )],
        &[secured_sapphire()],
    );
    let mat = secured_sapphire();
    let starter_slot = DeckCardUpgradeSlot::build_validated(
        UpgradeSlotRequest {
            card_name: "Command Tower",
            provenance: CardProvenance::SoulboundStarter,
            legal_starter_deck_count: 1,
            design_id: "cut-oval",
            material: &mat,
            cut_quality: GemCutQuality::Prismatic,
            optics: flawless_essex_optics(),
            requested_essex: false,
            legality_mode: FormatLegalityMode::CompetitiveStrict,
        },
        &picker,
    )
    .expect("cosmetic slot on starter succeeds");

    for action in actions {
        assert!(matches!(
            starter_slot.check_action(action),
            Err(LapidaryUpgradeError::SoulboundStarterLocked { .. })
        ));
    }
}

#[test]
fn live_summary_integrates_curve_pips_banlist_badges_and_roundtrips_serde() {
    let mut state = DeckbuilderState::new(
        sample_deckbuilder_catalog(),
        FormatId::Commander,
        "lobby-lapidary",
        LobbyRole::Admin,
    );
    let _ = state.apply(DeckbuilderInput::AddCard {
        card_name: "Atraxa, Praetors' Voice".to_owned(),
        section: DeckPaneSection::Commander,
        quantity: 1,
    });
    let _ = state.apply(DeckbuilderInput::AddCard {
        card_name: "Sol Ring".to_owned(),
        section: DeckPaneSection::Mainboard,
        quantity: 1,
    });
    let _ = state.apply(DeckbuilderInput::AddCard {
        card_name: "Mana Crypt".to_owned(),
        section: DeckPaneSection::Mainboard,
        quantity: 1,
    });

    let picker = LapidaryPickerView::from_inventory(
        &[LearnedDesignEntry::permanent(
            "cut-essex",
            "Master Essex Dome",
            true,
        )],
        &[secured_sapphire()],
    );
    let mat = secured_sapphire();
    let slot_essex = DeckCardUpgradeSlot::build_validated(
        UpgradeSlotRequest {
            card_name: "Sol Ring",
            provenance: CardProvenance::Crafted,
            legal_starter_deck_count: 1,
            design_id: "cut-essex",
            material: &mat,
            cut_quality: GemCutQuality::Flawless,
            optics: flawless_essex_optics(),
            requested_essex: true,
            legality_mode: FormatLegalityMode::RoguelikeExtraction,
        },
        &picker,
    )
    .expect("valid essex slot");
    let slot_starter = DeckCardUpgradeSlot::build_validated(
        UpgradeSlotRequest {
            card_name: "Command Tower",
            provenance: CardProvenance::SoulboundStarter,
            legal_starter_deck_count: 1,
            design_id: "cut-essex",
            material: &mat,
            cut_quality: GemCutQuality::Standard,
            optics: OpticalMetricsBps::default(),
            requested_essex: false,
            legality_mode: FormatLegalityMode::RoguelikeExtraction,
        },
        &picker,
    )
    .expect("valid starter slot");

    // CompetitiveStrict clamps bonuses to zero even if passed pre-computed roguelike slots.
    let comp = build_deck_lapidary_summary(
        &state,
        &[slot_essex.clone(), slot_starter.clone()],
        FormatLegalityMode::CompetitiveStrict,
        1,
    );
    assert!(comp.competitive_legality_preserved);
    assert_eq!(comp.total_roguelike_bonus_bps, 0);
    assert_eq!(comp.peak_card_bonus_bps, 0);
    assert_eq!(comp.essex_masterwork_count, 1);
    assert_eq!(comp.locked_starter_count, 1);
    assert!(comp.legal_starter_floor_ok);
    assert!(comp.slots.iter().all(|s| s.cosmetic_only));

    // RoguelikeExtraction exposes bounded nonzero bonus and preserves live analytics/banlist badges.
    let rogue = build_deck_lapidary_summary(
        &state,
        &[slot_essex, slot_starter],
        FormatLegalityMode::RoguelikeExtraction,
        1,
    );
    assert!(!rogue.competitive_legality_preserved);
    assert!(rogue.total_roguelike_bonus_bps > 0);
    assert!(rogue.peak_card_bonus_bps <= MAX_ROGUELIKE_BONUS_BPS);
    assert!(rogue.mana_curve.iter().sum::<u32>() >= 1);
    assert_eq!(rogue.slotted_card_count, 2);

    let json_1 = serde_json::to_string(&rogue).expect("serialize DeckLapidarySummary");
    let decoded: DeckLapidarySummary =
        serde_json::from_str(&json_1).expect("deserialize DeckLapidarySummary");
    let json_2 = serde_json::to_string(&decoded).expect("reserialize DeckLapidarySummary");
    assert_eq!(json_1, json_2);
    assert_eq!(rogue, decoded);
}
