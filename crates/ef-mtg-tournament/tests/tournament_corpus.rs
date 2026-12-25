//! Integration tests for `ef-mtg-tournament` 14-format corpus and Swiss standings engine.

use std::collections::BTreeSet;

use ef_mtg_tournament::{
    MIN_MWP_FLOOR, SwissTournamentConfig, TournamentCorpusConfig, TournamentCorpusReport,
    TournamentError, TournamentFormat, all_tournament_formats, format_spec, run_swiss_tournament,
    run_tournament_corpus,
};

#[test]
fn all_14_tournament_formats_have_valid_specs() {
    let formats = all_tournament_formats();
    assert_eq!(formats.len(), 14);

    let unique: BTreeSet<TournamentFormat> = formats.into_iter().collect();
    assert_eq!(unique.len(), 14);

    for fmt in formats {
        let spec = format_spec(fmt);
        assert_eq!(spec.format, fmt);
        assert!((2..=6).contains(&spec.seat_count), "{fmt}: seat_count");
        assert!(spec.starting_life >= 20, "{fmt}: starting_life");
        assert!(
            spec.deck_size == 60 || spec.deck_size == 100,
            "{fmt}: deck_size"
        );
        assert!(spec.best_of == 1 || spec.best_of == 3, "{fmt}: best_of");
        assert!(!spec.cr_refs.is_empty(), "{fmt}: cr_refs");
    }

    assert_eq!(
        format_spec(TournamentFormat::PauperEdh4p).commander_damage_threshold,
        Some(16)
    );
    assert_eq!(
        format_spec(TournamentFormat::Commander6pGrandMelee).range_of_influence,
        Some(1)
    );
    assert_eq!(
        format_spec(TournamentFormat::Emperor3v3).range_of_influence,
        Some(1)
    );
    assert_eq!(format_spec(TournamentFormat::ConstructedBo3).best_of, 3);
    assert_eq!(format_spec(TournamentFormat::DuelCommander1v1).best_of, 3);
}

#[test]
fn full_280_game_corpus_passes_with_zero_violations_and_repeatable_hash() {
    let cfg = TournamentCorpusConfig::default();
    assert_eq!(cfg.games_per_format, 20);
    assert_eq!(cfg.base_seed, 0x70E9_2026);
    assert_eq!(cfg.max_turns_per_game, 12);

    let report_a = run_tournament_corpus(&cfg);
    let report_b = run_tournament_corpus(&cfg);

    assert_eq!(report_a.total_games, 280);
    assert_eq!(report_a.formats_tested, 14);
    assert_eq!(report_a.by_format.len(), 14);
    assert_eq!(
        report_a.total_violations,
        0,
        "violations by format: {:?}",
        report_a
            .by_format
            .iter()
            .filter(|s| s.violations > 0)
            .map(|s| (s.format, s.violations))
            .collect::<Vec<_>>()
    );
    assert!(report_a.passed);
    assert_eq!(report_a.corpus_hash, report_b.corpus_hash);

    assert!(
        report_a.total_eliminations > 0,
        "expected real eliminations"
    );
    assert!(
        report_a.total_commander_kills > 0,
        "expected lethal commander damage kills"
    );
    assert!(report_a.total_loop_draws > 0, "expected cEDH loop draws");

    for summary in &report_a.by_format {
        assert_eq!(summary.games_played, 20);
        assert_eq!(summary.wins + summary.draws, 20);
        assert_eq!(summary.violations, 0);
    }

    // Serde JSON round-trip check.
    let json = serde_json::to_string(&report_a).expect("serialize corpus report");
    let decoded: TournamentCorpusReport =
        serde_json::from_str(&json).expect("deserialize corpus report");
    assert_eq!(decoded.total_games, report_a.total_games);
    assert_eq!(decoded.corpus_hash, report_a.corpus_hash);
    assert_eq!(decoded.passed, report_a.passed);
    assert_eq!(decoded.by_format, report_a.by_format);

    eprintln!(
        "280-game corpus: elims={} cmdr_kills={} loop_draws={} hash={:#018x} elapsed_ms={:.2}",
        report_a.total_eliminations,
        report_a.total_commander_kills,
        report_a.total_loop_draws,
        report_a.corpus_hash,
        report_a.elapsed_ms,
    );
}

