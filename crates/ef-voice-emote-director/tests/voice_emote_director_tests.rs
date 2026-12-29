use std::collections::BTreeSet;

use ef_voice_emote_director::types::SplitMixNextIndexExt;
use ef_voice_emote_director::{
    AHA_NARRATOR_SPEAKER_ID, BPS_SCALE, CANONICAL_SPEAKERS, CuePriority, DistributionProfile,
    FALLBACK_VOICE_ID, SplitMix64, SuppressionReason, VoiceCueDescriptor, VoiceDirectorConfig,
    VoiceDirectorError, VoiceEmoteDirector, VoiceEventKind, canonical_voice_cues,
    is_valid_omnivoice_tag, showcase_voice_emote_director, showcase_voice_emote_director_json,
    validate_config, validate_cue_catalog, validate_omnivoice_tags,
};

fn default_director(profile: DistributionProfile, seed: u64) -> VoiceEmoteDirector {
    let config = VoiceDirectorConfig {
        seed,
        distribution_profile: profile,
        ..VoiceDirectorConfig::default()
    };
    VoiceEmoteDirector::new(config).expect("valid default director")
}

#[test]
fn canonical_catalog_covers_all_twelve_events_with_rotation_depth() {
    let cues = canonical_voice_cues();
    validate_cue_catalog(&cues).expect("canonical catalog must validate");
    for event in VoiceEventKind::all() {
        let count = cues.iter().filter(|c| c.event_kind == event).count();
        assert!(
            count >= 3,
            "event {} should have at least 3 cues, found {count}",
            event.as_str()
        );
    }
}

#[test]
fn canonical_catalog_covers_all_required_speakers() {
    let cues = canonical_voice_cues();
    let present: BTreeSet<&str> = cues.iter().map(|c| c.speaker_id.as_str()).collect();
    for speaker in CANONICAL_SPEAKERS {
        assert!(
            present.contains(speaker),
            "canonical speaker `{speaker}` missing from catalog"
        );
    }
}

#[test]
fn canonical_cues_carry_valid_omnivoice_tags_and_fallback_voice_id() {
    for cue in canonical_voice_cues() {
        assert_eq!(cue.fallback_voice_id, FALLBACK_VOICE_ID);
        assert!(
            !cue.omnivoice_tags.is_empty(),
            "cue `{}` should include performance tags",
            cue.cue_id
        );
        validate_omnivoice_tags(&cue.omnivoice_tags)
            .unwrap_or_else(|err| panic!("cue `{}` failed tag check: {err}", cue.cue_id));
        assert!(cue.render_tagged_line().contains(&cue.display_line));
    }
}

#[test]
fn all_twelve_event_kinds_dispatch_successfully() {
    let mut director = default_director(DistributionProfile::NonCommercial, 42);
    let mut ts = 0u64;
    for event in VoiceEventKind::all() {
        let decision = director.dispatch_event(event, ts);
        assert!(decision.played, "event {} failed to play", event.as_str());
        let cue = decision.cue.expect("played decision must include cue");
        assert_eq!(cue.event_kind, event);
        ts += 10_000;
    }
    assert_eq!(director.counters().total_events, 12);
    assert_eq!(director.counters().total_played, 12);
    assert_eq!(director.counters().total_suppressed, 0);
}

#[test]
fn identical_seeds_produce_identical_rotation_and_digest() {
    let mut a = default_director(DistributionProfile::NonCommercial, 9_991);
    let mut b = default_director(DistributionProfile::NonCommercial, 9_991);
    let events = [
        VoiceEventKind::MulliganKeep,
        VoiceEventKind::CommanderCast,
        VoiceEventKind::Counterspell,
        VoiceEventKind::BoardWipe,
        VoiceEventKind::Betrayal,
        VoiceEventKind::LethalSwing,
        VoiceEventKind::MatchVictory,
    ];
    let mut ts = 0;
    for ev in events {
        assert_eq!(a.dispatch_event(ev, ts), b.dispatch_event(ev, ts));
        ts += 10_000;
    }
    assert_eq!(a.state_digest(), b.state_digest());
}

