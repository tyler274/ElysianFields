#![forbid(unsafe_code)]

//! Regression tests for G140.483 `ef-mtg-corpus` audit hardening:
//! unbounded `CorpusRunConfig` rejection, zero-quantity commander color-identity
//! isolation, and duplicate/unseated deck rejection in `FormatHarness::validate_setup`.

use ef_mtg_corpus::{
    COLOR_BIT_BLACK, COLOR_BIT_MASK_ALL, COLOR_BIT_WHITE, CommanderDeckEntry,
    CommanderDeckViolation, CorpusRunConfig, DEFAULT_CORPUS_SEED, DeckCardCopyRule, FormatConfig,
    FormatDeckInput, FormatHarness, FormatViolation, MAX_CORPUS_FORMATS_PER_RUN,
    MAX_CORPUS_GAMES_PER_FORMAT, MAX_CORPUS_TOTAL_GAMES, MAX_CORPUS_TURNS_PER_GAME,
    MultiplayerFormat, audit_commander_deck_legality, commander_color_identity_mask,
    run_corpus_suite,
};
use ef_mtg_rules::PlayerId;

#[test]
fn corpus_suite_rejects_unbounded_config_without_oom_or_hang() {
    let oversized_games = CorpusRunConfig {
        seed: DEFAULT_CORPUS_SEED,
        games_per_format: usize::MAX,
        max_turns_per_game: 8,
        formats: vec![MultiplayerFormat::FreeForAllCommander],
    };
    let report = run_corpus_suite(&oversized_games);
    assert!(!report.all_passed);
    assert_eq!(report.games_played, 0);
    assert!(report.game_summaries.is_empty());
    assert!(
        report
            .invariant_violations
            .iter()
            .any(|v| v.contains(&MAX_CORPUS_GAMES_PER_FORMAT.to_string()))
    );

    let oversized_turns = CorpusRunConfig {
        seed: DEFAULT_CORPUS_SEED,
        games_per_format: 1,
        max_turns_per_game: MAX_CORPUS_TURNS_PER_GAME.saturating_add(1),
        formats: vec![MultiplayerFormat::FreeForAllCommander],
    };
    let turns_report = run_corpus_suite(&oversized_turns);
    assert!(!turns_report.all_passed);
    assert_eq!(turns_report.games_played, 0);

    let oversized_formats = CorpusRunConfig {
        seed: DEFAULT_CORPUS_SEED,
        games_per_format: 1,
        max_turns_per_game: 4,
        formats: vec![MultiplayerFormat::FreeForAllCommander; MAX_CORPUS_FORMATS_PER_RUN + 1],
    };
    let fmt_report = run_corpus_suite(&oversized_formats);
    assert!(!fmt_report.all_passed);
    assert_eq!(fmt_report.games_played, 0);

    // Total games ceiling (e.g. 7 formats * 1_000 games = 7_000 > MAX_CORPUS_TOTAL_GAMES).
    let oversized_total = CorpusRunConfig {
        seed: DEFAULT_CORPUS_SEED,
        games_per_format: MAX_CORPUS_GAMES_PER_FORMAT,
        max_turns_per_game: 1,
        formats: vec![MultiplayerFormat::FreeForAllCommander; 7],
    };
    let total_report = run_corpus_suite(&oversized_total);
    assert!(!total_report.all_passed);
    assert_eq!(total_report.games_played, 0);
    assert!(
        total_report
            .invariant_violations
            .iter()
            .any(|v| v.contains(&MAX_CORPUS_TOTAL_GAMES.to_string()))
    );
}

#[test]
fn zero_quantity_commander_does_not_grant_color_identity() {
    let mut entries = vec![
        CommanderDeckEntry {
            card_id: 1,
            quantity: 1,
            color_identity_mask: COLOR_BIT_WHITE,
            copy_rule: DeckCardCopyRule::Singleton,
            is_commander: true,
        },
        // Bogus zero-quantity WUBRG commander must not expand identity mask.
        CommanderDeckEntry {
            card_id: 2,
            quantity: 0,
            color_identity_mask: COLOR_BIT_MASK_ALL,
            copy_rule: DeckCardCopyRule::Singleton,
            is_commander: true,
        },
        // Off-color black card must still be flagged against mono-white commander.
        CommanderDeckEntry {
            card_id: 3,
            quantity: 1,
            color_identity_mask: COLOR_BIT_BLACK,
            copy_rule: DeckCardCopyRule::Singleton,
            is_commander: false,
        },
    ];
    for id in 4..=101u32 {
        entries.push(CommanderDeckEntry {
            card_id: id,
            quantity: 1,
            color_identity_mask: COLOR_BIT_WHITE,
            copy_rule: DeckCardCopyRule::Singleton,
            is_commander: false,
        });
    }

    assert_eq!(commander_color_identity_mask(&entries), COLOR_BIT_WHITE);
    let report = audit_commander_deck_legality(&entries);
    assert!(!report.is_legal);
    assert_eq!(report.commander_color_mask, COLOR_BIT_WHITE);
    assert!(
        report
            .violations
            .contains(&CommanderDeckViolation::ZeroQuantityEntry { card_id: 2 })
    );
    assert!(
        report
            .violations
            .contains(&CommanderDeckViolation::OffColorIdentity {
                card_id: 3,
                card_mask: COLOR_BIT_BLACK,
                commander_mask: COLOR_BIT_WHITE,
            })
    );
}

#[test]
fn format_validate_setup_rejects_unseated_and_duplicate_player_decks() {
    let players = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let cfg = FormatConfig::for_format(MultiplayerFormat::FreeForAllCommander, &players);
    let harness = match FormatHarness::new(cfg) {
        Ok(h) => h,
        Err(errs) => panic!("expected valid harness, got {errs:?}"),
    };

    let bad_decks = [
        FormatDeckInput::valid_for(MultiplayerFormat::FreeForAllCommander, PlayerId(1)),
        FormatDeckInput::valid_for(MultiplayerFormat::FreeForAllCommander, PlayerId(1)),
        FormatDeckInput::valid_for(MultiplayerFormat::FreeForAllCommander, PlayerId(2)),
        FormatDeckInput::valid_for(MultiplayerFormat::FreeForAllCommander, PlayerId(99)),
    ];
    let errs = match harness.validate_setup(&bad_decks) {
        Ok(()) => panic!("duplicate/unseated decks must fail validation"),
        Err(errs) => errs,
    };
    assert!(errs.contains(&FormatViolation::DuplicatePlayer {
        player: PlayerId(1)
    }));
    assert!(errs.contains(&FormatViolation::UnseatedPlayerDeck {
        player: PlayerId(99)
    }));
}
