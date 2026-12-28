#![forbid(unsafe_code)]

//! Regression tests for G140 deep audit of `ef-playable-shell`.

use ef_playable_shell::{
    LaunchModeId, NavDirection, PlayableShell, RenderBudgetTier, SaveProfileV1, ShellCommand,
    ShellError,
};

#[test]
fn navigate_normalizes_out_of_bounds_focused_index_without_overflow() {
    let mut shell = PlayableShell::new("stelle", RenderBudgetTier::Desktop).expect("shell");

    shell.focused_index = usize::MAX;
    let _ = shell
        .apply_command(ShellCommand::Navigate(NavDirection::Right))
        .expect("right should normalize");
    assert!(shell.focused_index < LaunchModeId::ALL.len());

    shell.focused_index = usize::MAX;
    let _ = shell
        .apply_command(ShellCommand::Navigate(NavDirection::Left))
        .expect("left should normalize");
    assert!(shell.focused_index < LaunchModeId::ALL.len());
}

#[test]
fn launch_history_is_bounded_across_repeated_launches() {
    let mut shell = PlayableShell::new("stelle", RenderBudgetTier::Desktop).expect("shell");
    for _ in 0..300 {
        let _ = shell
            .launch_commander_pod(Default::default())
            .expect("pod launch");
    }
    assert_eq!(shell.launched_history.len(), 256);
}

#[test]
fn save_profile_rejects_control_chars_and_oversized_player_id() {
    let ctrl = SaveProfileV1::new_default("stelle\nadmin");
    assert!(matches!(
        ctrl,
        Err(ShellError::InvalidSaveField {
            field: "player_id",
            ..
        })
    ));

    let long_id = "x".repeat(129);
    let oversized = SaveProfileV1::new_default(long_id);
    assert!(matches!(
        oversized,
        Err(ShellError::InvalidSaveField {
            field: "player_id",
            ..
        })
    ));
}
