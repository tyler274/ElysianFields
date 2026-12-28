//! Integration tests for `ef-mtg-cards`.

use std::collections::BTreeSet;

use ef_mtg_cards::{
    CardImportError, EffectNode, RampEntry, TargetFilter, TriggerCondition, evergreen_staples,
    parse_mtgjson_set_json,
};
use ef_mtg_rules::{
    CardDef, CardDefId, Color, ColorIdentity, CommanderDeckSpec, CommanderLegality, CounterKind,
    validate_commander_deck,
};

#[test]
fn all_16_staples_registered_with_unique_ids_and_valid_card_defs() {
    let registry = evergreen_staples();
    assert_eq!(registry.len(), 16);
    assert!(!registry.is_empty());

    let expected_names = [
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Command Tower",
        "Sol Ring",
        "Arcane Signet",
        "Swords to Plowshares",
        "Counterspell",
        "Lightning Bolt",
        "Cultivate",
        "Beast Within",
        "Wrath of God",
        "Rhystic Study",
        "Llanowar Elves",
    ];

    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for bp in registry.all() {
        assert!(ids.insert(bp.id.clone()), "duplicate CardDefId: {}", bp.id);
        assert!(
            names.insert(bp.name.as_str()),
            "duplicate name: {}",
            bp.name
        );
        let def = bp.to_card_def();
        assert_eq!(def.id, bp.id);
        assert_eq!(def.name, bp.name);
        assert_eq!(def.color_identity, bp.color_identity);
        assert_eq!(def.power_toughness, bp.power_toughness);
    }

    for name in expected_names {
        assert!(names.contains(name), "missing staple: {name}");
    }

    // Spot-check Rhystic Study models its tax trigger cleanly as TaxOrTrigger.
    let rhystic = registry
        .get(&CardDefId::new("mtg-rhystic-study"))
        .expect("Rhystic Study registered");
    assert_eq!(rhystic.triggered.len(), 1);
    assert_eq!(
        rhystic.triggered[0].condition,
        TriggerCondition::SpellCastByOpponent
    );
    assert!(matches!(
        &rhystic.triggered[0].effect,
        EffectNode::TaxOrTrigger { generic_tax: 1, fallback_effect }
            if **fallback_effect == EffectNode::DrawCards { count: 1 }
    ));
}

#[test]
fn commander_100_card_deck_with_compiled_staples_passes_validation() {
    let registry = evergreen_staples();
    let five_color = Color::ALL.into_iter().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    });

    let commander = CardDef {
        id: CardDefId::new("test-5c-commander"),
        name: "Wandering Archivist".to_owned(),
        color_identity: five_color,
        is_legendary: true,
        is_basic_land: false,
        can_be_commander: true,
        commander_legality: CommanderLegality::Single,
        power_toughness: Some((4, 4)),
    };

    let mut main_deck: Vec<CardDef> = Vec::with_capacity(99);
    // Include all 11 non-basic staples once.
    for id in [
        "mtg-command-tower",
        "mtg-sol-ring",
        "mtg-arcane-signet",
        "mtg-swords-to-plowshares",
        "mtg-counterspell",
        "mtg-lightning-bolt",
        "mtg-cultivate",
        "mtg-beast-within",
        "mtg-wrath-of-god",
        "mtg-rhystic-study",
        "mtg-llanowar-elves",
    ] {
        let bp = registry.get(&CardDefId::new(id)).expect("staple present");
        main_deck.push(bp.to_card_def());
    }

    // Fill remaining 88 slots with basic lands (exempt from singleton rule).
    let basics = [
        "mtg-plains",
        "mtg-island",
        "mtg-swamp",
        "mtg-mountain",
        "mtg-forest",
    ];
    for i in 0..88 {
        let bp = registry
            .get(&CardDefId::new(basics[i % basics.len()]))
            .expect("basic land present");
        let def = bp.to_card_def();
        assert!(def.is_basic_land);
        main_deck.push(def);
    }

    let spec = CommanderDeckSpec {
        commanders: vec![commander],
        main_deck,
    };
    assert_eq!(validate_commander_deck(&spec), Ok(()));
}

