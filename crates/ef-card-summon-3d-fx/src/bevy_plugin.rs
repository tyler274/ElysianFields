//! Opt-in Bevy `0.20.1` plugin wiring [`SummonChoreographer`] into `bevy_pbr`
//! holographic [`StandardMaterial`] handles, ECS portal entities, and `bevy_gizmos`
//! ring/beam debug visualization.

use std::collections::{BTreeMap, BTreeSet};

use bevy::app::{App, Plugin, Update};
use bevy::asset::{Assets, Handle};
use bevy::color::{Color, LinearRgba};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::common_conditions::resource_exists;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::gizmos::config::GizmoConfigStore;
use bevy::gizmos::prelude::Gizmos;
use bevy::math::{Isometry3d, Quat, Vec3};
use bevy::pbr::StandardMaterial;
use bevy::time::Time;
use bevy::transform::components::Transform;

use crate::choreographer::{FrameSnapshot, SubmissionOutcome, SummonChoreographer};
use crate::keyframes::AudioCueTrigger;
use crate::types::{CombatFxRequest, FxMode, Rgba8, SummonRequest, TimelineKind};

const DEFAULT_HEADLESS_DT_MS: u32 = 16;

/// Ordered [`Update`] sets registered by [`CardSummon3dFxBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardSummon3dFxSystemSet {
    /// Drain summon, token-batch, storm, combat-FX, and turn-reset messages.
    SubmitRequests,
    /// Advance [`SummonChoreographer`] monotonically from [`Time`] or fixed step.
    TickChoreographer,
    /// Synchronize portal ECS entities, transforms, and `bevy_pbr` materials.
    SyncEntities,
    /// Draw optional `bevy_gizmos` summon ring and pillar diagnostics.
    DrawGizmos,
}

/// Optional deterministic clock override for [`CardSummon3dFxBevyPlugin`].
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CardSummonFxConfig {
    /// When `Some(ms)`, steps the choreographer by a fixed `ms` per update tick
    /// instead of reading [`Time::delta`].
    pub fixed_step_ms: Option<u32>,
}

/// ECS resource owning the active [`SummonChoreographer`] and latest snapshot telemetry.
#[derive(Resource, Debug, Clone)]
pub struct CardSummonChoreographerResource {
    /// Underlying deterministic hologram choreography engine.
    pub choreographer: SummonChoreographer,
    /// Most recent snapshot emitted by [`SummonChoreographer::tick_ms`].
    pub last_snapshot: Option<FrameSnapshot>,
    /// Most recent submission outcome accepted by the choreographer.
    pub last_outcome: Option<SubmissionOutcome>,
    /// Most recent validation or budget submission error string, if any.
    pub last_error: Option<String>,
    /// Total update ticks executed by the plugin.
    pub ticks: u64,
}

impl Default for CardSummonChoreographerResource {
    fn default() -> Self {
        Self {
            choreographer: SummonChoreographer::with_defaults(),
            last_snapshot: None,
            last_outcome: None,
            last_error: None,
            ticks: 0,
        }
    }
}

/// Cached `bevy_pbr` [`StandardMaterial`] handles keyed by active timeline ID.
#[derive(Resource, Debug, Clone, Default)]
pub struct CardSummonPbrMaterials {
    /// Material handle per active hologram summon timeline ID.
    pub materials_by_timeline: BTreeMap<u64, Handle<StandardMaterial>>,
    /// Total material allocations performed across all timelines.
    pub build_count: u64,
}

/// ECS message requesting a single hologram card summon or spell-cast timeline.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SubmitSummonFxMessage(pub SummonRequest);

/// ECS message requesting a clustered batch of identical token summons.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SubmitTokenBatchFxMessage {
    /// Template summon request for the token archetype.
    pub request: SummonRequest,
    /// Number of tokens created in this batch (`>= 1`).
    pub count: u32,
}

/// ECS message requesting a storm cascade of spell copies.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SubmitStormSpellFxMessage {
    /// Template summon request for the storm spell.
    pub request: SummonRequest,
    /// Total storm copies (`>= 1`).
    pub storm_count: u32,
}

/// ECS message requesting a combat clash or spell-stack VFX event.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SubmitCombatFxMessage(pub CombatFxRequest);

