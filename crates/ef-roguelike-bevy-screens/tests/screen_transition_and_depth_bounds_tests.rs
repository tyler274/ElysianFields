use ef_roguelike_bevy_screens::{
    ActiveScreen, MAX_MAP_DEPTH, MAX_SCREEN_HISTORY_CAP, MIN_SCREEN_HISTORY_CAP, ScreenBoundError,
    ScreenHistoryStack, clamp_map_depth_pure, clamp_screen_history_cap_pure,
    is_screen_transition_allowed_pure, validate_map_depth_pure, validate_screen_transition_pure,
};

#[test]
fn map_depth_clamping_and_validation() {
    assert_eq!(clamp_map_depth_pure(0), 0);
    assert_eq!(clamp_map_depth_pure(MAX_MAP_DEPTH), MAX_MAP_DEPTH);
    assert_eq!(clamp_map_depth_pure(u16::MAX), MAX_MAP_DEPTH);

    assert_eq!(validate_map_depth_pure(10), Ok(10));
    assert_eq!(
        validate_map_depth_pure(MAX_MAP_DEPTH + 1),
        Err(ScreenBoundError::MapDepthOutOfRange {
            depth: MAX_MAP_DEPTH + 1,
            max_depth: MAX_MAP_DEPTH,
        })
    );
}

#[test]
fn screen_transition_matrix_fails_closed() {
    assert!(!is_screen_transition_allowed_pure(
        ActiveScreen::StarMap,
        ActiveScreen::StarMap
    ));
    assert!(is_screen_transition_allowed_pure(
        ActiveScreen::StarMap,
        ActiveScreen::BlessingDraft
    ));
    assert!(is_screen_transition_allowed_pure(
        ActiveScreen::BlessingDraft,
        ActiveScreen::ShopRespite
    ));
    assert!(is_screen_transition_allowed_pure(
        ActiveScreen::Occurrence,
        ActiveScreen::BlessingDraft
    ));
    assert_eq!(
        validate_screen_transition_pure(ActiveScreen::Occurrence, ActiveScreen::RaccoonRaidHud),
        Err(ScreenBoundError::DisallowedScreenTransition {
            from: ActiveScreen::Occurrence,
            to: ActiveScreen::RaccoonRaidHud,
        })
    );
}

#[test]
fn screen_history_back_stack_preserves_push_pop_symmetry_and_cap() {
    assert_eq!(clamp_screen_history_cap_pure(0), MIN_SCREEN_HISTORY_CAP);
    assert_eq!(clamp_screen_history_cap_pure(999), MAX_SCREEN_HISTORY_CAP);

    let mut stack = ScreenHistoryStack::new_clamped(ActiveScreen::StarMap, 2);
    assert_eq!(stack.cap(), 2);
    assert_eq!(stack.back_len(), 0);
    assert_eq!(stack.pop_screen(), Err(ScreenBoundError::HistoryStackEmpty));

    assert_eq!(
        stack.push_screen(ActiveScreen::BlessingDraft),
        Ok(ActiveScreen::BlessingDraft)
    );
    assert_eq!(
        stack.push_screen(ActiveScreen::ShopRespite),
        Ok(ActiveScreen::ShopRespite)
    );
    assert_eq!(stack.back_len(), 2);
    assert_eq!(
        stack.push_screen(ActiveScreen::StarMap),
        Err(ScreenBoundError::HistoryStackFull { len: 2, cap: 2 })
    );
    assert_eq!(stack.current(), ActiveScreen::ShopRespite);

    assert_eq!(stack.pop_screen(), Ok(ActiveScreen::BlessingDraft));
    assert_eq!(stack.pop_screen(), Ok(ActiveScreen::StarMap));
    assert_eq!(stack.back_len(), 0);
}
