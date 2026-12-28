//! G146.50 E2E QA suite for `ef-commander-matchmaker`:
//! - Rule-0 tag canonicalization strips invisible/bidi/control chars
//! - Elo score symmetry bounds and zero-sum pod conservation

#![forbid(unsafe_code)]

use ef_commander_matchmaker::{
    EloConfig, SeasonLeaderboard, canonicalize_rule0_tag, expected_score_bps,
    showcase_commander_matchmaker,
};

#[test]
fn matchmaker_rule0_sanitization_and_elo_zero_sum_hold() {
    assert_eq!(
        canonicalize_rule0_tag("  No\u{200b}_Infinites\u{202e}\u{0085} "),
        "no-infinites"
    );
    assert_eq!(canonicalize_rule0_tag("\u{200b}\u{202e}\u{00ad}"), "");

    for diff in [0, 200, 1_500, i32::MAX] {
        let a = expected_score_bps(diff);
        let b = expected_score_bps(-diff);
        assert_eq!(a + b, 10_000);
    }

    let mut board = SeasonLeaderboard::new("g146", EloConfig::default()).expect("board");
    for (id, elo) in [("a", 1_500), ("b", 1_600), ("c", 1_450), ("d", 1_750)] {
        board.register_player(id, Some(elo)).expect("reg");
    }
    let before = board.total_elo_pool();
    let _ = board
        .record_pod_winner(&["a", "b", "c", "d"], "c")
        .expect("pod");
    assert_eq!(board.total_elo_pool(), before);

    assert_eq!(
        showcase_commander_matchmaker(),
        showcase_commander_matchmaker()
    );
}