/// ECS message resetting per-turn clarity governor counters for `turn_number`.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BeginTurnFxMessage(pub u32);

/// ECS message re-emitting triggered [`AudioCueTrigger`] events downstream.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct CardSummonAudioCueMessage(pub AudioCueTrigger);

/// ECS component synchronized with each active [`SummonChoreographer`] timeline.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct SummonPortalEntity {
    /// Unique timeline identifier assigned by [`SummonChoreographer`].
    pub timeline_id: u64,
    /// Timeline choreography category.
    pub kind: TimelineKind,
    /// Assigned board-clarity throttle tier.
    pub mode: FxMode,
    /// Current portal radius converted from millimeters to meters.
    pub portal_radius_m: f32,
    /// Current portal elevation above the tabletop in meters.
    pub portal_elevation_m: f32,
    /// Normalized portal ring opacity in `0.0..=1.0`.
    pub portal_opacity: f32,
    /// Normalized elemental burst intensity in `0.0..=1.0`.
    pub burst_intensity: f32,
    /// Normalized wireframe hologram opacity in `0.0..=1.0`.
    pub wireframe_opacity: f32,
    /// Normalized solid hologram opacity in `0.0..=1.0`.
    pub solid_opacity: f32,
    /// Currently active particle emitter count reported by the governor.
    pub active_emitters: u16,
    /// Optional stacked token or storm badge label (e.g., `"x12"`).
    pub badge: Option<String>,
    /// Primary HSR Path color encoded as linear/sRGB byte tuple `[r, g, b, a]`.
    pub color_rgba: [u8; 4],
}

/// Converts an [`Rgba8`] swatch into a Bevy sRGB [`Color`].
#[must_use]
pub fn rgba8_to_color(c: Rgba8) -> Color {
    Color::srgba(
        f32::from(c.r) / 255.0,
        f32::from(c.g) / 255.0,
        f32::from(c.b) / 255.0,
        f32::from(c.a) / 255.0,
    )
}

/// Builds an emissive translucent `bevy_pbr` [`StandardMaterial`] for a summon hologram.
#[must_use]
pub fn build_hologram_material(
    path_color: Rgba8,
    element_color: Rgba8,
    solid_opacity: f32,
    burst_intensity: f32,
) -> StandardMaterial {
    let alpha = solid_opacity.clamp(0.1, 1.0);
    let emissive_gain = 1.0 + burst_intensity.clamp(0.0, 1.0) * 3.0;
    let base_color = Color::srgba(
        f32::from(path_color.r) / 255.0,
        f32::from(path_color.g) / 255.0,
        f32::from(path_color.b) / 255.0,
        alpha,
    );
    let emissive = LinearRgba::new(
        (f32::from(element_color.r) / 255.0) * emissive_gain,
        (f32::from(element_color.g) / 255.0) * emissive_gain,
        (f32::from(element_color.b) / 255.0) * emissive_gain,
        1.0,
    );

    StandardMaterial {
        base_color,
        emissive,
        perceptual_roughness: 0.25,
        metallic: 0.15,
        unlit: false,
        ..Default::default()
    }
}

/// Opt-in Bevy `0.20.1` plugin integrating [`SummonChoreographer`] with `bevy_pbr`
/// materials, ECS portal entities, and `bevy_gizmos` diagnostics.
#[derive(Debug, Default)]
pub struct CardSummon3dFxBevyPlugin;

impl Plugin for CardSummon3dFxBevyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CardSummonFxConfig>()
            .init_resource::<CardSummonChoreographerResource>()
            .init_resource::<CardSummonPbrMaterials>()
            .add_message::<SubmitSummonFxMessage>()
            .add_message::<SubmitTokenBatchFxMessage>()
            .add_message::<SubmitStormSpellFxMessage>()
            .add_message::<SubmitCombatFxMessage>()
            .add_message::<BeginTurnFxMessage>()
            .add_message::<CardSummonAudioCueMessage>()
            .configure_sets(
                Update,
                (
                    CardSummon3dFxSystemSet::SubmitRequests,
                    CardSummon3dFxSystemSet::TickChoreographer,
                    CardSummon3dFxSystemSet::SyncEntities,
                    CardSummon3dFxSystemSet::DrawGizmos,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    apply_summon_fx_messages.in_set(CardSummon3dFxSystemSet::SubmitRequests),
                    tick_summon_choreographer.in_set(CardSummon3dFxSystemSet::TickChoreographer),
                    sync_summon_portal_entities.in_set(CardSummon3dFxSystemSet::SyncEntities),
                    draw_summon_portal_gizmos
                        .in_set(CardSummon3dFxSystemSet::DrawGizmos)
                        .run_if(resource_exists::<GizmoConfigStore>),
                ),
            );
    }
}