#[test]
fn different_seeds_diverge_across_event_stream() {
    let mut a = default_director(DistributionProfile::NonCommercial, 1);
    let mut b = default_director(DistributionProfile::NonCommercial, 12_345_678);
    let mut seq_a = Vec::new();
    let mut seq_b = Vec::new();
    let mut ts = 0;
    for _ in 0..8 {
        seq_a.push(
            a.dispatch_event(VoiceEventKind::CommanderCast, ts)
                .cue
                .unwrap()
                .cue_id,
        );
        seq_b.push(
            b.dispatch_event(VoiceEventKind::CommanderCast, ts)
                .cue
                .unwrap()
                .cue_id,
        );
        ts += 10_000;
    }
    assert_ne!(seq_a, seq_b);
    assert_ne!(a.state_digest(), b.state_digest());
}

#[test]
fn rotation_never_emits_back_to_back_repeat_for_any_event() {
    let mut director = default_director(DistributionProfile::NonCommercial, 777);
    let mut ts = 0;
    for event in VoiceEventKind::all() {
        let mut prev_id: Option<String> = None;
        for _ in 0..18 {
            let decision = director.dispatch_event(event, ts);
            assert!(decision.played);
            let cue_id = decision.cue.unwrap().cue_id;
            if let Some(ref prev) = prev_id {
                assert_ne!(
                    prev,
                    &cue_id,
                    "event {} repeated `{cue_id}` back-to-back",
                    event.as_str()
                );
            }
            prev_id = Some(cue_id);
            ts += 12_000;
        }
    }
}

#[test]
fn splitmix64_handles_edge_bounds_deterministically() {
    let mut rng = SplitMix64::new(0);
    assert_eq!(rng.next_index(0), 0);
    assert_eq!(rng.next_index(1), 0);
    let idx = rng.next_index(7);
    assert!(idx < 7);
    let mut rng_copy = SplitMix64::new(0);
    let _ = rng_copy.next_index(0);
    let _ = rng_copy.next_index(1);
    assert_eq!(idx, rng_copy.next_index(7));
    assert_eq!(rng.state(), rng_copy.state());
}

#[test]
fn speaker_cooldown_suppresses_repeat_until_window_expires() {
    let config = VoiceDirectorConfig {
        global_min_gap_ms: 500,
        min_speaker_cooldown_ms: 5_000,
        ..VoiceDirectorConfig::default()
    };
    let mut director = VoiceEmoteDirector::new(config).unwrap();

    let first = director.dispatch_from_speaker(VoiceEventKind::CommanderCast, "stelle", 0);
    assert!(first.played);

    // Active cue finishes at 2_600ms, global gap ends at 500ms, speaker cooldown lasts until 5_000ms.
    let blocked = director.dispatch_from_speaker(VoiceEventKind::CommanderCast, "stelle", 3_000);
    assert!(!blocked.played);
    assert_eq!(
        blocked.suppression,
        Some(SuppressionReason::SpeakerCooldown)
    );

    let allowed = director.dispatch_from_speaker(VoiceEventKind::CommanderCast, "stelle", 5_000);
    assert!(allowed.played);
}

#[test]
fn global_min_gap_suppresses_different_speaker_equal_priority() {
    let config = VoiceDirectorConfig {
        global_min_gap_ms: 4_000,
        min_speaker_cooldown_ms: 1_000,
        ..VoiceDirectorConfig::default()
    };
    let mut director = VoiceEmoteDirector::new(config).unwrap();

    let first = director.dispatch_from_speaker(VoiceEventKind::EmoteTriggered, "march_7th", 0);
    assert!(first.played);
    // March cue finishes at 2_300ms; global gap still blocks until 4_000ms.
    let blocked = director.dispatch_from_speaker(VoiceEventKind::EmoteTriggered, "dan_heng", 3_000);
    assert!(!blocked.played);
    assert_eq!(blocked.suppression, Some(SuppressionReason::GlobalMinGap));

    let allowed = director.dispatch_from_speaker(VoiceEventKind::EmoteTriggered, "dan_heng", 4_000);
    assert!(allowed.played);
}

#[test]
fn active_cue_blocks_equal_or_lower_priority_events() {
    let mut director = default_director(DistributionProfile::NonCommercial, 10);
    let board_wipe = director.dispatch_event(VoiceEventKind::BoardWipe, 0);
    assert!(board_wipe.played);

    // Lower priority while BoardWipe is active.
    let lower = director.dispatch_event(VoiceEventKind::EmoteTriggered, 500);
    assert!(!lower.played);
    assert_eq!(
        lower.suppression,
        Some(SuppressionReason::ActiveCuePriority)
    );

    // Equal priority while BoardWipe is active.
    let equal = director.dispatch_event(VoiceEventKind::Betrayal, 700);
    assert!(!equal.played);
    assert_eq!(
        equal.suppression,
        Some(SuppressionReason::ActiveCuePriority)
    );
}

