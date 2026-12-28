#![forbid(unsafe_code)]
//! Integration tests for 4-seat permutation bijection/uniqueness, Commander
//! color-identity and singleton legality auditing, and Rule-0 banlist parity.

use ef_mtg_corpus::{
    COLOR_BIT_BLACK, COLOR_BIT_BLUE, COLOR_BIT_GREEN, COLOR_BIT_RED, COLOR_BIT_WHITE,
    CORPUS_INVARIANTS_KANI_HARNESS_COUNT, CommanderDeckEntry, CommanderDeckViolation,
    DeckCardCopyRule, FOUR_SEAT_PERMUTATION_COUNT, Rule0BanlistOverride, Rule0OverrideKind,
    Rule0ParityResult, SeatPermutationError, all_four_seat_permutations,
    audit_commander_deck_legality, build_rule0_banlist_audit, canonical_four_seat_mapping,
    card_fits_color_identity, check_pod_rule0_hash_parity, four_seat_permutation_digest,
    verify_all_four_seat_permutations,
};

#[test]
fn all_24_four_seat_permutations_are_bijective_and_have_distinct_digests() {
    assert_eq!(CORPUS_INVARIANTS_KANI_HARNESS_COUNT, 2);
    let audit = verify_all_four_seat_permutations();
    assert_eq!(audit.total_checked, FOUR_SEAT_PERMUTATION_COUNT);
    assert_eq!(audit.distinct_digests, FOUR_SEAT_PERMUTATION_COUNT);
    assert!(audit.all_bijective);
    assert!(audit.all_distinct);
    assert_eq!(audit.audit_digest_hex.len(), 16);

    // Determinism check against repeated execution.
    assert_eq!(audit, verify_all_four_seat_permutations());

    // Invalid permutations fail cleanly.
    assert_eq!(
        canonical_four_seat_mapping([0, 1, 1, 3]),
        Err(SeatPermutationError::DuplicateSeat { seat: 1 })
    );
    assert_eq!(
        four_seat_permutation_digest([0, 1, 2, 4]),
        Err(SeatPermutationError::SeatOutOfBounds { seat: 4 })
    );
    assert_eq!(all_four_seat_permutations().len(), 24);
}

fn make_legal_azorius_deck() -> Vec<CommanderDeckEntry> {
    let mut entries = vec![CommanderDeckEntry {
        card_id: 1,
        quantity: 1,
        color_identity_mask: COLOR_BIT_WHITE | COLOR_BIT_BLUE,
        copy_rule: DeckCardCopyRule::Singleton,
        is_commander: true,
    }];
    // 62 singleton non-basic cards (W/U/colorless).
    for id in 2..=63u32 {
        let mask = match id % 3 {
            0 => COLOR_BIT_WHITE,
            1 => COLOR_BIT_BLUE,
            _ => 0,
        };
        entries.push(CommanderDeckEntry {
            card_id: id,
            quantity: 1,
            color_identity_mask: mask,
            copy_rule: DeckCardCopyRule::Singleton,
            is_commander: false,
        });
    }
    // 37 basic lands (19 Plains + 18 Islands) -> total 1 + 62 + 37 = 100.
    entries.push(CommanderDeckEntry {
        card_id: 9001,
        quantity: 19,
        color_identity_mask: COLOR_BIT_WHITE,
        copy_rule: DeckCardCopyRule::BasicLand,
        is_commander: false,
    });
    entries.push(CommanderDeckEntry {
        card_id: 9002,
        quantity: 18,
        color_identity_mask: COLOR_BIT_BLUE,
        copy_rule: DeckCardCopyRule::BasicLand,
        is_commander: false,
    });
    entries
}

