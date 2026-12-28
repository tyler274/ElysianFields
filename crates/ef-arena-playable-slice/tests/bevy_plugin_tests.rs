#![cfg(feature = "bevy-plugin")]

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::state::state::State;
use bevy::ui::widget::Text;
use ef_arena_playable_slice::SlicePhase;
use ef_arena_playable_slice::bevy_plugin::{
    ArenaPlayableSliceBevyPlugin, PlayableSliceHudRoot, PlayableSliceMetricsText,
    PlayableSlicePhaseText, PlayableSliceResource, PlayableSliceState, RunPlayableSliceEvent,
    ToggleSliceClarityEvent, TransitionSlicePhaseEvent,
};
use ef_arena_table_ux::TacticalClarityMode;

#[test]
fn playable_slice_plugin_transitions_state_and_updates_ui() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ArenaPlayableSliceBevyPlugin));
    app.update();

    assert_eq!(
        app.world().resource::<State<PlayableSliceState>>().get(),
        &PlayableSliceState::Onboarding
    );
    assert_eq!(
        app.world_mut()
            .query::<&PlayableSliceHudRoot>()
            .iter(app.world())
            .count(),
        1
    );

    // Transition to LiveMatchTable via message.
    app.world_mut().write_message(TransitionSlicePhaseEvent {
        next_phase: SlicePhase::LiveMatchTable,
    });
    app.update();
    app.update();

    assert_eq!(
        app.world().resource::<State<PlayableSliceState>>().get(),
        &PlayableSliceState::LiveMatchTable
    );

    // Toggle clarity mode on active table frame.
    let before = app
        .world()
        .resource::<PlayableSliceResource>()
        .active_frame
        .as_ref()
        .expect("active frame")
        .clarity_mode;
    assert_eq!(before, TacticalClarityMode::Cinematic3d);

    app.world_mut().write_message(ToggleSliceClarityEvent);
    app.update();

    let after = app
        .world()
        .resource::<PlayableSliceResource>()
        .active_frame
        .as_ref()
        .expect("active frame")
        .clarity_mode;
    assert_ne!(before, after);

    // Run full showcase and verify VictorySettled state + PASS metrics text.
    app.world_mut()
        .write_message(RunPlayableSliceEvent::default());
    app.update();
    app.update();

    assert_eq!(
        app.world().resource::<State<PlayableSliceState>>().get(),
        &PlayableSliceState::VictorySettled
    );
    let mut phase_q = app
        .world_mut()
        .query_filtered::<&Text, bevy::ecs::query::With<PlayableSlicePhaseText>>();
    let phase_text = phase_q.iter(app.world()).next().expect("phase text");
    assert!(phase_text.0.contains("Victory"));

    let mut metrics_q = app
        .world_mut()
        .query_filtered::<&Text, bevy::ecs::query::With<PlayableSliceMetricsText>>();
    let metrics_text = metrics_q.iter(app.world()).next().expect("metrics text");
    assert!(metrics_text.0.contains("Checks: PASS"));
}
