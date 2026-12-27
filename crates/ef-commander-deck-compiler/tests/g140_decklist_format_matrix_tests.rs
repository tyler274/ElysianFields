//! Commander Decklist Import / Export Format Matrix Tests (G140.9).
//!
//! Exercises the five target Commander decklist format families:
//! - Moxfield (`MoxfieldText`, `MoxfieldJson`)
//! - Archidekt (`ArchidektText`, `ArchidektCsv`, `ArchidektJson`)
//! - MTGO (`MtgoDek`, `MtgoText`)
//! - MTG Arena (`MtgaText`)
//! - EDHREC (`EdhrecText`)
//!
//! Verifies 100-card validation (exact 100 legal; 99 and 101 rejected), color identity
//! rejection, banlist enforcement, singleton enforcement, maybeboard exclusion, and
//! Lobby Admin Rule-0 override handling (unban, house ban precedence, color-identity
//! relaxation, and non-admin fail-closed authorization).

use ef_commander_deck_compiler::{
    CardCatalogResolver, CompilerError, CompilerOptions, DecklistFormat, compile_commander_deck,
    compile_from_imported_decklist, imported_to_compiler_input,
};
use ef_decklist_import::{
    DeckEntry, DeckSection, ImportedDecklist, export_decklist, import_decklist,
};
use ef_format_ruleset_engine::{CardIssue, DeckIssue, LobbyRulesetOverride, RulesetError};
use ef_mtg_rules::{Color, ColorIdentity};

/// Canonical five format variants representing Moxfield, Archidekt, MTGO, MTG Arena, and EDHREC.
const CANONICAL_FIVE_FORMATS: &[DecklistFormat] = &[
    DecklistFormat::MoxfieldText,
    DecklistFormat::ArchidektText,
    DecklistFormat::MtgoDek,
    DecklistFormat::MtgaText,
    DecklistFormat::EdhrecText,
];

/// All commander-preserving variants across the five target format families.
const COMMANDER_PRESERVING_MATRIX: &[DecklistFormat] = &[
    DecklistFormat::MoxfieldText,
    DecklistFormat::MoxfieldJson,
    DecklistFormat::ArchidektText,
    DecklistFormat::ArchidektCsv,
    DecklistFormat::ArchidektJson,
    DecklistFormat::MtgoDek,
    DecklistFormat::MtgaText,
    DecklistFormat::EdhrecText,
];

const TEST_DECK_TITLE: &str = "Krenko Format Matrix";

fn base_krenko_100() -> ImportedDecklist {
    let mut deck = ImportedDecklist::new(DecklistFormat::MoxfieldText, 100);
    deck.deck_name = Some(TEST_DECK_TITLE.to_owned());
    deck.push_entry(
        DeckSection::Commander,
        DeckEntry::new(1, "Krenko, Mob Boss"),
    );
    for (qty, name) in [
        (1, "Sol Ring"),
        (1, "Arcane Signet"),
        (1, "Command Tower"),
        (1, "Lightning Greaves"),
        (1, "Swiftfoot Boots"),
        (1, "Chaos Warp"),
        (1, "Blasphemous Act"),
        (92, "Mountain"),
    ] {
        deck.push_entry(DeckSection::Mainboard, DeckEntry::new(qty, name));
    }
    deck
}

fn replace_mountains(deck: &mut ImportedDecklist, delta_cards: u32, extra_cards: &[(u32, &str)]) {
    let mountain = deck
        .mainboard
        .iter_mut()
        .find(|e| e.raw_name == "Mountain")
        .expect("base deck contains Mountain");
    assert!(
        mountain.quantity > delta_cards,
        "base deck must retain positive Mountain count"
    );
    mountain.quantity -= delta_cards;
    for &(qty, name) in extra_cards {
        deck.push_entry(DeckSection::Mainboard, DeckEntry::new(qty, name));
    }
}

