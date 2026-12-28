#![forbid(unsafe_code)]

use ef_commander_matchmaker::{
    EloConfig, SeasonLeaderboard, expected_score_bps, showcase_commander_matchmaker,
};

#[test]
fn g144_elo_expected_score_symmetry_and_zero_sum_pod_conservation() {
    for d in [0, 50, 200, 400, 1_200, 50_000, i32::MAX] {
        let a = expected_score_bps(d);
        let b = expected_score_bps(-d);
        assert!((0..=10_000).contains(&a));
        assert!((0..=10_000).contains(&b));
        assert_eq!(a + b, 10_000);
    }
    let min_val = expected_score_bps(i32::MIN);
    assert!((0..=10_000).contains(&min_val));

    let mut board = SeasonLeaderboard::new("g144-season", EloConfig::default()).expect("board");
    for (id, elo) in [("p1", 1_500), ("p2", 1_650), ("p3", 1_400), ("p4", 1_900)] {
        board
            .register_player(id, Some(elo))
            .expect("register player");
    }
    let pool_before = board.total_elo_pool();
    let _ = board
        .record_pod_winner(&["p1", "p2", "p3", "p4"], "p3")
        .expect("pod update");
    assert_eq!(board.total_elo_pool(), pool_before);
}

#[test]
fn g144_matchmaker_showcase_is_deterministic() {
    let a = showcase_commander_matchmaker();
    let b = showcase_commander_matchmaker();
    assert_eq!(a, b);
}
