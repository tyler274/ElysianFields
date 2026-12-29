//! Deterministic ECS update systems executed in chained order inside [`crate::Tabletop3dRuntimePlugin`].

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::{Commands, MessageWriter, Query, Res, ResMut};
use ef_arena_table_ux::{
    AnimClipState, CameraFocusTarget, PermanentCluster, TACTICAL_GHOST_MAX_OPACITY,
    TableViewportMode, TacticalClarityMode,
};
use ef_mtg_rules::{CardDefId, ObjectId, PlayerId};

use crate::components::{Card3dEntity, HeroRigController, SwarmClusterTransform};
use crate::fx_math::sanitize_dt_secs;
use crate::resources::{
    BudgetTelemetryResource, ClarityTransitionState, ClusterSyncMeta, CommanderCameraRig,
    DEFAULT_SPLIT_ANIM_DURATION_SECS, PendingTableFrame, RuntimeTimeStep, TabletopClusterIndex,
    TabletopSyncEvent, VfxTriggerQueue, default_seat_anchor, ease_out_cubic, lerp_3d,
};
use crate::rig_binding::rig_clip_spec;
use crate::swarm_bridge::{sanitize_finite_f32, sanitize_finite_vec3};

/// Minimum squared eye/look-at delta before snapping camera coordinates cleanly onto the target.
const CAMERA_SETTLE_EPSILON_SQ: f32 = 1.0e-6;

