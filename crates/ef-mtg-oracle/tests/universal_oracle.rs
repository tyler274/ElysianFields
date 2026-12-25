//! Integration tests for universal MTG layouts, CR 708/702.26/730/729/707 states,
//! Oracle-to-IR compilation, offline MTGJSON AtomicCards ingestion, and 26 showcase cards.

use std::collections::BTreeSet;

use ef_mtg_oracle::{
    CardLayout, CopyOverlay, DayNightGlobal, FaceDownState, MutateStack, OracleError, OracleIr,
    PhasingState, compile_oracle_text, ingest_atomic_cards_json, wild_showcase_catalog,
};
use ef_mtg_rules::{CardDefId, ColorIdentity};

#[test]
fn all_23_card_layouts_distinct_and_serde_roundtrip() {
    assert_eq!(CardLayout::ALL.len(), 23);

    let mut seen_variants = BTreeSet::new();
    let mut seen_labels = BTreeSet::new();

    for layout in CardLayout::ALL {
        assert!(seen_variants.insert(layout), "duplicate layout {layout:?}");
        assert!(
            seen_labels.insert(layout.as_str()),
            "duplicate label {}",
            layout.as_str()
        );
        let json = serde_json::to_string(&layout).expect("serialize layout");
        let back: CardLayout = serde_json::from_str(&json).expect("deserialize layout");
        assert_eq!(back, layout);
        assert_eq!(
            CardLayout::from_mtgjson_layout(layout.as_str()),
            Some(layout)
        );
    }
}

#[test]
fn wild_showcase_catalog_has_all_26_cards_and_high_coverage() {
    let catalog = wild_showcase_catalog();
    assert_eq!(catalog.len(), 26);

    let expected_names = [
        "Shahrazad",
        "Humility",
        "Opalescence",
        "Blood Moon",
        "Urborg, Tomb of Yawgmoth",
        "Doubling Season",
        "Hardened Scales",
        "Trinisphere",
        "Panglacial Wurm",
        "Painter's Servant",
        "Rest in Peace",
        "Teferi's Protection",
        "Bonecrusher Giant",
        "Delver of Secrets",
        "Valki // Tibalt",
        "Urza's Saga",
        "Gemrazer",
        "Fire // Ice",
        "Willbender",
        "Jace, the Mind Sculptor",
        "Invasion of Ikoria",
        "Sol Ring",
        "Rhystic Study",
        "Sylvan Library",
        "Chaos Warp",
        "Clone",
    ];

    let mut ids = BTreeSet::new();
    let mut total_clauses = 0usize;
    let mut compiled_clauses = 0usize;

    for name in expected_names {
        let entry = catalog
            .iter()
            .find(|c| c.card.name == name)
            .unwrap_or_else(|| panic!("missing showcase card {name}"));
        assert!(
            ids.insert(entry.card.id.clone()),
            "duplicate id {} for {name}",
            entry.card.id
        );
        let def = entry.card.to_card_def();
        assert_eq!(def.id, entry.card.id);
        assert_eq!(def.name, entry.card.name);
        assert!(!entry.card.faces.is_empty());
        assert!(!entry.ir.is_empty(), "{name} should emit non-empty IR");

        total_clauses += entry.metrics.total_clauses;
        compiled_clauses += entry.metrics.compiled_clauses;
        assert_eq!(
            entry.metrics.compiled_clauses + entry.metrics.fallback_clauses,
            entry.metrics.total_clauses
        );
    }

    let overall_pct = (compiled_clauses as f32 / total_clauses as f32) * 100.0;
    assert!(
        overall_pct >= 80.0,
        "expected overall showcase coverage >= 80.0%, got {overall_pct:.1}% ({compiled_clauses}/{total_clauses})"
    );

    let find = |name: &str| {
        catalog
            .iter()
            .find(|c| c.card.name == name)
            .expect("showcase card exists")
    };

    assert!(
        find("Shahrazad")
            .ir
            .iter()
            .any(|clause| matches!(clause, OracleIr::SubgameSpec { .. })),
        "Shahrazad must emit SubgameSpec"
    );
    assert!(
        find("Doubling Season")
            .ir
            .iter()
            .any(|clause| matches!(clause, OracleIr::ReplacementSpec(_))),
        "Doubling Season must emit ReplacementSpec"
    );
    assert!(
        find("Rest in Peace")
            .ir
            .iter()
            .any(|clause| matches!(clause, OracleIr::ReplacementSpec(_))),
        "Rest in Peace must emit ReplacementSpec"
    );
    assert!(
        find("Humility")
            .ir
            .iter()
            .any(|clause| matches!(clause, OracleIr::ContinuousLayerEffect { layer: 6, .. })),
        "Humility must emit ContinuousLayerEffect"
    );
    assert!(
        find("Blood Moon")
            .ir
            .iter()
            .any(|clause| matches!(clause, OracleIr::ContinuousLayerEffect { layer: 4, .. })),
        "Blood Moon must emit ContinuousLayerEffect"
    );
    assert!(
        find("Clone")
            .ir
            .iter()
            .any(|clause| matches!(clause, OracleIr::ContinuousLayerEffect { layer: 1, .. })),
        "Clone must emit Layer 1 ContinuousLayerEffect"
    );
    assert!(
        find("Sol Ring")
            .ir
            .iter()
            .any(|clause| matches!(clause, OracleIr::ActivatedAbility { .. })),
        "Sol Ring must emit ActivatedAbility"
    );
}

