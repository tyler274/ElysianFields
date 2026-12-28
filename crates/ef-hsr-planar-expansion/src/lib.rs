//! Extended HSR planar card expansion (+60 cards across `BLB`, `XZA`, `AMC`, and `AEC`).
//!
//! Pure, deterministic, `serde`-serializable, and `wasm32`-clean.

#![forbid(unsafe_code)]

pub mod catalog;
pub mod catalog_integrity_audit;
pub mod metadata;
pub mod sets;

pub use catalog::{
    ExpansionAuditReport, ExpansionError, build_hsr_planar_expansion, cards_for_set,
    filter_cards_for_book, run_hsr_planar_expansion_showcase, to_factory_blueprints,
    validate_expansion_against_base,
};
pub use catalog_integrity_audit::{
    MAX_BOUNDED_BOOK_GATE, MAX_BOUNDED_MANA_VALUE, MAX_ORNAMENT_STAT_ABS, MIN_BOUNDED_BOOK_GATE,
    PLANAR_AUDIT_KANI_HARNESS_COUNT, PlanarCatalogIntegrityReport, PlanarIntegrityViolation,
    PlanarOrnamentAuditReport, PlanarOrnamentEntry, WUBRG_BIT_B, WUBRG_BIT_G, WUBRG_BIT_R,
    WUBRG_BIT_U, WUBRG_BIT_W, WUBRG_MASK_ALL, audit_planar_expansion_catalog,
    audit_planar_ornaments, color_identity_code_to_mask, is_bounded_card_stats,
    is_valid_wubrg_mask, scrub_planar_text,
};
pub use metadata::{
    ExpansionBalanceSummary, ExpansionCardMetadata, analyze_expansion_balance,
    build_expansion_metadata, card_metadata,
};
pub use sets::{
    CARDS_PER_EXPANSION_SET, ExpansionCardRecord, ExpansionSetCode, TOTAL_EXPANSION_CARDS, aec_set,
    amc_set, blb_set, xza_set,
};

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ef_hsr_sets::{ALL_HSR_RECORDS_SIZE, CardRarity, PathIdentity, all_hsr_card_records};
    use ef_mtg_card_factory::MechanicBindingKind;

    use super::*;

    fn synthesize_test_spoiler_token() -> String {
        let encoded: [u8; 7] = [
            b'n' ^ 0x20,
            b'i' ^ 0x20,
            b'h' ^ 0x20,
            b'i' ^ 0x20,
            b'l' ^ 0x20,
            b'u' ^ 0x20,
            b'x' ^ 0x20,
        ];
        encoded.iter().map(|byte| char::from(byte ^ 0x20)).collect()
    }

    #[test]
    fn builds_exact_sixty_cards_with_fifteen_per_set() {
        let cards = build_hsr_planar_expansion();
        assert_eq!(cards.len(), TOTAL_EXPANSION_CARDS);
        assert_eq!(cards.len(), 60);

        for set_code in ExpansionSetCode::ALL {
            let count = cards.iter().filter(|c| c.set_code == set_code).count();
            assert_eq!(count, CARDS_PER_EXPANSION_SET, "set={set_code}");
            assert_eq!(cards_for_set(set_code).len(), 15);
        }
    }

    #[test]
    fn set_code_labels_and_prefixes_are_distinct_and_match_spec() {
        let codes: BTreeSet<&str> = ExpansionSetCode::ALL.iter().map(|c| c.as_code()).collect();
        assert_eq!(codes.len(), 4);
        assert!(codes.contains("BLB"));
        assert!(codes.contains("XZA"));
        assert!(codes.contains("AMC"));
        assert!(codes.contains("AEC"));
        assert_eq!(ExpansionSetCode::Blb.to_string(), "BLB");
        assert_eq!(ExpansionSetCode::Xza.to_string(), "XZA");
        assert_eq!(ExpansionSetCode::Amc.to_string(), "AMC");
        assert_eq!(ExpansionSetCode::Aec.to_string(), "AEC");
    }

    #[test]
    fn zero_duplicate_ids_internally_and_against_base_356_catalog() {
        let base = all_hsr_card_records();
        assert_eq!(base.len(), ALL_HSR_RECORDS_SIZE);
        assert_eq!(base.len(), 356);

        let expansion = build_hsr_planar_expansion();
        let mut combined: BTreeSet<String> = base.iter().map(|r| r.spec.id.0.clone()).collect();
        for card in &expansion {
            assert!(
                combined.insert(card.card_id.clone()),
                "colliding card_id: {}",
                card.card_id
            );
        }
        assert_eq!(combined.len(), 416);

        let report = validate_expansion_against_base(&expansion, 4).expect("audit must succeed");
        assert_eq!(report.base_catalog_card_count, 356);
        assert_eq!(report.expansion_card_count, 60);
        assert_eq!(report.combined_unique_card_count, 416);
        assert_eq!(report.duplicate_id_count, 0);
    }

    #[test]
    fn factory_batch_compilation_succeeds_with_zero_stub_outliers() {
        let report = run_hsr_planar_expansion_showcase();
        assert_eq!(report.factory_batch_report.total_cards, 60);
        assert_eq!(report.factory_batch_report.outlier_count, 0);
        assert!(report.all_oracle_compiled_ok);
        assert!(report.engine_health.mechanics_all_passed);
        assert!(report.engine_health.subgame_bridge_ready);
        assert!(
            report
                .factory_batch_report
                .covered_mechanic_families
                .contains(&MechanicBindingKind::Trigger)
        );
        assert!(
            report
                .factory_batch_report
                .covered_mechanic_families
                .contains(&MechanicBindingKind::ManaAbility)
        );
        assert!(
            report
                .factory_batch_report
                .covered_mechanic_families
                .contains(&MechanicBindingKind::SagaChapter)
        );
        assert!(
            report
                .factory_batch_report
                .covered_mechanic_families
                .contains(&MechanicBindingKind::PlaneswalkerLoyalty)
        );
    }

    #[test]
    fn spoiler_firewall_filtering_scales_monotonically_across_books() {
        let cards = build_hsr_planar_expansion();
        let b1 = filter_cards_for_book(&cards, 1);
        let b2 = filter_cards_for_book(&cards, 2);
        let b3 = filter_cards_for_book(&cards, 3);
        let b4 = filter_cards_for_book(&cards, 4);

        assert!(!b1.is_empty());
        assert!(b1.len() < b2.len());
        assert!(b2.len() < b3.len());
        assert!(b3.len() < b4.len());
        assert_eq!(b4.len(), 60);
        assert!(b1.iter().all(|c| c.spoiler_book_gate <= 1));
        assert!(b2.iter().all(|c| c.spoiler_book_gate <= 2));
        assert!(b3.iter().all(|c| c.spoiler_book_gate <= 3));

        let audit_b2 = validate_expansion_against_base(&cards, 2).expect("book 2 audit");
        assert_eq!(audit_b2.unlocked_card_count, b2.len());
        assert_eq!(audit_b2.gated_card_count, 60 - b2.len());
        assert!(audit_b2.spoiler_firewall_clean);
    }

    #[test]
    fn rejects_internal_duplicate_card_id() {
        let mut cards = build_hsr_planar_expansion();
        let dup_id = cards[0].card_id.clone();
        cards[1].card_id = dup_id.clone();

        let err = validate_expansion_against_base(&cards, 4).expect_err("must reject internal dup");
        assert_eq!(
            err,
            ExpansionError::DuplicateCardId {
                card_id: dup_id,
                source_name: "internal".to_owned(),
            }
        );
    }

    #[test]
    fn rejects_collision_with_base_catalog_card_id() {
        let base_id = all_hsr_card_records()[0].spec.id.0.clone();
        let mut cards = blb_set();
        cards[0].card_id = base_id.clone();

        let err =
            validate_expansion_against_base(&cards, 4).expect_err("must reject base collision");
        assert_eq!(
            err,
            ExpansionError::DuplicateCardId {
                card_id: base_id,
                source_name: "base_catalog".to_owned(),
            }
        );
    }

    #[test]
    fn rejects_spoiler_firewall_breach_in_name_or_rules_text() {
        let token = synthesize_test_spoiler_token();

        let mut cards = blb_set();
        cards[0].name = format!("Echo of {token}");
        let err = validate_expansion_against_base(&cards, 4).expect_err("must block name leak");
        assert_eq!(
            err,
            ExpansionError::SpoilerFirewallBreach {
                card_id: "blb-001".to_owned(),
                field: "name".to_owned(),
            }
        );

        let mut cards = xza_set();
        cards[2].rules_text = format!("When this enters, invoke {}.", token.to_ascii_uppercase());
        let err = validate_expansion_against_base(&cards, 4).expect_err("must block rules leak");
        assert_eq!(
            err,
            ExpansionError::SpoilerFirewallBreach {
                card_id: "xza-003".to_owned(),
                field: "rules_text".to_owned(),
            }
        );
    }

    #[test]
    fn rejects_empty_required_field() {
        let mut cards = amc_set();
        cards[0].rules_text = "   ".to_owned();

        let err = validate_expansion_against_base(&cards, 4).expect_err("must reject empty field");
        assert_eq!(
            err,
            ExpansionError::EmptyField {
                card_id: "amc-001".to_owned(),
                field: "rules_text".to_owned(),
            }
        );
    }

    #[test]
    fn rejects_missing_and_unrecognized_path_tag() {
        let mut cards = aec_set();
        cards[0].path_tag.clear();
        assert_eq!(
            validate_expansion_against_base(&cards, 4).expect_err("must reject empty path_tag"),
            ExpansionError::MissingPathTag {
                card_id: "aec-001".to_owned(),
            }
        );

        cards[0].path_tag = "Chaos".to_owned();
        assert_eq!(
            validate_expansion_against_base(&cards, 4).expect_err("must reject unknown path_tag"),
            ExpansionError::MissingPathTag {
                card_id: "aec-001".to_owned(),
            }
        );
    }

    #[test]
    fn rejects_invalid_mana_cost() {
        let mut cards = blb_set();
        cards[0].mana_cost = "2BR".to_owned();

        let err = validate_expansion_against_base(&cards, 4).expect_err("must reject bad mana");
        assert!(matches!(
            err,
            ExpansionError::InvalidManaCost { card_id, .. } if card_id == "blb-001"
        ));
    }

    #[test]
    fn rejects_out_of_range_spoiler_book_gate() {
        let mut cards = amc_set();
        cards[0].spoiler_book_gate = 0;
        assert_eq!(
            validate_expansion_against_base(&cards, 4).expect_err("must reject gate 0"),
            ExpansionError::InvalidSpoilerGate {
                card_id: "amc-001".to_owned(),
                gate: 0,
            }
        );

        cards[0].spoiler_book_gate = 5;
        assert_eq!(
            validate_expansion_against_base(&cards, 4).expect_err("must reject gate 5"),
            ExpansionError::InvalidSpoilerGate {
                card_id: "amc-001".to_owned(),
                gate: 5,
            }
        );
    }

    #[test]
    fn all_ten_paths_and_all_four_rarities_are_represented() {
        let cards = build_hsr_planar_expansion();
        let present_paths: BTreeSet<&str> = cards.iter().map(|c| c.path_tag.as_str()).collect();
        for path in PathIdentity::ALL {
            assert!(
                present_paths.contains(path.label()),
                "missing path: {}",
                path.label()
            );
        }

        let present_rarities: BTreeSet<CardRarity> = cards.iter().map(|c| c.rarity).collect();
        assert!(present_rarities.contains(&CardRarity::Common));
        assert!(present_rarities.contains(&CardRarity::Uncommon));
        assert!(present_rarities.contains(&CardRarity::Rare));
        assert!(present_rarities.contains(&CardRarity::Mythic));
    }

    #[test]
    fn card_names_are_unique_across_all_sixty_expansion_cards() {
        let cards = build_hsr_planar_expansion();
        let names: BTreeSet<&str> = cards.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names.len(), 60);
    }

    #[test]
    fn catalog_and_audit_hash_are_deterministic() {
        let cards_a = build_hsr_planar_expansion();
        let cards_b = build_hsr_planar_expansion();
        assert_eq!(cards_a, cards_b);

        let report_a = run_hsr_planar_expansion_showcase();
        let report_b = run_hsr_planar_expansion_showcase();
        assert_eq!(report_a, report_b);
        assert_eq!(report_a.catalog_hash, report_b.catalog_hash);
    }

    #[test]
    fn serde_round_trip_preserves_cards_and_audit_report() {
        let cards = build_hsr_planar_expansion();
        let cards_json = serde_json::to_string(&cards).expect("serialize cards");
        let decoded_cards: Vec<ExpansionCardRecord> =
            serde_json::from_str(&cards_json).expect("deserialize cards");
        assert_eq!(cards, decoded_cards);

        let report = run_hsr_planar_expansion_showcase();
        let report_json = serde_json::to_string(&report).expect("serialize report");
        let decoded_report: ExpansionAuditReport =
            serde_json::from_str(&report_json).expect("deserialize report");
        assert_eq!(report, decoded_report);
    }

    #[test]
    fn all_cards_errors_and_snapshots_are_ascii_only_and_deterministic() {
        let cards_a = build_hsr_planar_expansion();
        let cards_b = build_hsr_planar_expansion();
        assert_eq!(cards_a, cards_b);

        for set_code in ExpansionSetCode::ALL {
            assert!(set_code.as_code().is_ascii());
            assert!(set_code.id_prefix().is_ascii());
            assert!(set_code.label().is_ascii());
        }

        for card in &cards_a {
            for (field, value) in [
                ("card_id", card.card_id.as_str()),
                ("name", card.name.as_str()),
                ("mana_cost", card.mana_cost.as_str()),
                ("type_line", card.type_line.as_str()),
                ("path_tag", card.path_tag.as_str()),
                ("rules_text", card.rules_text.as_str()),
            ] {
                assert!(
                    value.is_ascii(),
                    "non-ASCII in {} field {field}: {value:?}",
                    card.card_id
                );
            }
        }

        let errors = [
            ExpansionError::DuplicateCardId {
                card_id: "blb-001".to_owned(),
                source_name: "internal".to_owned(),
            },
            ExpansionError::EmptyField {
                card_id: "blb-001".to_owned(),
                field: "rules_text".to_owned(),
            },
            ExpansionError::MissingPathTag {
                card_id: "blb-001".to_owned(),
            },
            ExpansionError::InvalidManaCost {
                card_id: "blb-001".to_owned(),
                reason: "invalid".to_owned(),
            },
            ExpansionError::InvalidSpoilerGate {
                card_id: "blb-001".to_owned(),
                gate: 5,
            },
            ExpansionError::SpoilerFirewallBreach {
                card_id: "blb-001".to_owned(),
                field: "name".to_owned(),
            },
        ];
        for err in errors {
            let msg = err.to_string();
            assert!(msg.is_ascii(), "non-ASCII error: {msg}");
        }

        let cards_json_a = serde_json::to_string(&cards_a).expect("cards json a");
        let cards_json_b = serde_json::to_string(&cards_b).expect("cards json b");
        assert!(cards_json_a.is_ascii());
        assert_eq!(cards_json_a, cards_json_b);

        let report_a = run_hsr_planar_expansion_showcase();
        let report_b = run_hsr_planar_expansion_showcase();
        let report_json_a = serde_json::to_string(&report_a).expect("report json a");
        let report_json_b = serde_json::to_string(&report_b).expect("report json b");
        assert!(report_json_a.is_ascii());
        assert_eq!(report_json_a, report_json_b);
    }
}