/// Step 1: Ingests [`PendingTableFrame`], spawns new clusters, updates existing components,
/// triggers split animations on newly split clusters, and despawns removed clusters with zero orphans.
#[allow(clippy::too_many_arguments)]
pub fn sync_arena_frame_to_ecs(
    mut commands: Commands,
    mut pending: ResMut<PendingTableFrame>,
    mut clarity: ResMut<ClarityTransitionState>,
    mut camera: ResMut<CommanderCameraRig>,
    mut telemetry: ResMut<BudgetTelemetryResource>,
    mut index: ResMut<TabletopClusterIndex>,
    mut vfx_queue: ResMut<VfxTriggerQueue>,
    mut events: MessageWriter<TabletopSyncEvent>,
    mut existing_query: Query<(
        &mut Card3dEntity,
        &mut HeroRigController,
        &mut SwarmClusterTransform,
    )>,
) {
    let Some(frame) = pending.take() else {
        return;
    };

    telemetry.max_hero_budget = frame.budget.max_hero_3d_models;
    telemetry.max_total_budget = frame.budget.max_total_3d_entities;

    if frame.clarity_mode != clarity.active_mode {
        let previous = clarity.active_mode;
        clarity.begin_transition(frame.clarity_mode);
        emit_event(
            TabletopSyncEvent::ClarityModeChanged {
                previous,
                next: frame.clarity_mode,
                transition_duration_secs: clarity.transition_duration_secs,
            },
            &mut vfx_queue,
            &mut events,
        );
    }

    let is_commander = frame.battlefield.viewport_mode == TableViewportMode::CommanderAdaptiveSeats;
    let target_positions = compute_cluster_positions(
        &frame.clusters,
        frame.battlefield.local_player,
        is_commander,
    );

    let camera_hint = match frame.battlefield.camera_focus {
        CameraFocusTarget::ActiveSeat(player_id) => {
            Some(default_seat_anchor(player_id, is_commander))
        }
        CameraFocusTarget::InspectCard(object_id) => frame
            .clusters
            .iter()
            .find(|c| c.representative_id == object_id || c.member_ids.contains(&object_id))
            .and_then(|c| target_positions.get(&c.cluster_id).copied()),
        CameraFocusTarget::Overview
        | CameraFocusTarget::CombatLane
        | CameraFocusTarget::StackCenter => None,
    };

    if camera.retarget(
        frame.battlefield.viewport_mode,
        frame.battlefield.camera_focus,
        camera_hint,
    ) {
        emit_event(
            TabletopSyncEvent::CameraTargetChanged {
                viewport_mode: frame.battlefield.viewport_mode,
                focus_target: frame.battlefield.camera_focus,
            },
            &mut vfx_queue,
            &mut events,
        );
    }

    let mut incoming_by_id: BTreeMap<u64, &PermanentCluster> = BTreeMap::new();
    for cluster in &frame.clusters {
        incoming_by_id.insert(cluster.cluster_id, cluster);
    }

    // Track clusters that shrank so newly introduced sibling clusters can be tagged as splits.
    let mut shrunken_sources: Vec<ShrunkenSource> = Vec::new();
    for (cluster_id, meta) in &index.entries {
        if let Some(incoming) = incoming_by_id.get(cluster_id)
            && incoming.count < meta.count
        {
            let pos = existing_query.get(meta.entity).map_or_else(
                |_| default_seat_anchor(meta.controller, is_commander),
                |(_, _, tf)| tf.current_pos,
            );
            shrunken_sources.push(ShrunkenSource {
                cluster_id: *cluster_id,
                controller: meta.controller,
                card_def_id: meta.card_def_id.clone(),
                pos,
                old_members: meta.member_ids.clone(),
            });
        }
    }

    let mut present_ids: BTreeSet<u64> = BTreeSet::new();

    for cluster in &frame.clusters {
        present_ids.insert(cluster.cluster_id);
        let model = &cluster.champion_3d_model;
        let (target_elevation, target_opacity) = resolve_clarity_targets(
            frame.clarity_mode,
            model.elevation_scale,
            model.mesh_opacity,
        );
        let target_pos = target_positions
            .get(&cluster.cluster_id)
            .copied()
            .unwrap_or_else(|| default_seat_anchor(cluster.signature.controller, is_commander));
        let vfx_aura_active = model.path_aura_id.is_some()
            && model.lod_tier.is_3d_entity()
            && frame.clarity_mode != TacticalClarityMode::TacticalFlatOverlay;

        if let Some(meta) = index.entries.get_mut(&cluster.cluster_id) {
            if let Ok((mut card, mut rig, mut tf)) = existing_query.get_mut(meta.entity) {
                card.object_id = cluster.representative_id;
                card.lod_tier = model.lod_tier;
                let aura_changed = card.path_aura_id != model.path_aura_id;
                card.path_aura_id.clone_from(&model.path_aura_id);

                if rig.anim_clip != model.anim_clip {
                    let previous = rig.anim_clip;
                    rig.anim_clip = model.anim_clip;
                    rig.clip_time_secs = 0.0;
                    emit_event(
                        TabletopSyncEvent::AnimClipChanged {
                            cluster_id: cluster.cluster_id,
                            object_id: cluster.representative_id,
                            previous,
                            next: model.anim_clip,
                        },
                        &mut vfx_queue,
                        &mut events,
                    );
                }
                rig.cloth_hair_lod_active = model.cloth_hair_lod_active;
                rig.vfx_aura_active = vfx_aura_active;
                rig.rig_priority_score = model.priority_score;

                if aura_changed && let Some(aura_id) = &model.path_aura_id {
                    emit_event(
                        TabletopSyncEvent::PathAuraBound {
                            cluster_id: cluster.cluster_id,
                            object_id: cluster.representative_id,
                            path_aura_id: aura_id.clone(),
                            anim_clip: model.anim_clip,
                        },
                        &mut vfx_queue,
                        &mut events,
                    );
                }

                tf.count = cluster.count;
                tf.badge_label.clone_from(&cluster.badge_label);
                tf.target_pos = target_pos;
                tf.target_elevation = target_elevation;
                tf.target_opacity = target_opacity;

                meta.object_id = cluster.representative_id;
                meta.controller = cluster.signature.controller;
                meta.card_def_id = cluster.signature.card_def_id.clone();
                meta.count = cluster.count;
                meta.member_ids.clone_from(&cluster.member_ids);
                meta.anim_clip = model.anim_clip;
                meta.path_aura_id.clone_from(&model.path_aura_id);
            }
        } else {
            let split_source = find_split_source(cluster, &shrunken_sources);
            let is_split = split_source.is_some();
            let initial_pos = split_source.map_or(target_pos, |src| src.pos);
            let initial_split_progress = if is_split { 0.0 } else { 1.0 };

            let (initial_elevation, initial_opacity) = if clarity.progress < 1.0 {
                (
                    if target_elevation > 0.0 { 0.0 } else { 1.0 },
                    if frame.clarity_mode == TacticalClarityMode::TacticalFlatOverlay {
                        1.0
                    } else {
                        target_opacity
                    },
                )
            } else {
                (target_elevation, target_opacity)
            };

            let entity = commands
                .spawn((
                    Card3dEntity {
                        object_id: cluster.representative_id,
                        cluster_id: cluster.cluster_id,
                        lod_tier: model.lod_tier,
                        path_aura_id: model.path_aura_id.clone(),
                    },
                    HeroRigController {
                        anim_clip: model.anim_clip,
                        clip_time_secs: 0.0,
                        cloth_hair_lod_active: model.cloth_hair_lod_active,
                        vfx_aura_active,
                        rig_priority_score: model.priority_score,
                    },
                    SwarmClusterTransform {
                        cluster_id: cluster.cluster_id,
                        count: cluster.count,
                        badge_label: cluster.badge_label.clone(),
                        current_pos: initial_pos,
                        target_pos,
                        current_elevation: initial_elevation,
                        target_elevation,
                        current_opacity: initial_opacity,
                        target_opacity,
                        split_anim_progress: initial_split_progress,
                    },
                ))
                .id();

            index.entries.insert(
                cluster.cluster_id,
                ClusterSyncMeta {
                    entity,
                    object_id: cluster.representative_id,
                    controller: cluster.signature.controller,
                    card_def_id: cluster.signature.card_def_id.clone(),
                    count: cluster.count,
                    member_ids: cluster.member_ids.clone(),
                    anim_clip: model.anim_clip,
                    path_aura_id: model.path_aura_id.clone(),
                },
            );

            if let Some(src) = split_source {
                emit_event(
                    TabletopSyncEvent::ClusterSplit {
                        cluster_id: cluster.cluster_id,
                        source_cluster_id: Some(src.cluster_id),
                        count: cluster.count,
                    },
                    &mut vfx_queue,
                    &mut events,
                );
            } else {
                emit_event(
                    TabletopSyncEvent::ClusterSpawned {
                        cluster_id: cluster.cluster_id,
                        object_id: cluster.representative_id,
                        count: cluster.count,
                        path_aura_id: model.path_aura_id.clone(),
                        lod_tier: model.lod_tier,
                    },
                    &mut vfx_queue,
                    &mut events,
                );
            }

            if let Some(aura_id) = &model.path_aura_id {
                emit_event(
                    TabletopSyncEvent::PathAuraBound {
                        cluster_id: cluster.cluster_id,
                        object_id: cluster.representative_id,
                        path_aura_id: aura_id.clone(),
                        anim_clip: model.anim_clip,
                    },
                    &mut vfx_queue,
                    &mut events,
                );
            }

            if model.anim_clip == AnimClipState::SummonEntry {
                emit_event(
                    TabletopSyncEvent::SummonTriggered {
                        cluster_id: cluster.cluster_id,
                        object_id: cluster.representative_id,
                        path_aura_id: model.path_aura_id.clone(),
                        clip: model.anim_clip,
                    },
                    &mut vfx_queue,
                    &mut events,
                );
            }
        }
    }

    // Despawn removed/conceded clusters with zero orphans.
    let stale_ids: Vec<u64> = index
        .entries
        .keys()
        .copied()
        .filter(|id| !present_ids.contains(id))
        .collect();
    for stale_id in stale_ids {
        if let Some(meta) = index.entries.remove(&stale_id) {
            commands.entity(meta.entity).despawn();
            emit_event(
                TabletopSyncEvent::ClusterDespawned {
                    cluster_id: stale_id,
                    object_id: meta.object_id,
                },
                &mut vfx_queue,
                &mut events,
            );
        }
    }

    telemetry.sync_ticks = telemetry.sync_ticks.saturating_add(1);
}

