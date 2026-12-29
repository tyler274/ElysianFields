#![forbid(unsafe_code)]

use ef_roguelike_bevy_screens::{
    ActiveScreen, MAX_MAP_DEPTH, MAX_SCREEN_HISTORY_CAP, MIN_SCREEN_HISTORY_CAP, ScreenBoundError,
    ScreenHistoryStack, clamp_map_depth_pure, clamp_screen_history_cap_pure,
    is_screen_transition_allowed_pure, pop_depth_checked_pure, push_depth_checked_pure,
    screen_from_rank_pure, validate_map_depth_pure, validate_screen_transition_pure,
};

#[test]
fn screen_transition_matrix_and_map_depth_bounds_fail_closed() {
    assert_eq!(clamp_map_depth_pure(u16::MAX), MAX_MAP_DEPTH);
    assert_eq!(
        validate_map_depth_pure(MAX_MAP_DEPTH + 1),
        Err(ScreenBoundError::MapDepthOutOfRange {
            depth: MAX_MAP_DEPTH + 1,
            max_depth: MAX_MAP_DEPTH,
        })
    );
    assert_eq!(validate_map_depth_pure(0), Ok(0));
    assert_eq!(screen_from_rank_pure(5), None);

    for rank in 0..=4u8 {
        let screen = screen_from_rank_pure(rank).expect("valid screen rank");
        assert!(!is_screen_transition_allowed_pure(screen, screen));
        assert_eq!(
            validate_screen_transition_pure(screen, screen),
            Err(ScreenBoundError::DisallowedScreenTransition {
                from: screen,
                to: screen,
            })
        );
        if screen != ActiveScreen::StarMap {
            assert!(is_screen_transition_allowed_pure(
                ActiveScreen::StarMap,
                screen
            ));
            assert!(is_screen_transition_allowed_pure(
                screen,
                ActiveScreen::StarMap
            ));
        }
    }
    assert!(is_screen_transition_allowed_pure(
        ActiveScreen::Occurrence,
        ActiveScreen::BlessingDraft
    ));
    assert!(!is_screen_transition_allowed_pure(
        ActiveScreen::RaccoonRaidHud,
        ActiveScreen::BlessingDraft
    ));
}

#[test]
fn screen_history_stack_enforces_capacity_and_push_pop_symmetry() {
    assert_eq!(clamp_screen_history_cap_pure(0), MIN_SCREEN_HISTORY_CAP);
    assert_eq!(
        clamp_screen_history_cap_pure(usize::MAX),
        MAX_SCREEN_HISTORY_CAP
    );
    assert_eq!(
        pop_depth_checked_pure(0),
        Err(ScreenBoundError::HistoryStackEmpty)
    );
    assert_eq!(
        push_depth_checked_pure(MAX_SCREEN_HISTORY_CAP, usize::MAX),
        Err(ScreenBoundError::HistoryStackFull {
            len: MAX_SCREEN_HISTORY_CAP,
            cap: MAX_SCREEN_HISTORY_CAP,
        })
    );

    let mut stack = ScreenHistoryStack::new_clamped(ActiveScreen::StarMap, 2);
    assert_eq!(stack.cap(), 2);
    assert_eq!(stack.back_len(), 0);
    assert!(stack.push_screen(ActiveScreen::Occurrence).is_ok());
    assert!(stack.push_screen(ActiveScreen::BlessingDraft).is_ok());
    assert_eq!(
        stack.push_screen(ActiveScreen::ShopRespite),
        Err(ScreenBoundError::HistoryStackFull { len: 2, cap: 2 })
    );
    assert_eq!(stack.current(), ActiveScreen::BlessingDraft);
    assert_eq!(stack.pop_screen(), Ok(ActiveScreen::Occurrence));
    assert_eq!(stack.pop_screen(), Ok(ActiveScreen::StarMap));
    assert_eq!(stack.pop_screen(), Err(ScreenBoundError::HistoryStackEmpty));
}