#[test]
fn swiss_8_player_3_round_constructed_bo3_has_valid_omw_and_zero_rematches() {
    let cfg = SwissTournamentConfig {
        player_count: 8,
        rounds: 3,
        format: TournamentFormat::ConstructedBo3,
        seed: 0xC0DE_1337,
    };

    let report_a = run_swiss_tournament(&cfg).expect("constructed bo3 swiss");
    let report_b = run_swiss_tournament(&cfg).expect("constructed bo3 swiss repeat");

    assert!(report_a.passed, "{:?}", report_a.invariant_violations);
    assert!(report_a.invariant_violations.is_empty());
    assert_eq!(report_a.rounds_completed, 3);
    assert_eq!(report_a.total_matches, 12);
    assert_eq!(report_a.standings.len(), 8);
    assert!(report_a.champion_id.is_some());
    assert_eq!(report_a.tournament_hash, report_b.tournament_hash);

    // Ensure zero rematches across 3 rounds of 8-player Swiss.
    let mut pairs = BTreeSet::new();
    for m in &report_a.matches {
        assert_eq!(m.players.len(), 2);
        let a = m.players[0].min(m.players[1]);
        let b = m.players[0].max(m.players[1]);
        assert!(pairs.insert((a, b)), "unexpected rematch ({a}, {b})");
    }

    for row in &report_a.standings {
        assert!(row.omw_pct >= MIN_MWP_FLOOR - 1e-5);
        assert!(row.omw_pct <= 1.0 + 1e-5);
        assert_eq!(row.wins + row.losses + row.draws, 3);
        assert_eq!(row.match_points, row.wins * 3 + row.draws);
    }

    let json = serde_json::to_string(&report_a).expect("serialize swiss report");
    let decoded: ef_mtg_tournament::SwissTournamentReport =
        serde_json::from_str(&json).expect("deserialize swiss report");
    assert_eq!(decoded, report_a);

    eprintln!(
        "ConstructedBo3 Swiss: champion={:?} top={:?} hash={:#018x}",
        report_a.champion_id, report_a.standings[0], report_a.tournament_hash,
    );
}

#[test]
fn swiss_8_player_3_round_cedh_4p_pods_valid_and_deterministic() {
    let cfg = SwissTournamentConfig {
        player_count: 8,
        rounds: 3,
        format: TournamentFormat::CompetitiveEdh4p,
        seed: 0xCED4_2026,
    };

    let report_a = run_swiss_tournament(&cfg).expect("cedh 4p swiss");
    let report_b = run_swiss_tournament(&cfg).expect("cedh 4p swiss repeat");

    assert!(report_a.passed, "{:?}", report_a.invariant_violations);
    assert_eq!(report_a.rounds_completed, 3);
    assert_eq!(report_a.total_matches, 6);
    assert_eq!(report_a.standings.len(), 8);
    assert!(report_a.champion_id.is_some());
    assert_eq!(report_a.tournament_hash, report_b.tournament_hash);

    for row in &report_a.standings {
        assert!(row.omw_pct >= MIN_MWP_FLOOR - 1e-5);
        assert!(row.omw_pct <= 1.0 + 1e-5);
    }

    eprintln!(
        "CompetitiveEdh4p Swiss: champion={:?} top={:?} hash={:#018x}",
        report_a.champion_id, report_a.standings[0], report_a.tournament_hash,
    );
}

#[test]
fn swiss_rejects_unsupported_format_and_bad_counts() {
    let bad_fmt = run_swiss_tournament(&SwissTournamentConfig {
        player_count: 6,
        rounds: 2,
        format: TournamentFormat::Emperor3v3,
        seed: 1,
    });
    assert!(matches!(
        bad_fmt,
        Err(TournamentError::UnsupportedSwissFormat(
            TournamentFormat::Emperor3v3
        ))
    ));

    let bad_count = run_swiss_tournament(&SwissTournamentConfig {
        player_count: 7,
        rounds: 2,
        format: TournamentFormat::ConstructedBo3,
        seed: 1,
    });
    assert!(matches!(
        bad_count,
        Err(TournamentError::InvalidPlayerCount { .. })
    ));

    let bad_rounds = run_swiss_tournament(&SwissTournamentConfig {
        player_count: 8,
        rounds: 0,
        format: TournamentFormat::ConstructedBo3,
        seed: 1,
    });
    assert!(matches!(
        bad_rounds,
        Err(TournamentError::InvalidRoundCount(0))
    ));
}