/// Step 2: Smoothly interpolates elevation, opacity, and cluster split slide-out progress.
///
/// Guarantees exact convergence to target values once `clarity.progress` reaches `1.0`
/// (default `0.15` s = `150` ms), including `elevation == 0.0` and `opacity <= 0.25` in
/// [`TacticalClarityMode::TacticalFlatOverlay`].
pub fn advance_clarity_transition(
    time_step: Res<RuntimeTimeStep>,
    mut clarity: ResMut<ClarityTransitionState>,
    mut transforms: Query<&mut SwarmClusterTransform>,
) {
    let dt = sanitize_dt_secs(time_step.dt_secs);
    let reduced_motion =
        !clarity.transition_duration_secs.is_finite() || clarity.transition_duration_secs <= 0.0;

    if reduced_motion {
        clarity.progress = 1.0;
        for mut tf in &mut transforms {
            tf.current_elevation = sanitize_finite_f32(tf.target_elevation, 0.0);
            tf.current_opacity = sanitize_finite_f32(tf.target_opacity, 1.0).clamp(0.0, 1.0);
            tf.split_anim_progress = 1.0;
            tf.current_pos = sanitize_finite_vec3(tf.target_pos);
        }
        return;
    }

    let duration = clarity.transition_duration_secs.max(f32::EPSILON);
    clarity.progress = sanitize_finite_f32(clarity.progress, 1.0).clamp(0.0, 1.0);

    let prev_eased = ease_out_cubic(clarity.progress);
    if clarity.progress < 1.0 && dt > 0.0 {
        clarity.progress = (clarity.progress + dt / duration).clamp(0.0, 1.0);
    }
    let next_eased = ease_out_cubic(clarity.progress);
    let remaining_span = (1.0 - prev_eased).max(f32::EPSILON);
    let step_alpha = if clarity.progress >= 1.0 {
        1.0
    } else {
        sanitize_finite_f32((next_eased - prev_eased) / remaining_span, 1.0).clamp(0.0, 1.0)
    };

    let split_step = if dt > 0.0 {
        sanitize_finite_f32(dt / DEFAULT_SPLIT_ANIM_DURATION_SECS, 1.0)
    } else {
        0.0
    };

    for mut tf in &mut transforms {
        let target_elev = sanitize_finite_f32(tf.target_elevation, 0.0);
        let cur_elev = sanitize_finite_f32(tf.current_elevation, target_elev);
        let target_opac = sanitize_finite_f32(tf.target_opacity, 1.0).clamp(0.0, 1.0);
        let cur_opac = sanitize_finite_f32(tf.current_opacity, target_opac).clamp(0.0, 1.0);
        let target_pos = sanitize_finite_vec3(tf.target_pos);
        let cur_pos = sanitize_finite_vec3(tf.current_pos);

        if clarity.progress >= 1.0 {
            tf.current_elevation = target_elev;
            tf.current_opacity = target_opac;
        } else {
            tf.current_elevation = sanitize_finite_f32(
                cur_elev + (target_elev - cur_elev) * step_alpha,
                target_elev,
            );
            tf.current_opacity = sanitize_finite_f32(
                cur_opac + (target_opac - cur_opac) * step_alpha,
                target_opac,
            )
            .clamp(0.0, 1.0);
        }

        tf.split_anim_progress = sanitize_finite_f32(tf.split_anim_progress, 1.0).clamp(0.0, 1.0);
        if tf.split_anim_progress < 1.0 && split_step > 0.0 {
            let prev_split = ease_out_cubic(tf.split_anim_progress);
            tf.split_anim_progress = (tf.split_anim_progress + split_step).clamp(0.0, 1.0);
            if tf.split_anim_progress >= 1.0 {
                tf.current_pos = target_pos;
            } else {
                let next_split = ease_out_cubic(tf.split_anim_progress);
                let split_alpha = sanitize_finite_f32(
                    (next_split - prev_split) / (1.0 - prev_split).max(f32::EPSILON),
                    1.0,
                )
                .clamp(0.0, 1.0);
                tf.current_pos = sanitize_finite_vec3(lerp_3d(cur_pos, target_pos, split_alpha));
            }
        } else {
            tf.current_pos = target_pos;
        }
    }
}