#[test]
fn lethal_swing_preempts_ambient_emote() {
    let mut director = default_director(DistributionProfile::NonCommercial, 12);
    let ambient = director.dispatch_event(VoiceEventKind::EmoteTriggered, 0);
    let ambient_id = ambient.cue.unwrap().cue_id;

    let lethal = director.dispatch_event(VoiceEventKind::LethalSwing, 400);
    assert!(lethal.played);
    assert_eq!(
        lethal.preempted_cue_id.as_deref(),
        Some(ambient_id.as_str())
    );
    assert_eq!(
        lethal.duck_state.target_gain_bps,
        CuePriority::Critical.duck_gain_bps()
    );
    assert_eq!(director.counters().total_preemptions, 1);
}

#[test]
fn match_victory_preempts_lethal_swing_and_deepens_ducking() {
    let mut director = default_director(DistributionProfile::NonCommercial, 15);
    let lethal = director.dispatch_event(VoiceEventKind::LethalSwing, 0);
    let lethal_id = lethal.cue.unwrap().cue_id;

    let victory = director.dispatch_event(VoiceEventKind::MatchVictory, 500);
    assert!(victory.played);
    assert_eq!(
        victory.preempted_cue_id.as_deref(),
        Some(lethal_id.as_str())
    );
    assert_eq!(
        victory.duck_state.target_gain_bps,
        CuePriority::Terminal.duck_gain_bps()
    );
    assert!(victory.duck_state.target_gain_bps < lethal.duck_state.target_gain_bps);
}

#[test]
fn match_defeat_preempts_commander_cast() {
    let mut director = default_director(DistributionProfile::NonCommercial, 17);
    let cmd = director.dispatch_event(VoiceEventKind::CommanderCast, 0);
    let cmd_id = cmd.cue.unwrap().cue_id;

    let defeat = director.dispatch_event(VoiceEventKind::MatchDefeat, 300);
    assert!(defeat.played);
    assert_eq!(defeat.preempted_cue_id.as_deref(), Some(cmd_id.as_str()));
}

#[test]
fn ducking_envelope_recovers_to_unity_after_release_window() {
    let mut director = default_director(DistributionProfile::NonCommercial, 21);
    let decision = director.dispatch_from_speaker(VoiceEventKind::MulliganKeep, "march_7th", 1_000);
    assert!(decision.played);
    let cue = decision.cue.unwrap();
    let end = 1_000 + cue.estimated_duration_ms;
    let release = end + director.config().duck_release_ms;

    let mid = director.tick(end);
    assert!(mid.duck_active);
    assert!(mid.target_gain_bps < BPS_SCALE);
    assert!(director.active_cue().is_none());

    let recovered = director.tick(release);
    assert!(!recovered.duck_active);
    assert_eq!(recovered.target_gain_bps, BPS_SCALE);
}