#[test]
fn effect_node_ast_serde_json_round_trip() {
    let nodes = vec![
        EffectNode::DealDamage { amount: 3 },
        EffectNode::DrawCards { count: 2 },
        EffectNode::GainLife { amount: 4 },
        EffectNode::LoseLife { amount: 1 },
        EffectNode::CreateToken {
            name: "Beast".to_owned(),
            power: 3,
            toughness: 3,
            colors: vec![Color::Green],
        },
        EffectNode::AddMana {
            colors: vec![Color::White, Color::Blue],
        },
        EffectNode::AddColorlessMana { amount: 2 },
        EffectNode::ModifyPtUntilEot {
            power_delta: 2,
            toughness_delta: -1,
        },
        EffectNode::AddCounters {
            kind: CounterKind::PlusOnePlusOne,
            count: 2,
        },
        EffectNode::DestroyTarget {
            filter: TargetFilter::NonlandPermanent,
        },
        EffectNode::DestroyAll {
            filter: TargetFilter::Creature,
        },
        EffectNode::ExileTarget {
            filter: TargetFilter::Creature,
        },
        EffectNode::CounterSpell,
        EffectNode::RampBasicLand {
            tapped: RampEntry::Tapped,
        },
        EffectNode::ModalChoice {
            choose_count: 1,
            options: vec![
                EffectNode::DrawCards { count: 1 },
                EffectNode::GainLife { amount: 3 },
            ],
        },
        EffectNode::Sequence(vec![
            EffectNode::RampBasicLand {
                tapped: RampEntry::Untapped,
            },
            EffectNode::DrawCards { count: 1 },
        ]),
        EffectNode::TaxOrTrigger {
            generic_tax: 1,
            fallback_effect: Box::new(EffectNode::DrawCards { count: 1 }),
        },
    ];

    let json = serde_json::to_string(&nodes).expect("serialize effect nodes");
    let decoded: Vec<EffectNode> = serde_json::from_str(&json).expect("deserialize effect nodes");
    assert_eq!(decoded, nodes);
}

#[test]
fn mtgjson_subset_import_parses_cards_and_emits_diagnostics() {
    let raw = r#"{
        "name": "Sample Commander Subset",
        "code": "SCS",
        "cards": [
            {
                "name": "Arcane Insight",
                "manaCost": "{2}{U}{U}",
                "colorIdentity": ["U"],
                "typeLine": "Instant",
                "text": "Counter target spell. Draw 2 cards.",
                "keywords": []
            },
            {
                "name": "Cinder Flash",
                "manaCost": "{R}",
                "colorIdentity": ["R"],
                "typeLine": "Instant",
                "text": "Cinder Flash deals 3 damage to any target. Gain 1 life.",
                "keywords": []
            },
            {
                "name": "Riddle of the Aeon",
                "manaCost": "{1}{W}",
                "colorIdentity": ["W"],
                "typeLine": "Legendary Creature — Human Wizard",
                "text": "Flying. Destroy target creature. Whenever you cast a second spell each turn, phase out up to two permanents you control.",
                "power": "2",
                "toughness": "2",
                "keywords": ["Flying"]
            }
        ]
    }"#;

    let report = parse_mtgjson_set_json(raw).expect("valid MTGJSON subset");
    assert_eq!(report.set_code, "SCS");
    assert_eq!(report.blueprints.len(), 3);

    let insight = &report.blueprints[0];
    assert_eq!(insight.mana_cost.mana_value(), 4);
    assert_eq!(
        insight.color_identity,
        ColorIdentity::from_color(Color::Blue)
    );
    assert_eq!(
        insight.effects,
        vec![EffectNode::CounterSpell, EffectNode::DrawCards { count: 2 }]
    );

    let flash = &report.blueprints[1];
    assert_eq!(flash.mana_cost.mana_value(), 1);
    assert_eq!(
        flash.effects,
        vec![
            EffectNode::DealDamage { amount: 3 },
            EffectNode::GainLife { amount: 1 },
        ]
    );

    let riddle = &report.blueprints[2];
    assert_eq!(riddle.power_toughness, Some((2, 2)));
    assert!(riddle.to_card_def().can_be_commander);
    assert_eq!(
        riddle.effects,
        vec![EffectNode::DestroyTarget {
            filter: TargetFilter::Creature
        }]
    );

    // Complex clause was explicitly diagnosed instead of silently dropped.
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].card_name, "Riddle of the Aeon");
    assert!(report.diagnostics[0].clause.contains("phase out"));
}