#[test]
fn cr_708_face_down_states_yield_2_2_colorless_nameless_creature() {
    assert!(!FaceDownState::FaceUp.is_face_down());
    assert!(
        FaceDownState::FaceUp
            .effective_characteristics_when_face_down()
            .is_none()
    );

    for state in [
        FaceDownState::Morph,
        FaceDownState::Manifest,
        FaceDownState::Cloak,
        FaceDownState::Disguise,
    ] {
        assert!(state.is_face_down());
        let chars = state
            .effective_characteristics_when_face_down()
            .expect("face-down characteristics");
        assert_eq!(chars.name, None);
        assert_eq!(chars.types, vec!["Creature".to_owned()]);
        assert!(chars.subtypes.is_empty());
        assert_eq!(chars.color_identity, ColorIdentity::EMPTY);
        assert_eq!(chars.power, 2);
        assert_eq!(chars.toughness, 2);
        assert!(chars.rules_text.is_empty());
        assert_eq!(chars.mana_value, 0);
        assert_eq!(chars.source_state, state);
    }

    assert!(!FaceDownState::Morph.grants_ward_two());
    assert!(!FaceDownState::Manifest.grants_ward_two());
    assert!(FaceDownState::Cloak.grants_ward_two());
    assert!(FaceDownState::Disguise.grants_ward_two());
}

#[test]
fn cr_729_mutate_stack_top_vs_under_ordering() {
    let base = CardDefId::new("parcelbeast");
    let top_one = CardDefId::new("gemrazer");
    let under_one = CardDefId::new("migratory-greathorn");
    let top_two = CardDefId::new("brokkos-apex-of-forever");

    let mut stack = MutateStack::new(base.clone());
    assert_eq!(stack.len(), 1);
    assert!(!stack.is_empty());
    assert_eq!(stack.stack_order(), vec![&base]);

    stack.mutate_on_top(top_one.clone());
    assert_eq!(stack.top_card, top_one);
    assert_eq!(stack.under_cards, vec![base.clone()]);

    stack.mutate_under(under_one.clone());
    assert_eq!(stack.top_card, top_one);
    assert_eq!(stack.under_cards, vec![base.clone(), under_one.clone()]);

    stack.mutate_on_top(top_two.clone());
    assert_eq!(stack.top_card, top_two);
    assert_eq!(stack.under_cards, vec![top_one, base, under_one]);
    assert_eq!(stack.len(), 4);
}

#[test]
fn cr_702_26_phasing_state_toggling() {
    let mut state = PhasingState::PhasedIn;
    assert!(state.is_phased_in());
    assert_eq!(state.toggle_phase_on_untap(), PhasingState::PhasedOut);
    assert!(!state.is_phased_in());
    assert_eq!(state.toggle_phase_on_untap(), PhasingState::PhasedIn);
    assert!(state.is_phased_in());
    assert_eq!(
        PhasingState::PhasedIn.next_on_untap(),
        PhasingState::PhasedOut
    );
}

