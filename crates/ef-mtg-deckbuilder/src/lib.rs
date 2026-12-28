//! MTGA/Commander decklist import/export, deckbuilder filters, wildcards, London Mulligan, and sideboarding.
#![forbid(unsafe_code)]

pub mod canonical_rule0_validation;
pub mod commander_legality_and_admin_override;
pub mod deck_tester;
pub mod decklist;
pub mod filter;
pub mod mulligan;
pub mod rule0;
pub mod sideboard;
pub mod wildcards;

pub use canonical_rule0_validation::{
    AnteStarterExemption, CanonicalPairKind, CanonicalRule0Input, CanonicalRule0ValidationResult,
    DecklistViewerRole, Rule0CardSpec, WUBRG_CI_B, WUBRG_CI_G, WUBRG_CI_MASK, WUBRG_CI_R,
    WUBRG_CI_U, WUBRG_CI_W, can_read_decklist, evaluate_ante_starter_exemption, is_card_ci_legal,
    partner_ci_union, validate_canonical_rule0,
};
pub use commander_legality_and_admin_override::{
    ADMIN_OVERRIDE_KANI_HARNESS_COUNT, AdminOverrideAuditRecord, AdminOverrideConfig,
    AdminOverrideConfigError, AdminValidatedCard, CardBanMembership, DEFAULT_COMMANDER_COPY_LIMIT,
    DEFAULT_COMMANDER_DECK_SIZE, LegalityVerdict, MAX_ADMIN_COPY_LIMIT, MAX_HOUSE_RULE_TAG_BYTES,
    MAX_HOUSE_RULE_TAGS, MAX_OVERRIDE_DECK_SIZE, MIN_OVERRIDE_DECK_SIZE, OverrideValidationIssue,
    ServerAdminValidationReport, build_override_audit_record, check_override_bounds_pure,
    is_card_effectively_banned_pure, validate_admin_override_config,
    validate_commander_with_admin_overrides,
};
pub use deck_tester::{
    CompanionRequirement, DeckTester, DeckTesterAssertionResult, DeckTesterError,
};
pub use decklist::{
    BO1_MAX_WISHBOARD, COMMANDER_EXACT_TOTAL, CardCatalogSnapshot, CatalogCardEntry,
    DEFAULT_CONSTRUCTED_COPY_LIMIT, DeckEntry, DeckFormat, DeckLegalityIssue, DeckLegalityReport,
    DeckList, DeckParseError, DeckSection, HSR_STORY_DUEL_MAX_SIDEBOARD, LIMITED_MIN_MAINBOARD,
    LandKind, STANDARD_MAX_SIDEBOARD, STANDARD_MIN_MAINBOARD, export_decklist, is_basic_land_name,
    parse_decklist, validate_deck_legality,
};
pub use ef_hsr_sets::ascii_safe_display_text;
pub use filter::{
    ColorIdentityPipsSummary, ColorMatchMode, DeckAnalytics, DeckAnalyticsPreview, DeckQueryFilter,
    ManaCurveBucket, build_mana_curve_buckets, compute_color_identity_pips_summary,
    compute_deck_analytics, compute_deck_analytics_preview, filter_cards,
};
pub use mulligan::{
    DEFAULT_OPENING_HAND_SIZE, LondonMulliganState, MulliganError, MulliganPhase,
    MulliganSplitMixExt, OpeningHandResult, SplitMix64,
};
pub use rule0::{
    AnteRulesetMode, BanlistPolicy, CommanderPairingKind, DecklistVisibility, ForgedVariantPolicy,
    Rule0Diagnostic, Rule0DiagnosticCode, Rule0DiagnosticConfig, Rule0DiagnosticReport,
    Rule0DiagnosticSeverity, validate_deck_with_rule0,
};
pub use sideboard::{SideboardError, SideboardSwap, apply_sideboard_swap};
pub use wildcards::{MissingDeckCost, Rarity, WildcardBalances, WildcardError, WildcardLedger};

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality};

    use super::*;

    fn id_color(colors: &[Color]) -> ColorIdentity {
        colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
            acc.union(ColorIdentity::from_color(c))
        })
    }

    struct CardSeed<'a> {
        id: &'a str,
        name: &'a str,
        set_code: &'a str,
        colors: &'a [Color],
        mana_value: u32,
        rarity: Rarity,
        type_line: &'a str,
        land_kind: LandKind,
        commander_legality: CommanderLegality,
    }

    fn make_card(seed: CardSeed<'_>) -> CatalogCardEntry {
        let cid = id_color(seed.colors);
        let mut color_pips = BTreeMap::new();
        for &c in seed.colors {
            color_pips.insert(c, 1);
        }
        CatalogCardEntry {
            id: CardDefId::new(seed.id),
            name: seed.name.to_owned(),
            set_code: seed.set_code.to_owned(),
            collector_number: Some("1".to_owned()),
            color_identity: cid,
            colors: cid,
            mana_value: seed.mana_value,
            color_pips,
            rarity: seed.rarity,
            type_line: seed.type_line.to_owned(),
            oracle_text: format!("Sample text for {}.", seed.name),
            path_tag: None,
            land_kind: seed.land_kind,
            is_legendary: seed.commander_legality != CommanderLegality::NotEligible,
            commander_legality: seed.commander_legality,
        }
    }

    fn sample_catalog() -> CardCatalogSnapshot {
        let mut cards = vec![
            make_card(CardSeed {
                id: "bolt",
                name: "Lightning Bolt",
                set_code: "STA",
                colors: &[Color::Red],
                mana_value: 1,
                rarity: Rarity::Uncommon,
                type_line: "Instant",
                land_kind: LandKind::NonLand,
                commander_legality: CommanderLegality::NotEligible,
            }),
            make_card(CardSeed {
                id: "bear",
                name: "Astral Vanguard",
                set_code: "PEN",
                colors: &[Color::White],
                mana_value: 2,
                rarity: Rarity::Common,
                type_line: "Creature - Human Soldier",
                land_kind: LandKind::NonLand,
                commander_legality: CommanderLegality::NotEligible,
            }),
            make_card(CardSeed {
                id: "dragon",
                name: "Solar Dragon",
                set_code: "PEN",
                colors: &[Color::Red, Color::White],
                mana_value: 5,
                rarity: Rarity::Mythic,
                type_line: "Creature - Dragon",
                land_kind: LandKind::NonLand,
                commander_legality: CommanderLegality::NotEligible,
            }),
            make_card(CardSeed {
                id: "cmd-sunday",
                name: "Sunday, Harmonious Choir",
                set_code: "PEN",
                colors: &[Color::White, Color::Blue],
                mana_value: 4,
                rarity: Rarity::Mythic,
                type_line: "Legendary Creature - Halovian Conductor",
                land_kind: LandKind::NonLand,
                commander_legality: CommanderLegality::Single,
            }),
            make_card(CardSeed {
                id: "partner-a",
                name: "Topaz, Debt Collector",
                set_code: "PEN",
                colors: &[Color::Red],
                mana_value: 3,
                rarity: Rarity::Rare,
                type_line: "Legendary Creature - Merchant",
                land_kind: LandKind::NonLand,
                commander_legality: CommanderLegality::Partner,
            }),
            make_card(CardSeed {
                id: "partner-b",
                name: "Numby, Star Trotter",
                set_code: "PEN",
                colors: &[Color::White],
                mana_value: 2,
                rarity: Rarity::Rare,
                type_line: "Legendary Creature - Trotter",
                land_kind: LandKind::NonLand,
                commander_legality: CommanderLegality::Partner,
            }),
            make_card(CardSeed {
                id: "sol-ring",
                name: "Sol Ring",
                set_code: "CMM",
                colors: &[],
                mana_value: 1,
                rarity: Rarity::Uncommon,
                type_line: "Artifact",
                land_kind: LandKind::NonLand,
                commander_legality: CommanderLegality::NotEligible,
            }),
            make_card(CardSeed {
                id: "counter",
                name: "Dream Cancel",
                set_code: "PEN",
                colors: &[Color::Blue],
                mana_value: 3,
                rarity: Rarity::Common,
                type_line: "Instant",
                land_kind: LandKind::NonLand,
                commander_legality: CommanderLegality::NotEligible,
            }),
            make_card(CardSeed {
                id: "titan",
                name: "Stellaron Colossus",
                set_code: "PEN",
                colors: &[],
                mana_value: 8,
                rarity: Rarity::Mythic,
                type_line: "Artifact Creature - Construct",
                land_kind: LandKind::NonLand,
                commander_legality: CommanderLegality::NotEligible,
            }),
            make_card(CardSeed {
                id: "forest",
                name: "Forest",
                set_code: "JMP",
                colors: &[],
                mana_value: 0,
                rarity: Rarity::Common,
                type_line: "Basic Land - Forest",
                land_kind: LandKind::BasicLand,
                commander_legality: CommanderLegality::NotEligible,
            }),
            make_card(CardSeed {
                id: "plains",
                name: "Plains",
                set_code: "JMP",
                colors: &[],
                mana_value: 0,
                rarity: Rarity::Common,
                type_line: "Basic Land - Plains",
                land_kind: LandKind::BasicLand,
                commander_legality: CommanderLegality::NotEligible,
            }),
            make_card(CardSeed {
                id: "mountain",
                name: "Mountain",
                set_code: "JMP",
                colors: &[],
                mana_value: 0,
                rarity: Rarity::Common,
                type_line: "Basic Land - Mountain",
                land_kind: LandKind::BasicLand,
                commander_legality: CommanderLegality::NotEligible,
            }),
        ];

        cards[1].path_tag = Some("Harmony".to_owned());
        cards[2].path_tag = Some("Destruction".to_owned());
        cards[3].path_tag = Some("Harmony".to_owned());
        cards[7].oracle_text = "Counter target spell in the dreamscape.".to_owned();

        CardCatalogSnapshot::new(cards)
    }

    #[test]
    fn decklist_round_trip_is_lossless_with_comments_and_sections() {
        let raw = "\
# Commander deck sample
// Ignore double-slash comments too

Commander
1 Sunday, Harmonious Choir (PEN) 1

Companion
1 Astral Vanguard

Deck
4 Lightning Bolt (STA) 42
2 Forest
1 Sol Ring (CMM)

Sideboard
2 Dream Cancel (PEN) 1

Maybeboard
1 Solar Dragon (PEN) 1
";
        let parsed = parse_decklist(raw).expect("valid decklist");
        assert_eq!(parsed.commander_count(), 1);
        assert_eq!(parsed.total_in_section(DeckSection::Companion), 1);
        assert_eq!(parsed.mainboard_count(), 7);
        assert_eq!(parsed.sideboard_count(), 2);
        assert_eq!(parsed.total_in_section(DeckSection::Maybeboard), 1);
        assert_eq!(parsed.deck[0].set_code.as_deref(), Some("STA"));
        assert_eq!(parsed.deck[0].collector_number.as_deref(), Some("42"));
        assert_eq!(parsed.deck[1].set_code, None);
        assert_eq!(parsed.deck[2].set_code.as_deref(), Some("CMM"));
        assert_eq!(parsed.deck[2].collector_number, None);

        let exported = export_decklist(&parsed);
        let reparsed = parse_decklist(&exported).expect("reparse exported decklist");
        assert_eq!(parsed, reparsed);
    }

    #[test]
    fn parse_decklist_rejects_zero_and_malformed_lines() {
        let zero = parse_decklist("0 Forest");
        assert!(matches!(zero, Err(DeckParseError::ZeroQuantity { .. })));

        let bad = parse_decklist("not_a_number Bolt");
        assert!(matches!(bad, Err(DeckParseError::InvalidLine { .. })));
    }

    #[test]
    fn standard_legality_passes_valid_and_catches_copy_and_sideboard_violations() {
        let catalog = sample_catalog();
        let valid = parse_decklist(
            "Deck\n4 Lightning Bolt\n4 Astral Vanguard\n52 Mountain\n\nSideboard\n4 Dream Cancel\n11 Plains\n",
        )
        .expect("parse valid");
        let report = validate_deck_legality(&valid, DeckFormat::Standard60, &catalog);
        assert!(report.is_legal, "issues: {:?}", report.issues);
        assert_eq!(report.mainboard_count, 60);
        assert_eq!(report.sideboard_count, 15);

        let invalid = parse_decklist(
            "Deck\n3 Lightning Bolt\n52 Mountain\n\nSideboard\n2 Lightning Bolt\n14 Plains\n",
        )
        .expect("parse invalid");
        let report = validate_deck_legality(&invalid, DeckFormat::Standard60, &catalog);
        assert!(!report.is_legal);
        assert!(
            report
                .issues
                .iter()
                .any(|i| matches!(i, DeckLegalityIssue::MainboardTooSmall { .. }))
        );
        assert!(
            report
                .issues
                .iter()
                .any(|i| matches!(i, DeckLegalityIssue::SideboardTooLarge { .. }))
        );
        assert!(report.issues.iter().any(|i| matches!(
            i,
            DeckLegalityIssue::CopyLimitExceeded {
                card_name,
                actual_copies: 5,
                ..
            } if card_name == "Lightning Bolt"
        )));
    }

    #[test]
    fn commander_legality_checks_size_singleton_and_color_identity() {
        let catalog = sample_catalog();
        let mut deck = DeckList::new();
        deck.commander
            .push(DeckEntry::new(1, "Sunday, Harmonious Choir"));
        deck.deck.push(DeckEntry::new(1, "Sol Ring"));
        deck.deck.push(DeckEntry::new(98, "Plains"));

        let ok = validate_deck_legality(&deck, DeckFormat::Commander100, &catalog);
        assert!(ok.is_legal, "issues: {:?}", ok.issues);
        assert_eq!(
            ok.commander_identity,
            id_color(&[Color::White, Color::Blue])
        );

        // Introduce off-color Lightning Bolt (R) and duplicate Sol Ring.
        deck.deck[0] = DeckEntry::new(2, "Sol Ring");
        deck.deck.push(DeckEntry::new(1, "Lightning Bolt"));
        deck.deck[1] = DeckEntry::new(96, "Plains");

        let bad = validate_deck_legality(&deck, DeckFormat::Commander100, &catalog);
        assert!(!bad.is_legal);
        assert!(bad.issues.iter().any(|i| matches!(
            i,
            DeckLegalityIssue::ColorIdentityViolation { card_name, .. } if card_name == "Lightning Bolt"
        )));
        assert!(bad.issues.iter().any(|i| matches!(
            i,
            DeckLegalityIssue::CopyLimitExceeded {
                card_name,
                max_copies: 1,
                actual_copies: 2,
            } if card_name == "Sol Ring"
        )));
    }

    #[test]
    fn commander_partner_pairing_and_missing_commander_validation() {
        let catalog = sample_catalog();
        let mut partner_deck = DeckList::new();
        partner_deck
            .commander
            .push(DeckEntry::new(1, "Topaz, Debt Collector"));
        partner_deck
            .commander
            .push(DeckEntry::new(1, "Numby, Star Trotter"));
        partner_deck.deck.push(DeckEntry::new(1, "Lightning Bolt"));
        partner_deck.deck.push(DeckEntry::new(97, "Plains"));
        let report = validate_deck_legality(&partner_deck, DeckFormat::Commander100, &catalog);
        assert!(report.is_legal, "issues: {:?}", report.issues);

        let mut no_cmd = DeckList::new();
        no_cmd.deck.push(DeckEntry::new(100, "Plains"));
        let report = validate_deck_legality(&no_cmd, DeckFormat::Commander100, &catalog);
        assert!(report.issues.contains(&DeckLegalityIssue::MissingCommander));
    }

    #[test]
    fn limited_and_bo1_and_story_duel_format_thresholds() {
        let catalog = sample_catalog();
        let limited = parse_decklist("Deck\n6 Lightning Bolt\n34 Mountain\n").expect("parse");
        let rep = validate_deck_legality(&limited, DeckFormat::Limited40, &catalog);
        assert!(rep.is_legal, "Limited allows >4 copies: {:?}", rep.issues);

        let bo1 = parse_decklist("Deck\n60 Plains\n\nSideboard\n8 Mountain\n").expect("parse");
        let rep_bo1 = validate_deck_legality(&bo1, DeckFormat::Bo1Wishboard, &catalog);
        assert!(
            rep_bo1
                .issues
                .contains(&DeckLegalityIssue::SideboardTooLarge { max: 7, actual: 8 })
        );

        let story = parse_decklist("Deck\n40 Plains\n\nSideboard\n10 Mountain\n").expect("parse");
        assert!(validate_deck_legality(&story, DeckFormat::HsrStoryDuel, &catalog).is_legal);
    }

    #[test]
    fn filter_cards_supports_color_modes_mv_rarity_type_path_set_and_text() {
        let catalog = sample_catalog();
        let rw = id_color(&[Color::Red, Color::White]);

        let subset = filter_cards(
            catalog.cards(),
            &DeckQueryFilter {
                colors: Some(rw),
                color_match_mode: ColorMatchMode::SubsetOf,
                min_mana_value: Some(1),
                max_mana_value: Some(5),
                ..DeckQueryFilter::default()
            },
        );
        let names: Vec<&str> = subset.iter().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"Lightning Bolt"));
        assert!(names.contains(&"Astral Vanguard"));
        assert!(names.contains(&"Solar Dragon"));
        assert!(names.contains(&"Sol Ring"));
        assert!(!names.contains(&"Dream Cancel"));

        let exact_rw = filter_cards(
            catalog.cards(),
            &DeckQueryFilter {
                colors: Some(rw),
                color_match_mode: ColorMatchMode::Exact,
                rarities: vec![Rarity::Mythic],
                card_type: Some("dragon".to_owned()),
                path_tag: Some("destruction".to_owned()),
                set_code: Some("pen".to_owned()),
                ..DeckQueryFilter::default()
            },
        );
        assert_eq!(exact_rw.len(), 1);
        assert_eq!(exact_rw[0].name, "Solar Dragon");

        let oracle_hit = filter_cards(
            catalog.cards(),
            &DeckQueryFilter {
                text: Some("dreamscape".to_owned()),
                ..DeckQueryFilter::default()
            },
        );
        assert_eq!(oracle_hit.len(), 1);
        assert_eq!(oracle_hit[0].name, "Dream Cancel");
    }

    #[test]
    fn deck_analytics_computes_mana_curve_pips_types_and_avg_mv_excluding_lands() {
        let catalog = sample_catalog();
        let deck = parse_decklist(
            "Deck\n2 Lightning Bolt\n1 Astral Vanguard\n1 Solar Dragon\n1 Stellaron Colossus\n3 Plains\n",
        )
        .expect("parse");

        let analytics = compute_deck_analytics(&deck, &catalog);
        assert_eq!(analytics.total_cards, 8);
        assert_eq!(analytics.nonland_cards, 5);
        assert_eq!(analytics.land_cards, 3);
        assert_eq!(analytics.mana_curve, [0, 2, 1, 0, 0, 1, 0, 1]);
        assert_eq!(analytics.color_pips.get(&Color::Red).copied(), Some(3));
        assert_eq!(analytics.color_pips.get(&Color::White).copied(), Some(2));
        assert_eq!(analytics.type_breakdown.get("Instant").copied(), Some(2));
        assert_eq!(analytics.type_breakdown.get("Creature").copied(), Some(3));
        assert_eq!(analytics.type_breakdown.get("Land").copied(), Some(3));
        // (1*2 + 2*1 + 5*1 + 8*1) / 5 = 17 / 5 = 3.4
        assert!((analytics.average_mana_value - 3.4).abs() < 1e-9);
    }

    #[test]
    fn wildcard_ledger_computes_missing_and_rolls_back_atomically_on_shortfall() {
        let deck = parse_decklist("Deck\n6 Lightning Bolt\n2 Solar Dragon\n").expect("parse");
        let rarity_of = |name: &str| match name {
            "Solar Dragon" => Rarity::Mythic,
            _ => Rarity::Uncommon,
        };

        let mut owned = BTreeMap::new();
        owned.insert("Lightning Bolt".to_owned(), 1);
        let mut ledger = WildcardLedger::with_owned(WildcardBalances::new(0, 5, 0, 1), owned);

        // Non-singleton caps Lightning Bolt at 4, so missing = 3 Uncommon + 2 Mythic.
        let cost = ledger.compute_missing_cost(&deck, false, &rarity_of);
        assert_eq!(cost.required, WildcardBalances::new(0, 3, 0, 2));
        assert_eq!(cost.total_missing_copies, 5);

        let before = ledger.clone();
        let err = ledger
            .craft_missing_for_deck(&deck, false, &rarity_of)
            .expect_err("should fail on mythic shortfall");
        assert_eq!(
            err,
            WildcardError::InsufficientWildcards {
                rarity: Rarity::Mythic,
                needed: 2,
                available: 1,
            }
        );
        // Atomic rollback guarantee: neither balances nor owned copies changed.
        assert_eq!(ledger, before);

        // Add the missing mythic wildcard and craft cleanly.
        ledger.balances.add(Rarity::Mythic, 1);
        let crafted = ledger
            .craft_missing_for_deck(&deck, false, &rarity_of)
            .expect("atomic craft should succeed");
        assert_eq!(crafted.total_missing_copies, 5);
        assert_eq!(ledger.balances, WildcardBalances::new(0, 2, 0, 0));
        assert_eq!(ledger.owned_copies("Lightning Bolt"), 4);
        assert_eq!(ledger.owned_copies("Solar Dragon"), 2);

        // Singleton cap prevents crafting a second copy.
        let cap_err = ledger.craft_card("Sol Ring", Rarity::Uncommon, 2, true);
        assert!(matches!(
            cap_err,
            Err(WildcardError::OwnershipCapExceeded { cap: 1, .. })
        ));
    }

    #[test]
    fn london_mulligan_is_deterministic_and_enforces_exact_bottom_order() {
        let deck: Vec<String> = (1..=15).map(|i| format!("Card-{i:02}")).collect();

        let mut a = LondonMulliganState::new(deck.clone(), 42_007, false);
        let mut b = LondonMulliganState::new(deck, 42_007, false);
        let hand_a = a.draw_opening_hand().expect("draw a").to_vec();
        let hand_b = b.draw_opening_hand().expect("draw b").to_vec();
        assert_eq!(hand_a, hand_b);
        assert_eq!(hand_a.len(), 7);
        assert_eq!(a.required_bottom_count(), 0);

        // Take two mulligans -> must bottom 2 cards in chosen order.
        a.mulligan().expect("mull 1");
        let hand_after_2 = a.mulligan().expect("mull 2").to_vec();
        assert_eq!(hand_after_2.len(), 7);
        assert_eq!(a.required_bottom_count(), 2);

        let expected_first = hand_after_2[5].clone();
        let expected_second = hand_after_2[1].clone();

        assert!(matches!(
            a.keep(&[0]),
            Err(MulliganError::WrongBottomCount {
                expected: 2,
                actual: 1
            })
        ));
        assert!(matches!(
            a.keep(&[2, 2]),
            Err(MulliganError::DuplicateBottomIndex { index: 2 })
        ));
        assert!(matches!(
            a.keep(&[0, 9]),
            Err(MulliganError::OutOfBoundsBottomIndex {
                index: 9,
                hand_size: 7
            })
        ));

        let result = a.keep(&[5, 1]).expect("keep with ordered bottom");
        assert_eq!(result.hand.len(), 5);
        assert_eq!(result.mulligans_taken, 2);
        assert_eq!(
            result.bottomed_cards,
            vec![expected_first.clone(), expected_second.clone()]
        );
        let lib_len = result.library.len();
        assert_eq!(result.library[lib_len - 2], expected_first);
        assert_eq!(result.library[lib_len - 1], expected_second);
        assert_eq!(a.phase, MulliganPhase::Kept);
    }

    #[test]
    fn london_mulligan_supports_free_first_mulligan() {
        let deck: Vec<String> = (1..=12).map(|i| format!("Card-{i:02}")).collect();
        let mut state = LondonMulliganState::new(deck, 99, true);
        state.draw_opening_hand().expect("draw");
        state.mulligan().expect("free first mull");
        assert_eq!(state.required_bottom_count(), 0);

        state.mulligan().expect("second mull costs 1");
        assert_eq!(state.required_bottom_count(), 1);
        let kept = state.keep(&[0]).expect("keep 6");
        assert_eq!(kept.hand.len(), 6);
        assert_eq!(kept.mulligans_taken, 2);
    }

    #[test]
    fn sideboard_swap_conserves_combined_pool_and_enforces_limits() {
        let deck = parse_decklist(
            "Deck\n4 Lightning Bolt\n4 Astral Vanguard\n52 Mountain\n\nSideboard\n3 Dream Cancel\n2 Solar Dragon\n10 Plains\n",
        )
        .expect("parse");

        let swap = SideboardSwap {
            out_main: vec!["Lightning Bolt".to_owned(), "Astral Vanguard".to_owned()],
            in_sideboard: vec!["Dream Cancel".to_owned(), "Solar Dragon".to_owned()],
        };
        let swapped = apply_sideboard_swap(&deck, &swap, 60, 15).expect("valid swap");
        assert_eq!(swapped.mainboard_count(), 60);
        assert_eq!(swapped.sideboard_count(), 15);
        assert_eq!(
            swapped
                .deck
                .iter()
                .find(|e| e.name == "Lightning Bolt")
                .map(|e| e.quantity),
            Some(3)
        );
        assert_eq!(
            swapped
                .sideboard
                .iter()
                .find(|e| e.name == "Lightning Bolt")
                .map(|e| e.quantity),
            Some(1)
        );

        // Verify exact multiset conservation across combined pool.
        let mut before = BTreeMap::new();
        for e in deck.deck.iter().chain(deck.sideboard.iter()) {
            *before.entry(e.name.clone()).or_insert(0u32) += e.quantity;
        }
        let mut after = BTreeMap::new();
        for e in swapped.deck.iter().chain(swapped.sideboard.iter()) {
            *after.entry(e.name.clone()).or_insert(0u32) += e.quantity;
        }
        assert_eq!(before, after);

        // Taking out more than putting in drops mainboard below 60 and exceeds sideboard 15.
        let bad_swap = SideboardSwap {
            out_main: vec!["Mountain".to_owned()],
            in_sideboard: vec![],
        };
        assert!(matches!(
            apply_sideboard_swap(&deck, &bad_swap, 60, 15),
            Err(SideboardError::MainboardBelowMinimum {
                min_mainboard: 60,
                actual: 59
            })
        ));

        let missing = SideboardSwap {
            out_main: vec!["Solar Dragon".to_owned()],
            in_sideboard: vec![],
        };
        assert!(matches!(
            apply_sideboard_swap(&deck, &missing, 60, 15),
            Err(SideboardError::MissingFromMainboard { .. })
        ));
    }

    #[test]
    fn hsr_catalog_snapshot_loads_real_cards() {
        let catalog = CardCatalogSnapshot::from_hsr_catalog();
        assert!(!catalog.cards().is_empty());
        assert!(
            catalog
                .find_by_name("Stelle, Trailblazer of Destruction")
                .is_some()
        );
    }

    #[test]
    fn commander_rejects_ineligible_and_incompatible_pairs() {
        let catalog = sample_catalog();
        let mut ineligible = DeckList::new();
        ineligible.commander.push(DeckEntry::new(1, "Sol Ring"));
        ineligible.deck.push(DeckEntry::new(99, "Plains"));
        let rep = validate_deck_legality(&ineligible, DeckFormat::Commander100, &catalog);
        assert!(rep.issues.iter().any(|i| matches!(
            i,
            DeckLegalityIssue::IneligibleCommander { card_name } if card_name == "Sol Ring"
        )));

        let mut incompatible = DeckList::new();
        incompatible
            .commander
            .push(DeckEntry::new(1, "Sunday, Harmonious Choir"));
        incompatible
            .commander
            .push(DeckEntry::new(1, "Topaz, Debt Collector"));
        incompatible.deck.push(DeckEntry::new(98, "Plains"));
        let rep2 = validate_deck_legality(&incompatible, DeckFormat::Commander100, &catalog);
        assert!(
            rep2.issues
                .iter()
                .any(|i| matches!(i, DeckLegalityIssue::IncompatibleCommanders { .. }))
        );
    }

    #[test]
    fn london_mulligan_rejects_mulligan_past_zero_cards() {
        let deck: Vec<String> = (1..=4).map(|i| format!("C{i}")).collect();
        let mut state = LondonMulliganState::new(deck, 7, false).with_opening_hand_size(2);
        state.draw_opening_hand().expect("draw");
        state.mulligan().expect("mull to 1 bottom");
        state.mulligan().expect("mull to 2 bottom");
        assert!(matches!(
            state.mulligan(),
            Err(MulliganError::CannotMulliganFurther)
        ));
    }

    #[test]
    fn core_types_round_trip_through_serde_json() {
        let deck = parse_decklist("Commander\n1 Sunday, Harmonious Choir\n\nDeck\n1 Sol Ring\n")
            .expect("parse");
        let deck_json = serde_json::to_string(&deck).expect("serialize deck");
        let deck_back: DeckList = serde_json::from_str(&deck_json).expect("deserialize deck");
        assert_eq!(deck, deck_back);

        let state = LondonMulliganState::new(vec!["A".to_owned(), "B".to_owned()], 123, true);
        let state_json = serde_json::to_string(&state).expect("serialize mulligan");
        let state_back: LondonMulliganState =
            serde_json::from_str(&state_json).expect("deserialize mulligan");
        assert_eq!(state, state_back);
    }

    #[test]
    fn ascii_display_helpers_preserve_canonical_lookup_and_emit_ascii_only() {
        let catalog = CardCatalogSnapshot::from_hsr_catalog();
        assert!(!catalog.cards().is_empty());

        for card in catalog.cards() {
            assert!(
                card.display_name().is_ascii(),
                "non-ASCII display_name for {}: {}",
                card.id.as_str(),
                card.display_name()
            );
            assert!(
                card.display_type_line().is_ascii(),
                "non-ASCII display_type_line for {}: {}",
                card.id.as_str(),
                card.display_type_line()
            );
            assert!(
                card.display_oracle_text().is_ascii(),
                "non-ASCII display_oracle_text for {}: {}",
                card.id.as_str(),
                card.display_oracle_text()
            );
            assert!(
                !card.type_line.contains('\u{2014}'),
                "synthesized type_line for {} must not contain em-dash: {}",
                card.id.as_str(),
                card.type_line
            );
        }

        // Canonical lookup and ASCII display lookup must both resolve xlu-002.
        let by_canonical = catalog
            .find_by_name("Dan Heng \u{00B7} Imbibitor Lunae")
            .expect("canonical lookup for xlu-002");
        let by_ascii = catalog
            .find_by_name("Dan Heng | Imbibitor Lunae")
            .expect("ASCII display lookup for xlu-002");
        assert_eq!(by_canonical.id.as_str(), "xlu-002");
        assert_eq!(by_ascii.id.as_str(), "xlu-002");
        assert_eq!(by_canonical.name, "Dan Heng \u{00B7} Imbibitor Lunae");
        assert_eq!(by_canonical.display_name(), "Dan Heng | Imbibitor Lunae");
    }

    #[test]
    fn deterministic_deckbuilder_snapshot_is_ascii_only() {
        let mut catalog = sample_catalog();
        let mut cards = catalog.cards().to_vec();
        // Verify extract_primary_type still handles raw Unicode em-dash inputs.
        cards.push(make_card(CardSeed {
            id: "unicode-emdash-card",
            name: "Em-Dash Adept",
            set_code: "STA",
            colors: &[Color::Blue],
            mana_value: 2,
            rarity: Rarity::Common,
            type_line: "Creature \u{2014} Human Wizard",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::NotEligible,
        }));
        catalog = CardCatalogSnapshot::new(cards);

        let deck = parse_decklist(
            "Commander\n1 Sunday, Harmonious Choir (PEN) 1\n\nDeck\n1 Sol Ring (CMM) 1\n1 Em-Dash Adept (STA) 1\n97 Plains\n",
        )
        .expect("parse snapshot deck");
        let exported_a = export_decklist(&deck);
        let exported_b = export_decklist(&deck);
        assert_eq!(exported_a, exported_b);
        assert!(exported_a.is_ascii());

        let report_a = validate_deck_legality(&deck, DeckFormat::Commander100, &catalog);
        let report_b = validate_deck_legality(&deck, DeckFormat::Commander100, &catalog);
        assert_eq!(report_a, report_b);
        let report_json = serde_json::to_string_pretty(&report_a).expect("serialize report");
        assert!(report_json.is_ascii());
        assert!(report_a.is_legal, "issues: {:?}", report_a.issues);

        let analytics = compute_deck_analytics(&deck, &catalog);
        assert_eq!(analytics.type_breakdown.get("Creature").copied(), Some(2));
        let analytics_json = serde_json::to_string_pretty(&analytics).expect("serialize analytics");
        assert!(analytics_json.is_ascii());
    }

    #[test]
    fn hsr_catalog_entries_have_derived_non_zero_mana_values_for_nonlands() {
        let catalog = CardCatalogSnapshot::from_hsr_catalog();
        assert!(!catalog.cards().is_empty());

        for card in catalog.cards() {
            if card.is_land() {
                assert_eq!(
                    card.mana_value, 0,
                    "land {} must have mana_value 0",
                    card.name
                );
            } else {
                assert!(
                    card.mana_value >= 1,
                    "nonland HSR card {} must not default to mana_value 0",
                    card.name
                );
            }
        }

        let expected = [
            ("A Moment of Quiet", 2),
            ("AR - 1368", 2),
            ("AR-214", 3),
            ("Abrade", 2),
            ("Abusive Troupe Master", 3),
            ("Acheron, Emanator of Nihility", 5),
            ("Aether Vial", 1),
            ("Aetherflux Reservoir", 4),
            ("Brainstorm", 1),
            ("Swords to Plowshares", 1),
        ];
        for (name, mv) in expected {
            let entry = catalog
                .find_by_name(name)
                .unwrap_or_else(|| panic!("missing HSR catalog card {name}"));
            assert_eq!(entry.mana_value, mv, "unexpected mana_value for {name}");
        }
    }
}
