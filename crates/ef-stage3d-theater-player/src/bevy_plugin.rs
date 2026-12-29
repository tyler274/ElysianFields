//! Opt-in, ALSA-free Bevy `0.20.1` plugin wiring [`Stage3dTheaterPlayer`] into
//! `bevy_gltf` [`GltfAssetLabel`] scene references and `bevy_animation`
//! [`AnimationPlayer`] actor drivers.

use bevy::animation::AnimationPlayer;
use bevy::app::{App, Plugin, Update};
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::gltf::GltfAssetLabel;
use bevy::time::Time;
use ef_audio_director::{MusicState, WorldAlbum};
use ef_stage3d_core::{DistributionProfile, Stage3dAct};

use crate::player::Stage3dTheaterPlayer;
use crate::timeline::{CameraShotKind, PlaybackSpeedMode, TheaterCueFrame};

const DEFAULT_HEADLESS_STEP_MS: u64 = 16;

/// Ordered [`Update`] sets registered by [`Stage3dTheaterBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage3dTheaterSystemSet {
    /// Drain act-loading, act-selection, speed, and play/pause messages.
    ApplyCommands,
    /// Advance [`Stage3dTheaterPlayer`] monotonically and emit [`TheaterCueFrame`] messages.
    StepPlayback,
    /// Synchronize `bevy_gltf` / `bevy_animation` actor driver components.
    SyncStageActors,
}

/// Configuration controlling playback stepping for [`Stage3dTheaterBevyPlugin`].
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage3dTheaterConfig {
    /// Optional fixed millisecond step per tick for deterministic playback tests.
    pub fixed_step_ms: Option<u64>,
    /// Whether playback automatically advances during `Update`.
    pub playing: bool,
}

impl Default for Stage3dTheaterConfig {
    fn default() -> Self {
        Self {
            fixed_step_ms: None,
            playing: true,
        }
    }
}

/// ECS resource owning the active [`Stage3dTheaterPlayer`] and playback telemetry.
#[derive(Resource, Debug, Clone)]
pub struct Stage3dTheaterResource {
    /// Underlying Spoiler-Firewall-enforcing Stage3D theater player.
    pub player: Stage3dTheaterPlayer,
    /// Total cue frames emitted by this plugin.
    pub emitted_frames: u64,
    /// Most recent cue frame emitted during playback.
    pub last_frame: Option<TheaterCueFrame>,
    /// Most recent compile, licensing, or Spoiler Firewall error message.
    pub last_error: Option<String>,
}

impl Default for Stage3dTheaterResource {
    fn default() -> Self {
        Self {
            player: Stage3dTheaterPlayer::new(
                PlaybackSpeedMode::Normal1x,
                DistributionProfile::Commercial,
                1,
            ),
            emitted_frames: 0,
            last_frame: None,
            last_error: None,
        }
    }
}

/// ECS message compiling and appending a [`Stage3dAct`] to the theater player.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct LoadTheaterActMessage {
    /// Raw Stage3D act payload validated against Spoiler Firewall and voice licensing.
    pub act: Stage3dAct,
    /// World soundtrack album paired with the act.
    pub world_album: WorldAlbum,
}

/// ECS message switching the active loaded act index.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectTheaterActMessage(pub usize);

/// ECS message changing playback speed mode and recompiling loaded acts.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetTheaterSpeedMessage(pub PlaybackSpeedMode);

/// ECS message toggling playback advance (`true` = playing, `false` = paused).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetTheaterPlayingMessage(pub bool);

/// ECS message emitted once for every due [`TheaterCueFrame`].
#[derive(Message, Debug, Clone, PartialEq)]
pub struct TheaterCueFrameEmittedMessage(pub TheaterCueFrame);

/// ECS component binding a Stage3D cast actor to Bevy `0.20.1` `bevy_gltf` /
/// `bevy_animation` playback state without requiring `bevy_audio` or ALSA.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct TheaterActorGltfDriver {
    /// Canonical Stage3D cast actor identifier.
    pub actor_id: String,
    /// glTF primary scene asset label formatted from [`GltfAssetLabel::Scene`].
    pub gltf_scene_label: String,
    /// Active VRM expression preset label.
    pub active_expression: String,
    /// Dominant lip-sync viseme cue for the current beat.
    pub dominant_viseme: String,
    /// Active adaptive music state synced to this actor's frame.
    pub active_music_state: MusicState,
    /// Active camera framing shot.
    pub active_camera_shot: CameraShotKind,
    /// Optional VFX shader key synced from the active beat's compiled choreography.
    pub active_vfx_shader: Option<String>,
    /// True while this actor is the speaking performer on the latest frame.
    pub speaking: bool,
    /// True when a Bevy [`AnimationPlayer`] component is attached to this entity.
    pub animation_player_attached: bool,
}

impl TheaterActorGltfDriver {
    /// Creates a new actor driver initialized to idle defaults.
    #[must_use]
    pub fn new(actor_id: impl Into<String>) -> Self {
        Self {
            actor_id: actor_id.into(),
            gltf_scene_label: default_theater_gltf_scene_label(),
            active_expression: "neutral".to_owned(),
            dominant_viseme: "sil".to_owned(),
            active_music_state: MusicState::ExplorationAmbient,
            active_camera_shot: CameraShotKind::EstablishingWide,
            active_vfx_shader: None,
            speaking: false,
            animation_player_attached: false,
        }
    }
}

/// Returns the canonical Bevy `bevy_gltf` scene label (`"Scene0"`).
#[must_use]
pub fn default_theater_gltf_scene_label() -> String {
    format!("{}", GltfAssetLabel::Scene(0))
}

