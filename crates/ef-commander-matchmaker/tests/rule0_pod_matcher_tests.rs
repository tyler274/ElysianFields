#![forbid(unsafe_code)]
//! Integration tests for Rule-0 4-player Commander pod matching, banlist hash
//! canonicalization, decklist-visibility isolation, bracket spread capping,
//! Ante opt-in isolation, and deterministic Swiss 4-pod seating.

use ef_commander_matchmaker::{
    PodDecklistPolicy, RULE0_MATCHER_KANI_HARNESS_COUNT, Rule0IncompatibilityReason,
    Rule0MatchConfig, Rule0PodCandidate, check_4seat_compatibility, compute_banlist_hash,
    rule0_round_digest_hex, seat_swiss_4pods,
};

fn cand(
    id: &str,
    banlist_hash: u64,
    visibility_policy: PodDecklistPolicy,
    bracket: u8,
    ante_opt_in: bool,
    match_points: u32,
) -> Rule0PodCandidate {
    Rule0PodCandidate {
        player_id: id.to_owned(),
        banlist_hash,
        visibility_policy,
        bracket,
        ante_opt_in,
        match_points,
        opp_match_win_bps: 5_000,
        game_win_bps: 5_000,
        rating_elo: 1_500,
    }
}

#[test]
fn banlist_hash_is_order_and_case_independent_and_sensitive() {
    assert_eq!(RULE0_MATCHER_KANI_HARNESS_COUNT, 2);
    let h1 = compute_banlist_hash(&["Mana Crypt", "  jeweled lotus "], &["Braids"]);
    let h2 = compute_banlist_hash(
        &["JEWELED LOTUS", "mana crypt", "mana crypt"],
        &[" braids "],
    );
    let h3 = compute_banlist_hash(&["Mana Crypt"], &["Braids"]);
    assert_eq!(h1, h2);
    assert_ne!(h1, h3);
}

#[test]
fn compatibility_rejects_banlist_visibility_ante_and_bracket_violations() {
    let h_a = compute_banlist_hash(&["CardA"], &[]);
    let h_b = compute_banlist_hash(&["CardB"], &[]);

    let base = [
        cand("p1", h_a, PodDecklistPolicy::Hidden, 2, false, 6).compatibility_key(),
        cand("p2", h_a, PodDecklistPolicy::Hidden, 3, false, 6).compatibility_key(),
        cand("p3", h_a, PodDecklistPolicy::Hidden, 2, false, 6).compatibility_key(),
        cand("p4", h_a, PodDecklistPolicy::Hidden, 3, false, 6).compatibility_key(),
    ];
    assert_eq!(check_4seat_compatibility(base, 1), Ok(()));

    let mut bad_ban = base;
    bad_ban[3].banlist_hash = h_b;
    assert_eq!(
        check_4seat_compatibility(bad_ban, 1),
        Err(Rule0IncompatibilityReason::BanlistHashMismatch)
    );

    let mut bad_vis = base;
    bad_vis[2].visibility_code = PodDecklistPolicy::Open.code();
    assert_eq!(
        check_4seat_compatibility(bad_vis, 1),
        Err(Rule0IncompatibilityReason::VisibilityMismatch)
    );

    let mut bad_ante = base;
    bad_ante[1].ante_opt_in = true;
    assert_eq!(
        check_4seat_compatibility(bad_ante, 1),
        Err(Rule0IncompatibilityReason::AnteOptInMismatch)
    );

    let mut bad_spread = base;
    bad_spread[0].bracket = 1;
    bad_spread[3].bracket = 4;
    assert_eq!(
        check_4seat_compatibility(bad_spread, 1),
        Err(Rule0IncompatibilityReason::BracketSpreadExceeded)
    );
}

#[test]
fn swiss_4pod_seating_isolates_ante_banlist_and_visibility_deterministically() {
    let h1 = compute_banlist_hash(&["Alpha"], &[]);
    let h2 = compute_banlist_hash(&["Beta"], &[]);
    let cfg = Rule0MatchConfig::default();

    let players = vec![
        cand("a1", h1, PodDecklistPolicy::Hidden, 2, false, 9),
        cand("a2", h1, PodDecklistPolicy::Hidden, 2, false, 6),
        cand("a3", h1, PodDecklistPolicy::Hidden, 3, false, 6),
        cand("a4", h1, PodDecklistPolicy::Hidden, 3, false, 3),
        // Separate Ante pod with identical banlist & visibility
        cand("ante1", h1, PodDecklistPolicy::Hidden, 3, true, 9),
        cand("ante2", h1, PodDecklistPolicy::Hidden, 3, true, 6),
        cand("ante3", h1, PodDecklistPolicy::Hidden, 4, true, 3),
        cand("ante4", h1, PodDecklistPolicy::Hidden, 4, true, 0),
        // Incompatible stragglers must remain unmatched
        cand("stray_ban", h2, PodDecklistPolicy::Hidden, 2, false, 12),
        cand("stray_vis", h1, PodDecklistPolicy::Open, 2, false, 12),
        cand("stray_bracket", h1, PodDecklistPolicy::Hidden, 4, false, 12),
    ];

    let s1 = seat_swiss_4pods(2, &players, cfg);
    let s2 = seat_swiss_4pods(2, &players, cfg);
    assert_eq!(s1, s2);
    assert_eq!(s1.round_digest_hex, rule0_round_digest_hex(&s1));
    assert_eq!(s1.pods.len(), 2);
    assert_eq!(s1.unmatched_player_ids.len(), 3);

    for pod in &s1.pods {
        assert_eq!(pod.banlist_hash, h1);
        assert_eq!(pod.visibility_policy, PodDecklistPolicy::Hidden);
        assert!(pod.bracket_spread <= cfg.max_bracket_spread);
        let all_ante = pod.seat_player_ids.iter().all(|id| id.starts_with("ante"));
        let none_ante = pod.seat_player_ids.iter().all(|id| !id.starts_with("ante"));
        assert!(all_ante || none_ante);
        assert_eq!(pod.is_ante_pod, all_ante);
    }
    assert!(s1.unmatched_player_ids.contains(&"stray_ban".to_owned()));
    assert!(s1.unmatched_player_ids.contains(&"stray_vis".to_owned()));
    assert!(
        s1.unmatched_player_ids
            .contains(&"stray_bracket".to_owned())
    );
}
