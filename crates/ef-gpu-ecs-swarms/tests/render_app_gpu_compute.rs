#![forbid(unsafe_code)]
#![cfg(feature = "bevy-plugin")]

use std::mem::{align_of, size_of};

use bevy::MinimalPlugins;
use bevy::app::{App, SubApp};
use bevy::render::renderer::{RenderGraph, RenderGraphSystems};
use bevy::render::{ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems};
use ef_gpu_ecs_swarms::{
    ArchetypeKind, EfGpuSwarmRenderPlugin, ExtractedSwarmFrame, GPU_SWARM_DISPATCH_PLAN_BYTES,
    GpuSubEcs, GpuSubEcsResource, GpuSwarmDispatchPlan, PreparedSwarmBuffers, RenderSwarmNodeTrace,
    SWARM_COMPACT_ENTRY_POINT, SWARM_COMPACT_SHADER_NAME, SWARM_DISPATCH_FLAG_CPU_FALLBACK,
    SWARM_DISPATCH_FLAG_FINITE_VERIFIED, SWARM_DISPATCH_FLAG_RENDER_APP_ACTIVE,
    SWARM_DISPATCH_FLAG_ZERO_WORK_SKIP, SWARM_FRAME_STAT_GPU_BYTES, SWARM_INSTANCE_GPU_BYTES,
    SWARM_STEP_ENTRY_POINT, SWARM_STEP_SHADER_NAME, SpawnParams, SwarmComputeNodeLabel,
    SwarmExecutionBackend, SwarmFrameStatGpu, SwarmInstanceGpu, SwarmRenderBridgeState,
    TokenEquivalenceKey, TokenSwarmRegistry,
};

#[test]
fn gpu_aligned_structs_are_repr_c_and_16_byte_multiples() {
    assert_eq!(size_of::<SwarmInstanceGpu>(), SWARM_INSTANCE_GPU_BYTES);
    assert_eq!(size_of::<SwarmInstanceGpu>(), 48);
    assert!(size_of::<SwarmInstanceGpu>().is_multiple_of(16));
    assert_eq!(align_of::<SwarmInstanceGpu>(), 16);

    assert_eq!(size_of::<SwarmFrameStatGpu>(), SWARM_FRAME_STAT_GPU_BYTES);
    assert_eq!(size_of::<SwarmFrameStatGpu>(), 48);
    assert!(size_of::<SwarmFrameStatGpu>().is_multiple_of(16));
    assert_eq!(align_of::<SwarmFrameStatGpu>(), 16);

    assert_eq!(
        size_of::<GpuSwarmDispatchPlan>(),
        GPU_SWARM_DISPATCH_PLAN_BYTES
    );
    assert_eq!(size_of::<GpuSwarmDispatchPlan>(), 64);
    assert!(size_of::<GpuSwarmDispatchPlan>().is_multiple_of(16));
    assert_eq!(align_of::<GpuSwarmDispatchPlan>(), 16);

    let inst = SwarmInstanceGpu {
        pos_life: [1.5, -2.25, 3.0, 9.5],
        vel_scale: [0.25, 0.5, -0.75, 1.25],
        entity_id: 42,
        alive_flag: 1,
        payload: 0xDEAD_BEEF,
        archetype_id: ArchetypeKind::TokenSwarm.index() as u32,
    };
    assert!(inst.is_finite());
    assert_eq!(SwarmInstanceGpu::from_le_bytes(inst.to_le_bytes()), inst);

    let stat = SwarmFrameStatGpu {
        frame_index: 7,
        token_live: 100_000,
        vfx_live: 0,
        foil_live: 0,
        strand_live: 0,
        spawned_count: 100_000,
        reclaimed_count: 0,
        dispatched_groups: 3126,
        skipped_dispatches: 0,
        cpu_overhead_bps: 120,
        sync_epoch: 1,
        flags: SWARM_DISPATCH_FLAG_RENDER_APP_ACTIVE,
    };
    assert_eq!(stat.total_live(), 100_000);
    assert_eq!(SwarmFrameStatGpu::from_le_bytes(stat.to_le_bytes()), stat);

    let plan = GpuSwarmDispatchPlan::from_live_counts(
        7,
        [100_000, 0, 0, 0],
        4,
        1,
        3,
        SWARM_DISPATCH_FLAG_RENDER_APP_ACTIVE,
    )
    .expect("plan");
    assert_eq!(
        GpuSwarmDispatchPlan::from_le_bytes(plan.to_le_bytes()),
        plan
    );
}