/// Step 3: Advances humanoid rig animation clocks, synchronizes Path VFX enablement,
/// and smoothly damps the 1v1 or 4-player [`CommanderCameraRig`].
pub fn step_hero_rig_and_camera(
    time_step: Res<RuntimeTimeStep>,
    clarity: Res<ClarityTransitionState>,
    mut camera: ResMut<CommanderCameraRig>,
    mut rigs: Query<(&Card3dEntity, &mut HeroRigController)>,
) {
    let dt = sanitize_dt_secs(time_step.dt_secs);
    let reduced_motion =
        !clarity.transition_duration_secs.is_finite() || clarity.transition_duration_secs <= 0.0;

    for (card, mut rig) in &mut rigs {
        let spec = rig_clip_spec(rig.anim_clip);
        let cur_time = sanitize_finite_f32(rig.clip_time_secs, 0.0).max(0.0);
        if reduced_motion {
            rig.clip_time_secs = if spec.looping || spec.duration_secs <= 0.0 {
                0.0
            } else {
                spec.duration_secs
            };
        } else if dt > 0.0 && spec.duration_secs > 0.0 {
            let next_time = cur_time + dt;
            rig.clip_time_secs = if spec.looping {
                next_time.rem_euclid(spec.duration_secs)
            } else {
                next_time.min(spec.duration_secs)
            };
        } else {
            rig.clip_time_secs = cur_time;
        }

        rig.vfx_aura_active = card.path_aura_id.is_some()
            && card.lod_tier.is_3d_entity()
            && clarity.active_mode != TacticalClarityMode::TacticalFlatOverlay;
    }

    let target_eye = sanitize_finite_vec3(camera.target_eye);
    let target_look = sanitize_finite_vec3(camera.target_look_at);
    let cur_eye = sanitize_finite_vec3(camera.current_eye);
    let cur_look = sanitize_finite_vec3(camera.current_look_at);

    if reduced_motion || (camera.damping.is_infinite() && camera.damping > 0.0) {
        camera.current_eye = target_eye;
        camera.current_look_at = target_look;
        return;
    }

    if dt > 0.0 {
        let damping = sanitize_finite_f32(camera.damping, 0.0).max(0.0);
        let damp_alpha = sanitize_finite_f32(1.0 - (-damping * dt).exp(), 1.0).clamp(0.0, 1.0);
        camera.current_eye = sanitize_finite_vec3(lerp_3d(cur_eye, target_eye, damp_alpha));
        camera.current_look_at = sanitize_finite_vec3(lerp_3d(cur_look, target_look, damp_alpha));

        if sq_dist(camera.current_eye, target_eye) <= CAMERA_SETTLE_EPSILON_SQ {
            camera.current_eye = target_eye;
        }
        if sq_dist(camera.current_look_at, target_look) <= CAMERA_SETTLE_EPSILON_SQ {
            camera.current_look_at = target_look;
        }
    } else {
        camera.current_eye = cur_eye;
        camera.current_look_at = cur_look;
    }
}

