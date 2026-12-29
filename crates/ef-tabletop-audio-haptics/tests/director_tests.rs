//! Integration tests for `ef-tabletop-audio-haptics`.

use std::collections::BTreeSet;

use ef_tabletop_audio_haptics::{
    AccessibilityConfig, AudioHapticsError, BPS_SCALE, DEFAULT_MAX_SIMULTANEOUS_VOICES,
    DirectorConfig, HsrPath, ManaColor, REDUCED_HAPTICS_CEILING_BPS, TabletopAudioEvent,
    TabletopAudioHapticsDirector, ThrottleReason, VoiceOutcome, VoicePriority,
    compute_haptic_pulse, showcase_tabletop_audio_haptics, showcase_tabletop_audio_haptics_json,
    transpose_millihz,
};

fn distinct_low_events() -> [TabletopAudioEvent; 3] {
    [
        TabletopAudioEvent::CardHoverRustle,
        TabletopAudioEvent::HandFanFlick,
        TabletopAudioEvent::PriorityWarningTick,
    ]
}

#[test]
fn wubrg_and_colorless_have_distinct_pitch_semitone_and_timbre() {
    let colors = ManaColor::all();
    let mut midi = BTreeSet::new();
    let mut freqs = BTreeSet::new();
    let mut offsets = BTreeSet::new();
    let mut timbres = BTreeSet::new();

    for c in colors {
        let p = c.pitch_profile();
        assert!(midi.insert(p.base_midi_note), "duplicate MIDI for {c:?}");
        assert!(freqs.insert(p.freq_millihz), "duplicate freq for {c:?}");
        assert!(
            offsets.insert(p.semitone_offset),
            "duplicate semitone offset for {c:?}"
        );
        assert!(timbres.insert(p.timbre), "duplicate timbre for {c:?}");
    }
    assert_eq!(midi.len(), 6);
    assert_eq!(timbres.len(), 6);
}

#[test]
fn transpose_millihz_is_exact_integer_equal_temperament() {
    assert_eq!(transpose_millihz(440_000, 0), 440_000);
    assert_eq!(transpose_millihz(440_000, 12), 880_000);
    assert_eq!(transpose_millihz(220_000, 24), 880_000);
    let fifth = transpose_millihz(440_000, 7);
    assert!((659_250..=659_260).contains(&fifth), "got {fifth}");
}

#[test]
fn single_event_dispatch_and_expiry_lifecycle() {
    let mut d = TabletopAudioHapticsDirector::default();
    let rep = d
        .trigger(
            100,
            &TabletopAudioEvent::ManaTapChime {
                color: ManaColor::Blue,
            },
        )
        .unwrap();
    assert!(matches!(
        rep.outcome,
        VoiceOutcome::Played {
            preempted_voice_id: None,
            ..
        }
    ));
    assert_eq!(rep.active_voices, 1);
    assert_eq!(rep.cue_tag, "chime.mana.tap.u");

    d.advance_to(1_000).unwrap();
    assert_eq!(d.active_voices().len(), 0);
}

#[test]
fn time_regression_returns_typed_error() {
    let mut d = TabletopAudioHapticsDirector::default();
    d.advance_to(500).unwrap();
    let err = d.advance_to(499).unwrap_err();
    assert_eq!(
        err,
        AudioHapticsError::TimeRegression {
            current_ms: 500,
            requested_ms: 499
        }
    );
}

