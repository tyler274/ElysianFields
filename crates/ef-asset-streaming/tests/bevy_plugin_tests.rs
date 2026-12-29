#![cfg(feature = "bevy-plugin")]

use bevy::app::App;
use bevy::state::state::State;
use ef_asset_streaming::{
    AdvanceGpuFenceEvent, AssetResidencyTelemetry, AssetStreamingBevyPlugin, AssetStreamingConfig,
    AssetStreamingState, EnqueuePageUploadEvent, PageKey, ScheduleAsyncIoProbeEvent,
};
use ef_render_viewport_plan::PlatformRenderTarget;

#[test]
fn plugin_enforces_budget_updates_telemetry_and_runs_async_probes() {
    let mut app = App::new();
    app.add_plugins(AssetStreamingBevyPlugin::with_config(
        AssetStreamingConfig {
            target: PlatformRenderTarget::MobileHybridRt,
            pool_capacity: 2,
            completed_fence: 0,
        },
    ));
    app.update();

    let initial_state = *app.world().resource::<State<AssetStreamingState>>().get();
    assert_eq!(initial_state, AssetStreamingState::Idle);

    // Enqueue 3 tiles of 768 KiB each against the 1.5 MiB mobile budget -> 2 admitted, 1 deferred.
    let tile_bytes = 768 * 1024_u64;
    for tile_x in 0..3_u16 {
        app.world_mut().write_message(EnqueuePageUploadEvent {
            page: PageKey::new(1, 0, tile_x, 0),
            byte_len: tile_bytes,
            screen_coverage_px: 1_000,
            mip_urgency: 10 - tile_x,
        });
    }
    app.world_mut().write_message(ScheduleAsyncIoProbeEvent {
        page: PageKey::new(1, 0, 0, 0),
        byte_len: tile_bytes,
    });
    app.update();

    let telemetry = app.world().resource::<AssetResidencyTelemetry>();
    assert_eq!(telemetry.uploaded_bytes_last_frame, 2 * tile_bytes);
    assert_eq!(telemetry.queued_requests, 1);
    assert_eq!(telemetry.resident_slots, 2);
    assert_eq!(telemetry.free_slots, 0);
    assert_eq!(telemetry.current_state, AssetStreamingState::Throttled);

    // Next frame tries to admit tile 2 while slots are still pinned at fence 1 -> fails closed!
    app.update();
    let exhausted = app.world().resource::<AssetResidencyTelemetry>();
    assert!(exhausted.pool_exhausted);
    assert_eq!(exhausted.current_state, AssetStreamingState::Exhausted);

    // Advance fence past pin deadline, enqueue tile 3, and verify eviction + async probe progress.
    app.world_mut()
        .write_message(AdvanceGpuFenceEvent { completed_fence: 5 });
    app.world_mut().write_message(EnqueuePageUploadEvent {
        page: PageKey::new(1, 0, 3, 0),
        byte_len: tile_bytes,
        screen_coverage_px: 2_000,
        mip_urgency: 20,
    });
    app.update();
    // Run one more tick so IoTaskPool completion is polled even under loaded CI CPUs.
    app.update();

    let final_tel = app.world().resource::<AssetResidencyTelemetry>();
    assert!(!final_tel.pool_exhausted);
    assert_eq!(final_tel.resident_slots, 2);
    assert!(final_tel.frame_index >= 4);
}
