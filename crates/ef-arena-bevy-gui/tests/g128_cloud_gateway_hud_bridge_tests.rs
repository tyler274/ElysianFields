//! Headless Bevy `0.20.1` integration tests for `G128CloudGatewayHudBridgePlugin`.

use bevy::MinimalPlugins;
use bevy::app::App;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, CloudAiBackendKind, G115UnifiedGuiState,
    G128_COMMERCIAL_FALLBACK_NARRATOR_UUID, G128_DOWNLOAD_PLATFORM_COUNT,
    G128CloudGatewayHudBridgePlugin, G128CloudGatewayHudState, GatewayProbeStatus,
    UpdateCloudGatewayHudCommand, build_headless_arena_app,
};

#[test]
fn arena_bevy_gui_mounts_cloud_gateway_bridge_and_exposes_five_platform_catalog() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    assert!(app.is_plugin_added::<G128CloudGatewayHudBridgePlugin>());

    app.world_mut()
        .resource_mut::<G115UnifiedGuiState>()
        .current_chapter = 4;
    app.update();

    let state = app.world().resource::<G128CloudGatewayHudState>();
    assert_eq!(state.downloads.len(), G128_DOWNLOAD_PLATFORM_COUNT);
    let ids: Vec<&str> = state
        .downloads
        .iter()
        .map(|d| d.platform_id.as_str())
        .collect();
    assert_eq!(
        ids,
        vec![
            "windows-x86_64",
            "macos-arm64",
            "linux-x86_64",
            "wasm-web",
            "android-apk",
        ]
    );
    assert!(state.policy.spoiler_firewall_active);
    assert_eq!(state.active_ai_backend, CloudAiBackendKind::Offline);
    assert_eq!(state.restarts_required, 0);
    assert_eq!(
        state.active_narrator_uuid,
        G128_COMMERCIAL_FALLBACK_NARRATOR_UUID
    );
    assert!(state.tick_count >= 1);
    assert_ne!(state.snapshot_digest, 0);

    // Chapter 5 unlocks Book 5A+ spoiler firewall gating.
    app.world_mut()
        .resource_mut::<G115UnifiedGuiState>()
        .current_chapter = 5;
    app.update();
    assert!(
        !app.world()
            .resource::<G128CloudGatewayHudState>()
            .policy
            .spoiler_firewall_active
    );
}

#[test]
fn ai_backend_switch_probe_status_and_commercial_narrator_fallback_hold() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G128CloudGatewayHudBridgePlugin));

    // Requesting cloud backend while unconfigured fails closed to Offline.
    app.world_mut().write_message(UpdateCloudGatewayHudCommand {
        ai_backend: Some(CloudAiBackendKind::GeminiFreeTier),
        upstream_ai_configured: Some(false),
        requested_narrator_uuid: Some("not-a-valid-uuid".to_owned()),
        requested_non_commercial_clone: Some(true),
        commercial_profile: Some(true),
        ..UpdateCloudGatewayHudCommand::default()
    });
    app.update();

    let state = app.world().resource::<G128CloudGatewayHudState>();
    assert_eq!(state.active_ai_backend, CloudAiBackendKind::Offline);
    assert_eq!(
        state.active_narrator_uuid,
        G128_COMMERCIAL_FALLBACK_NARRATOR_UUID
    );
    assert!(state.policy.used_narrator_fallback);
    assert_eq!(state.restarts_required, 0);

    // Once upstream AI is configured, zero-restart switch to GPU L4 succeeds.
    app.world_mut().write_message(UpdateCloudGatewayHudCommand {
        probe_status: Some(GatewayProbeStatus {
            healthz_ok: true,
            readyz_ok: true,
            draining: false,
            active_pods: 3,
            last_probe_tick: 42,
        }),
        ai_backend: Some(CloudAiBackendKind::GpuL4ScaleToZero),
        upstream_ai_configured: Some(true),
        ..UpdateCloudGatewayHudCommand::default()
    });
    app.update();

    let state = app.world().resource::<G128CloudGatewayHudState>();
    assert!(state.probe.healthz_ok && state.probe.readyz_ok);
    assert_eq!(state.probe.active_pods, 3);
    assert_eq!(
        state.active_ai_backend,
        CloudAiBackendKind::GpuL4ScaleToZero
    );
    assert_eq!(state.active_ai_backend.slug(), "gpu-l4-scale-to-zero");
    assert_eq!(state.restarts_required, 0);
}

#[test]
fn gateway_hud_snapshot_digest_is_deterministic_across_fresh_apps() {
    let cmd = UpdateCloudGatewayHudCommand {
        probe_status: Some(GatewayProbeStatus {
            healthz_ok: true,
            readyz_ok: true,
            draining: false,
            active_pods: 2,
            last_probe_tick: 9,
        }),
        ai_backend: Some(CloudAiBackendKind::GeminiFreeTier),
        upstream_ai_configured: Some(true),
        current_chapter: Some(3),
        requested_narrator_uuid: Some(G128_COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned()),
        requested_non_commercial_clone: Some(false),
        commercial_profile: Some(true),
    };

    let mut app_a = App::new();
    app_a.add_plugins((MinimalPlugins, G128CloudGatewayHudBridgePlugin));
    app_a.world_mut().write_message(cmd.clone());
    app_a.update();

    let mut app_b = App::new();
    app_b.add_plugins((MinimalPlugins, G128CloudGatewayHudBridgePlugin));
    app_b.world_mut().write_message(cmd);
    app_b.update();

    let digest_a = app_a
        .world()
        .resource::<G128CloudGatewayHudState>()
        .snapshot_digest;
    let digest_b = app_b
        .world()
        .resource::<G128CloudGatewayHudState>()
        .snapshot_digest;
    assert_eq!(digest_a, digest_b);
    assert_ne!(digest_a, 0);
}