#[test]
fn config_validation_rejects_invalid_bounds() {
    let zero_voices = DirectorConfig {
        max_simultaneous_voices: 0,
        ..DirectorConfig::default()
    };
    assert_eq!(
        TabletopAudioHapticsDirector::new(zero_voices).unwrap_err(),
        AudioHapticsError::ZeroMaxVoices
    );

    let bad_duck = DirectorConfig {
        commander_duck_bps: 10_001,
        ..DirectorConfig::default()
    };
    assert!(matches!(
        TabletopAudioHapticsDirector::new(bad_duck).unwrap_err(),
        AudioHapticsError::InvalidBasisPoints {
            field: "commander_duck_bps",
            value: 10_001
        }
    ));

    let bad_crossfade = DirectorConfig {
        ost_crossfade_ms: 0,
        ..DirectorConfig::default()
    };
    assert_eq!(
        TabletopAudioHapticsDirector::new(bad_crossfade).unwrap_err(),
        AudioHapticsError::InvalidCrossfadeDuration { duration_ms: 0 }
    );
}

#[test]
fn five_hundred_token_burst_caps_at_12_and_coalesces_rising_crescendo() {
    let mut d = TabletopAudioHapticsDirector::default();
    assert_eq!(
        d.config().max_simultaneous_voices,
        DEFAULT_MAX_SIMULTANEOUS_VOICES
    );

    let mut last_crescendo = 0u8;
    for i in 0..500u64 {
        let color = ManaColor::all()[(i as usize) % 6];
        let rep = d
            .trigger(i, &TabletopAudioEvent::LandDropThud { color })
            .unwrap();
        assert!(
            rep.active_voices <= 12,
            "voice cap violated at {i}ms: {}",
            rep.active_voices
        );
        if let VoiceOutcome::Coalesced {
            crescendo_semitones,
            ..
        } = rep.outcome
        {
            assert!(crescendo_semitones >= last_crescendo);
            last_crescendo = crescendo_semitones;
        }
    }

    let snap = d.snapshot();
    assert_eq!(snap.total_events_received, 500);
    assert_eq!(snap.total_played, 1);
    assert_eq!(snap.total_coalesced, 499);
    assert!(snap.peak_active_voices <= 12);
    assert_eq!(last_crescendo, d.config().max_crescendo_semitones);
    assert!(snap.active_voices[0].pitch_freq_millihz > snap.active_voices[0].base_freq_millihz);
}

#[test]
fn storm_forty_combo_coalesces_into_single_rising_harmonic_crescendo() {
    let mut d = TabletopAudioHapticsDirector::default();
    let mut max_semi = 0u8;
    for i in 0..40u64 {
        let rep = d
            .trigger(
                i * 5,
                &TabletopAudioEvent::SpellCastWhoosh {
                    mv: u16::try_from((i % 4) + 1).unwrap(),
                    instant: true,
                },
            )
            .unwrap();
        assert!(rep.active_voices <= 12);
        if let VoiceOutcome::Coalesced {
            crescendo_semitones,
            ..
        } = rep.outcome
        {
            max_semi = max_semi.max(crescendo_semitones);
        }
    }

    let snap = d.snapshot();
    assert_eq!(snap.total_played, 1);
    assert_eq!(snap.total_coalesced, 39);
    assert_eq!(max_semi, 18);
    assert_eq!(snap.active_voices[0].coalesce_count, 40);
}

#[test]
fn custom_max_simultaneous_voices_is_strictly_enforced() {
    let cfg = DirectorConfig {
        max_simultaneous_voices: 4,
        coalesce_window_override_ms: Some(0),
        ..DirectorConfig::default()
    };
    let mut d = TabletopAudioHapticsDirector::new(cfg).unwrap();
    for i in 0..10u64 {
        let rep = d
            .trigger(
                i * 10,
                &TabletopAudioEvent::ManaTapChime {
                    color: ManaColor::all()[(i as usize) % 6],
                },
            )
            .unwrap();
        assert!(rep.active_voices <= 4);
    }
    let snap = d.snapshot();
    assert_eq!(snap.peak_active_voices, 4);
    assert_eq!(snap.total_played, 4);
    assert_eq!(snap.total_throttled, 6);
}

