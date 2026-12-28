//! Unified automated MTG card compiler bridging Oracle IR, importer, mechanics, and subgames.
//!
//! Pure, deterministic, `serde`-serializable, and `wasm32`-clean.

#![forbid(unsafe_code)]

pub mod card_factory_stat_and_mana_bounds;
pub mod compiler;
pub mod worklist;

pub use card_factory_stat_and_mana_bounds::{
    CARD_FACTORY_BOUNDS_KANI_HARNESS_COUNT, CardFactoryBoundsError, CreatureStatsInt,
    MAX_CREATURE_STAT, MAX_TOTAL_MANA_VALUE, MIN_CREATURE_STAT, ManaPipBreakdown,
    clamp_creature_stat_pure, clamp_creature_stats_pure, sum_mana_value_checked_pure,
    validate_creature_stats, validate_creature_stats_pure, validate_mana_pip_breakdown,
    validate_mana_value_conservation_pure, validate_unique_card_ids,
};

pub use compiler::{
    CardBlueprintInput, CompiledCardSpec, CoverageTier, EngineBindingHealth, MechanicBindingKind,
    UniversalCardBatchReport, check_engine_binding_health, compile_universal_card_batch,
};
pub use worklist::{OutlierPriority, OutlierTask, prioritize_outliers};

use ef_mtg_oracle::CardLayout;