fn apply_summon_fx_messages(
    mut state: ResMut<CardSummonChoreographerResource>,
    mut turn_events: MessageReader<BeginTurnFxMessage>,
    mut summon_events: MessageReader<SubmitSummonFxMessage>,
    mut token_events: MessageReader<SubmitTokenBatchFxMessage>,
    mut storm_events: MessageReader<SubmitStormSpellFxMessage>,
    mut combat_events: MessageReader<SubmitCombatFxMessage>,
) {
    for turn in turn_events.read() {
        state.choreographer.begin_turn(turn.0);
    }

    for msg in summon_events.read() {
        match state.choreographer.submit_summon(&msg.0) {
            Ok(outcome) => {
                state.last_outcome = Some(outcome);
                state.last_error = None;
            }
            Err(err) => {
                state.last_error = Some(err.to_string());
            }
        }
    }

    for msg in token_events.read() {
        match state
            .choreographer
            .submit_token_batch(&msg.request, msg.count)
        {
            Ok(outcome) => {
                state.last_outcome = Some(outcome);
                state.last_error = None;
            }
            Err(err) => {
                state.last_error = Some(err.to_string());
            }
        }
    }

    for msg in storm_events.read() {
        match state
            .choreographer
            .submit_storm_spell(&msg.request, msg.storm_count)
        {
            Ok(outcomes) => {
                if let Some(last) = outcomes.into_iter().last() {
                    state.last_outcome = Some(last);
                }
                state.last_error = None;
            }
            Err(err) => {
                state.last_error = Some(err.to_string());
            }
        }
    }

    for msg in combat_events.read() {
        match state.choreographer.submit_combat_event(&msg.0) {
            Ok(outcome) => {
                state.last_outcome = Some(outcome);
                state.last_error = None;
            }
            Err(err) => {
                state.last_error = Some(err.to_string());
            }
        }
    }
}

fn tick_summon_choreographer(
    config: Res<CardSummonFxConfig>,
    time: Option<Res<Time>>,
    mut state: ResMut<CardSummonChoreographerResource>,
    mut audio_writer: MessageWriter<CardSummonAudioCueMessage>,
) {
    let dt_ms = config.fixed_step_ms.unwrap_or_else(|| {
        time.map_or(DEFAULT_HEADLESS_DT_MS, |t| {
            let millis = t.delta().as_millis();
            u32::try_from(millis)
                .unwrap_or(u32::MAX)
                .max(DEFAULT_HEADLESS_DT_MS)
        })
    });

    let snapshot = state.choreographer.tick_ms(dt_ms);
    for cue in &snapshot.triggered_audio_cues {
        audio_writer.write(CardSummonAudioCueMessage(cue.clone()));
    }
    state.last_snapshot = Some(snapshot);
    state.ticks = state.ticks.saturating_add(1);
}