#[test]
fn critical_commander_summon_steals_from_low_card_hover() {
    let cfg = DirectorConfig {
        max_simultaneous_voices: 1,
        ..DirectorConfig::default()
    };
    let mut d = TabletopAudioHapticsDirector::new(cfg).unwrap();
    let low = d.trigger(0, &TabletopAudioEvent::CardHoverRustle).unwrap();
    let low_id = match low.outcome {
        VoiceOutcome::Played { voice_id, .. } => voice_id,
        other => panic!("expected played, got {other:?}"),
    };

    let crit = d
        .trigger(
            10,
            &TabletopAudioEvent::CommanderSummonFanfare {
                hsr_path: HsrPath::Destruction,
            },
        )
        .unwrap();
    assert_eq!(crit.priority, VoicePriority::Critical);
    assert!(matches!(
        crit.outcome,
        VoiceOutcome::Played {
            preempted_voice_id: Some(id),
            ..
        } if id == low_id
    ));
    assert_eq!(d.active_voices().len(), 1);
    assert_eq!(d.active_voices()[0].priority, VoicePriority::Critical);
}

#[test]
fn critical_boss_phase_steals_from_low_hand_fan() {
    let cfg = DirectorConfig {
        max_simultaneous_voices: 1,
        ..DirectorConfig::default()
    };
    let mut d = TabletopAudioHapticsDirector::new(cfg).unwrap();
    d.trigger(0, &TabletopAudioEvent::HandFanFlick).unwrap();
    let rep = d
        .trigger(
            5,
            &TabletopAudioEvent::BossPhaseTransition {
                boss_id: "phantylia".to_owned(),
                phase_index: 2,
                ost_stem: "abundant_ebon_deer".to_owned(),
            },
        )
        .unwrap();
    assert!(matches!(
        rep.outcome,
        VoiceOutcome::Played {
            preempted_voice_id: Some(_),
            ..
        }
    ));
}

#[test]
fn critical_raccoon_betrayal_siren_steals_from_low_priority_tick() {
    let cfg = DirectorConfig {
        max_simultaneous_voices: 1,
        ..DirectorConfig::default()
    };
    let mut d = TabletopAudioHapticsDirector::new(cfg).unwrap();
    d.trigger(0, &TabletopAudioEvent::PriorityWarningTick)
        .unwrap();
    let rep = d
        .trigger(5, &TabletopAudioEvent::RaccoonBetrayalSiren)
        .unwrap();
    assert!(matches!(
        rep.outcome,
        VoiceOutcome::Played {
            preempted_voice_id: Some(_),
            ..
        }
    ));
}

#[test]
fn low_events_never_steal_from_critical_voice() {
    let cfg = DirectorConfig {
        max_simultaneous_voices: 1,
        ..DirectorConfig::default()
    };
    let mut d = TabletopAudioHapticsDirector::new(cfg).unwrap();
    d.trigger(
        0,
        &TabletopAudioEvent::CommanderSummonFanfare {
            hsr_path: HsrPath::Preservation,
        },
    )
    .unwrap();

    for (idx, event) in distinct_low_events().iter().enumerate() {
        let rep = d.trigger((idx as u64 + 1) * 10, event).unwrap();
        assert_eq!(
            rep.outcome,
            VoiceOutcome::Throttled {
                reason: ThrottleReason::VoiceCapReached
            }
        );
        assert_eq!(d.active_voices()[0].priority, VoicePriority::Critical);
    }
    assert_eq!(d.snapshot().total_preempted, 0);
}

#[test]
fn low_never_steals_from_normal_or_high() {
    let cfg = DirectorConfig {
        max_simultaneous_voices: 1,
        ..DirectorConfig::default()
    };
    let mut d = TabletopAudioHapticsDirector::new(cfg).unwrap();
    d.trigger(0, &TabletopAudioEvent::CounterspellShatter)
        .unwrap();
    let rep = d.trigger(10, &TabletopAudioEvent::CardHoverRustle).unwrap();
    assert_eq!(
        rep.outcome,
        VoiceOutcome::Throttled {
            reason: ThrottleReason::VoiceCapReached
        }
    );
    assert_eq!(d.active_voices()[0].priority, VoicePriority::High);
}

