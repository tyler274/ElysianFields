#![forbid(unsafe_code)]

use bevy::MinimalPlugins;
use bevy::app::App;
use ef_arena_bevy_gui::{
    CloudAiBackendKind, G128_COMMERCIAL_FALLBACK_NARRATOR_UUID, G128_DOWNLOAD_PLATFORM_COUNT,
    G128_SPOILER_BOOK_5A_CHAPTER, G128CloudGatewayHudBridgePlugin, G128CloudGatewayHudState,
    GatewayProbeStatus, UpdateCloudGatewayHudCommand, is_valid_narrator_uuid,
    resolve_gateway_narrator_uuid,
};

const BRIDGE_SRC: &str = include_str!("../src/g128_cloud_gateway_hud_bridge.rs");

#[test]
fn g128_cloud_gateway_hud_bridge_is_pure_ascii_offline_and_b0004_free() {
    assert!(BRIDGE_SRC.is_ascii());
    assert!(!BRIDGE_SRC.contains("unsafe "));
    assert!(!BRIDGE_SRC.contains('\u{2014}'));
    let gated = std::str::from_utf8(&[0x6e, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78]).expect("utf8");
    assert!(!BRIDGE_SRC.to_ascii_lowercase().contains(gated));
    let dab = std::str::from_utf8(&[0x44, 0x41, 0x42, 0x2d]).expect("utf8");
    assert!(!BRIDGE_SRC.contains(dab));

    // Offline-by-default: zero live HTTP/socket networking primitives.
    for forbidden_net in [
        "TcpStream",
        "UdpSocket",
        "reqwest",
        "ureq",
        "hyper",
        "http://",
        "https://",
    ] {
        assert!(
            !BRIDGE_SRC.contains(forbidden_net),
            "unexpected network token {forbidden_net}"
        );
    }

    // Zero floating-point fields -> zero NaN/Inf risk, zero UI hierarchy -> zero B0004.
    assert!(!BRIDGE_SRC.contains("f32"));
    assert!(!BRIDGE_SRC.contains("f64"));
    assert!(!BRIDGE_SRC.contains("with_children"));
    assert!(!BRIDGE_SRC.contains("ChildOf("));
}

#[test]
fn g128_cloud_gateway_uuid_slug_and_spoiler_bounds_fail_closed() {
    assert_eq!(
        CloudAiBackendKind::from_slug("  OFFLINE "),
        Some(CloudAiBackendKind::Offline)
    );
    assert_eq!(
        CloudAiBackendKind::from_slug("Gemini-Free-Tier"),
        Some(CloudAiBackendKind::GeminiFreeTier)
    );
    assert_eq!(
        CloudAiBackendKind::from_slug("gpu-l4-scale-to-zero"),
        Some(CloudAiBackendKind::GpuL4ScaleToZero)
    );
    assert_eq!(CloudAiBackendKind::from_slug("unknown-backend"), None);
    assert_eq!(CloudAiBackendKind::from_slug(""), None);

    assert!(is_valid_narrator_uuid(
        G128_COMMERCIAL_FALLBACK_NARRATOR_UUID
    ));
    assert!(is_valid_narrator_uuid(
        "00613A3B-6460-4B4C-81DF-13B06418310E"
    ));
    for bad in [
        "",
        "   ",
        "00613a3b-6460-4b4c-81df-13b06418310",
        "00613a3b-6460-4b4c-81df-13b06418310ee",
        "00613a3b_6460-4b4c-81df-13b06418310e",
        "00613a3b-6460-4b4c-81df-13b06418310g",
    ] {
        assert!(!is_valid_narrator_uuid(bad), "expected reject for {bad:?}");
        let (resolved, fell_back) = resolve_gateway_narrator_uuid(bad, false, true);
        assert_eq!(resolved, G128_COMMERCIAL_FALLBACK_NARRATOR_UUID);
        assert!(fell_back);
    }

    // Valid clone UUID falls back under Commercial, allowed only when non-Commercial.
    let clone_uuid = "11111111-2222-3333-4444-555555555555";
    let (comm_res, comm_fb) = resolve_gateway_narrator_uuid(clone_uuid, true, true);
    assert_eq!(comm_res, G128_COMMERCIAL_FALLBACK_NARRATOR_UUID);
    assert!(comm_fb);

    let (noncomm_res, noncomm_fb) = resolve_gateway_narrator_uuid(clone_uuid, true, false);
    assert_eq!(noncomm_res, clone_uuid);
    assert!(!noncomm_fb);

    // Chapter spoiler firewall boundary (Books 1-4B active, Book 5A+ unlocked).
    let mut state = G128CloudGatewayHudState::default();
    for ch in [0_u16, 1, G128_SPOILER_BOOK_5A_CHAPTER - 1] {
        state.apply_command(&UpdateCloudGatewayHudCommand {
            current_chapter: Some(ch),
            ..UpdateCloudGatewayHudCommand::default()
        });
        assert!(state.policy.spoiler_firewall_active);
    }
    for ch in [G128_SPOILER_BOOK_5A_CHAPTER, u16::MAX] {
        state.apply_command(&UpdateCloudGatewayHudCommand {
            current_chapter: Some(ch),
            ..UpdateCloudGatewayHudCommand::default()
        });
        assert!(!state.policy.spoiler_firewall_active);
    }
}