#[allow(clippy::cast_precision_loss)]
fn sync_summon_portal_entities(
    mut commands: Commands,
    state: Res<CardSummonChoreographerResource>,
    mut materials_cache: ResMut<CardSummonPbrMaterials>,
    mut material_assets: Option<ResMut<Assets<StandardMaterial>>>,
    mut existing: Query<(Entity, &mut SummonPortalEntity, &mut Transform)>,
) {
    let Some(snapshot) = state.last_snapshot.as_ref() else {
        return;
    };

    let timeline_meta: BTreeMap<u64, (Rgba8, Rgba8, Option<String>)> = state
        .choreographer
        .active_timelines()
        .iter()
        .map(|tl| {
            let badge = if tl.nameplate.stack_badge.is_empty() {
                None
            } else {
                Some(tl.nameplate.stack_badge.clone())
            };
            (
                tl.id,
                (tl.profile.primary_color, tl.profile.accent_color, badge),
            )
        })
        .collect();

    let mut live_ids = BTreeSet::new();
    let mut existing_by_id: BTreeMap<u64, (Entity, SummonPortalEntity, Transform)> =
        BTreeMap::new();
    for (entity, portal, transform) in &mut existing {
        existing_by_id.insert(portal.timeline_id, (entity, portal.clone(), *transform));
    }

    for pose in &snapshot.active_timelines {
        live_ids.insert(pose.timeline_id);
        let (primary, accent, badge) = timeline_meta.get(&pose.timeline_id).cloned().unwrap_or((
            Rgba8::new(140, 200, 255, 255),
            Rgba8::new(255, 230, 140, 255),
            None,
        ));

        let portal_state = SummonPortalEntity {
            timeline_id: pose.timeline_id,
            kind: pose.kind,
            mode: pose.mode,
            portal_radius_m: pose.portal_radius_mm as f32 / 1000.0,
            portal_elevation_m: pose.portal_elevation_mm as f32 / 1000.0,
            portal_opacity: f32::from(pose.portal_opacity_permille) / 1000.0,
            burst_intensity: f32::from(pose.burst_intensity_permille) / 1000.0,
            wireframe_opacity: f32::from(pose.wireframe_opacity_permille) / 1000.0,
            solid_opacity: f32::from(pose.solid_opacity_permille) / 1000.0,
            active_emitters: pose.active_emitters,
            badge,
            color_rgba: [primary.r, primary.g, primary.b, primary.a],
        };

        let scale = (f32::from(pose.hologram_scale_permille) / 1000.0).max(0.05);
        let transform = Transform {
            translation: Vec3::new(
                pose.hologram_pos_mm.x as f32 / 1000.0,
                pose.hologram_pos_mm.y as f32 / 1000.0,
                pose.hologram_pos_mm.z as f32 / 1000.0,
            ),
            rotation: Quat::from_rotation_y(
                (pose.portal_rotation_deg_x10 as f32 / 10.0).to_radians(),
            ),
            scale: Vec3::splat(scale),
        };

        if let Some(assets) = material_assets.as_deref_mut() {
            let mat = build_hologram_material(
                primary,
                accent,
                portal_state.solid_opacity,
                portal_state.burst_intensity,
            );
            if let Some(handle) = materials_cache.materials_by_timeline.get(&pose.timeline_id) {
                if let Some(mut existing_mat) = assets.get_mut(handle) {
                    *existing_mat = mat;
                }
            } else {
                let handle = assets.add(mat);
                materials_cache
                    .materials_by_timeline
                    .insert(pose.timeline_id, handle);
                materials_cache.build_count = materials_cache.build_count.saturating_add(1);
            }
        }

        if let Some((entity, _, _)) = existing_by_id.remove(&pose.timeline_id) {
            commands.entity(entity).insert((portal_state, transform));
        } else {
            commands.spawn((portal_state, transform));
        }
    }

    for (stale_id, (entity, _, _)) in existing_by_id {
        if !live_ids.contains(&stale_id) {
            commands.entity(entity).despawn();
            materials_cache.materials_by_timeline.remove(&stale_id);
        }
    }

    materials_cache
        .materials_by_timeline
        .retain(|id, _| live_ids.contains(id));
}

fn draw_summon_portal_gizmos(
    mut gizmos: Gizmos,
    portals: Query<(&SummonPortalEntity, &Transform)>,
) {
    for (portal, transform) in &portals {
        let [r, g, b, _] = portal.color_rgba;
        let ring_color = Color::srgba(
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
            portal.portal_opacity.clamp(0.1, 1.0),
        );
        let center = Vec3::new(
            transform.translation.x,
            portal.portal_elevation_m,
            transform.translation.z,
        );
        let iso = Isometry3d::new(center, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2));
        let radius = portal.portal_radius_m.max(0.1);
        gizmos.circle(iso, radius, ring_color);
        gizmos.line(center, transform.translation, ring_color);
    }
}