#[test]
fn equal_priority_never_thrashes_when_cap_is_full() {
    let cfg = DirectorConfig {
        max_simultaneous_voices: 1,
        ..DirectorConfig::default()
    };
    let mut d = TabletopAudioHapticsDirector::new(cfg).unwrap();
    d.trigger(0, &TabletopAudioEvent::CounterspellShatter)
        .unwrap();
    let rep = d
        .trigger(
            10,
            &TabletopAudioEvent::CombatImpact {
                damage: 5,
                trample: false,
                lethal: false,
            },
        )
        .unwrap();
    assert_eq!(
        rep.outcome,
        VoiceOutcome::Throttled {
            reason: ThrottleReason::VoiceCapReached
        }
    );
    assert_eq!(d.snapshot().total_preempted, 0);
}

#[test]
fn preemption_evicts_oldest_lowest_priority_voice() {
    let cfg = DirectorConfig {
        max_simultaneous_voices: 2,
        ..DirectorConfig::default()
    };
    let mut d = TabletopAudioHapticsDirector::new(cfg).unwrap();
    let first = d.trigger(10, &TabletopAudioEvent::CardHoverRustle).unwrap();
    let first_id = match first.outcome {
        VoiceOutcome::Played { voice_id, .. } => voice_id,
        _ => panic!("expected played"),
    };
    d.trigger(20, &TabletopAudioEvent::HandFanFlick).unwrap();

    let crit = d
        .trigger(30, &TabletopAudioEvent::BoardWipeShockwave)
        .unwrap();
    assert!(matches!(
        crit.outcome,
        VoiceOutcome::Played {
            preempted_voice_id: Some(id),
            ..
        } if id == first_id
    ));
}

#[test]
fn boss_phase_crossfade_progresses_linearly_to_completion() {
    let cfg = DirectorConfig {
        ost_crossfade_ms: 1_000,
        duck_attack_ms: 1,
        ..DirectorConfig::default()
    };
    let mut d = TabletopAudioHapticsDirector::new(cfg).unwrap();
    d.trigger(
        100,
        &TabletopAudioEvent::BossPhaseTransition {
            boss_id: "cocolia".to_owned(),
            phase_index: 1,
            ost_stem: "cocolia_phase1".to_owned(),
        },
    )
    .unwrap();
    assert_eq!(d.ost_crossfade().unwrap().progress_bps, 0);
    assert_eq!(d.active_ost_stem(), Some("cocolia_phase1"));

    d.advance_to(600).unwrap();
    let mid = d.ost_crossfade().unwrap();
    assert_eq!(mid.progress_bps, 5_000);
    assert_eq!(mid.from_gain_bps, mid.to_gain_bps);

    d.advance_to(1_100).unwrap();
    let end = d.ost_crossfade().unwrap();
    assert_eq!(end.progress_bps, BPS_SCALE);
    assert_eq!(end.from_gain_bps, 0);
}

#[test]
fn second_boss_phase_crossfades_from_previous_stem() {
    let mut d = TabletopAudioHapticsDirector::default();
    d.trigger(
        0,
        &TabletopAudioEvent::BossPhaseTransition {
            boss_id: "sunday".to_owned(),
            phase_index: 1,
            ost_stem: "order_overture".to_owned(),
        },
    )
    .unwrap();
    d.trigger(
        1_500,
        &TabletopAudioEvent::BossPhaseTransition {
            boss_id: "sunday".to_owned(),
            phase_index: 2,
            ost_stem: "hope_is_the_thing_with_feathers".to_owned(),
        },
    )
    .unwrap();
    let cf = d.ost_crossfade().unwrap();
    assert_eq!(cf.from_stem.as_deref(), Some("order_overture"));
    assert_eq!(cf.to_stem, "hope_is_the_thing_with_feathers");
    assert_eq!(cf.phase_index, 2);
}

