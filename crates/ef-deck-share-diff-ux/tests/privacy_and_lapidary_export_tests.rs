//! Integration tests for privacy-safe deck share codes, lapidary upgrade diff
//! badges, and Arena / Moxfield / Archidekt text delta export.

use ef_deck_share_diff_ux::base32;
use ef_deck_share_diff_ux::crc32::crc32_ieee;
use ef_deck_share_diff_ux::{
    COLOR_IDENTITY_B, COLOR_IDENTITY_U, ColorPips, DeckCard, DeckFormat, DeckSection,
    DeckSharePrivacyMode, DeckSnapshot, DeckTextExportFormat, ExportLegalityMode, GemCutTier,
    IntaglioGrade, LapidaryCardUpgrade, LapidaryDiffKind, MAX_ROGUELIKE_UPGRADE_BPS,
    PRIVACY_SHARE_PREFIX, PrivacyShareError, REDACTED_DECK_LABEL, compute_upgrade_power_delta_bps,
    decode_privacy_share_code, diff_decks, diff_lapidary_upgrades, effective_upgrade_power_bps,
    encode_privacy_share_code, encode_share_code, filter_cards_for_privacy, fnv1a_64,
    format_deck_delta_text, format_privacy_deck_text, project_deck_for_privacy,
    should_include_card_in_export,
};

const SECRET_DECK_NAME: &str = "CANARY_SECRET_DECK_TITLE_99";
const COMMANDER_CANARY: &str = "CANARY_COMMANDER_ALPHA";
const MAIN_CANARY: &str = "CANARY_MAIN_NINETY_NINE_BETA";
const SIDEBOARD_CANARY: &str = "CANARY_SIDEBOARD_GAMMA";
const MAYBEBOARD_CANARY: &str = "CANARY_MAYBEBOARD_DELTA";

