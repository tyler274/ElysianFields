//! Integration QA tests for `ef-mtg-corpus` covering four-seat permutation
//! bijections, color identity masking, deterministic corpus indexing and
//! hashing, Rule-0 pod parity, and executable Judge Scenario integrity.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_corpus::{
    COLOR_BIT_BLACK, COLOR_BIT_BLUE, COLOR_BIT_GREEN, COLOR_BIT_MASK_ALL, COLOR_BIT_RED,
    COLOR_BIT_WHITE, CORPUS_INVARIANTS_KANI_HARNESS_COUNT, CommanderDeckEntry, CorpusRunConfig,
    CorpusSuiteReport, DEFAULT_CORPUS_SEED, DeckCardCopyRule, FOUR_SEAT_PERMUTATION_COUNT,
    MultiplayerFormat, Rule0BanlistOverride, Rule0OverrideKind, Rule0ParityResult,
    SeatPermutationError, all_four_seat_permutations, all_judge_scenarios,
    build_rule0_banlist_audit, canonical_four_seat_mapping, card_fits_color_identity,
    check_pod_rule0_hash_parity, commander_color_identity_mask, fnv1a_64,
    four_seat_permutation_digest, is_valid_four_seat_permutation, run_all_judge_scenarios,
    run_corpus_suite, verify_all_four_seat_permutations,
};

#[test]
fn four_seat_permutation_bijection_and_color_identity_mask_contracts() {
    const {
        assert!(CORPUS_INVARIANTS_KANI_HARNESS_COUNT == 2);
        assert!(FOUR_SEAT_PERMUTATION_COUNT == 24);
        assert!(COLOR_BIT_MASK_ALL == 0b1_1111);
    }

    let perms = all_four_seat_permutations();
    assert_eq!(perms.len(), FOUR_SEAT_PERMUTATION_COUNT);
    let mut digests = BTreeSet::new();
    for perm in perms {
        assert!(is_valid_four_seat_permutation(perm));
        let mapping = canonical_four_seat_mapping(perm).expect("valid bijection");
        assert_eq!(mapping.len(), 4);
        let d = four_seat_permutation_digest(perm).expect("valid digest");
        assert!(digests.insert(d), "permutation digests must be unique");
    }
    let audit = verify_all_four_seat_permutations();
    assert!(audit.all_bijective && audit.all_distinct);
    assert_eq!(audit.distinct_digests, FOUR_SEAT_PERMUTATION_COUNT);

    assert!(!is_valid_four_seat_permutation([0, 0, 2, 3]));
    assert!(!is_valid_four_seat_permutation([0, 1, 2, 9]));
    assert_eq!(
        canonical_four_seat_mapping([2, 2, 0, 1]),
        Err(SeatPermutationError::DuplicateSeat { seat: 2 })
    );
    assert_eq!(
        four_seat_permutation_digest([0, 1, 2, 5]),
        Err(SeatPermutationError::SeatOutOfBounds { seat: 5 })
    );

    let partners = [
        CommanderDeckEntry {
            card_id: 1,
            quantity: 1,
            color_identity_mask: COLOR_BIT_WHITE | COLOR_BIT_BLUE | 0b1110_0000,
            copy_rule: DeckCardCopyRule::Singleton,
            is_commander: true,
        },
        CommanderDeckEntry {
            card_id: 2,
            quantity: 1,
            color_identity_mask: COLOR_BIT_BLACK,
            copy_rule: DeckCardCopyRule::Singleton,
            is_commander: true,
        },
        CommanderDeckEntry {
            card_id: 3,
            quantity: 1,
            color_identity_mask: COLOR_BIT_RED | COLOR_BIT_GREEN,
            copy_rule: DeckCardCopyRule::Singleton,
            is_commander: false,
        },
    ];
    let esper_mask = commander_color_identity_mask(&partners);
    assert_eq!(
        esper_mask,
        COLOR_BIT_WHITE | COLOR_BIT_BLUE | COLOR_BIT_BLACK
    );
    assert!(card_fits_color_identity(0, esper_mask));
    assert!(card_fits_color_identity(COLOR_BIT_BLUE, esper_mask));
    assert!(card_fits_color_identity(esper_mask, COLOR_BIT_MASK_ALL));
    assert!(!card_fits_color_identity(COLOR_BIT_RED, esper_mask));
    assert!(!card_fits_color_identity(COLOR_BIT_GREEN, esper_mask));
    assert!(!card_fits_color_identity(0b0010_0000, COLOR_BIT_MASK_ALL));
}

