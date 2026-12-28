#![forbid(unsafe_code)]

//! Regression tests for G140 deep audit of `ef-game-shell`.

use bevy::a11y::AccessibilityNode;
use bevy::prelude::{Text, With};
use ef_game_shell::state::{MAX_SHELL_ERROR_LOG_ENTRIES, MAX_SHELL_ERROR_MESSAGE_BYTES};
use ef_game_shell::{
    ActiveModeSummary, GameModeState, ShellCommand, ShellErrorLog, ShellRootNode,
    build_headless_shell_app, sanitize_ascii_ui_text,
};
use ef_mtg_rules::PlayerId;

#[test]
fn sanitize_ascii_ui_text_strips_control_and_bidi_characters() {
    let sanitized = sanitize_ascii_ui_text("ok\x1b[31m\n\r\t\x00\x7f\u{202e}spoof\u{200b}");
    assert!(sanitized.is_ascii());
    assert!(sanitized.bytes().all(|b| (0x20..=0x7e).contains(&b)));
    assert!(!sanitized.contains('\x1b'));
    assert!(!sanitized.contains('\n'));
    assert!(!sanitized.contains('\0'));
    assert!(!sanitized.contains('\x7f'));
}

#[test]
fn shell_error_log_bounds_entry_count_and_message_length() {
    let mut log = ShellErrorLog::default();
    let long_unicode = "\u{2026}".repeat(MAX_SHELL_ERROR_MESSAGE_BYTES);
    log.push(long_unicode);
    assert_eq!(log.0.len(), 1);
    assert!(log.0[0].len() <= MAX_SHELL_ERROR_MESSAGE_BYTES);
    assert!(log.0[0].is_ascii());

    for i in 0..(MAX_SHELL_ERROR_LOG_ENTRIES + 25) {
        log.push(format!("err-{i}"));
    }
    assert_eq!(log.0.len(), MAX_SHELL_ERROR_LOG_ENTRIES);
    assert_eq!(
        log.0.last().map(String::as_str),
        Some(format!("err-{}", MAX_SHELL_ERROR_LOG_ENTRIES + 24).as_str())
    );
}

#[test]
fn empty_encounter_id_and_oversized_coop_seat_list_fail_closed() {
    let mut app = build_headless_shell_app();
    app.update();

    app.world_mut()
        .write_message(ShellCommand::LaunchStoryEncounter {
            encounter_id: "   \n\t ".to_owned(),
        });
    app.update();
    app.update();
    let mode = *app
        .world()
        .resource::<bevy::state::state::State<GameModeState>>()
        .get();
    assert_eq!(mode, GameModeState::ParlorCarHub);
    assert_eq!(
        app.world().resource::<ShellErrorLog>().0.first(),
        Some(&"empty story encounter id".to_owned())
    );

    let many_seats: Vec<PlayerId> = (0_u32..32).map(PlayerId).collect();
    app.world_mut()
        .write_message(ShellCommand::StartRoguelikeRun {
            seed: 99,
            protocol: 1,
            coop_seats: many_seats,
        });
    app.update();
    app.update();
    let mode_after = *app
        .world()
        .resource::<bevy::state::state::State<GameModeState>>()
        .get();
    assert_eq!(mode_after, GameModeState::ParlorCarHub);
    assert_eq!(app.world().resource::<ShellErrorLog>().0.len(), 2);
}

#[test]
fn sync_shell_a11y_sanitizes_directly_mutated_summary_title_for_text_node() {
    let mut app = build_headless_shell_app();
    app.update();

    app.world_mut().resource_mut::<ActiveModeSummary>().title =
        "Hub\x1b[32m \u{2014} Alert\n".to_owned();
    app.update();

    let mut query = app
        .world_mut()
        .query_filtered::<(&Text, &AccessibilityNode), With<ShellRootNode>>();
    let (text, a11y) = query.single(app.world()).expect("root node");
    assert_eq!(text.0, "Hub [32m - Alert ");
    assert_eq!(a11y.0.label(), Some("Hub [32m - Alert "));
}
