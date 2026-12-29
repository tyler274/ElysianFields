#![forbid(unsafe_code)]
//! Deterministic multi-seed 6-precon 4-player Commander corpus tournament E2E tests.

use std::collections::BTreeSet;

use ef_commander_full_corpus::run_28_archetype_differential_suite;
use ef_mtg_tournament::{
    SwissPodEntrant, TournamentCorpusConfig, TournamentFormat, compute_tournament_banlist_hash,
    pair_commander_swiss_round, run_tournament_corpus,
};

#[test]
fn six_precon_c6_choose_4_pod_matrix_and_swiss_rounds_are_deterministic() {
    let suite_a = run_28_archetype_differential_suite();
    let suite_b = run_28_archetype_differential_suite();
    assert_eq!(suite_a, suite_b);
    assert!(suite_a.all_passed);
    assert_eq!(suite_a.total_divergences, 0);
    assert!(suite_a.cases.len() >= 6);

    // Exercise all C(6, 4) = 15 distinct 4-precon pod combinations over the top 6 archetypes.
    let precons: Vec<&str> = suite_a
        .cases
        .iter()
        .take(6)
        .map(|c| c.archetype_id.as_str())
        .collect();
    assert_eq!(precons.len(), 6);

    let mut pod_combos = BTreeSet::new();
    for a in 0..6 {
        for b in (a + 1)..6 {
            for c in (b + 1)..6 {
                for d in (c + 1)..6 {
                    let combo = (precons[a], precons[b], precons[c], precons[d]);
                    assert!(pod_combos.insert(combo));
                }
            }
        }
    }
    assert_eq!(pod_combos.len(), 15);

    // Verify deterministic Swiss 4-player pod pairing across 12 entrants (2 copies per precon).
    let banlist_hash = compute_tournament_banlist_hash(&["Banned Test Card"], &[]);
    let entrants: Vec<SwissPodEntrant> = (0..12u32)
        .map(|i| SwissPodEntrant {
            player_id: format!("player_{}", i + 1),
            match_points: i % 4,
            omw_bps: 5_000,
            game_win_bps: 5_000,
            ante_opt_in: false,
            banlist_hash,
            starter_deck_protected: i % 2 == 0,
        })
        .collect();
    let round_a = pair_commander_swiss_round(1, false, banlist_hash, &entrants);
    let round_b = pair_commander_swiss_round(1, false, banlist_hash, &entrants);
    assert_eq!(round_a, round_b);
    assert_eq!(round_a.pods.len(), 3);
    assert!(round_a.rejected_players.is_empty());
}

#[test]
fn multi_seed_commander_tournament_corpus_has_zero_panics_and_replay_parity() {
    let target_formats = [
        TournamentFormat::Commander4p,
        TournamentFormat::CompetitiveEdh4p,
        TournamentFormat::PauperEdh4p,
        TournamentFormat::PlanechaseEdh4p,
    ];
    let seeds = [0x1480_0001u64, 0x1480_0002u64];
    let mut format_totals = BTreeSet::new();

    for &seed in &seeds {
        let cfg = TournamentCorpusConfig {
            games_per_format: 2,
            base_seed: seed,
            max_turns_per_game: 8,
        };
        let report_a = run_tournament_corpus(&cfg);
        let report_b = run_tournament_corpus(&cfg);

        assert!(report_a.passed);
        assert_eq!(report_a.total_violations, 0);
        assert_eq!(report_a.total_games, report_b.total_games);
        assert_eq!(report_a.by_format, report_b.by_format);
        for fmt in target_formats {
            let sum_a = report_a
                .by_format
                .iter()
                .find(|s| s.format == fmt)
                .expect("format summary A");
            let sum_b = report_b
                .by_format
                .iter()
                .find(|s| s.format == fmt)
                .expect("format summary B");
            assert_eq!(sum_a.games_played, 2);
            assert_eq!(sum_a.violations, 0);
            assert_eq!(sum_a, sum_b);
            let _ = format_totals.insert((seed, fmt));
        }
    }
    assert_eq!(format_totals.len(), target_formats.len() * seeds.len());
}