/// Step 4: Recomputes live entity counts, 3D density budgets, and exact token conservation.
pub fn update_budget_telemetry(
    mut telemetry: ResMut<BudgetTelemetryResource>,
    entities: Query<(&Card3dEntity, &SwarmClusterTransform)>,
) {
    let mut active_entities = 0usize;
    let mut hero_3d_count = 0usize;
    let mut total_3d_count = 0usize;
    let mut total_tokens = 0u64;

    for (card, tf) in &entities {
        active_entities = active_entities.saturating_add(1);
        if card.lod_tier.is_hero_3d() {
            hero_3d_count = hero_3d_count.saturating_add(1);
        }
        if card.lod_tier.is_3d_entity() {
            total_3d_count = total_3d_count.saturating_add(1);
        }
        total_tokens = total_tokens.saturating_add(tf.count);
    }

    telemetry.active_entities = active_entities;
    telemetry.hero_3d_count = hero_3d_count;
    telemetry.total_3d_count = total_3d_count;
    telemetry.total_tokens_represented = total_tokens;
    telemetry.budget_ok =
        hero_3d_count <= telemetry.max_hero_budget && total_3d_count <= telemetry.max_total_budget;
}

fn resolve_clarity_targets(
    mode: TacticalClarityMode,
    elevation_scale: f32,
    mesh_opacity: f32,
) -> (f32, f32) {
    let safe_opacity = sanitize_finite_f32(mesh_opacity, 1.0);
    let safe_elevation = sanitize_finite_f32(elevation_scale, 0.0).max(0.0);
    match mode {
        TacticalClarityMode::TacticalFlatOverlay => {
            (0.0, safe_opacity.clamp(0.0, TACTICAL_GHOST_MAX_OPACITY))
        }
        TacticalClarityMode::CombatFocus3d | TacticalClarityMode::Cinematic3d => {
            (safe_elevation, safe_opacity.clamp(0.0, 1.0))
        }
    }
}