fn roundtrip_compile(
    deck: &ImportedDecklist,
    format: DecklistFormat,
    ruleset_override: Option<LobbyRulesetOverride>,
    options: &CompilerOptions,
) -> Result<ef_commander_deck_compiler::CompiledPlayableDeck, CompilerError> {
    let exported = export_decklist(deck, format);
    let mut imported = import_decklist(&exported, Some(format))
        .unwrap_or_else(|err| panic!("import failed for {format}: {err}"));
    imported.deck_name = Some(TEST_DECK_TITLE.to_owned());
    let mut input = imported_to_compiler_input(&imported);
    input.ruleset_override = ruleset_override;
    let resolver = CardCatalogResolver::default_offline();
    compile_commander_deck(&input, &resolver, options)
}

#[test]
fn matrix_five_formats_cross_export_import_preserves_100_card_legality_and_digest() {
    let base = base_krenko_100();
    assert_eq!(base.commander_deck_size(), 100);

    let baseline = compile_from_imported_decklist(&base, &CompilerOptions::default())
        .expect("baseline Krenko 100-card deck compiles legally");
    assert!(baseline.legality.is_legal);
    assert_eq!(baseline.total_cards(), 100);
    let expected_ci = ColorIdentity::from_color(Color::Red);
    assert_eq!(baseline.color_identity, expected_ci);

    for &format in COMMANDER_PRESERVING_MATRIX {
        let compiled = roundtrip_compile(&base, format, None, &CompilerOptions::default())
            .unwrap_or_else(|err| panic!("{format} must compile legally: {err}"));
        assert!(compiled.legality.is_legal, "{format}: expected legal deck");
        assert_eq!(compiled.total_cards(), 100, "{format}: card count drift");
        assert_eq!(
            compiled.color_identity, expected_ci,
            "{format}: color identity drift"
        );
        assert_eq!(
            compiled.commanders.len(),
            1,
            "{format}: expected 1 commander"
        );
        assert_eq!(
            compiled.commanders[0].name, "Krenko, Mob Boss",
            "{format}: commander mismatch"
        );
        assert_eq!(
            compiled.digest, baseline.digest,
            "{format}: compiled digest drifted from Moxfield baseline"
        );
    }

    // MTGO plain text does not serialize a commander header on export; it flattens all
    // 100 cards cleanly into mainboard. Header-assisted MTGO plain text compiles legally.
    let mtgo_flat_text = export_decklist(&base, DecklistFormat::MtgoText);
    let mtgo_flat = import_decklist(&mtgo_flat_text, Some(DecklistFormat::MtgoText))
        .expect("MTGO plain text imports");
    assert_eq!(mtgo_flat.section_count(DeckSection::Mainboard), 100);
    assert_eq!(mtgo_flat.section_count(DeckSection::Commander), 0);

    let mtgo_with_header = "\
Commander
1 Krenko, Mob Boss

Deck
1 Sol Ring
1 Arcane Signet
1 Command Tower
1 Lightning Greaves
1 Swiftfoot Boots
1 Chaos Warp
1 Blasphemous Act
92 Mountain
";
    let mtgo_headed = import_decklist(mtgo_with_header, Some(DecklistFormat::MtgoText))
        .expect("header-assisted MTGO plain text imports");
    let mut mtgo_headed = mtgo_headed;
    mtgo_headed.deck_name = Some(TEST_DECK_TITLE.to_owned());
    let mtgo_compiled = compile_from_imported_decklist(&mtgo_headed, &CompilerOptions::default())
        .expect("header-assisted MTGO plain text compiles legally");
    assert_eq!(mtgo_compiled.total_cards(), 100);
    assert_eq!(mtgo_compiled.digest, baseline.digest);

    // Pairwise ring across the 5 canonical formats: Moxfield -> Archidekt -> MTGO -> Arena -> EDHREC -> Moxfield.
    let ring = [
        DecklistFormat::ArchidektText,
        DecklistFormat::MtgoDek,
        DecklistFormat::MtgaText,
        DecklistFormat::EdhrecText,
        DecklistFormat::MoxfieldText,
    ];
    let mut current = base;
    for target in ring {
        let exported = export_decklist(&current, target);
        let mut next = import_decklist(&exported, Some(target))
            .unwrap_or_else(|err| panic!("ring import failed for {target}: {err}"));
        next.deck_name = Some(TEST_DECK_TITLE.to_owned());
        let compiled = compile_from_imported_decklist(&next, &CompilerOptions::default())
            .unwrap_or_else(|err| panic!("ring compile failed for {target}: {err}"));
        assert_eq!(compiled.total_cards(), 100, "ring {target}: count drift");
        assert_eq!(
            compiled.digest, baseline.digest,
            "ring {target}: digest drift"
        );
        current = next;
    }
}

