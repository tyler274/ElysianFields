//! Showcase helper summarizing tabletop audio, OST crossfade, coalescing, ducking, and haptics.

use crate::director::TabletopAudioHapticsDirector;
use crate::types::{AudioHapticsShowcase, HsrPath, ManaColor, TabletopAudioEvent};

/// Runs a deterministic showcase scenario for MCP/CLI verification and returns summary telemetry.
#[must_use]
pub fn showcase_tabletop_audio_haptics() -> AudioHapticsShowcase {
    let mut director = TabletopAudioHapticsDirector::default();
    let mut t: u64 = 0;

    let opening = [
        TabletopAudioEvent::TurnStartChime,
        TabletopAudioEvent::CardHoverRustle,
        TabletopAudioEvent::HandFanFlick,
        TabletopAudioEvent::LandDropThud {
            color: ManaColor::White,
        },
        TabletopAudioEvent::ManaTapChime {
            color: ManaColor::White,
        },
        TabletopAudioEvent::ManaTapChime {
            color: ManaColor::Blue,
        },
        TabletopAudioEvent::ManaTapChime {
            color: ManaColor::Black,
        },
        TabletopAudioEvent::ManaTapChime {
            color: ManaColor::Red,
        },
        TabletopAudioEvent::ManaTapChime {
            color: ManaColor::Green,
        },
        TabletopAudioEvent::ManaTapChime {
            color: ManaColor::Colorless,
        },
    ];

    for event in &opening {
        let _ = director.trigger(t, event);
        t += 120;
    }

    // Commander summon + HOYO-MiX boss phase transition with voice ducking.
    let _ = director.trigger(
        t,
        &TabletopAudioEvent::CommanderSummonFanfare {
            hsr_path: HsrPath::Trailblaze,
        },
    );
    t += 180;
    let _ = director.trigger(
        t,
        &TabletopAudioEvent::BossPhaseTransition {
            boss_id: "cocolia".to_owned(),
            phase_index: 2,
            ost_stem: "wildfire_phase2".to_owned(),
        },
    );
    t += 200;

    // Storm-40 flurry coalescing into a rising harmonic crescendo.
    for i in 0..40u16 {
        let _ = director.trigger(
            t,
            &TabletopAudioEvent::SpellCastWhoosh {
                mv: (i % 5) + 1,
                instant: i % 2 == 0,
            },
        );
        t += 4;
    }

    // Betrayal siren, counterspell, lethal trample hit, and victory fanfare.
    let _ = director.trigger(t, &TabletopAudioEvent::RaccoonBetrayalSiren);
    t += 90;
    let _ = director.trigger(t, &TabletopAudioEvent::CounterspellShatter);
    t += 90;
    let _ = director.trigger(
        t,
        &TabletopAudioEvent::CombatImpact {
            damage: 18,
            trample: true,
            lethal: true,
        },
    );
    t += 600;
    let _ = director.trigger(t, &TabletopAudioEvent::VictoryFanfare);

    let snap = director.snapshot();
    AudioHapticsShowcase {
        scenario: "tabletop_wubrg_boss_storm40_lethal".to_owned(),
        events_processed: snap.total_events_received,
        played_voices: snap.total_played,
        coalesced_voices: snap.total_coalesced,
        preempted_voices: snap.total_preempted,
        throttled_voices: snap.total_throttled,
        peak_active_voices: snap.peak_active_voices,
        max_simultaneous_voices: snap.max_simultaneous_voices,
        haptic_pulses_emitted: snap.total_haptics_emitted,
        min_bgm_duck_bps: director.min_bgm_duck_bps(),
        active_ost_stem: snap.active_ost_stem,
        digest_fnv1a64: snap.digest_fnv1a64,
    }
}

/// Returns [`showcase_tabletop_audio_haptics`] encoded as pretty JSON.
#[must_use]
pub fn showcase_tabletop_audio_haptics_json() -> String {
    serde_json::to_string_pretty(&showcase_tabletop_audio_haptics())
        .unwrap_or_else(|_| "{}".to_owned())
}