#[test]
fn g128_cloud_gateway_disconnect_resets_live_probe_and_cloud_backend() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G128CloudGatewayHudBridgePlugin));

    app.world_mut().write_message(UpdateCloudGatewayHudCommand {
        probe_status: Some(GatewayProbeStatus {
            healthz_ok: true,
            readyz_ok: true,
            draining: false,
            active_pods: 7,
            last_probe_tick: 123,
        }),
        ai_backend: Some(CloudAiBackendKind::GpuL4ScaleToZero),
        upstream_ai_configured: Some(true),
        current_chapter: Some(4),
        requested_narrator_uuid: Some(G128_COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned()),
        requested_non_commercial_clone: Some(false),
        commercial_profile: Some(true),
    });
    app.update();

    let connected = app.world().resource::<G128CloudGatewayHudState>().clone();
    assert!(connected.probe.healthz_ok && connected.probe.readyz_ok);
    assert_eq!(connected.probe.active_pods, 7);
    assert_eq!(
        connected.active_ai_backend,
        CloudAiBackendKind::GpuL4ScaleToZero
    );
    assert!(connected.upstream_ai_configured);

    // Dropping upstream_ai_configured without specifying ai_backend falls back to Offline.
    app.world_mut().write_message(UpdateCloudGatewayHudCommand {
        upstream_ai_configured: Some(false),
        ..UpdateCloudGatewayHudCommand::default()
    });
    app.update();
    assert_eq!(
        app.world()
            .resource::<G128CloudGatewayHudState>()
            .active_ai_backend,
        CloudAiBackendKind::Offline
    );

    // Disconnect clears probe and backend cleanly while keeping catalog & chapter gate.
    app.world_mut()
        .resource_mut::<G128CloudGatewayHudState>()
        .reset_on_disconnect();
    let disconnected = app.world().resource::<G128CloudGatewayHudState>();
    assert_eq!(disconnected.probe, GatewayProbeStatus::default());
    assert_eq!(disconnected.active_ai_backend, CloudAiBackendKind::Offline);
    assert!(!disconnected.upstream_ai_configured);
    assert_eq!(disconnected.downloads.len(), G128_DOWNLOAD_PLATFORM_COUNT);
    assert_eq!(disconnected.current_chapter, 4);
    assert!(disconnected.policy.spoiler_firewall_active);
    assert!(disconnected.policy.commercial_profile);
    assert_eq!(disconnected.restarts_required, 0);
    assert_ne!(disconnected.snapshot_digest, connected.snapshot_digest);

    // Matches a fresh default state at chapter 4.
    let mut expected = G128CloudGatewayHudState {
        current_chapter: 4,
        ..G128CloudGatewayHudState::default()
    };
    expected.enforce_invariants();
    let _ = expected.recompute_digest();
    assert_eq!(disconnected.snapshot_digest, expected.snapshot_digest);
}