#[test]
fn matrix_deck_size_validation_rejects_99_and_101_cards_across_all_five_formats() {
    let mut deck_99 = base_krenko_100();
    replace_mountains(&mut deck_99, 1, &[]);
    assert_eq!(deck_99.commander_deck_size(), 99);

    let mut deck_101 = base_krenko_100();
    let mountain = deck_101
        .mainboard
        .iter_mut()
        .find(|e| e.raw_name == "Mountain")
        .expect("base deck contains Mountain");
    mountain.quantity += 1;
    assert_eq!(deck_101.commander_deck_size(), 101);

    for &format in CANONICAL_FIVE_FORMATS {
        let err_99 = roundtrip_compile(&deck_99, format, None, &CompilerOptions::default())
            .expect_err("99-card deck must fail Commander validation");
        match err_99 {
            CompilerError::LegalityFailed { report, .. } => {
                assert!(
                    report.deck_issues.iter().any(|i| matches!(
                        i,
                        DeckIssue::DeckSizeTooSmall {
                            min: 100,
                            actual: 99
                        }
                    )),
                    "{format}: expected DeckSizeTooSmall(100, 99), got {:?}",
                    report.deck_issues
                );
            }
            other => panic!("{format}: expected LegalityFailed for 99 cards, got {other:?}"),
        }

        let err_101 = roundtrip_compile(&deck_101, format, None, &CompilerOptions::default())
            .expect_err("101-card deck must fail Commander validation");
        match err_101 {
            CompilerError::LegalityFailed { report, .. } => {
                assert!(
                    report.deck_issues.iter().any(|i| matches!(
                        i,
                        DeckIssue::DeckSizeTooLarge {
                            max: 100,
                            actual: 101
                        }
                    )),
                    "{format}: expected DeckSizeTooLarge(100, 101), got {:?}",
                    report.deck_issues
                );
            }
            other => panic!("{format}: expected LegalityFailed for 101 cards, got {other:?}"),
        }
    }
}

#[test]
fn matrix_color_identity_rejection_across_all_five_formats() {
    let mut off_color = base_krenko_100();
    replace_mountains(
        &mut off_color,
        3,
        &[
            (1, "Swords to Plowshares"),
            (1, "Counterspell"),
            (1, "Demonic Tutor"),
        ],
    );
    assert_eq!(off_color.commander_deck_size(), 100);

    for &format in CANONICAL_FIVE_FORMATS {
        let err = roundtrip_compile(&off_color, format, None, &CompilerOptions::default())
            .expect_err("off-color cards must fail mono-red Commander color identity check");
        match err {
            CompilerError::LegalityFailed { report, .. } => {
                for card in ["Swords to Plowshares", "Counterspell", "Demonic Tutor"] {
                    assert!(
                        report.card_issues.iter().any(|i| {
                            matches!(
                                i,
                                CardIssue::ColorIdentityViolation { card_name, .. }
                                if card_name == card
                            )
                        }),
                        "{format}: expected ColorIdentityViolation for `{card}`, got {:?}",
                        report.card_issues
                    );
                }
            }
            other => panic!("{format}: expected LegalityFailed for off-color cards, got {other:?}"),
        }
    }
}

