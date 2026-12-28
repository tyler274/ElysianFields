//! Integration tests for 4-player Commander Swiss pairing, banlist gate,
//! Ante opt-in isolation, and starter-deck protection.

use ef_mtg_tournament::{
    SWISS_OMW_FLOOR_BPS, SwissPodEntrant, can_join_tournament_pod, compute_tournament_banlist_hash,
    pair_commander_swiss_round,
};

fn entrant(id: &str, pts: u32, omw: u16, ante: bool, hash: u64, starter: bool) -> SwissPodEntrant {
    SwissPodEntrant {
        player_id: id.to_string(),
        match_points: pts,
        omw_bps: omw,
        game_win_bps: 5_000,
        ante_opt_in: ante,
        banlist_hash: hash,
        starter_deck_protected: starter,
    }
}

#[test]
fn banlist_hash_is_order_and_case_independent() {
    let h1 = compute_tournament_banlist_hash(&["Mana Crypt", "Dockside"], &["Gifts Ungiven"]);
    let h2 = compute_tournament_banlist_hash(&["  dockside ", "MANA CRYPT"], &["gifts ungiven"]);
    let h3 = compute_tournament_banlist_hash(&["Mana Crypt"], &["Gifts Ungiven"]);
    assert_eq!(h1, h2);
    assert_ne!(h1, h3);
}

#[test]
fn swiss_pairing_isolates_ante_rejects_bad_hash_and_protects_starters() {
    let pod_hash = compute_tournament_banlist_hash(&["Mana Crypt"], &[]);
    let wrong_hash = compute_tournament_banlist_hash(&["Sol Ring"], &[]);

    let entrants = vec![
        entrant("p1", 6, 6_000, true, pod_hash, true),
        entrant("p2", 6, 5_500, true, pod_hash, false),
        entrant("p3", 3, 2_000, true, pod_hash, true),
        entrant("p4", 3, 4_500, true, pod_hash, false),
        entrant("p5_bye", 0, 3_333, true, pod_hash, false),
        entrant("p_no_ante", 9, 9_000, false, pod_hash, true),
        entrant("p_bad_hash", 9, 9_000, true, wrong_hash, false),
    ];

    assert_eq!(entrants[2].clamped_omw_bps(), SWISS_OMW_FLOOR_BPS);

    let r1 = pair_commander_swiss_round(1, true, pod_hash, &entrants);
    let r2 = pair_commander_swiss_round(1, true, pod_hash, &entrants);
    assert_eq!(r1, r2);
    assert_eq!(r1.pods.len(), 1);
    assert_eq!(r1.pods[0].starter_decks_at_risk, 0);
    assert_eq!(r1.pods[0].starter_protected_count, 2);
    assert_eq!(r1.bye_player_ids, vec!["p5_bye"]);
    assert_eq!(r1.rejected_players.len(), 2);

    // Rejected players never appear in any pod.
    for pod in &r1.pods {
        assert!(!pod.seated_player_ids.contains(&"p_no_ante".to_string()));
        assert!(!pod.seated_player_ids.contains(&"p_bad_hash".to_string()));
    }

    // Spot check admission gate matching both formal harnesses.
    for pod_ante in [false, true] {
        for player_ante in [false, true] {
            for (ph, plh) in [(pod_hash, pod_hash), (pod_hash, wrong_hash)] {
                let allowed = can_join_tournament_pod(pod_ante, ph, player_ante, plh);
                if ph != plh || pod_ante != player_ante {
                    assert!(!allowed);
                }
            }
        }
    }
}
