//! Headless Bevy `0.20.1` plugin and ECS resources for Scene Studio authoring and script ticks.

use bevy::MinimalPlugins;
use bevy::prelude::{App, Message, MessageReader, Plugin, Res, ResMut, Resource, Update};
use bevy::state::app::StatesPlugin;

use crate::SceneStudioError;
use crate::history::SceneHistoryStack;
use crate::scene_doc::EfSceneDoc;
use crate::scripting::{ScriptEvalState, ScriptEvent, evaluate_script_event};

/// Active declarative scene document held in the Bevy ECS world.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct ActiveSceneDoc(pub EfSceneDoc);

/// Active bounded undo/redo history stack paired with [`ActiveSceneDoc`].
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct ActiveSceneHistory(pub SceneHistoryStack);

/// Runtime state accumulated while evaluating queued [`PendingScriptEvent`] messages.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct SceneScriptRuntime {
    /// Persistent script flags, counters, step budget, and emitted action log.
    pub eval_state: ScriptEvalState,
    /// Total number of script events successfully evaluated.
    pub processed_events: u64,
    /// Most recent evaluation error, if any.
    pub last_error: Option<SceneStudioError>,
}

/// Queued script event processed by [`SceneStudioPlugin`] during [`Update`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct PendingScriptEvent(pub ScriptEvent);

/// Headless Bevy `0.20.1` plugin registering Scene Studio resources and script evaluation system.
#[derive(Debug, Default, Clone, Copy)]
pub struct SceneStudioPlugin;

impl Plugin for SceneStudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveSceneDoc>()
            .init_resource::<ActiveSceneHistory>()
            .init_resource::<SceneScriptRuntime>()
            .add_message::<PendingScriptEvent>()
            .add_systems(Update, process_pending_script_events);
    }
}

/// Builds a ready-to-tick headless Bevy `0.20.1` app with `MinimalPlugins`,
/// `StatesPlugin`, and [`SceneStudioPlugin`].
pub fn build_headless_scene_studio_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, SceneStudioPlugin));
    app
}

fn process_pending_script_events(
    mut events: MessageReader<PendingScriptEvent>,
    doc: Res<ActiveSceneDoc>,
    mut runtime: ResMut<SceneScriptRuntime>,
) {
    for pending in events.read() {
        let Some(graph) = doc.0.script_graph.as_ref() else {
            continue;
        };
        match evaluate_script_event(graph, &pending.0, &mut runtime.eval_state) {
            Ok(_actions) => {
                runtime.processed_events = runtime.processed_events.saturating_add(1);
                runtime.last_error = None;
            }
            Err(err) => {
                runtime.last_error = Some(err);
            }
        }
    }
}