#[test]
fn corpus_suite_determinism_seed_sensitivity_and_json_roundtrip() {
    let cfg = CorpusRunConfig {
        seed: DEFAULT_CORPUS_SEED,
        games_per_format: 2,
        max_turns_per_game: 8,
        formats: MultiplayerFormat::ALL.to_vec(),
    };
    let report_a = run_corpus_suite(&cfg);
    let report_b = run_corpus_suite(&cfg);
    assert!(report_a.all_passed && report_b.all_passed);
    assert!(report_a.invariant_violations.is_empty());
    assert_eq!(report_a.games_played, 12);
    assert_eq!(report_a.corpus_hash, report_b.corpus_hash);
    assert_eq!(report_a.format_counts, report_b.format_counts);
    for (ga, gb) in report_a
        .game_summaries
        .iter()
        .zip(report_b.game_summaries.iter())
    {
        assert_eq!(ga.game_hash, gb.game_hash);
        assert_eq!(ga.turns_executed, gb.turns_executed);
    }

    let alt_cfg = CorpusRunConfig {
        seed: DEFAULT_CORPUS_SEED.wrapping_add(1),
        ..cfg
    };
    let alt_report = run_corpus_suite(&alt_cfg);
    assert!(alt_report.all_passed);
    assert_ne!(alt_report.corpus_hash, report_a.corpus_hash);

    let json = serde_json::to_string(&report_a).expect("serialize corpus report");
    assert!(json.is_ascii());
    let decoded: CorpusSuiteReport =
        serde_json::from_str(&json).expect("deserialize corpus report");
    assert_eq!(decoded.corpus_hash, report_a.corpus_hash);
    assert_eq!(decoded.games_played, report_a.games_played);
    assert_eq!(decoded.format_counts, report_a.format_counts);
}

#[test]
fn commander_rule0_hash_parity_and_judge_scenarios_integrity() {
    assert_eq!(fnv1a_64(b"corpus-qa"), fnv1a_64(b"corpus-qa"));
    assert_ne!(fnv1a_64(b"corpus-qa"), fnv1a_64(b"corpus-qb"));

    let ov1 = [
        Rule0BanlistOverride {
            card_id: 10,
            kind: Rule0OverrideKind::AllowBanned,
            reason_code: 1,
        },
        Rule0BanlistOverride {
            card_id: 20,
            kind: Rule0OverrideKind::BanLegal,
            reason_code: 2,
        },
    ];
    let ov2 = [ov1[1], ov1[0]];
    let a = build_rule0_banlist_audit(0x1234_5678, &ov1);
    let b = build_rule0_banlist_audit(0x1234_5678, &ov2);
    assert_eq!(a.effective_banlist_hash, b.effective_banlist_hash);
    let h = a.effective_banlist_hash;
    let alt = h ^ 1;
    assert_eq!(
        check_pod_rule0_hash_parity([h, h, h, h]),
        Rule0ParityResult::Aligned { hash: h }
    );
    assert_eq!(
        check_pod_rule0_hash_parity([h, alt, h, alt]),
        Rule0ParityResult::Mismatch {
            expected: h,
            seat_hashes: [h, alt, h, alt],
            mismatched_seat_mask: 0b1010,
        }
    );

    assert_eq!(all_judge_scenarios().len(), 20);
    let s1 = run_all_judge_scenarios();
    let s2 = run_all_judge_scenarios();
    assert!(s1.all_passed && s2.all_passed);
    assert!(s1.invariant_violations.is_empty());
    assert_eq!(s1.corpus_hash, s2.corpus_hash);
    assert_eq!(s1.scenario_results.len(), 20);
}