#[test]
fn commander_deck_audit_accepts_legal_100_and_repeatable_cards_and_rejects_violations() {
    let legal = make_legal_azorius_deck();
    let report = audit_commander_deck_legality(&legal);
    assert!(report.is_legal);
    assert_eq!(report.total_cards, 100);
    assert_eq!(report.commander_count, 1);
    assert_eq!(
        report.commander_color_mask,
        COLOR_BIT_WHITE | COLOR_BIT_BLUE
    );
    assert!(report.violations.is_empty());
    assert_eq!(report.deck_digest_hex.len(), 16);

    // Order independence of the canonical deck digest.
    let mut reversed = legal.clone();
    reversed.reverse();
    assert_eq!(
        audit_commander_deck_legality(&reversed).deck_digest_hex,
        report.deck_digest_hex
    );

    // Explicitly repeatable non-basic card stays legal when total remains 100.
    let mut repeatable = legal.clone();
    repeatable[1] = CommanderDeckEntry {
        card_id: 2,
        quantity: 5,
        color_identity_mask: COLOR_BIT_BLUE,
        copy_rule: DeckCardCopyRule::RepeatableAnyNumber,
        is_commander: false,
    };
    // Trim 4 Plains so deck stays at 100.
    let len = repeatable.len();
    repeatable[len - 2].quantity = 15;
    assert!(audit_commander_deck_legality(&repeatable).is_legal);

    // Reject off-color card, non-basic duplicate, and invalid deck size.
    let mut bad = legal;
    bad.push(CommanderDeckEntry {
        card_id: 777,
        quantity: 1,
        color_identity_mask: COLOR_BIT_RED | COLOR_BIT_GREEN,
        copy_rule: DeckCardCopyRule::Singleton,
        is_commander: false,
    });
    bad.push(CommanderDeckEntry {
        card_id: 2,
        quantity: 1,
        color_identity_mask: COLOR_BIT_BLUE,
        copy_rule: DeckCardCopyRule::Singleton,
        is_commander: false,
    });
    let bad_report = audit_commander_deck_legality(&bad);
    assert!(!bad_report.is_legal);
    assert!(
        bad_report
            .violations
            .contains(&CommanderDeckViolation::OffColorIdentity {
                card_id: 777,
                card_mask: COLOR_BIT_RED | COLOR_BIT_GREEN,
                commander_mask: COLOR_BIT_WHITE | COLOR_BIT_BLUE,
            })
    );
    assert!(
        bad_report
            .violations
            .contains(&CommanderDeckViolation::DuplicateNonBasic {
                card_id: 2,
                total_quantity: 2,
            })
    );
    assert!(
        bad_report
            .violations
            .contains(&CommanderDeckViolation::InvalidDeckSize {
                expected: 100,
                actual: 102,
            })
    );

    assert!(!card_fits_color_identity(COLOR_BIT_BLACK, COLOR_BIT_WHITE));
    assert!(!card_fits_color_identity(0b10_0000, COLOR_BIT_WHITE));
}

#[test]
fn rule0_banlist_override_audit_is_order_independent_flags_conflicts_and_checks_pod_parity() {
    let base_hash: u64 = 0xDEAD_BEEF_CAFE_BABE;
    let ov_a = [
        Rule0BanlistOverride {
            card_id: 42,
            kind: Rule0OverrideKind::AllowBanned,
            reason_code: 1,
        },
        Rule0BanlistOverride {
            card_id: 108,
            kind: Rule0OverrideKind::BanLegal,
            reason_code: 2,
        },
        Rule0BanlistOverride {
            card_id: 42,
            kind: Rule0OverrideKind::AllowBanned,
            reason_code: 1,
        },
    ];
    let ov_b = [ov_a[1], ov_a[0]];

    let audit_a = build_rule0_banlist_audit(base_hash, &ov_a);
    let audit_b = build_rule0_banlist_audit(base_hash, &ov_b);
    assert_eq!(audit_a, audit_b);
    assert_eq!(audit_a.canonical_overrides.len(), 2);
    assert_eq!(audit_a.allow_banned_count, 1);
    assert_eq!(audit_a.ban_legal_count, 1);
    assert!(audit_a.conflicting_card_ids.is_empty());
    assert_eq!(audit_a.effective_banlist_digest_hex.len(), 16);

    // Conflicting allow+ban on the same card_id is surfaced explicitly.
    let conflict = build_rule0_banlist_audit(
        base_hash,
        &[
            Rule0BanlistOverride {
                card_id: 55,
                kind: Rule0OverrideKind::AllowBanned,
                reason_code: 1,
            },
            Rule0BanlistOverride {
                card_id: 55,
                kind: Rule0OverrideKind::BanLegal,
                reason_code: 3,
            },
        ],
    );
    assert_eq!(conflict.conflicting_card_ids, vec![55]);

    // Pod parity check passes when all 4 seats match, fails with seat bitmask otherwise.
    let h = audit_a.effective_banlist_hash;
    assert_eq!(
        check_pod_rule0_hash_parity([h, h, h, h]),
        Rule0ParityResult::Aligned { hash: h }
    );
    assert_eq!(
        check_pod_rule0_hash_parity([h, h, conflict.effective_banlist_hash, h]),
        Rule0ParityResult::Mismatch {
            expected: h,
            seat_hashes: [h, h, conflict.effective_banlist_hash, h],
            mismatched_seat_mask: 0b0100,
        }
    );
}
