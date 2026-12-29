#![forbid(unsafe_code)]

use ef_roguelike_bevy_screens::{
    ActiveScreen, MAX_MAP_DEPTH, MAX_SCREEN_HISTORY_CAP, MIN_SCREEN_HISTORY_CAP, ScreenBoundError,
    clamp_map_depth_pure, clamp_screen_history_cap_pure, is_screen_transition_allowed_pure,
    validate_map_depth_pure,
};

#[test]
fn roguelike_screen_depth_and_history_cap_stay_strictly_bounded() {
    assert_eq!(clamp_map_depth_pure(0), 0);
    assert_eq!(clamp_map_depth_pure(u16::MAX), MAX_MAP_DEPTH);
    assert_eq!(
        validate_map_depth_pure(MAX_MAP_DEPTH.saturating_add(1)),
        Err(ScreenBoundError::MapDepthOutOfRange {
            depth: MAX_MAP_DEPTH + 1,
            max_depth: MAX_MAP_DEPTH,
        })
    );
    assert_eq!(clamp_screen_history_cap_pure(0), MIN_SCREEN_HISTORY_CAP);
    assert_eq!(
        clamp_screen_history_cap_pure(usize::MAX),
        MAX_SCREEN_HISTORY_CAP
    );
}

#[test]
fn roguelike_screen_transition_matrix_blocks_self_and_illegal_jumps() {
    for screen in [
        ActiveScreen::StarMap,
        ActiveScreen::BlessingDraft,
        ActiveScreen::ShopRespite,
        ActiveScreen::Occurrence,
        ActiveScreen::RaccoonRaidHud,
    ] {
        assert!(!is_screen_transition_allowed_pure(screen, screen));
    }
    assert!(is_screen_transition_allowed_pure(
        ActiveScreen::StarMap,
        ActiveScreen::RaccoonRaidHud
    ));
    assert!(is_screen_transition_allowed_pure(
        ActiveScreen::RaccoonRaidHud,
        ActiveScreen::StarMap
    ));
    assert!(!is_screen_transition_allowed_pure(
        ActiveScreen::RaccoonRaidHud,
        ActiveScreen::ShopRespite
    ));
}
