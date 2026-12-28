#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-arena-gui-state`:
//! control/C1/invisible/BiDi stripping on join address and player name inputs
//! and deterministic screen transition safety.

use ef_arena_gui_state::{ArenaGuiState, ArenaUiInput};

#[test]
fn join_form_strips_controls_c1_and_bidi_from_address_and_name() {
    let mut state = ArenaGuiState::new();
    let _ = state.apply(ArenaUiInput::SetJoinAddress(
        " 127.0.0.1:7777\x00\n\u{0085}\u{200B}\u{202E} ".to_owned(),
    ));
    assert_eq!(state.join_form.server_address, "127.0.0.1:7777");

    let _ = state.apply(ArenaUiInput::SetPlayerName(
        " Stelle\x00\u{0085}\u{00AD}\u{061C}\u{180E}\u{200B}\u{202E}\u{2066}\u{FEFF} ".to_owned(),
    ));
    assert_eq!(state.join_form.player_name, "Stelle");

    // Invisible-only name must be rejected without clobbering existing name.
    let _ = state.apply(ArenaUiInput::SetPlayerName(
        "\u{200B}\u{202E}\u{0085}".to_owned(),
    ));
    assert_eq!(state.join_form.player_name, "Stelle");
}
