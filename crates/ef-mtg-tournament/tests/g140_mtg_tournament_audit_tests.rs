#![forbid(unsafe_code)]
//! Regression tests for bounded Swiss backtracking, duplicate entrant rejection,
//! player/round limits, and pure-ASCII corpus integrity in `ef-mtg-tournament`.

use std::collections::BTreeSet;

use ef_mtg_tournament::swiss::{MAX_SWISS_PLAYERS, MAX_SWISS_ROUNDS};
use ef_mtg_tournament::{
    SwissEntrantRecord, SwissPairingBoundsError, SwissPodEntrant, SwissTournamentConfig,
    TournamentError, TournamentFormat, pair_commander_swiss_round, pair_swiss_round_no_repeats,
    run_swiss_tournament,
};

#[test]
fn swiss_rejects_excessive_player_and_round_counts() {
    let too_many_players = SwissTournamentConfig {
        player_count: MAX_SWISS_PLAYERS + 2,
        rounds: 2,
        format: TournamentFormat::ConstructedBo3,
        seed: 7,
    };
    assert!(matches!(
        run_swiss_tournament(&too_many_players),
        Err(TournamentError::InvalidPlayerCount { .. })
    ));

    let u32_overflow_players = SwissTournamentConfig {
        player_count: usize::MAX,
        rounds: 1,
        format: TournamentFormat::ConstructedBo3,
        seed: 7,
    };
    assert!(matches!(
        run_swiss_tournament(&u32_overflow_players),
        Err(TournamentError::InvalidPlayerCount { .. })
    ));

    let too_many_rounds = SwissTournamentConfig {
        player_count: 4,
        rounds: MAX_SWISS_ROUNDS + 1,
        format: TournamentFormat::ConstructedBo3,
        seed: 7,
    };
    assert!(matches!(
        run_swiss_tournament(&too_many_rounds),
        Err(TournamentError::InvalidRoundCount(_))
    ));
}

#[test]
fn repeat_free_swiss_backtracking_is_bounded_on_dense_graph() {
    // 16 entrants forming an unsatisfiable repeat-free pairing graph:
    // the first 15 have played everyone among themselves except player 16,
    // leaving 14 players who cannot all pair cleanly without exhausting the budget.
    let mut entrants = Vec::with_capacity(16);
    for id in 1..=16_u32 {
        let mut prior = BTreeSet::new();
        if id <= 15 {
            for other in 1..=15_u32 {
                if other != id {
                    let _ = prior.insert(other);
                }
            }
        }
        entrants.push(SwissEntrantRecord {
            player_id: id,
            match_points: 0,
            received_bye: false,
            prior_opponents: prior,
        });
    }
    let err = pair_swiss_round_no_repeats(&entrants)
        .expect_err("unsatisfiable dense graph must terminate and fail closed");
    assert!(matches!(
        err,
        SwissPairingBoundsError::NoRepeatFreePairingAvailable { player_count: 16 }
    ));
}

#[test]
fn commander_swiss_pod_rejects_duplicate_player_ids() {
    let pod_hash = 0x1234_5678_u64;
    let entrants = vec![
        SwissPodEntrant {
            player_id: "alice".to_owned(),
            match_points: 6,
            omw_bps: 5_000,
            game_win_bps: 6_000,
            ante_opt_in: false,
            banlist_hash: pod_hash,
            starter_deck_protected: true,
        },
        SwissPodEntrant {
            player_id: "alice".to_owned(),
            match_points: 6,
            omw_bps: 5_000,
            game_win_bps: 6_000,
            ante_opt_in: false,
            banlist_hash: pod_hash,
            starter_deck_protected: true,
        },
        SwissPodEntrant {
            player_id: "bob".to_owned(),
            match_points: 3,
            omw_bps: 5_000,
            game_win_bps: 5_000,
            ante_opt_in: false,
            banlist_hash: pod_hash,
            starter_deck_protected: false,
        },
        SwissPodEntrant {
            player_id: "carol".to_owned(),
            match_points: 3,
            omw_bps: 5_000,
            game_win_bps: 5_000,
            ante_opt_in: false,
            banlist_hash: pod_hash,
            starter_deck_protected: false,
        },
        SwissPodEntrant {
            player_id: "dave".to_owned(),
            match_points: 0,
            omw_bps: 3_300,
            game_win_bps: 4_000,
            ante_opt_in: false,
            banlist_hash: pod_hash,
            starter_deck_protected: false,
        },
    ];

    let pairing = pair_commander_swiss_round(1, false, pod_hash, &entrants);
    assert_eq!(pairing.pods.len(), 1);
    assert!(pairing.bye_player_ids.is_empty());
    assert_eq!(
        pairing.rejected_players,
        vec![("alice".to_owned(), "duplicate_player_id".to_owned())]
    );
    let unique: BTreeSet<&str> = pairing.pods[0]
        .seated_player_ids
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(unique.len(), 4);
}