/// Returns a deterministic showcase batch exercising all 12 [`MechanicBindingKind`] families
/// plus representative outliers spanning every [`OutlierPriority`] tier.
#[must_use]
pub fn canonical_showcase_batch() -> Vec<CardBlueprintInput> {
    vec![
        CardBlueprintInput {
            card_name: "Astral Relay Beacon".to_owned(),
            set_code: "SHW".to_owned(),
            type_line: "Artifact".to_owned(),
            mana_cost: Some("{2}".to_owned()),
            oracle_text: "{T}: Add {C}.\n{T}: Draw a card.".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Trailblaze Archivist".to_owned(),
            set_code: "SHW".to_owned(),
            type_line: "Legendary Planeswalker \u{2014} Archivist".to_owned(),
            mana_cost: Some("{2}{U}{W}".to_owned()),
            oracle_text: "+1: Scry 1.\n-2: Draw a card.".to_owned(),
            layout: CardLayout::Planeswalker,
            loyalty: Some("3".to_owned()),
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Chronicle of Jarilo".to_owned(),
            set_code: "SHW".to_owned(),
            type_line: "Enchantment \u{2014} Saga".to_owned(),
            mana_cost: Some("{1}{W}".to_owned()),
            oracle_text: "I \u{2014} Search your library for a Plains card.\nII \u{2014} Creatures you control get +1/+1 until end of turn.".to_owned(),
            layout: CardLayout::Saga,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Invasion of Belobog".to_owned(),
            set_code: "SHW".to_owned(),
            type_line: "Battle \u{2014} Siege".to_owned(),
            mana_cost: Some("{3}{R}".to_owned()),
            oracle_text: "When Invasion of Belobog enters, it deals 3 damage to any target.".to_owned(),
            layout: CardLayout::Battle,
            loyalty: None,
            defense: Some("5".to_owned()),
            keywords: Vec::new(),
            has_back_face: true,
        },
        CardBlueprintInput {
            card_name: "Cinderframe Pilot // Complete Ignition".to_owned(),
            set_code: "SHW".to_owned(),
            type_line: "Legendary Creature \u{2014} Soldier".to_owned(),
            mana_cost: Some("{2}{R}".to_owned()),
            oracle_text: "When Cinderframe Pilot attacks, transform it.".to_owned(),
            layout: CardLayout::TransformDfc,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: true,
        },
        CardBlueprintInput {
            card_name: "Starlight Greaves".to_owned(),
            set_code: "SHW".to_owned(),
            type_line: "Artifact \u{2014} Equipment".to_owned(),
            mana_cost: Some("{2}".to_owned()),
            oracle_text: "Equipped creature gets +2/+1.\nEquip {2}".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: vec!["Equip".to_owned()],
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Echoing Recall".to_owned(),
            set_code: "SHW".to_owned(),
            type_line: "Instant".to_owned(),
            mana_cost: Some("{1}{R}".to_owned()),
            oracle_text: "Echoing Recall deals 2 damage to any target.\nFlashback {3}{R}".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: vec!["Flashback".to_owned()],
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Aegis Veil Ward".to_owned(),
            set_code: "SHW".to_owned(),
            type_line: "Enchantment \u{2014} Aura".to_owned(),
            mana_cost: Some("{1}{W}".to_owned()),
            oracle_text: "If damage would be dealt to enchanted creature, prevent that damage instead.".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: vec!["Enchant".to_owned()],
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Mirage of Opalescence".to_owned(),
            set_code: "SHW".to_owned(),
            type_line: "Enchantment".to_owned(),
            mana_cost: Some("{2}{W}{W}".to_owned()),
            oracle_text: "Each other non-Aura enchantment is a creature with base power and toughness equal to its mana value.\nWhenever an enchantment enters, draw a card.".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Infinite Tale".to_owned(),
            set_code: "SHW".to_owned(),
            type_line: "Sorcery".to_owned(),
            mana_cost: Some("{W}{W}".to_owned()),
            oracle_text: "Players play a Magic subgame, using their libraries as their decks. Each player who doesn't win the subgame loses half their life, rounded up.".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Temporal Reset Engine".to_owned(),
            set_code: "SHW".to_owned(),
            type_line: "Sorcery".to_owned(),
            mana_cost: Some("{7}".to_owned()),
            oracle_text: "Restart the game, leaving in exile all non-Aura permanent cards exiled with Temporal Reset Engine.".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Tidebreaker Wager".to_owned(),
            set_code: "SHW".to_owned(),
            type_line: "Sorcery".to_owned(),
            mana_cost: Some("{2}{R}".to_owned()),
            oracle_text: "Flip a coin. If you win the flip, draw two cards.".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
    ]
}

/// Compiles [`canonical_showcase_batch`] into a [`UniversalCardBatchReport`].
#[must_use]
pub fn compile_universal_card_batch_showcase() -> UniversalCardBatchReport {
    let batch = canonical_showcase_batch();
    compile_universal_card_batch(&batch)
}

#[cfg(test)]
mod tests {
    use ef_mtg_importer::{ImportFormat, RawImportCard, RawImportFace};
    use ef_mtg_oracle::wild_showcase_catalog;

    use super::*;

    #[test]
    fn showcase_covers_all_twelve_mechanic_binding_families() {
        let report = compile_universal_card_batch_showcase();
        assert_eq!(report.total_cards, canonical_showcase_batch().len());
        assert_eq!(
            report.covered_mechanic_families.len(),
            MechanicBindingKind::ALL.len(),
            "covered={:?}",
            report.covered_mechanic_families
        );
        for kind in MechanicBindingKind::ALL {
            assert!(
                report.covered_mechanic_families.contains(&kind),
                "missing mechanic binding family: {kind:?}"
            );
            assert!(
                report
                    .mechanic_family_counts
                    .get(kind.as_str())
                    .copied()
                    .unwrap_or(0)
                    >= 1,
                "count for {kind:?} should be >= 1"
            );
        }
    }

    #[test]
    fn empty_batch_reports_zero_counts_and_hundred_pct() {
        let report = compile_universal_card_batch(&[]);
        assert_eq!(report.total_cards, 0);
        assert_eq!(report.full_coverage_count, 0);
        assert_eq!(report.partial_coverage_count, 0);
        assert_eq!(report.outlier_count, 0);
        assert!((report.full_coverage_pct - 100.0).abs() < f32::EPSILON);
        assert!((report.compiled_or_partial_pct - 100.0).abs() < f32::EPSILON);
        assert!(report.specs.is_empty());
        assert!(prioritize_outliers(&report).is_empty());
    }

    #[test]
    fn coverage_percentages_match_exact_counts() {
        let report = compile_universal_card_batch_showcase();
        let sum = report.full_coverage_count + report.partial_coverage_count + report.outlier_count;
        assert_eq!(sum, report.total_cards);
        let expected_full = (report.full_coverage_count as f32 / report.total_cards as f32) * 100.0;
        let expected_compiled = ((report.full_coverage_count + report.partial_coverage_count)
            as f32
            / report.total_cards as f32)
            * 100.0;
        assert!((report.full_coverage_pct - expected_full).abs() < 1e-4);
        assert!((report.compiled_or_partial_pct - expected_compiled).abs() < 1e-4);
    }

    #[test]
    fn compilation_and_hash_are_deterministic() {
        let a = compile_universal_card_batch_showcase();
        let b = compile_universal_card_batch_showcase();
        assert_eq!(a, b);
        assert_eq!(a.report_hash, b.report_hash);
        assert_eq!(prioritize_outliers(&a), prioritize_outliers(&b));
    }

    #[test]
    fn mana_and_tap_abilities_both_bind_on_dual_purpose_artifact() {
        let report = compile_universal_card_batch_showcase();
        let beacon = report
            .specs
            .iter()
            .find(|s| s.card_name == "Astral Relay Beacon")
            .expect("beacon spec missing");
        assert!(beacon.bindings.contains(&MechanicBindingKind::ManaAbility));
        assert!(beacon.bindings.contains(&MechanicBindingKind::TapAbility));
        assert_eq!(beacon.coverage_tier, CoverageTier::FullExecutable);
        assert!(beacon.cr_citations.iter().any(|c| c.contains("605")));
        assert!(beacon.cr_citations.iter().any(|c| c.contains("602")));
    }

    #[test]
    fn planeswalker_saga_and_battle_emit_exact_mechanics_citations() {
        let report = compile_universal_card_batch_showcase();
        let pw = report
            .specs
            .iter()
            .find(|s| s.card_name == "Trailblaze Archivist")
            .expect("planeswalker missing");
        assert!(
            pw.bindings
                .contains(&MechanicBindingKind::PlaneswalkerLoyalty)
        );
        assert!(pw.cr_citations.iter().any(|c| c.contains("704.5i")));

        let saga = report
            .specs
            .iter()
            .find(|s| s.card_name == "Chronicle of Jarilo")
            .expect("saga missing");
        assert!(saga.bindings.contains(&MechanicBindingKind::SagaChapter));
        assert!(saga.cr_citations.iter().any(|c| c.contains("704.5s")));

        let battle = report
            .specs
            .iter()
            .find(|s| s.card_name == "Invasion of Belobog")
            .expect("battle missing");
        assert!(battle.bindings.contains(&MechanicBindingKind::BattleSiege));
        assert!(battle.bindings.contains(&MechanicBindingKind::MdfcOrTdfc));
        assert!(battle.cr_citations.iter().any(|c| c.contains("704.5v")));
    }

    #[test]
    fn aura_equipment_alt_cost_replacement_and_layer_bind() {
        let report = compile_universal_card_batch_showcase();
        let equip = report
            .specs
            .iter()
            .find(|s| s.card_name == "Starlight Greaves")
            .expect("equipment missing");
        assert!(
            equip
                .bindings
                .contains(&MechanicBindingKind::AuraOrEquipment)
        );
        assert!(
            equip
                .bindings
                .contains(&MechanicBindingKind::ContinuousLayer)
        );

        let fb = report
            .specs
            .iter()
            .find(|s| s.card_name == "Echoing Recall")
            .expect("flashback missing");
        assert!(fb.bindings.contains(&MechanicBindingKind::AltCost));
        assert!(fb.cr_citations.iter().any(|c| c.contains("702.34")));

        let ward = report
            .specs
            .iter()
            .find(|s| s.card_name == "Aegis Veil Ward")
            .expect("aura ward missing");
        assert!(
            ward.bindings
                .contains(&MechanicBindingKind::AuraOrEquipment)
        );
        assert!(
            ward.bindings
                .contains(&MechanicBindingKind::ReplacementEffect)
        );
    }

    #[test]
    fn subgame_card_flags_partial_outlier_with_cr_727() {
        let report = compile_universal_card_batch_showcase();
        let sub = report
            .specs
            .iter()
            .find(|s| s.card_name == "Infinite Tale")
            .expect("subgame card missing");
        assert!(sub.bindings.contains(&MechanicBindingKind::Subgame));
        assert_eq!(sub.coverage_tier, CoverageTier::PartialNeedsOutlier);
        assert!(sub.cr_citations.iter().any(|c| c.contains("727")));
        assert!(sub.outlier_reason.is_some());
    }

    #[test]
    fn generated_rust_stub_lines_include_test_skeleton_and_outlier_todo() {
        let report = compile_universal_card_batch_showcase();
        let sub = report
            .specs
            .iter()
            .find(|s| s.card_name == "Infinite Tale")
            .expect("subgame card missing");
        assert_eq!(sub.generated_test_name, "test_card_infinite_tale");
        let joined = sub.rust_stub_lines.join("\n");
        assert!(joined.contains("#[test]"));
        assert!(joined.contains("fn test_card_infinite_tale()"));
        assert!(joined.contains("TODO(outlier)"));
        assert!(joined.contains("subgame"));
    }

    #[test]
    fn sanitize_ident_handles_punctuation_and_empty_names() {
        let batch = vec![
            CardBlueprintInput {
                card_name: "Alpha / Beta \u{2014} Gamma!".to_owned(),
                set_code: "TST".to_owned(),
                type_line: "Instant".to_owned(),
                mana_cost: Some("{U}".to_owned()),
                oracle_text: "Draw a card.".to_owned(),
                layout: CardLayout::Split,
                loyalty: None,
                defense: None,
                keywords: Vec::new(),
                has_back_face: false,
            },
            CardBlueprintInput {
                card_name: "!!!".to_owned(),
                set_code: "TST".to_owned(),
                type_line: "Instant".to_owned(),
                mana_cost: Some("{R}".to_owned()),
                oracle_text: "Draw a card.".to_owned(),
                layout: CardLayout::Normal,
                loyalty: None,
                defense: None,
                keywords: Vec::new(),
                has_back_face: false,
            },
        ];
        let report = compile_universal_card_batch(&batch);
        assert_eq!(
            report.specs[0].generated_test_name,
            "test_card_alpha_beta_gamma"
        );
        assert_eq!(report.specs[1].generated_test_name, "test_card_unnamed");
    }

    #[test]
    fn prioritize_outliers_orders_by_priority_then_card_name() {
        let report = UniversalCardBatchReport {
            total_cards: 5,
            full_coverage_count: 1,
            partial_coverage_count: 3,
            outlier_count: 1,
            full_coverage_pct: 20.0,
            compiled_or_partial_pct: 80.0,
            mechanic_family_counts: Default::default(),
            covered_mechanic_families: Vec::new(),
            specs: vec![
                CompiledCardSpec {
                    card_name: "Zeta Coin".to_owned(),
                    set_code: "TST".to_owned(),
                    coverage_tier: CoverageTier::PartialNeedsOutlier,
                    bindings: vec![MechanicBindingKind::Trigger],
                    cr_citations: vec!["CR 705".to_owned()],
                    generated_test_name: "test_card_zeta_coin".to_owned(),
                    rust_stub_lines: Vec::new(),
                    outlier_reason: Some("exotic edge-case mechanic: coin-flip".to_owned()),
                },
                CompiledCardSpec {
                    card_name: "Beta Subgame".to_owned(),
                    set_code: "TST".to_owned(),
                    coverage_tier: CoverageTier::PartialNeedsOutlier,
                    bindings: vec![MechanicBindingKind::Subgame],
                    cr_citations: vec!["CR 727".to_owned()],
                    generated_test_name: "test_card_beta_subgame".to_owned(),
                    rust_stub_lines: Vec::new(),
                    outlier_reason: Some("recursive subgame".to_owned()),
                },
                CompiledCardSpec {
                    card_name: "Delta Layer".to_owned(),
                    set_code: "TST".to_owned(),
                    coverage_tier: CoverageTier::PartialNeedsOutlier,
                    bindings: vec![MechanicBindingKind::ContinuousLayer],
                    cr_citations: vec!["CR 613.8".to_owned()],
                    generated_test_name: "test_card_delta_layer".to_owned(),
                    rust_stub_lines: Vec::new(),
                    outlier_reason: Some("layer dependency loop".to_owned()),
                },
                CompiledCardSpec {
                    card_name: "Omega Restart".to_owned(),
                    set_code: "TST".to_owned(),
                    coverage_tier: CoverageTier::OutlierStubOnly,
                    bindings: Vec::new(),
                    cr_citations: vec!["CR 726".to_owned()],
                    generated_test_name: "test_card_omega_restart".to_owned(),
                    rust_stub_lines: Vec::new(),
                    outlier_reason: Some(
                        "requires core rules primitive: restart the game".to_owned(),
                    ),
                },
                CompiledCardSpec {
                    card_name: "Alpha Clean".to_owned(),
                    set_code: "TST".to_owned(),
                    coverage_tier: CoverageTier::FullExecutable,
                    bindings: vec![MechanicBindingKind::ManaAbility],
                    cr_citations: vec!["CR 605".to_owned()],
                    generated_test_name: "test_card_alpha_clean".to_owned(),
                    rust_stub_lines: Vec::new(),
                    outlier_reason: None,
                },
            ],
            report_hash: 0,
        };

        let tasks = prioritize_outliers(&report);
        assert_eq!(tasks.len(), 4);
        assert_eq!(tasks[0].priority, OutlierPriority::P0RulesPrimitive);
        assert_eq!(tasks[0].card_name, "Omega Restart");
        assert_eq!(tasks[0].suggested_crate, "ef-mtg-rules");
        assert_eq!(tasks[1].priority, OutlierPriority::P1ReplacementOrLayer);
        assert_eq!(tasks[1].card_name, "Delta Layer");
        assert_eq!(tasks[1].suggested_crate, "ef-mtg-subgames");
        assert_eq!(tasks[2].priority, OutlierPriority::P2SubgameOrRecursive);
        assert_eq!(tasks[2].card_name, "Beta Subgame");
        assert_eq!(tasks[3].priority, OutlierPriority::P3FlavorOrEdgeCase);
        assert_eq!(tasks[3].card_name, "Zeta Coin");
    }

    #[test]
    fn prioritize_outliers_breaks_ties_alphabetically() {
        let report = UniversalCardBatchReport {
            total_cards: 2,
            full_coverage_count: 0,
            partial_coverage_count: 2,
            outlier_count: 0,
            full_coverage_pct: 0.0,
            compiled_or_partial_pct: 100.0,
            mechanic_family_counts: Default::default(),
            covered_mechanic_families: Vec::new(),
            specs: vec![
                CompiledCardSpec {
                    card_name: "Zephyr Flip".to_owned(),
                    set_code: "TST".to_owned(),
                    coverage_tier: CoverageTier::PartialNeedsOutlier,
                    bindings: Vec::new(),
                    cr_citations: vec!["CR 705".to_owned()],
                    generated_test_name: "test_card_zephyr_flip".to_owned(),
                    rust_stub_lines: Vec::new(),
                    outlier_reason: Some("coin-flip".to_owned()),
                },
                CompiledCardSpec {
                    card_name: "Amber Flip".to_owned(),
                    set_code: "TST".to_owned(),
                    coverage_tier: CoverageTier::PartialNeedsOutlier,
                    bindings: Vec::new(),
                    cr_citations: vec!["CR 705".to_owned()],
                    generated_test_name: "test_card_amber_flip".to_owned(),
                    rust_stub_lines: Vec::new(),
                    outlier_reason: Some("coin-flip".to_owned()),
                },
            ],
            report_hash: 0,
        };
        let tasks = prioritize_outliers(&report);
        assert_eq!(tasks[0].card_name, "Amber Flip");
        assert_eq!(tasks[1].card_name, "Zephyr Flip");
    }

    #[test]
    fn serde_round_trip_preserves_report_and_worklist() {
        let report = compile_universal_card_batch_showcase();
        let json = serde_json::to_string(&report).expect("serialize report");
        let decoded: UniversalCardBatchReport =
            serde_json::from_str(&json).expect("deserialize report");
        assert_eq!(report, decoded);

        let tasks = prioritize_outliers(&report);
        let tasks_json = serde_json::to_string(&tasks).expect("serialize tasks");
        let decoded_tasks: Vec<OutlierTask> =
            serde_json::from_str(&tasks_json).expect("deserialize tasks");
        assert_eq!(tasks, decoded_tasks);
    }

    #[test]
    fn bridges_oracle_showcase_catalog_and_raw_import_cards() {
        let oracle_cards = wild_showcase_catalog();
        assert_eq!(oracle_cards.len(), 26);
        let blueprints: Vec<CardBlueprintInput> = oracle_cards
            .iter()
            .map(|c| CardBlueprintInput::from_compiled_oracle(c, "ORC"))
            .collect();
        let report = compile_universal_card_batch(&blueprints);
        assert_eq!(report.total_cards, 26);
        assert!(
            report
                .covered_mechanic_families
                .contains(&MechanicBindingKind::Subgame)
        );
        let worklist = prioritize_outliers(&report);
        assert!(!worklist.is_empty());

        let raw = RawImportCard {
            name: "Guilded Signet".to_owned(),
            set_code: "IMP".to_owned(),
            collector_number: "001".to_owned(),
            layout: CardLayout::Normal,
            color_identity: vec!["W".to_owned()],
            keywords: Vec::new(),
            faces: vec![RawImportFace {
                name: "Guilded Signet".to_owned(),
                mana_cost: Some("{2}".to_owned()),
                type_line: "Artifact".to_owned(),
                oracle_text: "{T}: Add {W}.".to_owned(),
                power: None,
                toughness: None,
                loyalty: None,
                defense: None,
                keywords: Vec::new(),
                color_identity: vec!["W".to_owned()],
            }],
        };
        let _ = ImportFormat::CustomHsrSet;
        let imp_report = compile_universal_card_batch(&[CardBlueprintInput::from_raw_import(&raw)]);
        assert_eq!(imp_report.total_cards, 1);
        assert!(
            imp_report.specs[0]
                .bindings
                .contains(&MechanicBindingKind::ManaAbility)
        );
    }

    #[test]
    fn engine_binding_health_confirms_mechanics_and_subgame_bridges() {
        let health = check_engine_binding_health();
        assert_eq!(health.mechanics_checks_total, 7);
        assert!(health.mechanics_all_passed);
        assert!(health.subgame_bridge_ready);
    }

    #[test]
    fn modal_dfc_layout_binds_mdfc_and_cr_712_14a() {
        let input = CardBlueprintInput {
            card_name: "Skyline Spires // Skyline Study".to_owned(),
            set_code: "TST".to_owned(),
            type_line: "Land".to_owned(),
            mana_cost: None,
            oracle_text: "{T}: Add {U}.".to_owned(),
            layout: CardLayout::ModalDfc,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: true,
        };
        let report = compile_universal_card_batch(&[input]);
        let spec = &report.specs[0];
        assert!(spec.bindings.contains(&MechanicBindingKind::MdfcOrTdfc));
        assert!(spec.bindings.contains(&MechanicBindingKind::ManaAbility));
        assert!(spec.cr_citations.iter().any(|c| c == "CR 712.14a"));
    }

    #[test]
    fn showcase_worklist_contains_all_expected_outlier_cards() {
        let report = compile_universal_card_batch_showcase();
        let tasks = prioritize_outliers(&report);
        let names: Vec<&str> = tasks.iter().map(|t| t.card_name.as_str()).collect();
        assert!(names.contains(&"Temporal Reset Engine"));
        assert!(names.contains(&"Infinite Tale"));
        assert!(names.contains(&"Tidebreaker Wager"));
        // Verify non-decreasing priority ordering.
        for window in tasks.windows(2) {
            assert!(
                (window[0].priority, window[0].card_name.as_str())
                    <= (window[1].priority, window[1].card_name.as_str())
            );
        }
    }
}
