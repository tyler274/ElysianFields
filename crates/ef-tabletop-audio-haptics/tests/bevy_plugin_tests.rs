#![cfg(feature = "bevy-plugin")]
#![forbid(unsafe_code)]

use bevy::app::App;
use bevy::audio::{AudioPlugin, GlobalVolume, PlaybackMode, PlaybackSettings, Volume};
use ef_tabletop_audio_haptics::{
    AccessibilityConfig, AudioBus, HsrPath, ManaColor, TabletopAccessibilityCommand,
    TabletopAudioCommand, TabletopAudioEvent, TabletopAudioHapticsBevyPlugin,
    TabletopAudioHapticsResource, TabletopAudioTickCommand, TabletopCueEmission,
};

fn build_headless_app() -> App {
    let mut app = App::new();
    app.add_plugins(TabletopAudioHapticsBevyPlugin);
    app.update();
    app
}

#[test]
fn plugin_registers_with_minimal_plugins_and_real_bevy_audio_plugin() {
    let mut app = App::new();
    app.add_plugins(bevy::MinimalPlugins);
    app.add_plugins(TabletopAudioHapticsBevyPlugin);
    assert!(app.is_plugin_added::<AudioPlugin>());
    assert!(
        app.world()
            .contains_resource::<TabletopAudioHapticsResource>()
    );
    assert!(app.world().contains_resource::<GlobalVolume>());

    for _ in 0..4 {
        app.update();
    }
}

#[test]
fn plugin_routes_card_foley_wubrg_chimes_ducking_and_haptics() {
    let mut app = build_headless_app();

    // Emit card foley + WUBRG mana chimes + Commander summon fanfare (ducks BGM + emits haptics).
    let _ = app.world_mut().write_message(TabletopAudioCommand {
        delta_ms: 0,
        event: TabletopAudioEvent::CardHoverRustle,
    });
    for color in ManaColor::all() {
        let _ = app.world_mut().write_message(TabletopAudioCommand {
            delta_ms: 100,
            event: TabletopAudioEvent::ManaTapChime { color },
        });
    }
    let _ = app.world_mut().write_message(TabletopAudioCommand {
        delta_ms: 150,
        event: TabletopAudioEvent::CommanderSummonFanfare {
            hsr_path: HsrPath::Trailblaze,
        },
    });
    let _ = app
        .world_mut()
        .write_message(TabletopAudioTickCommand { delta_ms: 120 });
    app.update();

    let res = app.world().resource::<TabletopAudioHapticsResource>();
    assert!(res.last_error.is_none());
    assert_eq!(res.emitted_mana_chimes.len(), 6);
    assert!(res.bgm_duck_linear_volume < 1.0);
    assert!(!res.emitted_haptics.is_empty());

    // Confirm distinct WUBRG+C frequencies were recorded.
    let mut unique_freqs: Vec<u32> = res
        .emitted_mana_chimes
        .iter()
        .map(|c| c.freq_millihz)
        .collect();
    unique_freqs.sort_unstable();
    unique_freqs.dedup();
    assert_eq!(unique_freqs.len(), 6);

    // Confirm ECS entities carry TabletopCueEmission and live PlaybackSettings.
    let mut query = app
        .world_mut()
        .query::<(&TabletopCueEmission, &PlaybackSettings)>();
    let emissions: Vec<_> = query.iter(app.world()).collect();
    assert!(emissions.len() >= 8);
    assert!(
        emissions
            .iter()
            .any(|(e, s)| e.bus == AudioBus::Foley && matches!(s.mode, PlaybackMode::Despawn))
    );
    assert!(
        emissions
            .iter()
            .any(|(e, _)| e.bus == AudioBus::Chime && e.mana_color == Some(ManaColor::Blue))
    );

    // Verify accessibility volume + mute syncs to GlobalVolume.
    let _ = app.world_mut().write_message(TabletopAccessibilityCommand {
        accessibility: AccessibilityConfig {
            reduced_haptics: true,
            muted: false,
            haptic_intensity_bps: 5_000,
            master_volume_bps: 5_000,
        },
    });
    app.update();
    let gvol = app.world().resource::<GlobalVolume>();
    assert!((gvol.volume.to_linear() - 0.5).abs() < 1e-4);

    let _ = app.world_mut().write_message(TabletopAccessibilityCommand {
        accessibility: AccessibilityConfig {
            reduced_haptics: true,
            muted: true,
            haptic_intensity_bps: 5_000,
            master_volume_bps: 5_000,
        },
    });
    app.update();
    let gvol = app.world().resource::<GlobalVolume>();
    assert_eq!(gvol.volume.to_linear(), 0.0);
    assert!(matches!(
        app.world()
            .resource::<TabletopAudioHapticsResource>()
            .master_volume(),
        Volume::Linear(v) if v == 0.0
    ));
}