#[test]
fn bgm_ducking_engages_on_critical_events_and_releases_back_to_full() {
    let cfg = DirectorConfig {
        duck_attack_ms: 100,
        duck_release_ms: 400,
        commander_duck_bps: 3_500,
        ..DirectorConfig::default()
    };
    let mut d = TabletopAudioHapticsDirector::new(cfg).unwrap();
    assert_eq!(d.bgm_duck_bps(), BPS_SCALE);

    d.trigger(
        0,
        &TabletopAudioEvent::CommanderSummonFanfare {
            hsr_path: HsrPath::Harmony,
        },
    )
    .unwrap();
    d.advance_to(100).unwrap();
    assert_eq!(d.bgm_duck_bps(), 3_500);

    // Hold lasts until 1800ms; release takes 400ms.
    d.advance_to(1_800).unwrap();
    assert_eq!(d.bgm_duck_bps(), 3_500);
    d.advance_to(2_400).unwrap();
    assert_eq!(d.bgm_duck_bps(), BPS_SCALE);
}

#[test]
fn combat_haptics_scale_monotonically_with_damage() {
    let acc = AccessibilityConfig::default();
    let p1 = compute_haptic_pulse(
        &TabletopAudioEvent::CombatImpact {
            damage: 1,
            trample: false,
            lethal: false,
        },
        &acc,
    )
    .unwrap();
    let p5 = compute_haptic_pulse(
        &TabletopAudioEvent::CombatImpact {
            damage: 5,
            trample: false,
            lethal: false,
        },
        &acc,
    )
    .unwrap();
    let p12 = compute_haptic_pulse(
        &TabletopAudioEvent::CombatImpact {
            damage: 12,
            trample: false,
            lethal: false,
        },
        &acc,
    )
    .unwrap();
    let p30 = compute_haptic_pulse(
        &TabletopAudioEvent::CombatImpact {
            damage: 30,
            trample: false,
            lethal: false,
        },
        &acc,
    )
    .unwrap();

    assert!(p1.low_freq_bps < p5.low_freq_bps);
    assert!(p5.low_freq_bps < p12.low_freq_bps);
    assert!(p12.low_freq_bps <= p30.low_freq_bps);
    assert!(p1.duration_ms < p12.duration_ms);
    assert!(p12.duration_ms < p30.duration_ms);
}

#[test]
fn trample_and_lethal_boost_combat_haptics() {
    let acc = AccessibilityConfig::default();
    let base = compute_haptic_pulse(
        &TabletopAudioEvent::CombatImpact {
            damage: 8,
            trample: false,
            lethal: false,
        },
        &acc,
    )
    .unwrap();
    let trample = compute_haptic_pulse(
        &TabletopAudioEvent::CombatImpact {
            damage: 8,
            trample: true,
            lethal: false,
        },
        &acc,
    )
    .unwrap();
    let lethal = compute_haptic_pulse(
        &TabletopAudioEvent::CombatImpact {
            damage: 8,
            trample: true,
            lethal: true,
        },
        &acc,
    )
    .unwrap();

    assert!(trample.low_freq_bps > base.low_freq_bps);
    assert!(trample.duration_ms > base.duration_ms);
    assert_eq!(lethal.low_freq_bps, BPS_SCALE);
    assert!(lethal.duration_ms > trample.duration_ms);
}