#[test]
fn matrix_banlist_enforcement_across_all_five_formats() {
    let mut banned = base_krenko_100();
    replace_mountains(
        &mut banned,
        3,
        &[
            (1, "Mana Crypt"),
            (1, "Dockside Extortionist"),
            (1, "Jeweled Lotus"),
        ],
    );
    assert_eq!(banned.commander_deck_size(), 100);

    for &format in CANONICAL_FIVE_FORMATS {
        let err = roundtrip_compile(&banned, format, None, &CompilerOptions::default())
            .expect_err("banned cards must fail default Commander validation");
        match err {
            CompilerError::LegalityFailed { report, .. } => {
                for card in ["Mana Crypt", "Dockside Extortionist", "Jeweled Lotus"] {
                    assert!(
                        report.card_issues.iter().any(|i| {
                            matches!(i, CardIssue::Banned { card_name } if card_name == card)
                        }),
                        "{format}: expected Banned issue for `{card}`, got {:?}",
                        report.card_issues
                    );
                }
            }
            other => panic!("{format}: expected LegalityFailed for banned cards, got {other:?}"),
        }
    }
}

#[test]
fn matrix_rule0_lobby_override_unban_house_ban_color_relax_and_auth_gate() {
    let mut banned = base_krenko_100();
    replace_mountains(
        &mut banned,
        3,
        &[
            (1, "Mana Crypt"),
            (1, "Dockside Extortionist"),
            (1, "Jeweled Lotus"),
        ],
    );

    let mut unban_ov = LobbyRulesetOverride::default();
    unban_ov.unbanned_cards.insert("Mana Crypt".to_owned());
    unban_ov
        .unbanned_cards
        .insert("Dockside Extortionist".to_owned());
    unban_ov.unbanned_cards.insert("Jeweled Lotus".to_owned());

    let mut house_ban_ov = LobbyRulesetOverride {
        disable_banlist: true,
        ..LobbyRulesetOverride::default()
    };
    house_ban_ov
        .house_banned_cards
        .insert("Sol Ring".to_owned());

    let mut off_color = base_krenko_100();
    replace_mountains(
        &mut off_color,
        3,
        &[
            (1, "Swords to Plowshares"),
            (1, "Counterspell"),
            (1, "Demonic Tutor"),
        ],
    );
    let relax_ci_ov = LobbyRulesetOverride {
        enforce_color_identity: Some(false),
        ..LobbyRulesetOverride::default()
    };

    let non_admin_opts = CompilerOptions {
        admin_seat: 0,
        actor_seat: 2,
        ..CompilerOptions::default()
    };

    for &format in CANONICAL_FIVE_FORMATS {
        // 1. Admin unban unlocks all 3 banned cards.
        let unbanned = roundtrip_compile(
            &banned,
            format,
            Some(unban_ov.clone()),
            &CompilerOptions::default(),
        )
        .unwrap_or_else(|err| panic!("{format}: Rule-0 unban failed: {err}"));
        assert!(unbanned.legality.is_legal, "{format}: unban must be legal");
        assert_eq!(
            unbanned.legality.rule0_unbanned_hits.len(),
            3,
            "{format}: expected 3 rule0_unbanned_hits"
        );

        // 2. House ban takes precedence even when disable_banlist is true.
        let house_err = roundtrip_compile(
            &banned,
            format,
            Some(house_ban_ov.clone()),
            &CompilerOptions::default(),
        )
        .expect_err("house-banned Sol Ring must fail even when disable_banlist=true");
        match house_err {
            CompilerError::LegalityFailed { report, .. } => {
                assert!(
                    report.card_issues.iter().any(|i| {
                        matches!(i, CardIssue::HouseBanned { card_name } if card_name == "Sol Ring")
                    }),
                    "{format}: expected HouseBanned Sol Ring, got {:?}",
                    report.card_issues
                );
            }
            other => panic!("{format}: expected LegalityFailed for house ban, got {other:?}"),
        }

        // 3. Color identity relaxation allows off-color staples legally.
        let relaxed = roundtrip_compile(
            &off_color,
            format,
            Some(relax_ci_ov.clone()),
            &CompilerOptions::default(),
        )
        .unwrap_or_else(|err| panic!("{format}: Rule-0 color relax failed: {err}"));
        assert!(
            relaxed.legality.is_legal,
            "{format}: color-relaxed deck must be legal"
        );
        assert_eq!(
            relaxed.legality.rule0_relaxed_hits.len(),
            3,
            "{format}: expected 3 rule0_relaxed_hits"
        );

        // 4. Non-admin seat attempting any Rule-0 override MUST fail closed.
        let denied = roundtrip_compile(&banned, format, Some(unban_ov.clone()), &non_admin_opts)
            .expect_err("non-admin Rule-0 override must be rejected");
        assert!(
            matches!(
                denied,
                CompilerError::Ruleset(RulesetError::UnauthorizedAdmin {
                    admin_seat: 0,
                    actor_seat: 2
                })
            ),
            "{format}: expected UnauthorizedAdmin(0, 2), got {denied:?}"
        );
    }

    // 5. Non-strict UI preview mode compiles illegal deck while reporting is_legal=false.
    let preview_opts = CompilerOptions {
        allow_illegal_output: true,
        ..CompilerOptions::default()
    };
    let preview = roundtrip_compile(&banned, DecklistFormat::MoxfieldText, None, &preview_opts)
        .expect("allow_illegal_output=true must return preview deck");
    assert!(!preview.legality.is_legal);
    assert!(preview.legality.card_issues.len() >= 3);
}

