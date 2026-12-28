//! G146.62 E2E QA suite for `ef-interactive-duel`:
//! - Control/bidi action rejection and deterministic replay digests
//! - Bounded turn and replay log caps

#![forbid(unsafe_code)]

use ef_interactive_duel::{
    InteractiveBoundsError, InteractiveSession, MAX_INTERACTIVE_TURN_NUMBER, PlayMode,
    advance_turn_monotonic_pure,
};

#[test]
fn interactive_duel_rejects_control_bidi_and_stays_deterministic() {
    assert_eq!(
        advance_turn_monotonic_pure(MAX_INTERACTIVE_TURN_NUMBER, MAX_INTERACTIVE_TURN_NUMBER),
        Err(InteractiveBoundsError::TurnCeilingReached {
            current_turn: MAX_INTERACTIVE_TURN_NUMBER,
            max_turn: MAX_INTERACTIVE_TURN_NUMBER
        })
    );

    let mut s1 = InteractiveSession::new(PlayMode::Tutorial, 123).expect("s1");
    assert!(s1.apply_action("play_land\x00").is_err());
    assert!(s1.apply_action("play\u{202e}land").is_err());

    let mut s2 = InteractiveSession::new(PlayMode::Tutorial, 123).expect("s2");
    let o1 = s1.apply_action("play_land").expect("o1");
    let o2 = s2.apply_action("play_land").expect("o2");
    assert_eq!(o1.state_digest, o2.state_digest);
}
