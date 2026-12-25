//! Headless Bevy `0.20.1` plugin advancing active summon sequences.

use bevy::MinimalPlugins;
use bevy::prelude::{App, Plugin, Res, ResMut, Resource, Update};
use bevy::state::app::StatesPlugin;
use bevy::time::Time;

use crate::audio::{AudioCrossfadeCommand, BossPhaseAudioDirector};
use crate::sequence::{CameraRailPose, SummonSequence};
use crate::shaders::ShaderAssetCatalog;

/// Resource holding all active holographic summon sequences and recently retired IDs.
#[derive(Resource, Debug, Clone, Default)]
pub struct ActiveSummons {
    /// Currently playing summon sequences.
    pub sequences: Vec<SummonSequence>,
    /// Identifiers of sequences that have finished and been drained.
    pub completed_ids: Vec<String>,
    /// Most recently sampled camera rail pose, if any sequence has ticked.
    pub latest_pose: Option<CameraRailPose>,
}

impl ActiveSummons {
    /// Enqueues a new summon sequence for playback.
    pub fn push(&mut self, sequence: SummonSequence) {
        self.sequences.push(sequence);
    }

    /// Returns the number of currently active sequences.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.sequences.len()
    }

    /// Returns `true` when no summon sequences are active.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.sequences.is_empty()
    }

    /// Takes and clears the accumulated list of completed sequence IDs.
    pub fn drain_completed_ids(&mut self) -> Vec<String> {
        std::mem::take(&mut self.completed_ids)
    }
}

/// Bevy plugin registering summon sequence resources, shader catalog, and audio crossfade messages.
#[derive(Debug, Default)]
pub struct SummonVfxPlugin;

impl Plugin for SummonVfxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveSummons>()
            .init_resource::<BossPhaseAudioDirector>()
            .init_resource::<ShaderAssetCatalog>()
            .add_message::<AudioCrossfadeCommand>()
            .add_systems(Update, advance_active_summons);
    }
}

/// Builds a headless Bevy `0.20.1` application configured with `MinimalPlugins`,
/// `StatesPlugin`, and [`SummonVfxPlugin`].
pub fn build_headless_vfx_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, SummonVfxPlugin));
    app
}

/// Advances every active summon sequence by `dt` seconds, updates `latest_pose`,
/// and drains completed sequences into `completed_ids`.
pub fn advance_summons_by(active: &mut ActiveSummons, dt: f32) {
    let mut remaining = Vec::with_capacity(active.sequences.len());
    let mut next_pose = None;

    for mut sequence in active.sequences.drain(..) {
        let phase = sequence.advance(dt);
        let pose = sequence.current_pose();
        if next_pose.is_none() {
            next_pose = Some(pose);
        }
        if phase == crate::sequence::SummonPhase::Completed {
            active.completed_ids.push(sequence.sequence_id);
        } else {
            remaining.push(sequence);
        }
    }

    active.sequences = remaining;
    if next_pose.is_some() {
        active.latest_pose = next_pose;
    }
}

fn advance_active_summons(time: Res<Time>, mut active: ResMut<ActiveSummons>) {
    advance_summons_by(&mut active, time.delta_secs());
}