fn canary_commander_deck() -> DeckSnapshot {
    DeckSnapshot::new(SECRET_DECK_NAME, DeckFormat::Commander)
        .with_declared_bracket(3)
        .with_commander_color_identity(COLOR_IDENTITY_U | COLOR_IDENTITY_B)
        .with_cards([
            DeckCard::new(DeckSection::Commander, COMMANDER_CANARY, 1)
                .with_mana_value(3)
                .with_pips(ColorPips::new(0, 1, 1, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, MAIN_CANARY, 1)
                .with_mana_value(2)
                .with_pips(ColorPips::new(0, 1, 0, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Island", 98).with_basic_land(),
            DeckCard::new(DeckSection::Sideboard, SIDEBOARD_CANARY, 1).with_mana_value(4),
            DeckCard::new(DeckSection::Maybeboard, MAYBEBOARD_CANARY, 1).with_mana_value(5),
        ])
}

#[test]
fn host_validation_only_leaks_zero_card_names_or_title() {
    let deck = canary_commander_deck();
    let export = project_deck_for_privacy(&deck, DeckSharePrivacyMode::HostValidationOnly)
        .expect("project host validation");

    assert!(export.satisfies_privacy_contract());
    assert_eq!(export.snapshot.name, REDACTED_DECK_LABEL);
    assert!(export.snapshot.cards.is_empty());
    assert_eq!(export.original_section_counts.commander, 1);
    assert_eq!(export.original_section_counts.main, 99);
    assert_eq!(export.original_section_counts.sideboard, 1);
    assert_eq!(export.original_section_counts.maybeboard, 1);
    assert!(!export.leaks_any_name(&[
        SECRET_DECK_NAME,
        COMMANDER_CANARY,
        MAIN_CANARY,
        SIDEBOARD_CANARY,
        MAYBEBOARD_CANARY,
    ]));

    let json = serde_json::to_string(&export).expect("serialize export");
    for canary in [
        SECRET_DECK_NAME,
        COMMANDER_CANARY,
        MAIN_CANARY,
        SIDEBOARD_CANARY,
        MAYBEBOARD_CANARY,
    ] {
        assert!(!json.contains(canary), "leaked canary {canary} in JSON");
    }

    for fmt in [
        DeckTextExportFormat::Arena,
        DeckTextExportFormat::Moxfield,
        DeckTextExportFormat::Archidekt,
    ] {
        let text = format_privacy_deck_text(&export, fmt);
        assert!(text.is_ascii());
        for canary in [
            SECRET_DECK_NAME,
            COMMANDER_CANARY,
            MAIN_CANARY,
            SIDEBOARD_CANARY,
            MAYBEBOARD_CANARY,
        ] {
            assert!(
                !text.contains(canary),
                "leaked canary {canary} in {fmt:?} text"
            );
        }
    }
}

#[test]
fn reveal_commanders_only_reveals_commander_and_hides_all_non_commanders() {
    let deck = canary_commander_deck();
    let export = project_deck_for_privacy(&deck, DeckSharePrivacyMode::RevealCommandersOnly)
        .expect("project commanders only");

    assert!(export.satisfies_privacy_contract());
    assert_eq!(export.snapshot.cards.len(), 1);
    assert_eq!(export.snapshot.cards[0].section, DeckSection::Commander);
    assert_eq!(export.snapshot.cards[0].name, COMMANDER_CANARY);
    assert!(!export.leaks_any_name(&[MAIN_CANARY, SIDEBOARD_CANARY, MAYBEBOARD_CANARY]));

    for fmt in [
        DeckTextExportFormat::Arena,
        DeckTextExportFormat::Moxfield,
        DeckTextExportFormat::Archidekt,
    ] {
        let text = format_privacy_deck_text(&export, fmt);
        assert!(text.contains(COMMANDER_CANARY));
        assert!(!text.contains(MAIN_CANARY));
        assert!(!text.contains(SIDEBOARD_CANARY));
        assert!(!text.contains(MAYBEBOARD_CANARY));
    }
}

#[test]
fn full_open_decklists_exposes_all_sections_and_keeps_same_commitments() {
    let deck = canary_commander_deck();
    let host = project_deck_for_privacy(&deck, DeckSharePrivacyMode::HostValidationOnly)
        .expect("host export");
    let cmdr = project_deck_for_privacy(&deck, DeckSharePrivacyMode::RevealCommandersOnly)
        .expect("cmdr export");
    let full =
        project_deck_for_privacy(&deck, DeckSharePrivacyMode::FullOpenDecklists).expect("full");

    assert!(full.satisfies_privacy_contract());
    assert_eq!(full.snapshot.cards.len(), 5);
    assert_eq!(host.deck_commitment_fnv1a64, cmdr.deck_commitment_fnv1a64);
    assert_eq!(cmdr.deck_commitment_fnv1a64, full.deck_commitment_fnv1a64);
    assert_eq!(host.deck_commitment_crc32, cmdr.deck_commitment_crc32);
    assert_eq!(cmdr.deck_commitment_crc32, full.deck_commitment_crc32);
}

#[test]
fn privacy_share_code_round_trips_for_all_three_modes_without_wire_leaks() {
    let deck = canary_commander_deck();
    for mode in [
        DeckSharePrivacyMode::HostValidationOnly,
        DeckSharePrivacyMode::RevealCommandersOnly,
        DeckSharePrivacyMode::FullOpenDecklists,
    ] {
        let code = encode_privacy_share_code(&deck, mode).expect("encode privacy code");
        assert!(code.starts_with(PRIVACY_SHARE_PREFIX));
        assert!(code.is_ascii());

        let decoded = decode_privacy_share_code(&code).expect("decode privacy code");
        let projected = project_deck_for_privacy(&deck, mode).expect("project");
        assert_eq!(decoded, projected);

        // Verify the base32 wire bytes themselves contain zero secret card names.
        let body = code
            .strip_prefix(PRIVACY_SHARE_PREFIX)
            .expect("prefix")
            .split('-')
            .next()
            .expect("payload");
        let wire = base32::decode_unpadded(body).expect("decode base32");
        let wire_lossy = String::from_utf8_lossy(&wire);
        if mode != DeckSharePrivacyMode::FullOpenDecklists {
            assert!(!wire_lossy.contains(MAIN_CANARY));
            assert!(!wire_lossy.contains(SIDEBOARD_CANARY));
            assert!(!wire_lossy.contains(MAYBEBOARD_CANARY));
        }
        if mode == DeckSharePrivacyMode::HostValidationOnly {
            assert!(!wire_lossy.contains(COMMANDER_CANARY));
            assert!(!wire_lossy.contains(SECRET_DECK_NAME));
        }
    }
}

#[test]
fn privacy_share_code_rejects_every_single_character_tamper_and_checksum_mismatch() {
    let deck = canary_commander_deck();
    let code = encode_privacy_share_code(&deck, DeckSharePrivacyMode::RevealCommandersOnly)
        .expect("encode");

    let bytes = code.as_bytes();
    for idx in 0..bytes.len() {
        let mut mutated = bytes.to_vec();
        mutated[idx] = match mutated[idx] {
            b'A' => b'B',
            b'0' => b'1',
            b'-' => b'_',
            b':' => b';',
            b'E' => b'F',
            other if other.is_ascii_uppercase() => b'A',
            _ => b'0',
        };
        let bad = String::from_utf8(mutated).expect("ascii");
        assert!(
            decode_privacy_share_code(&bad).is_err(),
            "mutation at index {idx} unexpectedly passed"
        );
    }

    // Valid CRC-32 with forged FNV-1a trailer must fail with Fnv1aMismatch.
    let (prefix_and_crc, _fnv) = code.rsplit_once('-').expect("fnv trailer");
    let forged_fnv = format!("{prefix_and_crc}-0000000000000000");
    assert!(matches!(
        decode_privacy_share_code(&forged_fnv),
        Err(PrivacyShareError::Fnv1aMismatch { .. })
    ));

    // Recomputed FNV-1a over a forged CRC-32 must still fail with Crc32Mismatch.
    let (prefix_and_b32, _crc) = prefix_and_crc.rsplit_once('-').expect("crc trailer");
    let forged_mid = format!("{prefix_and_b32}-00000000");
    let forged_mid_fnv = fnv1a_64(forged_mid.as_bytes());
    let forged_both = format!("{forged_mid}-{forged_mid_fnv:016X}");
    assert!(matches!(
        decode_privacy_share_code(&forged_both),
        Err(PrivacyShareError::Crc32Mismatch { .. })
    ));
}

#[test]
fn privacy_share_code_fails_closed_when_envelope_smuggles_disallowed_cards() {
    let deck = canary_commander_deck();
    let inner_unredacted = encode_share_code(&deck).expect("inner full code");
    let inner_bytes = inner_unredacted.as_bytes();

    // Craft a syntactically valid envelope claiming HostValidationOnly while smuggling
    // the full deck inside inner_share_code.
    let mut payload = vec![
        1u8, // version
        DeckSharePrivacyMode::HostValidationOnly.tag(),
        DeckFormat::Commander.tag(),
        3u8, // bracket
        COLOR_IDENTITY_U | COLOR_IDENTITY_B,
        1,  // varint count: commander
        99, // varint count: main
        1,  // varint count: sideboard
        1,  // varint count: maybeboard
    ];
    payload.extend_from_slice(&0u64.to_be_bytes());
    payload.extend_from_slice(&0u32.to_be_bytes());
    let len = inner_bytes.len() as u32;
    let mut v = len;
    loop {
        let mut b = (v & 0x7F) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        payload.push(b);
        if v == 0 {
            break;
        }
    }
    payload.extend_from_slice(inner_bytes);

    let b32 = base32::encode_unpadded(&payload);
    let head = format!("{PRIVACY_SHARE_PREFIX}{b32}");
    let crc = crc32_ieee(head.as_bytes());
    let with_crc = format!("{head}-{crc:08X}");
    let fnv = fnv1a_64(with_crc.as_bytes());
    let smuggled = format!("{with_crc}-{fnv:016X}");

    assert!(matches!(
        decode_privacy_share_code(&smuggled),
        Err(PrivacyShareError::PrivacyInvariantViolation { .. })
    ));
}

#[test]
fn lapidary_upgrade_diff_forces_zero_power_delta_in_competitive_strict() {
    let before = vec![
        LapidaryCardUpgrade::new(
            DeckSection::Commander,
            COMMANDER_CANARY,
            GemCutTier::Raw,
            IntaglioGrade::None,
        ),
        LapidaryCardUpgrade::new(
            DeckSection::Main,
            "Sol Ring",
            GemCutTier::Standard,
            IntaglioGrade::FrontSignet,
        ),
    ];
    let after = vec![
        LapidaryCardUpgrade::new(
            DeckSection::Commander,
            COMMANDER_CANARY,
            GemCutTier::Flawless,
            IntaglioGrade::EssexCrystalMasterwork,
        ),
        LapidaryCardUpgrade::new(
            DeckSection::Main,
            "Sol Ring",
            GemCutTier::Standard,
            IntaglioGrade::FrontSignet,
        ),
        LapidaryCardUpgrade::new(
            DeckSection::Main,
            "Arcane Signet",
            GemCutTier::Prismatic,
            IntaglioGrade::ReversePavilion,
        ),
    ];

    let strict = diff_lapidary_upgrades(ExportLegalityMode::CompetitiveStrict, &before, &after);
    assert_eq!(strict.legality_mode, ExportLegalityMode::CompetitiveStrict);
    assert_eq!(strict.total_power_delta_bps, 0);
    assert_eq!(strict.upgraded_count, 0);
    assert_eq!(strict.downgraded_count, 0);
    assert_eq!(strict.cosmetic_only_count, 2);
    for badge in &strict.badges {
        assert_eq!(badge.power_delta_bps, 0);
        assert!(badge.badge_label.contains("COSMETIC ONLY"));
        assert!(badge.badge_label.is_ascii());
    }
    assert!(
        strict
            .badges
            .iter()
            .any(|b| b.card_name == COMMANDER_CANARY && b.kind == LapidaryDiffKind::CosmeticOnly)
    );

    let rogue = diff_lapidary_upgrades(ExportLegalityMode::RoguelikeExtraction, &before, &after);
    assert_eq!(rogue.legality_mode, ExportLegalityMode::RoguelikeExtraction);
    // Commander: 0 -> 1500 (+1500), Arcane Signet: 0 -> 1150 (+1150)
    assert_eq!(rogue.total_power_delta_bps, 2_650);
    assert_eq!(rogue.upgraded_count, 2);
    assert!(rogue.badges.iter().any(|b| b.card_name == COMMANDER_CANARY
        && b.kind == LapidaryDiffKind::Upgraded
        && b.power_delta_bps == 1_500));
}

#[test]
fn delta_text_formatter_supports_arena_moxfield_archidekt_and_privacy_tiers() {
    let before = canary_commander_deck();
    let mut after = before.clone();
    after.cards.push(
        DeckCard::new(DeckSection::Main, "CANARY_ADDED_MAIN_EPSILON", 1)
            .with_mana_value(1)
            .with_pips(ColorPips::new(0, 1, 0, 0, 0, 0)),
    );
    after.cards.push(
        DeckCard::new(DeckSection::Commander, "CANARY_COMMANDER_PARTNER", 1)
            .with_mana_value(2)
            .with_pips(ColorPips::new(0, 0, 1, 0, 0, 0)),
    );

    let report = diff_decks(&before, &after).expect("diff");

    // HostValidationOnly leaks zero card names across all three formats.
    for fmt in [
        DeckTextExportFormat::Arena,
        DeckTextExportFormat::Moxfield,
        DeckTextExportFormat::Archidekt,
    ] {
        let text = format_deck_delta_text(&report, fmt, DeckSharePrivacyMode::HostValidationOnly);
        assert!(text.is_ascii());
        assert!(!text.contains("CANARY_COMMANDER_PARTNER"));
        assert!(!text.contains("CANARY_ADDED_MAIN_EPSILON"));
        assert!(!text.contains(MAIN_CANARY));
    }

    // RevealCommandersOnly reveals commander delta and redacts main delta.
    for fmt in [
        DeckTextExportFormat::Arena,
        DeckTextExportFormat::Moxfield,
        DeckTextExportFormat::Archidekt,
    ] {
        let text = format_deck_delta_text(&report, fmt, DeckSharePrivacyMode::RevealCommandersOnly);
        assert!(text.contains("CANARY_COMMANDER_PARTNER"));
        assert!(!text.contains("CANARY_ADDED_MAIN_EPSILON"));
        assert!(text.contains("Redacted non-commander delta rows: 1"));
    }

    // FullOpenDecklists includes distinct site headers.
    let arena = format_deck_delta_text(
        &report,
        DeckTextExportFormat::Arena,
        DeckSharePrivacyMode::FullOpenDecklists,
    );
    let mox = format_deck_delta_text(
        &report,
        DeckTextExportFormat::Moxfield,
        DeckSharePrivacyMode::FullOpenDecklists,
    );
    let arch = format_deck_delta_text(
        &report,
        DeckTextExportFormat::Archidekt,
        DeckSharePrivacyMode::FullOpenDecklists,
    );
    assert!(arena.contains("\nCommander\n") && arena.contains("\nDeck\n"));
    assert!(mox.contains("\nCOMMANDER:\n") && mox.contains("\nDECK:\n"));
    assert!(arch.contains("\n[Commander]\n") && arch.contains("\n[Main]\n"));
    assert!(arena.contains("CANARY_ADDED_MAIN_EPSILON"));
    assert!(mox.contains("CANARY_ADDED_MAIN_EPSILON"));
    assert!(arch.contains("CANARY_ADDED_MAIN_EPSILON"));
}

#[test]
fn exhaustive_match_for_kani_harness_invariants() {
    for mode_raw in 0u8..3 {
        let mode = DeckSharePrivacyMode::from_u8_mod(mode_raw);
        for section in DeckSection::ALL {
            let allowed = should_include_card_in_export(mode, section);
            match mode {
                DeckSharePrivacyMode::HostValidationOnly => assert!(!allowed),
                DeckSharePrivacyMode::RevealCommandersOnly => {
                    assert_eq!(allowed, section == DeckSection::Commander);
                }
                DeckSharePrivacyMode::FullOpenDecklists => assert!(allowed),
            }
        }
        let filtered = filter_cards_for_privacy(mode, &canary_commander_deck().cards);
        match mode {
            DeckSharePrivacyMode::HostValidationOnly => assert!(filtered.is_empty()),
            DeckSharePrivacyMode::RevealCommandersOnly => {
                assert!(
                    filtered
                        .iter()
                        .all(|card| card.section == DeckSection::Commander)
                );
            }
            DeckSharePrivacyMode::FullOpenDecklists => assert_eq!(filtered.len(), 5),
        }
    }

    for b_cut in 0u8..6 {
        for b_int in 0u8..4 {
            for a_cut in 0u8..6 {
                for a_int in 0u8..4 {
                    let bc = GemCutTier::from_u8_mod(b_cut);
                    let bi = IntaglioGrade::from_u8_mod(b_int);
                    let ac = GemCutTier::from_u8_mod(a_cut);
                    let ai = IntaglioGrade::from_u8_mod(a_int);
                    assert_eq!(
                        effective_upgrade_power_bps(ExportLegalityMode::CompetitiveStrict, bc, bi),
                        0
                    );
                    assert_eq!(
                        compute_upgrade_power_delta_bps(
                            ExportLegalityMode::CompetitiveStrict,
                            bc,
                            bi,
                            ac,
                            ai
                        ),
                        0
                    );
                    assert!(
                        effective_upgrade_power_bps(
                            ExportLegalityMode::RoguelikeExtraction,
                            ac,
                            ai
                        ) <= MAX_ROGUELIKE_UPGRADE_BPS
                    );
                }
            }
        }
    }
}