#[test]
fn reduced_haptics_caps_intensity_and_shortens_duration() {
    let normal = AccessibilityConfig::default();
    let reduced = AccessibilityConfig {
        reduced_haptics: true,
        ..AccessibilityConfig::default()
    };
    let full = compute_haptic_pulse(&TabletopAudioEvent::BoardWipeShockwave, &normal).unwrap();
    let soft = compute_haptic_pulse(&TabletopAudioEvent::BoardWipeShockwave, &reduced).unwrap();

    assert!(soft.low_freq_bps <= REDUCED_HAPTICS_CEILING_BPS);
    assert!(soft.high_freq_bps <= REDUCED_HAPTICS_CEILING_BPS);
    assert!(soft.low_freq_bps < full.low_freq_bps);
    assert!(soft.duration_ms < full.duration_ms);
}

#[test]
fn muted_toggle_suppresses_audio_voices_and_haptics() {
    let mut d = TabletopAudioHapticsDirector::default();
    d.set_muted(true);
    let rep = d
        .trigger(0, &TabletopAudioEvent::RaccoonBetrayalSiren)
        .unwrap();
    assert_eq!(
        rep.outcome,
        VoiceOutcome::Throttled {
            reason: ThrottleReason::Muted
        }
    );
    assert!(rep.haptic.is_none());
    assert_eq!(rep.active_voices, 0);
}

#[test]
fn deterministic_fnv1a_digest_reproduces_and_diverges() {
    let run = |first_color: ManaColor| {
        let mut d = TabletopAudioHapticsDirector::default();
        d.trigger(0, &TabletopAudioEvent::TurnStartChime).unwrap();
        d.trigger(50, &TabletopAudioEvent::ManaTapChime { color: first_color })
            .unwrap();
        d.trigger(
            120,
            &TabletopAudioEvent::CombatImpact {
                damage: 7,
                trample: true,
                lethal: false,
            },
        )
        .unwrap();
        d.digest_fnv1a64()
    };

    assert_eq!(run(ManaColor::Red), run(ManaColor::Red));
    assert_ne!(run(ManaColor::Red), run(ManaColor::Green));
}

#[test]
fn json_round_trip_preserves_full_state_and_digest() {
    let mut d = TabletopAudioHapticsDirector::default();
    d.trigger(0, &TabletopAudioEvent::TurnStartChime).unwrap();
    d.trigger(
        100,
        &TabletopAudioEvent::BossPhaseTransition {
            boss_id: "hoolay".to_owned(),
            phase_index: 2,
            ost_stem: "crimson_howl".to_owned(),
        },
    )
    .unwrap();
    d.advance_to(350).unwrap();

    let json = d.to_json().unwrap();
    let restored = TabletopAudioHapticsDirector::from_json(&json).unwrap();
    assert_eq!(d, restored);
    assert_eq!(d.digest_fnv1a64(), restored.digest_fnv1a64());
    assert_eq!(d.snapshot(), restored.snapshot());
}

#[test]
fn hsr_paths_have_distinct_fanfare_motifs() {
    let paths = [
        HsrPath::Destruction,
        HsrPath::Hunt,
        HsrPath::Erudition,
        HsrPath::Harmony,
        HsrPath::Nihility,
        HsrPath::Preservation,
        HsrPath::Abundance,
        HsrPath::Remembrance,
        HsrPath::Trailblaze,
    ];
    let motifs: BTreeSet<&str> = paths.iter().map(HsrPath::fanfare_motif_id).collect();
    assert_eq!(motifs.len(), paths.len());
}

#[test]
fn showcase_helper_reports_coalescing_ducking_ost_and_cap_compliance() {
    let s = showcase_tabletop_audio_haptics();
    assert!(s.events_processed >= 50);
    assert!(s.coalesced_voices >= 39);
    assert!(s.peak_active_voices <= s.max_simultaneous_voices);
    assert!(s.haptic_pulses_emitted > 0);
    assert!(s.min_bgm_duck_bps < BPS_SCALE);
    assert_eq!(s.active_ost_stem.as_deref(), Some("wildfire_phase2"));

    let json = showcase_tabletop_audio_haptics_json();
    assert!(json.contains("wildfire_phase2"));
}

