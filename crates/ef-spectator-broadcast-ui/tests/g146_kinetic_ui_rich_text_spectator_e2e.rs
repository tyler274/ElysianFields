#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-spectator-broadcast-ui`:
//! anti-snipe frame delay gating, top-deck odds BPS bounds, and win-probability
//! distribution conservation.

use ef_spectator_broadcast_ui::{
    compute_top_deck_odds_bps, is_frame_delay_cleared, validate_win_prob_bps_distribution,
};

#[test]
fn spectator_anti_snipe_delay_and_bps_distributions_fail_closed() {
    assert!(!is_frame_delay_cleared(100, 105, 10));
    assert!(is_frame_delay_cleared(100, 110, 10));
    assert!(is_frame_delay_cleared(100, 200, 10));

    let odds = compute_top_deck_odds_bps(4, 40);
    assert_eq!(odds.draw_bps, 1_000);
    let zero_lib = compute_top_deck_odds_bps(4, 0);
    assert_eq!(zero_lib.draw_bps, 0);

    assert_eq!(
        validate_win_prob_bps_distribution(&[2_500, 2_500, 2_500, 2_500]),
        Ok(10_000)
    );
    assert!(validate_win_prob_bps_distribution(&[6_000, 5_000]).is_err());
}