#[test]
fn headless_app_without_render_app_falls_back_cleanly_to_cpu_soa() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, EfGpuSwarmRenderPlugin::default()));

    {
        let mut reg = app.world_mut().resource_mut::<TokenSwarmRegistry>();
        let _ = reg
            .spawn_or_coalesce(TokenEquivalenceKey::new_token(1, 0, 0), 512, 1, 1)
            .expect("spawn tokens");
    }

    for _ in 0..5 {
        app.update();
    }

    let state = app.world().resource::<SwarmRenderBridgeState>();
    assert_eq!(state.backend, SwarmExecutionBackend::CpuSoaFallback);
    assert!(!state.render_graph_registered);
    assert!(state.fallback_active);
    assert_eq!(state.cpu_fallback_ticks, 5);
    assert!(state.last_error.is_none());

    let plan = state.last_dispatch_plan.expect("fallback dispatch plan");
    assert_ne!(plan.flags & SWARM_DISPATCH_FLAG_CPU_FALLBACK, 0);
    assert_ne!(plan.flags & SWARM_DISPATCH_FLAG_FINITE_VERIFIED, 0);
    assert!(plan.total_live_instances > 0);
    assert_eq!(plan.archetype_sum(), u64::from(plan.total_live_instances));

    let gpu = app.world().resource::<GpuSubEcsResource>();
    assert!(gpu.last_error.is_none());
    assert_eq!(gpu.frames_stepped, 5);
}

