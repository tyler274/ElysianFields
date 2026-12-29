//! G146 E2E coverage for `ef-roguelike-bevy-screens`: screen depth/history caps,
//! transition invariants, and deterministic solo run view snapshots.

#![forbid(unsafe_code)]

use ef_commander_live_session::DeckId;
use ef_divergent_roguelike_session::{DivergentRunSession, RunConfig};
use ef_roguelike_bevy_screens::{
    ActiveScreen, MAX_MAP_DEPTH, MAX_SCREEN_HISTORY_CAP, MIN_SCREEN_HISTORY_CAP,
    RoguelikeScreensState, clamp_map_depth_pure, clamp_screen_history_cap_pure,
    is_screen_transition_allowed_pure,
};

#[test]
fn roguelike_screens_bounds_and_snapshot_parity_hold() {
    assert_eq!(clamp_map_depth_pure(u16::MAX), MAX_MAP_DEPTH);
    assert_eq!(clamp_screen_history_cap_pure(0), MIN_SCREEN_HISTORY_CAP);
    assert_eq!(
        clamp_screen_history_cap_pure(usize::MAX),
        MAX_SCREEN_HISTORY_CAP
    );
    assert!(!is_screen_transition_allowed_pure(
        ActiveScreen::RaccoonRaidHud,
        ActiveScreen::ShopRespite
    ));
    assert!(is_screen_transition_allowed_pure(
        ActiveScreen::StarMap,
        ActiveScreen::RaccoonRaidHud
    ));

    let run_a =
        DivergentRunSession::new(RunConfig::solo(42, DeckId::BelobogCitadel)).expect("solo run A");
    let run_b =
        DivergentRunSession::new(RunConfig::solo(42, DeckId::BelobogCitadel)).expect("solo run B");
    let state_a = RoguelikeScreensState::new(run_a, None);
    let state_b = RoguelikeScreensState::new(run_b, None);
    assert_eq!(state_a.active_screen, state_b.active_screen);
    assert_eq!(state_a.state_digest(), state_b.state_digest());
    assert_eq!(state_a.star_map_view(), state_b.star_map_view());
}
