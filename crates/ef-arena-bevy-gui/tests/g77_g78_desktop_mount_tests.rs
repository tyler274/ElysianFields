//! Integration tests for G77 & G78 mounted crates in `ef-arena-bevy-gui`.

#![forbid(unsafe_code)]

use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, DesktopHubTab, DesktopModeHubResource, G77G78UxResource,
    build_headless_arena_app,
};
use ef_stem_mixer_hud::{DistributionProfile, MixerPreset, ScenePhase, StemChannel};
use ef_table_chat_whispers::{
    ProjectedEntry, QuickCallout, SEAT_0, SEAT_1, SEAT_2, verify_no_leak,
};

#[test]
fn g77_g78_desktop_plugin_mounts_all_six_crates() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();
    let res = app.world().resource::<G77G78UxResource>();

    assert!(!res.synergy_report.edges.is_empty());
    assert!(!res.synergy_report.present_combos.is_empty());
    assert!(res.profile.total_matches >= 3);
    assert!(res.shortcuts_a11y.bindings.detect_conflicts().is_empty());
    assert_eq!(res.shortcuts_a11y.radial_menu.wedges().len(), 8);
    assert!(res.share_diff.before_share_code.starts_with("EFDECK1:"));
    assert!(!res.share_diff.report.rows.is_empty());
    assert!(res.chat_log.len() >= 5);
    assert_eq!(res.stem_snapshot.effective_gains.channels.len(), 7);
}

#[test]
fn g77_g78_desktop_chat_redaction_and_callouts() {
    let mut res = G77G78UxResource::default();

    // Seat 0 sees their whisper to Seat 2, NOT Seat 1<->3 alliance.
    res.set_chat_viewer(Some(SEAT_0));
    let s0 = res.projected_chat_feed();
    verify_no_leak(&s0).expect("seat 0 feed must pass leak check");
    let s0_text = format!("{:?}", s0.entries);
    assert!(s0_text.contains("Secret whisper"));
    assert!(!s0_text.contains("Secret alliance"));

    // Seat 1 sees their alliance, NOT Seat 0<->2 whisper.
    res.set_chat_viewer(Some(SEAT_1));
    let s1 = res.projected_chat_feed();
    verify_no_leak(&s1).expect("seat 1 feed must pass leak check");
    let s1_text = format!("{:?}", s1.entries);
    assert!(s1_text.contains("Secret alliance"));
    assert!(!s1_text.contains("Secret whisper"));

    // Spectator sees neither secret whisper nor alliance.
    res.set_chat_viewer(None);
    let spec = res.projected_chat_feed();
    verify_no_leak(&spec).expect("spectator feed must pass leak check");
    for entry in &spec.entries {
        if let ProjectedEntry::Visible { text, .. } = entry {
            assert!(!text.contains("Secret whisper"));
            assert!(!text.contains("Secret alliance"));
        }
    }

    // Callout posts cleanly, privacy mode toggles cleanly.
    res.send_chat_callout(QuickCallout::Truce);
    res.toggle_chat_privacy_mode();
    let stub = res.projected_chat_feed();
    verify_no_leak(&stub).expect("redacted stub feed must pass leak check");
    assert!(
        stub.entries
            .iter()
            .any(|e| matches!(e, ProjectedEntry::Redacted { .. }))
    );

    let _ = SEAT_2;
}

#[test]
fn g77_g78_desktop_mixer_commercial_gate_and_controls() {
    let mut res = G77G78UxResource::default();
    assert_eq!(
        res.stem_mixer.distribution_profile(),
        DistributionProfile::Commercial
    );
    assert!(res.canonical_narrator_fallback_active());
    assert!(res.stem_mixer.assert_commercial_safe().is_ok());

    res.apply_mixer_preset(MixerPreset::LateNight);
    assert_eq!(res.stem_mixer.active_preset(), Some(MixerPreset::LateNight));
    res.set_mixer_phase(ScenePhase::Combat);
    assert_eq!(res.stem_snapshot.active_phase, ScenePhase::Combat);
    res.toggle_stem_mute(StemChannel::Music);
    assert!(res.stem_mixer.channel(StemChannel::Music).muted);
    res.toggle_mixer_instant_skip();
    assert!(!res.stem_mixer.instant_skip_a11y());
    res.toggle_mixer_distribution_profile();
    assert_eq!(
        res.stem_mixer.distribution_profile(),
        DistributionProfile::NonCommercial
    );
    res.toggle_mixer_distribution_profile();
    assert_eq!(
        res.stem_mixer.distribution_profile(),
        DistributionProfile::Commercial
    );
    assert!(res.canonical_narrator_fallback_active());
}

#[test]
fn g77_g78_desktop_tabs_and_actions_render_cleanly() {
    let mut res = G77G78UxResource::default();
    res.cycle_profile_mode_filter();
    assert!(res.profile_mode_filter.is_some());
    res.cycle_colorblind_mode();
    res.verify_active_share_codes();
    assert!(res.share_verify_status.contains("CRC-32 OK"));

    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    for tab in [
        DesktopHubTab::SynergyAndCombos,
        DesktopHubTab::ProfileAndReplays,
        DesktopHubTab::ShortcutsAndA11y,
        DesktopHubTab::DeckShareAndDiff,
        DesktopHubTab::TableChatAndWhispers,
        DesktopHubTab::AudioStemMixer,
    ] {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .active_tab = tab;
        app.world_mut()
            .resource_mut::<ef_arena_bevy_gui::ArenaGuiSessionResource>()
            .ui_revision += 1;
        app.update();
    }
}