#[test]
fn render_app_registers_extract_prepare_and_compute_nodes() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);

    // Attach a lightweight RenderApp sub-app with Bevy 0.20.1 schedules (no GPU required).
    let mut render_app = SubApp::new();
    render_app.init_schedule(ExtractSchedule);
    render_app.init_schedule(Render);
    {
        let mut schedules = render_app
            .world_mut()
            .resource_mut::<bevy::ecs::schedule::Schedules>();
        if let Some(render_sched) = schedules.get_mut(Render) {
            render_sched.configure_sets(RenderSystems::Prepare);
        }
    }
    let mut render_graph_sched = RenderGraph::base_schedule();
    render_graph_sched.configure_sets(RenderGraphSystems::Render);
    render_app.add_schedule(render_graph_sched);
    app.insert_sub_app(RenderApp, render_app);

    app.add_plugins(EfGpuSwarmRenderPlugin::with_vertices_per_instance(6));

    // Confirm main-world registration metadata.
    let state = app.world().resource::<SwarmRenderBridgeState>();
    assert_eq!(state.backend, SwarmExecutionBackend::RenderAppCompute);
    assert!(state.render_graph_registered);
    assert!(!state.fallback_active);
    assert_eq!(state.registered_nodes, SwarmComputeNodeLabel::ALL);
    assert_eq!(
        state.registered_shaders,
        vec![
            SWARM_STEP_SHADER_NAME.to_owned(),
            SWARM_COMPACT_SHADER_NAME.to_owned(),
        ]
    );
    assert_eq!(
        SwarmComputeNodeLabel::SwarmStep.entry_point(),
        SWARM_STEP_ENTRY_POINT
    );
    assert_eq!(
        SwarmComputeNodeLabel::PingPongCompact.entry_point(),
        SWARM_COMPACT_ENTRY_POINT
    );

    // Seed tokens in main world and step once.
    {
        let mut reg = app.world_mut().resource_mut::<TokenSwarmRegistry>();
        let _ = reg
            .spawn_or_coalesce(TokenEquivalenceKey::new_token(7, 0, 0), 256, 1, 1)
            .expect("spawn tokens");
    }
    app.update();

    let expected_live = app
        .world()
        .resource::<GpuSubEcsResource>()
        .ecs
        .total_live_entities();
    assert!(expected_live > 0);

    // Move main world into RenderApp::MainWorld temporarily for ExtractSchedule, then restore.
    let mut main_world_res = MainWorld::default();
    core::mem::swap(&mut *main_world_res, app.world_mut());
    let mut returned = {
        let render_sub = app
            .get_sub_app_mut(RenderApp)
            .expect("RenderApp must be registered");
        render_sub.world_mut().insert_resource(main_world_res);
        render_sub.world_mut().run_schedule(ExtractSchedule);
        render_sub
            .world_mut()
            .remove_resource::<MainWorld>()
            .expect("MainWorld returned")
    };
    core::mem::swap(&mut *returned, app.world_mut());

    {
        let render_sub = app
            .get_sub_app_mut(RenderApp)
            .expect("RenderApp must be registered");
        render_sub.world_mut().run_schedule(Render);
        render_sub.world_mut().run_schedule(RenderGraph);

        let extracted = render_sub.world().resource::<ExtractedSwarmFrame>();
        assert!(extracted.last_error.is_none());
        assert_eq!(extracted.extract_ticks, 1);
        assert_eq!(extracted.instances.len(), expected_live as usize);
        assert_eq!(extracted.dispatch_plan.total_live_instances, expected_live);
        assert_eq!(extracted.dispatch_plan.draw_vertex_count, 6);
        assert_ne!(
            extracted.dispatch_plan.flags & SWARM_DISPATCH_FLAG_RENDER_APP_ACTIVE,
            0
        );
        assert_ne!(
            extracted.dispatch_plan.flags & SWARM_DISPATCH_FLAG_FINITE_VERIFIED,
            0
        );

        let prepared = render_sub.world().resource::<PreparedSwarmBuffers>();
        assert_eq!(prepared.prepare_ticks, 1);
        assert_eq!(
            prepared.instance_bytes_len,
            (expected_live as usize) * SWARM_INSTANCE_GPU_BYTES
        );
        assert_eq!(prepared.step_shader, SWARM_STEP_SHADER_NAME);
        assert_eq!(prepared.compact_shader, SWARM_COMPACT_SHADER_NAME);
        assert_eq!(
            GpuSwarmDispatchPlan::from_le_bytes(prepared.dispatch_plan_bytes),
            extracted.dispatch_plan
        );

        let trace = render_sub.world().resource::<RenderSwarmNodeTrace>();
        assert_eq!(trace.last_order, SwarmComputeNodeLabel::ALL);
        assert_eq!(
            trace.last_shaders,
            vec![
                SWARM_STEP_SHADER_NAME,
                SWARM_COMPACT_SHADER_NAME,
                "swarm_instanced_draw",
            ]
        );
        assert_eq!(trace.step_ticks, 1);
        assert_eq!(trace.compact_ticks, 1);
        assert_eq!(trace.draw_ticks, 1);
        assert_eq!(trace.last_step_groups_x, prepared.step_groups_x);
        assert_eq!(trace.last_compact_groups_x, prepared.compact_groups_x);
    }
}