#[test]
fn mtgjson_import_handles_snake_case_and_non_numeric_pt() {
    let raw = r#"{
        "name": "Compat Set",
        "code": "CMP",
        "cards": [
            {
                "name": "Shifting Avatar",
                "mana_cost": "{3}{G}",
                "color_identity": ["G"],
                "type_line": "Creature - Elemental",
                "text": "Draw 1 cards.",
                "power": "*",
                "toughness": "*"
            }
        ]
    }"#;

    let report = parse_mtgjson_set_json(raw).expect("compat import succeeds");
    assert_eq!(report.blueprints.len(), 1);
    assert_eq!(report.blueprints[0].power_toughness, None);
    assert_eq!(
        report.blueprints[0].type_line.subtypes,
        vec!["Elemental".to_owned()]
    );
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].clause, "*/*");
}

#[test]
fn mtgjson_import_rejects_invalid_json_and_malformed_mana_cost() {
    let err = parse_mtgjson_set_json("{not valid json").expect_err("invalid json must fail");
    assert!(matches!(err, CardImportError::InvalidJson(_)));

    let bad_mana = r#"{
        "name": "Bad Mana",
        "code": "BAD",
        "cards": [
            {
                "name": "Broken Spell",
                "manaCost": "{2}{Z}",
                "colorIdentity": [],
                "typeLine": "Sorcery"
            }
        ]
    }"#;
    let mana_err = parse_mtgjson_set_json(bad_mana).expect_err("invalid symbol must fail");
    assert!(matches!(mana_err, CardImportError::InvalidManaCost { .. }));
}

#[test]
fn registry_filters_by_color_identity_per_commander_rules() {
    let registry = evergreen_staples();
    let mono_blue = ColorIdentity::from_color(Color::Blue);
    let allowed: BTreeSet<&str> = registry
        .by_color_identity(mono_blue)
        .into_iter()
        .map(|card| card.name.as_str())
        .collect();

    assert!(allowed.contains("Island"));
    assert!(allowed.contains("Counterspell"));
    assert!(allowed.contains("Rhystic Study"));
    assert!(allowed.contains("Sol Ring"));
    assert!(allowed.contains("Arcane Signet"));
    assert!(allowed.contains("Command Tower"));

    assert!(!allowed.contains("Lightning Bolt"));
    assert!(!allowed.contains("Cultivate"));
    assert!(!allowed.contains("Llanowar Elves"));
    assert!(!allowed.contains("Swords to Plowshares"));
    assert!(!allowed.contains("Wrath of God"));
    assert!(!allowed.contains("Swamp"));
    assert_eq!(allowed.len(), 6);
}

#[test]
fn beast_within_oracle_text_matches_nonland_permanent_filter() {
    let registry = evergreen_staples();
    let bp = registry
        .get(&CardDefId::new("mtg-beast-within"))
        .expect("beast within staple present");
    assert!(bp.oracle_text.contains("nonland permanent"));
    assert!(matches!(
        bp.effects.as_slice(),
        [EffectNode::Sequence(steps)]
            if matches!(
                steps.first(),
                Some(EffectNode::DestroyTarget {
                    filter: TargetFilter::NonlandPermanent
                })
            )
    ));
}