#[test]
fn cr_730_day_night_transitions() {
    let mut cycle = DayNightGlobal::Unset;
    assert_eq!(cycle.advance_for_spells_cast(0), DayNightGlobal::Unset);
    assert_eq!(cycle.advance_for_spells_cast(3), DayNightGlobal::Unset);

    assert_eq!(cycle.set_day(), DayNightGlobal::Day);
    assert_eq!(cycle.advance_for_spells_cast(1), DayNightGlobal::Day);
    assert_eq!(cycle.advance_for_spells_cast(0), DayNightGlobal::Night);
    assert_eq!(cycle.advance_for_spells_cast(0), DayNightGlobal::Night);
    assert_eq!(cycle.advance_for_spells_cast(1), DayNightGlobal::Night);
    assert_eq!(cycle.advance_for_spells_cast(2), DayNightGlobal::Day);
    assert_eq!(cycle.advance_for_spells_cast(0), DayNightGlobal::Night);
    assert_eq!(cycle.advance_for_spells_cast(5), DayNightGlobal::Day);
}

#[test]
fn cr_707_copy_overlay_preserves_metadata_and_dedups_overrides() {
    let mut overlay = CopyOverlay::new("Gilded Drake", vec!["name".to_owned()]);
    overlay.record_override("types");
    overlay.record_override("name");
    assert_eq!(overlay.source_name, "Gilded Drake");
    assert_eq!(
        overlay.copiable_values_overridden,
        vec!["name".to_owned(), "types".to_owned()]
    );

    let json = serde_json::to_string(&overlay).expect("serialize copy overlay");
    let back: CopyOverlay = serde_json::from_str(&json).expect("deserialize copy overlay");
    assert_eq!(back, overlay);
}

#[test]
fn compiler_handles_modal_delayed_triggers_and_honest_fallbacks() {
    let text = "\
Choose one —
• Destroy target artifact.
• Draw two cards.
At the beginning of the next end step, sacrifice it.
Blorbulate the astral quux.";

    let (ir, metrics) = compile_oracle_text(text);
    assert_eq!(ir.len(), 3);
    assert!(matches!(
        &ir[0],
        OracleIr::ModalSpec { options } if options.len() == 2
    ));
    assert!(matches!(&ir[1], OracleIr::DelayedTrigger { .. }));
    assert!(matches!(&ir[2], OracleIr::FallbackClause(_)));
    assert_eq!(metrics.total_clauses, 3);
    assert_eq!(metrics.compiled_clauses, 2);
    assert_eq!(metrics.fallback_clauses, 1);
}

#[test]
fn ingest_atomic_cards_json_valid_and_error_cases() {
    let valid = r#"{
        "meta": { "version": "5.2.2" },
        "data": {
            "Sol Ring": [
                {
                    "name": "Sol Ring",
                    "layout": "normal",
                    "manaCost": "{1}",
                    "type": "Artifact",
                    "text": "{T}: Add {C}{C}.",
                    "colorIdentity": []
                }
            ],
            "Wear // Tear": [
                {
                    "name": "Wear // Tear",
                    "faceName": "Wear",
                    "layout": "split",
                    "manaCost": "{1}{R}",
                    "type": "Instant",
                    "text": "Destroy target artifact.\nFuse",
                    "colorIdentity": ["R", "W"],
                    "keywords": ["Fuse"]
                },
                {
                    "name": "Wear // Tear",
                    "faceName": "Tear",
                    "layout": "split",
                    "manaCost": "{W}",
                    "type": "Instant",
                    "text": "Destroy target enchantment.",
                    "colorIdentity": ["R", "W"]
                }
            ]
        }
    }"#;

    let cards = ingest_atomic_cards_json(valid).expect("valid AtomicCards subset");
    assert_eq!(cards.len(), 2);

    let sol_ring = cards
        .iter()
        .find(|c| c.card.name == "Sol Ring")
        .expect("Sol Ring");
    assert_eq!(sol_ring.card.layout, CardLayout::Normal);
    assert_eq!(sol_ring.metrics.fallback_clauses, 0);

    let wear_tear = cards
        .iter()
        .find(|c| c.card.name == "Wear // Tear")
        .expect("Wear // Tear");
    assert_eq!(wear_tear.card.layout, CardLayout::Fuse);
    assert_eq!(wear_tear.card.faces.len(), 2);

    assert!(matches!(
        ingest_atomic_cards_json("{ not json"),
        Err(OracleError::InvalidJson(_))
    ));
    assert!(matches!(
        ingest_atomic_cards_json(
            r#"{ "data": { "Broken": [ { "name": "Broken", "layout": "hex_octa", "type": "Artifact" } ] } }"#
        ),
        Err(OracleError::UnsupportedLayout { .. })
    ));
}