#[test]
fn matrix_singleton_copy_limit_and_maybeboard_exclusion() {
    let mut dup = base_krenko_100();
    replace_mountains(&mut dup, 1, &[(1, "Arcane Signet")]);
    assert_eq!(dup.commander_deck_size(), 100);

    for &format in CANONICAL_FIVE_FORMATS {
        let err = roundtrip_compile(&dup, format, None, &CompilerOptions::default())
            .expect_err("duplicate non-basic card must violate Commander singleton rule");
        match err {
            CompilerError::LegalityFailed { report, .. } => {
                assert!(
                    report.card_issues.iter().any(|i| {
                        matches!(
                            i,
                            CardIssue::CopyLimitExceeded { card_name, max_copies: 1, actual_copies: 2 }
                            if card_name == "Arcane Signet"
                        )
                    }),
                    "{format}: expected CopyLimitExceeded for Arcane Signet, got {:?}",
                    report.card_issues
                );
            }
            other => {
                panic!("{format}: expected LegalityFailed for singleton violation, got {other:?}")
            }
        }
    }

    // Maybeboard cards (including banned cards) are excluded from compiled mainboard.
    let mut with_maybe = base_krenko_100();
    with_maybe.push_entry(DeckSection::Maybeboard, DeckEntry::new(1, "Mana Crypt"));
    with_maybe.push_entry(DeckSection::Maybeboard, DeckEntry::new(1, "Jeweled Lotus"));

    for format in [DecklistFormat::MoxfieldText, DecklistFormat::ArchidektText] {
        let compiled = roundtrip_compile(&with_maybe, format, None, &CompilerOptions::default())
            .unwrap_or_else(|err| panic!("{format}: maybeboard must not fail legality: {err}"));
        assert!(compiled.legality.is_legal);
        assert_eq!(compiled.total_cards(), 100);
        assert!(
            compiled
                .mainboard
                .iter()
                .all(|c| c.name != "Mana Crypt" && c.name != "Jeweled Lotus"),
            "{format}: maybeboard card leaked into mainboard"
        );
    }
}