#[test]
fn hundred_thousand_tokens_extract_pack_alignment_conservation_and_no_nan() {
    const TOKEN_COUNT: u32 = 100_000;
    let mut ecs = GpuSubEcs::new([TOKEN_COUNT, 16, 16, 16], TOKEN_COUNT + 64).expect("ecs");

    for i in 0..TOKEN_COUNT {
        let angle = ((i % 1024) as f32) * (core::f32::consts::TAU / 1024.0);
        let radius = 0.5 + ((i / 1024) as f32) * 0.05;
        let _ = ecs
            .spawn(
                ArchetypeKind::TokenSwarm,
                SpawnParams {
                    pos: [angle.cos() * radius, 0.25, angle.sin() * radius],
                    vel: [angle.sin() * 0.1, 0.0, angle.cos() * 0.1],
                    lifetime_secs: 60.0,
                    payload: i,
                    scale: 1.0,
                },
            )
            .expect("spawn token");
    }

    let mut packed = Vec::with_capacity(TOKEN_COUNT as usize);
    let plan = ecs
        .extract_packed_instances(&mut packed, 4, SWARM_DISPATCH_FLAG_RENDER_APP_ACTIVE)
        .expect("extract 100K tokens");

    assert_eq!(packed.len(), TOKEN_COUNT as usize);
    assert_eq!(plan.total_live_instances, TOKEN_COUNT);
    assert_eq!(plan.token_live, TOKEN_COUNT);
    assert_eq!(plan.archetype_sum(), u64::from(TOKEN_COUNT));
    assert_eq!(plan.step_groups_x, 1563);
    assert_eq!(plan.compact_groups_x, 1563);
    assert_eq!(plan.draw_instance_count, TOKEN_COUNT);
    assert!(plan.step_groups_x * plan.workgroup_size >= TOKEN_COUNT);
    assert!((plan.step_groups_x - 1) * plan.workgroup_size < TOKEN_COUNT);
    assert!(size_of::<SwarmInstanceGpu>().is_multiple_of(16));
    assert_eq!(packed.len() * size_of::<SwarmInstanceGpu>(), 4_800_000);
    assert_ne!(plan.flags & SWARM_DISPATCH_FLAG_FINITE_VERIFIED, 0);

    for inst in &packed {
        assert!(inst.is_finite(), "non-finite float lane in packed instance");
        assert_eq!(inst.alive_flag, 1);
        assert_eq!(inst.archetype_id, ArchetypeKind::TokenSwarm.index() as u32);
    }

    // Verify NaN injection fails closed.
    let mut bad_ecs = GpuSubEcs::new([4, 4, 4, 4], 16).expect("bad ecs");
    let _ = bad_ecs
        .spawn(
            ArchetypeKind::TokenSwarm,
            SpawnParams::new([f32::NAN, 0.0, 0.0], [0.0; 3], 10.0, 1),
        )
        .expect("spawn bad");
    let mut bad_out = Vec::new();
    assert!(
        bad_ecs
            .extract_packed_instances(&mut bad_out, 4, 0)
            .is_err()
    );
}

#[test]
fn zero_live_tokens_sets_zero_work_skip_flag() {
    let ecs = GpuSubEcs::new([16, 16, 16, 16], 64).expect("empty ecs");
    let mut out = Vec::new();
    let plan = ecs
        .extract_packed_instances(&mut out, 4, SWARM_DISPATCH_FLAG_RENDER_APP_ACTIVE)
        .expect("empty plan");
    assert!(out.is_empty());
    assert!(plan.is_skipped());
    assert_eq!(plan.step_groups_x, 0);
    assert_eq!(plan.compact_groups_x, 0);
    assert_eq!(plan.draw_instance_count, 0);
    assert_ne!(plan.flags & SWARM_DISPATCH_FLAG_ZERO_WORK_SKIP, 0);
}

#[test]
fn bevy_renderapp_gpu_compute_doc_is_pure_ascii() {
    let doc = include_str!("../../../docs/game/BEVY_RENDERAPP_GPU_COMPUTE.md");
    assert!(!doc.is_empty());
    assert!(
        doc.is_ascii(),
        "docs/game/BEVY_RENDERAPP_GPU_COMPUTE.md must remain pure ASCII"
    );
    assert!(doc.contains("gpu_ecs_swarm_step"));
    assert!(doc.contains("gpu_ecs_pingpong_compact"));
    assert!(doc.contains("AsyncComputeTaskPool"));
}