#[test]
fn commercial_gate_fails_closed_on_cloned_character_line() {
    let cue = canonical_voice_cues()
        .into_iter()
        .find(|c| c.speaker_id == "stelle" && !c.commercial_safe)
        .expect("stelle non-commercial cue exists");
    let resolved = cue.resolve_for_profile(DistributionProfile::Commercial);

    assert!(resolved.commercial_safe);
    assert!(resolved.fallback_applied);
    assert_eq!(resolved.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(resolved.fallback_voice_id, FALLBACK_VOICE_ID);
    assert_eq!(resolved.original_speaker_id.as_deref(), Some("stelle"));
    assert!(resolved.cue_id.ends_with(".commercial_fallback"));
    validate_omnivoice_tags(&resolved.omnivoice_tags).expect("fallback tags valid");
}

#[test]
fn commercial_gate_preserves_already_safe_narrator_cue() {
    let cue = canonical_voice_cues()
        .into_iter()
        .find(|c| c.speaker_id == AHA_NARRATOR_SPEAKER_ID && c.commercial_safe)
        .expect("aha_narrator safe cue exists");
    let resolved = cue.resolve_for_profile(DistributionProfile::Commercial);

    assert_eq!(resolved, cue);
    assert!(!resolved.fallback_applied);
    assert!(resolved.original_speaker_id.is_none());
}

#[test]
fn non_commercial_profile_preserves_original_character_cue() {
    let cue = canonical_voice_cues()
        .into_iter()
        .find(|c| c.speaker_id == "kafka")
        .expect("kafka cue exists");
    let resolved = cue.resolve_for_profile(DistributionProfile::NonCommercial);
    assert_eq!(resolved, cue);
    assert!(!resolved.fallback_applied);
}

#[test]
fn director_resolve_for_profile_makes_entire_catalog_commercial_safe() {
    let director = default_director(DistributionProfile::Commercial, 99);
    let resolved = director.resolve_for_profile(DistributionProfile::Commercial);
    assert_eq!(resolved.len(), director.catalog().len());
    assert!(resolved.iter().all(|c| c.commercial_safe));
    assert!(
        resolved
            .iter()
            .all(|c| c.fallback_voice_id == FALLBACK_VOICE_ID)
    );
    assert!(
        resolved
            .iter()
            .filter(|c| c.fallback_applied)
            .all(|c| c.speaker_id == AHA_NARRATOR_SPEAKER_ID)
    );
}

#[test]
fn dispatch_from_unknown_speaker_returns_no_eligible_cue() {
    let mut director = default_director(DistributionProfile::NonCommercial, 3);
    let decision = director.dispatch_from_speaker(VoiceEventKind::CommanderCast, "nobody", 0);
    assert!(!decision.played);
    assert_eq!(decision.suppression, Some(SuppressionReason::NoEligibleCue));
}

#[test]
fn out_of_order_timestamp_clamps_monotonically() {
    let mut director = default_director(DistributionProfile::NonCommercial, 5);
    let first = director.dispatch_event(VoiceEventKind::MulliganKeep, 10_000);
    assert_eq!(first.timestamp_ms, 10_000);
    let second = director.dispatch_event(VoiceEventKind::EmoteTriggered, 2_000);
    assert_eq!(second.timestamp_ms, 10_000);
}

#[test]
fn omnivoice_tag_validator_accepts_valid_and_rejects_malformed_tags() {
    let valid = [
        "[whisper]",
        "[laugh]",
        "[sigh]",
        "[gasp]",
        "[heh]",
        "[deadpan]",
        "[shout]",
        "[breath]",
        "[pause:0.4s]",
        "[pause:1s]",
        "[pause:2.50s]",
        "[pause:10.0s]",
        "[pause:250ms]",
        "[tone:wry]",
        "[tone:low_measured]",
        "[tone:calm warm]",
    ];
    for tag in valid {
        assert!(is_valid_omnivoice_tag(tag), "expected valid tag `{tag}`");
    }

    let invalid = [
        "",
        "whisper",
        "[]",
        "[ whisper ]",
        "[unknown]",
        "[pause:0s]",
        "[pause:0.0s]",
        "[pause:10.5s]",
        "[pause:-1s]",
        "[pause:0ms]",
        "[pause:20000ms]",
        "[pause:abc]",
        "[pause:1.2.3s]",
        "[tone:]",
        "[tone: ]",
        "[tone:bad!]",
    ];
    for tag in invalid {
        assert!(!is_valid_omnivoice_tag(tag), "expected invalid tag `{tag}`");
    }
}

#[test]
fn json_snapshot_round_trip_preserves_digest_and_future_sequence() {
    let mut original = default_director(DistributionProfile::Commercial, 2026);
    let _ = original.dispatch_event(VoiceEventKind::MulliganKeep, 0);
    let _ = original.dispatch_event(VoiceEventKind::CommanderCast, 500);
    let _ = original.dispatch_event(VoiceEventKind::Counterspell, 5_000);

    let json = original.to_json().expect("snapshot serializes cleanly");
    let mut restored = VoiceEmoteDirector::from_json(&json).expect("snapshot restores cleanly");

    assert_eq!(original.state_digest(), restored.state_digest());
    assert_eq!(original.snapshot(), restored.snapshot());

    let follow_up = [
        (VoiceEventKind::BoardWipe, 10_000),
        (VoiceEventKind::Betrayal, 15_000),
        (VoiceEventKind::LethalSwing, 15_400),
        (VoiceEventKind::MatchVictory, 15_900),
    ];
    for (ev, ts) in follow_up {
        assert_eq!(
            original.dispatch_event(ev, ts),
            restored.dispatch_event(ev, ts)
        );
    }
    assert_eq!(original.state_digest(), restored.state_digest());
}

#[test]
fn fnv1a_digest_changes_with_state_and_config() {
    let d1 = default_director(DistributionProfile::NonCommercial, 100);
    let d2 = default_director(DistributionProfile::NonCommercial, 101);
    let d3 = default_director(DistributionProfile::Commercial, 100);
    assert_ne!(d1.state_digest(), d2.state_digest());
    assert_ne!(d1.state_digest(), d3.state_digest());

    let mut d4 = d1.clone();
    let _ = d4.dispatch_event(VoiceEventKind::TopdeckMiracle, 0);
    assert_ne!(d1.state_digest(), d4.state_digest());
}

#[test]
fn validation_rejects_bad_config_catalog_and_snapshot() {
    let bad_cfg = VoiceDirectorConfig {
        max_history_len: 0,
        ..VoiceDirectorConfig::default()
    };
    assert!(matches!(
        validate_config(&bad_cfg),
        Err(VoiceDirectorError::InvalidConfig { .. })
    ));

    let bad_gap = VoiceDirectorConfig {
        global_min_gap_ms: 99_999,
        ..VoiceDirectorConfig::default()
    };
    assert!(matches!(
        validate_config(&bad_gap),
        Err(VoiceDirectorError::InvalidConfig { .. })
    ));

    assert!(matches!(
        validate_cue_catalog(&[]),
        Err(VoiceDirectorError::InvalidConfig { .. })
    ));

    let bad_cue = VoiceCueDescriptor {
        cue_id: "bad_01".to_owned(),
        event_kind: VoiceEventKind::EmoteTriggered,
        speaker_id: "stelle".to_owned(),
        display_line: "oops".to_owned(),
        omnivoice_tags: vec!["[not_a_tag]".to_owned()],
        priority: CuePriority::Ambient,
        cooldown_ms: 1_000,
        estimated_duration_ms: 1_000,
        commercial_safe: true,
        fallback_voice_id: FALLBACK_VOICE_ID.to_owned(),
        fallback_applied: false,
        original_speaker_id: None,
    };
    assert!(matches!(
        validate_cue_catalog(&[bad_cue]),
        Err(VoiceDirectorError::InvalidCue { .. })
    ));

    assert!(matches!(
        VoiceEmoteDirector::from_json("{invalid json"),
        Err(VoiceDirectorError::JsonCodec(_))
    ));

    let director = default_director(DistributionProfile::NonCommercial, 9);
    let mut bad_snap = director.snapshot();
    bad_snap.duck_state.target_gain_bps = BPS_SCALE + 1;
    assert!(matches!(
        VoiceEmoteDirector::from_snapshot(bad_snap),
        Err(VoiceDirectorError::InvalidSnapshot { .. })
    ));
}

#[test]
fn history_buffer_respects_max_history_len() {
    let config = VoiceDirectorConfig {
        max_history_len: 4,
        ..VoiceDirectorConfig::default()
    };
    let mut director = VoiceEmoteDirector::new(config).unwrap();
    for i in 0..10u64 {
        let _ = director.dispatch_event(VoiceEventKind::CommanderCast, i * 10_000);
    }
    assert_eq!(director.history().len(), 4);
    assert_eq!(director.counters().total_events, 10);
}

#[test]
fn showcase_report_is_deterministic_and_exercises_preemption_and_commercial_fallback() {
    let r1 = showcase_voice_emote_director();
    let r2 = showcase_voice_emote_director();
    assert_eq!(r1, r2);
    assert_eq!(r1.covered_event_count, 12);
    assert!(r1.catalog_cue_count >= 36);
    assert!(r1.non_commercial_counters.total_preemptions >= 2);
    assert!(r1.commercial_counters.total_commercial_fallbacks >= 1);
    assert_eq!(r1.non_commercial_counters.total_commercial_fallbacks, 0);
    assert_ne!(r1.non_commercial_digest, r1.commercial_digest);

    let json = showcase_voice_emote_director_json();
    assert!(json.contains("aha_narrator"));
    assert!(json.contains(FALLBACK_VOICE_ID));
}

#[test]
fn zero_commercial_fallback_cue_cannot_leak_non_commercial_line_under_commercial_mode() {
    let mut director = default_director(DistributionProfile::Commercial, 55);
    let mut ts = 0;
    for event in VoiceEventKind::all() {
        let decision = director.dispatch_event(event, ts);
        if let Some(cue) = decision.cue {
            assert!(cue.commercial_safe);
            assert_eq!(cue.fallback_voice_id, FALLBACK_VOICE_ID);
            if cue.fallback_applied {
                assert_eq!(cue.speaker_id, AHA_NARRATOR_SPEAKER_ID);
            }
        }
        ts += 10_000;
    }
}

#[test]
fn canonical_cues_and_showcase_are_ascii_only_and_spoiler_safe() {
    assert_eq!(FALLBACK_VOICE_ID, "00613a3b-6460-4b4c-81df-13b06418310e");
    assert!(AHA_NARRATOR_SPEAKER_ID.is_ascii());
    assert!(ef_voice_emote_director::AHA_NARRATOR_PERSONA.is_ascii());
    assert!(
        !ef_voice_emote_director::AHA_NARRATOR_PERSONA
            .to_ascii_lowercase()
            .contains(concat!("nihi", "lux"))
    );

    for cue in canonical_voice_cues() {
        for field in [
            cue.cue_id.as_str(),
            cue.speaker_id.as_str(),
            cue.display_line.as_str(),
            cue.fallback_voice_id.as_str(),
        ] {
            assert!(
                field.is_ascii(),
                "cue `{}` contains non-ASCII text: {field}",
                cue.cue_id
            );
            assert!(
                !field.to_ascii_lowercase().contains(concat!("nihi", "lux")),
                "cue `{}` leaked spoiler name",
                cue.cue_id
            );
        }
        let tagged = cue.render_tagged_line();
        assert!(
            tagged.is_ascii(),
            "tagged line must be ASCII-only: {tagged}"
        );

        let resolved = cue.resolve_for_profile(DistributionProfile::Commercial);
        assert!(resolved.display_line.is_ascii());
        assert!(resolved.render_tagged_line().is_ascii());
        assert!(
            !resolved
                .display_line
                .to_ascii_lowercase()
                .contains(concat!("nihi", "lux"))
        );
    }

    let json = showcase_voice_emote_director_json();
    assert!(json.is_ascii(), "showcase JSON must be ASCII-only");
    assert!(
        !json.to_ascii_lowercase().contains(concat!("nihi", "lux")),
        "showcase JSON must not leak spoiler name"
    );
}

#[test]
fn commercial_fallback_overrides_custom_voice_id_and_snapshot_is_byte_identical() {
    let custom_non_commercial = VoiceCueDescriptor {
        cue_id: "custom_clone_01".to_owned(),
        event_kind: VoiceEventKind::CommanderCast,
        speaker_id: "stelle".to_owned(),
        display_line: "Custom cloned line.".to_owned(),
        omnivoice_tags: vec!["[deadpan]".to_owned()],
        priority: CuePriority::Standard,
        cooldown_ms: 3_000,
        estimated_duration_ms: 2_000,
        commercial_safe: false,
        fallback_voice_id: "spoofed-voice-id".to_owned(),
        fallback_applied: false,
        original_speaker_id: None,
    };

    let resolved = custom_non_commercial.resolve_for_profile(DistributionProfile::Commercial);
    assert!(resolved.commercial_safe);
    assert!(resolved.fallback_applied);
    assert_eq!(resolved.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(
        resolved.fallback_voice_id,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert_eq!(resolved.original_speaker_id.as_deref(), Some("stelle"));
    assert!(resolved.display_line.is_ascii());

    let showcase_a = showcase_voice_emote_director_json();
    let showcase_b = showcase_voice_emote_director_json();
    assert_eq!(showcase_a, showcase_b);

    let mut director = default_director(DistributionProfile::Commercial, 2027);
    let _ = director.dispatch_event(VoiceEventKind::MulliganKeep, 0);
    let _ = director.dispatch_event(VoiceEventKind::CommanderCast, 500);
    let _ = director.dispatch_event(VoiceEventKind::BoardWipe, 5_000);
    let _ = director.dispatch_event(VoiceEventKind::MatchVictory, 5_500);
    let json_1 = director.to_json().expect("snapshot encodes");
    assert!(json_1.is_ascii());
    let restored = VoiceEmoteDirector::from_json(&json_1).expect("snapshot decodes");
    let json_2 = restored.to_json().expect("restored snapshot encodes");
    assert_eq!(json_1, json_2);
    assert_eq!(restored.state_digest(), director.state_digest());
}
