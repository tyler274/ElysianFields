//! G145 E2E QA suite for `ef-commander-matchmaker` verifying control/bidi
//! stripping in Rule-0 tags and banlist hashes, strict Ante/visibility pod
//! segregation, and deterministic Swiss 4-pod seating.

#![forbid(unsafe_code)]

use ef_commander_matchmaker::{
    PodAnteMode, PodDecklistPolicy, PodSegregationKey, PodVisibilityPolicy, Rule0MatchConfig,
    Rule0PodCandidate, SegregatedPodQueue, SegregatedQueueTicket, canonicalize_rule0_tag,
    compute_banlist_hash, rule0_pair_conflicts, seat_swiss_4pods,
};

#[test]
fn rule0_tags_and_banlist_hash_strip_control_and_invisible_chars() {
    assert_eq!(
        canonicalize_rule0_tag("no\u{200B}_mass\u{00AD} ld\u{202E}"),
        "no-mass-ld"
    );
    assert!(rule0_pair_conflicts("no\u{200B}_mass_ld", "mass\x1B-ld-ok"));

    let clean = compute_banlist_hash(&["Sol Ring", "Mana Crypt"], &["Coalition Victory"]);
    let obfuscated = compute_banlist_hash(
        &["  mana\u{200B} crypt ", "sol\u{00AD} ring\u{202E}\x07"],
        &["\u{FEFF}coalition victory"],
    );
    assert_eq!(clean, obfuscated);
}

#[test]
fn segregated_queue_and_rule0_seating_isolate_ante_and_visibility() {
    let mut queue = SegregatedPodQueue::new();
    for id in 0..3 {
        queue
            .enqueue(SegregatedQueueTicket {
                player_id: id,
                bracket: 2,
                wait_ticks: 5,
                key: PodSegregationKey {
                    ante_mode: PodAnteMode::NoAnte,
                    visibility: PodVisibilityPolicy::Closed,
                    override_digest: 1,
                },
            })
            .expect("enqueue no-ante");
    }
    queue
        .enqueue(SegregatedQueueTicket {
            player_id: 99,
            bracket: 2,
            wait_ticks: 100,
            key: PodSegregationKey {
                ante_mode: PodAnteMode::AnteEnabled,
                visibility: PodVisibilityPolicy::Closed,
                override_digest: 1,
            },
        })
        .expect("enqueue ante");
    assert!(queue.form_segregated_pods(1).is_empty());

    let ban_hash = compute_banlist_hash(&["Mana Crypt"], &[]);
    let cands: Vec<Rule0PodCandidate> = (0..5)
        .map(|i| Rule0PodCandidate {
            player_id: format!("p{i}"),
            banlist_hash: ban_hash,
            visibility_policy: PodDecklistPolicy::Hidden,
            bracket: 2,
            ante_opt_in: i == 4,
            match_points: 3,
            opp_match_win_bps: 5_000,
            game_win_bps: 5_000,
            rating_elo: 1_500 + i * 10,
        })
        .collect();
    let r1 = seat_swiss_4pods(1, &cands, Rule0MatchConfig::default());
    let r2 = seat_swiss_4pods(1, &cands, Rule0MatchConfig::default());
    assert_eq!(r1, r2);
    assert_eq!(r1.pods.len(), 1);
    assert!(!r1.pods[0].is_ante_pod);
    assert_eq!(r1.unmatched_player_ids, vec!["p4".to_owned()]);
}