/// Opt-in, ALSA-free Bevy `0.20.1` plugin driving [`Stage3dTheaterPlayer`] playback
/// and syncing `bevy_gltf` / `bevy_animation` stage actor drivers.
#[derive(Debug, Default)]
pub struct Stage3dTheaterBevyPlugin;

impl Plugin for Stage3dTheaterBevyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Stage3dTheaterConfig>()
            .init_resource::<Stage3dTheaterResource>()
            .add_message::<LoadTheaterActMessage>()
            .add_message::<SelectTheaterActMessage>()
            .add_message::<SetTheaterSpeedMessage>()
            .add_message::<SetTheaterPlayingMessage>()
            .add_message::<TheaterCueFrameEmittedMessage>()
            .configure_sets(
                Update,
                (
                    Stage3dTheaterSystemSet::ApplyCommands,
                    Stage3dTheaterSystemSet::StepPlayback,
                    Stage3dTheaterSystemSet::SyncStageActors,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    apply_theater_commands.in_set(Stage3dTheaterSystemSet::ApplyCommands),
                    step_theater_playback.in_set(Stage3dTheaterSystemSet::StepPlayback),
                    sync_theater_actor_drivers.in_set(Stage3dTheaterSystemSet::SyncStageActors),
                ),
            );
    }
}

fn scrub_ascii_diag(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii() && (0x20..=0x7e).contains(&(c as u8)) {
                c
            } else {
                '?'
            }
        })
        .collect()
}

fn apply_theater_commands(
    mut config: ResMut<Stage3dTheaterConfig>,
    mut theater: ResMut<Stage3dTheaterResource>,
    mut load_reader: MessageReader<LoadTheaterActMessage>,
    mut select_reader: MessageReader<SelectTheaterActMessage>,
    mut speed_reader: MessageReader<SetTheaterSpeedMessage>,
    mut play_reader: MessageReader<SetTheaterPlayingMessage>,
) {
    for msg in load_reader.read() {
        match theater
            .player
            .compile_and_load_act(msg.act.clone(), msg.world_album)
        {
            Ok(_) => theater.last_error = None,
            Err(err) => theater.last_error = Some(scrub_ascii_diag(&err.to_string())),
        }
    }

    for msg in select_reader.read() {
        match theater.player.select_act(msg.0) {
            Ok(_) => theater.last_error = None,
            Err(err) => theater.last_error = Some(scrub_ascii_diag(&err.to_string())),
        }
    }

    for msg in speed_reader.read() {
        match theater.player.set_speed(msg.0) {
            Ok(()) => theater.last_error = None,
            Err(err) => theater.last_error = Some(scrub_ascii_diag(&err.to_string())),
        }
    }

    for msg in play_reader.read() {
        config.playing = msg.0;
    }
}

fn step_theater_playback(
    config: Res<Stage3dTheaterConfig>,
    time: Option<Res<Time>>,
    mut theater: ResMut<Stage3dTheaterResource>,
    mut frame_writer: MessageWriter<TheaterCueFrameEmittedMessage>,
) {
    if !config.playing || theater.player.act_count() == 0 {
        return;
    }

    let dt_ms = config.fixed_step_ms.unwrap_or_else(|| {
        time.map_or(DEFAULT_HEADLESS_STEP_MS, |t| {
            let millis = t.delta().as_millis();
            u64::try_from(millis)
                .unwrap_or(u64::MAX)
                .max(DEFAULT_HEADLESS_STEP_MS)
        })
    });

    match theater.player.step_ms(dt_ms) {
        Ok(frames) => {
            for frame in frames {
                theater.emitted_frames = theater.emitted_frames.saturating_add(1);
                theater.last_frame = Some(frame.clone());
                frame_writer.write(TheaterCueFrameEmittedMessage(frame));
            }
            theater.last_error = None;
        }
        Err(err) => {
            theater.last_error = Some(scrub_ascii_diag(&err.to_string()));
        }
    }
}

fn dominant_expression_label(pose: &ef_stage3d_core::VrmExpressionPose) -> &'static str {
    let candidates = [
        ("happy", pose.happy),
        ("angry", pose.angry),
        ("sad", pose.sad),
        ("relaxed", pose.relaxed),
        ("surprised", pose.surprised),
    ];
    let mut best = "neutral";
    let mut best_weight = 0.0_f32;
    for (label, weight) in candidates {
        if weight.is_finite() && weight > best_weight {
            best = label;
            best_weight = weight;
        }
    }
    best
}

fn sync_theater_actor_drivers(
    theater: Res<Stage3dTheaterResource>,
    mut actors: Query<(&mut TheaterActorGltfDriver, Option<&AnimationPlayer>)>,
) {
    let latest = theater.last_frame.as_ref();
    for (mut driver, player) in &mut actors {
        driver.animation_player_attached = player.is_some();
        if let Some(frame) = latest {
            driver.active_music_state = frame.music_state;
            driver.active_camera_shot = frame.camera_shot;
            if driver.actor_id == frame.speaker {
                driver.speaking = true;
                driver.active_expression =
                    dominant_expression_label(&frame.viseme_hint.pose).to_owned();
                driver.dominant_viseme = frame.viseme_hint.channel.clone();
                driver.active_vfx_shader = frame
                    .vfx_choreography
                    .as_ref()
                    .map(|c| c.kind.label().to_owned());
            } else {
                driver.speaking = false;
                driver.active_vfx_shader = None;
            }
        }
    }
}
