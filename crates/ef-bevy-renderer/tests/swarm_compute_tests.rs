#![forbid(unsafe_code)]

use std::mem::size_of;

use bevy::MinimalPlugins;
use bevy::prelude::App;
use bevy::state::app::StatesPlugin;
use bevy::tasks::{AsyncComputeTaskPool, TaskPoolBuilder};
use ef_bevy_renderer::{
    DEFAULT_SWARM_BATCH_SIZE, EfRendererPlugin, SWARM_RENDER_GRAPH_LABELS, SwarmComputeTelemetry,
    batch_process_swarm_instances,
};
use ef_gpu_ecs_swarms::{
    SWARM_COMPACT_SHADER_NAME, SWARM_DISPATCH_FLAG_FINITE_VERIFIED, SWARM_INSTANCE_GPU_BYTES,
    SWARM_STEP_SHADER_NAME, SwarmComputeNodeLabel, SwarmInstanceGpu,
};

fn build_100k_instances() -> Vec<SwarmInstanceGpu> {
    const COUNT: usize = 100_000;
    let mut instances = Vec::with_capacity(COUNT);
    for i in 0..COUNT {
        let f = (i % 1024) as f32 / 1024.0;
        let angle = f * core::f32::consts::TAU;
        instances.push(SwarmInstanceGpu {
            pos_life: [angle.cos() * 4.0, 0.5, angle.sin() * 4.0, 30.0],
            vel_scale: [angle.sin() * 0.2, 0.0, angle.cos() * 0.2, 1.0],
            entity_id: i as u32,
            alive_flag: 1,
            payload: i as u32,
            archetype_id: 0,
        });
    }
    instances
}

#[test]
fn async_compute_task_pool_batches_100k_tokens_deterministically() {
    let _pool = AsyncComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(2).build());
    let instances = build_100k_instances();

    assert_eq!(size_of::<SwarmInstanceGpu>(), SWARM_INSTANCE_GPU_BYTES);
    assert!(size_of::<SwarmInstanceGpu>().is_multiple_of(16));

    let first = batch_process_swarm_instances(&instances, DEFAULT_SWARM_BATCH_SIZE);
    let second = batch_process_swarm_instances(&instances, DEFAULT_SWARM_BATCH_SIZE);

    assert_eq!(first, second);
    assert!(first.used_async_pool);
    assert_eq!(first.total_instances, 100_000);
    assert_eq!(first.alive_instances, 100_000);
    assert_eq!(first.non_finite_instances, 0);
    assert_eq!(first.packed_bytes, 4_800_000);
    assert_eq!(first.compute_workgroups_x, 1563);
    assert_eq!(first.batch_count, 49);
    assert_eq!(
        first
            .batches
            .iter()
            .map(|b| b.instance_count)
            .sum::<usize>(),
        100_000
    );

    let other_chunk = batch_process_swarm_instances(&instances, 4096);
    assert_eq!(other_chunk.total_instances, first.total_instances);
    assert_eq!(other_chunk.alive_instances, first.alive_instances);
    assert_eq!(other_chunk.packed_bytes, first.packed_bytes);
    assert_eq!(other_chunk.compute_workgroups_x, first.compute_workgroups_x);
    assert_eq!(other_chunk.batch_count, 25);

    let mut telemetry = SwarmComputeTelemetry::default();
    telemetry.record_batch_result(&first, 12, 4);
    assert_eq!(telemetry.compute_runs, 1);
    assert_eq!(telemetry.compute_batches_dispatched, 49);
    assert_eq!(telemetry.total_instances_packed, 100_000);
    assert_eq!(telemetry.total_workgroups_dispatched, 1563);
    assert_eq!(telemetry.nan_or_inf_rejected, 0);
    assert_eq!(telemetry.conservations_verified, 1);
    assert!(telemetry.last_used_async_pool);
    let plan = telemetry.last_dispatch_plan.expect("dispatch plan");
    assert_ne!(plan.flags & SWARM_DISPATCH_FLAG_FINITE_VERIFIED, 0);
}

#[test]
fn swarm_compute_telemetry_tracks_nan_rejection_and_zero_work_skip() {
    let mut telemetry = SwarmComputeTelemetry::default();

    let empty = batch_process_swarm_instances(&[], DEFAULT_SWARM_BATCH_SIZE);
    assert_eq!(empty.compute_workgroups_x, 0);
    assert_eq!(empty.batch_count, 0);
    telemetry.record_batch_result(&empty, 0, 4);
    assert_eq!(telemetry.skipped_zero_work_batches, 1);
    assert_eq!(telemetry.conservations_verified, 1);

    let bad = vec![
        SwarmInstanceGpu {
            pos_life: [0.0, f32::NAN, 0.0, 1.0],
            vel_scale: [0.0, 0.0, 0.0, 1.0],
            entity_id: 1,
            alive_flag: 1,
            payload: 0,
            archetype_id: 0,
        },
        SwarmInstanceGpu {
            pos_life: [0.0, 0.0, f32::INFINITY, 1.0],
            vel_scale: [0.0, 0.0, 0.0, 1.0],
            entity_id: 2,
            alive_flag: 0,
            payload: 0,
            archetype_id: 0,
        },
    ];
    let bad_result = batch_process_swarm_instances(&bad, 1);
    assert_eq!(bad_result.non_finite_instances, 2);
    assert_eq!(bad_result.alive_instances, 1);
    telemetry.record_batch_result(&bad_result, 1, 4);
    assert_eq!(telemetry.nan_or_inf_rejected, 2);
    assert_eq!(telemetry.conservations_verified, 1);
    let plan = telemetry.last_dispatch_plan.expect("bad plan");
    assert_eq!(plan.flags & SWARM_DISPATCH_FLAG_FINITE_VERIFIED, 0);
}

#[test]
fn ef_renderer_plugin_headless_sets_swarm_compute_fallback_telemetry() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, EfRendererPlugin::default()));
    app.update();

    let telemetry = app.world().resource::<SwarmComputeTelemetry>();
    assert!(!telemetry.render_app_compute_registered);
    assert!(telemetry.render_app_fallback_active);
    assert_eq!(
        telemetry.registered_shaders,
        vec![
            SWARM_STEP_SHADER_NAME.to_owned(),
            SWARM_COMPACT_SHADER_NAME.to_owned(),
        ]
    );
    assert_eq!(SWARM_RENDER_GRAPH_LABELS, SwarmComputeNodeLabel::ALL);
}
