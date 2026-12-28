#![forbid(unsafe_code)]

use ef_match_stats_profile_ux::{
    LapidaryTrophyCase, MatchMode, MatchRecord, PlayerProfileV1, ReplayRef, TrophyEvent,
    apply_pod_rating_update,
};

fn valid_sha() -> String {
    "a".repeat(64)
}

fn record_with_link(link: &str) -> MatchRecord {
    MatchRecord {
        match_id: "m-1".to_owned(),
        mode: MatchMode::Commander4p,
        deck_id: "d-1".to_owned(),
        commander_name: "Cmd".to_owned(),
        pod_size: 4,
        seat_index: 0,
        placement: 1,
        won: true,
        turn_ended: 7,
        bracket: 3,
        auto_pass_count: 1,
        opponents: vec!["op-1".to_owned()],
        replay_ref: ReplayRef::new(link, valid_sha()),
        timestamp_epoch_s: 100,
    }
}

#[test]
fn replay_ref_rejects_double_encoded_traversal_nul_and_bidi_chars() {
    let bad_links = [
        "ef://replay/%252e%252e/secret.efreplay",
        "ef://replay/sub%5cfile.efreplay",
        "ef://replay/sub%255cfile.efreplay",
        "ef://replay/file%00.efreplay",
        "ef://replay/file%2500.efreplay",
        "ef://replay/file\u{202E}.efreplay",
        "ef://replay/file\u{00AD}.efreplay",
        "ef://replay/file\u{2060}.efreplay",
    ];
    for link in bad_links {
        let mut p = PlayerProfileV1::new("p1", "Alice", "Cmd", 3);
        assert!(
            p.record_match(record_with_link(link)).is_err(),
            "expected replay link to be rejected: {link:?}"
        );
    }

    let mut p = PlayerProfileV1::new("p1", "Alice", "Cmd", 3);
    assert!(
        p.record_match(record_with_link("ef://replay/clean-01.efreplay"))
            .is_ok()
    );
}

#[test]
fn pod_rating_update_is_zero_sum_and_trophy_case_is_monotonic() {
    let update = apply_pod_rating_update([1_200, 1_500, 900, 1_200], [1, 2, 3, 4], 32);
    let delta_sum: i32 = update.raw_deltas.iter().sum();
    assert_eq!(delta_sum, 0);
    assert!(
        update
            .new_ratings
            .iter()
            .all(|&r| (100..=4_000).contains(&r))
    );

    let mut case = LapidaryTrophyCase::default();
    case.apply_event(&TrophyEvent::ForgeEssexMasterwork {
        optical_score_bps: 12_500,
    });
    assert_eq!(case.peak_essex_cut_score_bps, 10_000);
    case.apply_event(&TrophyEvent::ForgeEssexMasterwork {
        optical_score_bps: 4_000,
    });
    assert_eq!(case.peak_essex_cut_score_bps, 10_000);
    assert_eq!(case.essex_masterworks_forged, 2);
}