#[test]
fn showcase_and_cue_tags_are_ascii_only_and_spoiler_safe() {
    let json = showcase_tabletop_audio_haptics_json();
    assert!(json.is_ascii(), "showcase JSON must be ASCII-only");
    assert!(
        !json.to_ascii_lowercase().contains(concat!("nihi", "lux")),
        "showcase JSON must not leak spoiler name"
    );

    let events = [
        TabletopAudioEvent::CardHoverRustle,
        TabletopAudioEvent::HandFanFlick,
        TabletopAudioEvent::TurnStartChime,
        TabletopAudioEvent::PriorityWarningTick,
        TabletopAudioEvent::CounterspellShatter,
        TabletopAudioEvent::BoardWipeShockwave,
        TabletopAudioEvent::RaccoonBetrayalSiren,
        TabletopAudioEvent::VictoryFanfare,
        TabletopAudioEvent::DefeatStinger,
        TabletopAudioEvent::SpellCastWhoosh {
            mv: 5,
            instant: true,
        },
        TabletopAudioEvent::CombatImpact {
            damage: 10,
            trample: true,
            lethal: true,
        },
        TabletopAudioEvent::BossPhaseTransition {
            boss_id: "cocolia".to_owned(),
            phase_index: 2,
            ost_stem: "wildfire_phase2".to_owned(),
        },
        TabletopAudioEvent::CommanderSummonFanfare {
            hsr_path: HsrPath::Trailblaze,
        },
    ];
    for event in &events {
        let (_, _, tag) = event.pitch_and_cue();
        assert!(tag.is_ascii(), "cue tag must be ASCII-only: {tag}");
        assert!(!tag.to_ascii_lowercase().contains(concat!("nihi", "lux")));
    }
    for color in ManaColor::all() {
        assert!(color.as_str().is_ascii());
        let (_, _, tap_tag) = TabletopAudioEvent::ManaTapChime { color }.pitch_and_cue();
        let (_, _, land_tag) = TabletopAudioEvent::LandDropThud { color }.pitch_and_cue();
        assert!(tap_tag.is_ascii());
        assert!(land_tag.is_ascii());
    }
}

#[test]
fn deterministic_snapshot_json_round_trip_is_byte_identical() {
    let json_a = showcase_tabletop_audio_haptics_json();
    let json_b = showcase_tabletop_audio_haptics_json();
    assert_eq!(json_a, json_b);

    let build_director = || {
        let mut d = TabletopAudioHapticsDirector::default();
        d.trigger(0, &TabletopAudioEvent::TurnStartChime).unwrap();
        for i in 0..8u64 {
            d.trigger(
                20 + i * 5,
                &TabletopAudioEvent::SpellCastWhoosh {
                    mv: 3,
                    instant: i % 2 == 0,
                },
            )
            .unwrap();
        }
        d.trigger(
            120,
            &TabletopAudioEvent::CommanderSummonFanfare {
                hsr_path: HsrPath::Erudition,
            },
        )
        .unwrap();
        d.trigger(
            200,
            &TabletopAudioEvent::BossPhaseTransition {
                boss_id: "sunday".to_owned(),
                phase_index: 2,
                ost_stem: "hope_phase2".to_owned(),
            },
        )
        .unwrap();
        d.advance_to(450).unwrap();
        d
    };

    let d1 = build_director();
    let d2 = build_director();
    let raw_1 = d1.to_json().unwrap();
    let raw_2 = d2.to_json().unwrap();
    assert_eq!(raw_1, raw_2);
    assert!(raw_1.is_ascii());

    let restored = TabletopAudioHapticsDirector::from_json(&raw_1).unwrap();
    assert_eq!(restored.to_json().unwrap(), raw_1);
    assert_eq!(restored.snapshot(), d1.snapshot());
    assert_eq!(restored.digest_fnv1a64(), d1.digest_fnv1a64());
    assert_ne!(restored.digest_fnv1a64(), 0);
}