fn compute_cluster_positions(
    clusters: &[PermanentCluster],
    local_player: PlayerId,
    is_commander: bool,
) -> BTreeMap<u64, [f32; 3]> {
    let mut seat_counters: BTreeMap<PlayerId, usize> = BTreeMap::new();
    let mut out = BTreeMap::new();

    for cluster in clusters {
        let controller = cluster.signature.controller;
        let slot = *seat_counters.entry(controller).or_default();
        if let Some(counter) = seat_counters.get_mut(&controller) {
            *counter = counter.saturating_add(1);
        }

        let anchor = default_seat_anchor(controller, is_commander);
        let row_z_offset = if controller == local_player {
            if cluster.is_creature {
                -1.2
            } else if cluster.is_land {
                0.8
            } else {
                0.2
            }
        } else if cluster.is_creature {
            0.9
        } else {
            -0.6
        };

        let col = (slot % 6) as f32;
        let row = (slot / 6) as f32;
        let x = anchor[0] + (col - 2.5) * 1.15;
        let z = anchor[2] + row_z_offset + row * 0.9;
        out.insert(cluster.cluster_id, [x, 0.0, z]);
    }

    out
}

struct ShrunkenSource {
    cluster_id: u64,
    controller: PlayerId,
    card_def_id: CardDefId,
    pos: [f32; 3],
    old_members: Vec<ObjectId>,
}

fn find_split_source<'a>(
    cluster: &PermanentCluster,
    shrunken_sources: &'a [ShrunkenSource],
) -> Option<&'a ShrunkenSource> {
    shrunken_sources.iter().find(|src| {
        src.controller == cluster.signature.controller
            && src.card_def_id == cluster.signature.card_def_id
            && (src.old_members.contains(&cluster.representative_id)
                || cluster
                    .member_ids
                    .iter()
                    .any(|id| src.old_members.contains(id))
                || src.old_members.is_empty())
    })
}

fn emit_event(
    event: TabletopSyncEvent,
    vfx_queue: &mut VfxTriggerQueue,
    writer: &mut MessageWriter<TabletopSyncEvent>,
) {
    vfx_queue.push(event.clone());
    writer.write(event);
}

fn sq_dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    dx * dx + dy * dy + dz * dz
}
