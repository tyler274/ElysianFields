//! Focused audit regression tests for `ef-stage3d-theater-player` covering
//! fail-closed `volume_book_ordinal` gating, canonical `fnv1a_f32` NaN hashing,
//! destination cue spoiler/ASCII gating, commercial narrator UUID fallback,
//! and pure-ASCII source hygiene.
#![forbid(unsafe_code)]

use ef_audio_director::{CANONICAL_NARRATOR_FALLBACK_ID, MusicState};
use ef_stage3d_core::{DistributionProfile, VrmExpressionPose};
use ef_stage3d_theater_player::destination_cues::{
    StagePlanetaryDestination, map_theater_frame_to_destination_cue,
};
use ef_stage3d_theater_player::timeline::{
    CameraShotKind, FNV1A_OFFSET_BASIS, TheaterCueFrame, TheaterPlayerError, VisemeHint, fnv1a_f32,
    volume_book_ordinal,
};
use ef_voice_cast_bridge::VoiceResolutionMode;

fn sample_frame(speaker: &str, display_name: &str, spoiler_safe: bool) -> TheaterCueFrame {
    TheaterCueFrame {
        frame_ms: 0,
        duration_ms: 250,
        end_ms: 250,
        act_id: "book-01-act-01".to_owned(),
        audio_cue_id: "cue-001".to_owned(),
        scene_id: "sc-01".to_owned(),
        speaker: speaker.to_owned(),
        speaker_display_name: display_name.to_owned(),
        resolved_voice_id: "vb-non-commercial-clone".to_owned(),
        voice_resolution_mode: VoiceResolutionMode::ClonedOfflineProfile,
        fallback_applied: false,
        viseme_hint: VisemeHint {
            channel: "aa".to_owned(),
            weight: 0.4,
            pose: VrmExpressionPose::default(),
        },
        subtitle_text: "Lanterns glow over the ridge.".to_owned(),
        non_verbal_caption: None,
        music_state: MusicState::ExplorationAmbient,
        music_track_id: "ost.jvi.exploration".to_owned(),
        music_gain_db: -3.0,
        camera_shot: CameraShotKind::EstablishingWide,
        vfx_choreography: None,
        spoiler_safe,
    }
}

#[test]
fn volume_book_ordinal_fails_closed_on_zero_and_unknown_volumes() {
    assert_eq!(volume_book_ordinal("book-01"), 1);
    assert_eq!(volume_book_ordinal("book-04b"), 4);
    assert_eq!(volume_book_ordinal("book-05a"), 5);
    assert_eq!(volume_book_ordinal("book-0"), u32::MAX);
    assert_eq!(volume_book_ordinal("book-00"), u32::MAX);
    assert_eq!(volume_book_ordinal("book-000"), u32::MAX);
    assert_eq!(volume_book_ordinal("book-abc"), u32::MAX);
    assert_eq!(volume_book_ordinal("unknown-vol"), u32::MAX);
}

#[test]
fn f32_digest_helper_canonicalizes_signed_zero_and_distinct_nan_payloads() {
    let pos_zero = fnv1a_f32(FNV1A_OFFSET_BASIS, 0.0_f32);
    let neg_zero = fnv1a_f32(FNV1A_OFFSET_BASIS, -0.0_f32);
    assert_eq!(pos_zero, neg_zero);

    let nan_a = f32::from_bits(0x7fc0_0001);
    let nan_b = f32::from_bits(0x7fc0_0099);
    assert_eq!(
        fnv1a_f32(FNV1A_OFFSET_BASIS, nan_a),
        fnv1a_f32(FNV1A_OFFSET_BASIS, nan_b)
    );
    assert_ne!(fnv1a_f32(FNV1A_OFFSET_BASIS, nan_a), pos_zero);
}

#[test]
fn destination_cue_mapper_rejects_unsafe_frame_and_enforces_commercial_uuid() {
    let unsafe_flag = sample_frame("narrator", "Narrator", false);
    assert!(matches!(
        map_theater_frame_to_destination_cue(
            &unsafe_flag,
            StagePlanetaryDestination::PenaconyDreamscape,
            DistributionProfile::Commercial,
            false,
        ),
        Err(TheaterPlayerError::SpoilerFirewallBreach { .. })
    ));

    let gated = String::from_utf8(vec![b'n', b'i', b'h', b'i', b'l', b'u', b'x']).expect("utf8");
    let unsafe_speaker_name = sample_frame("narrator", &format!("Aeon {gated}"), true);
    assert!(matches!(
        map_theater_frame_to_destination_cue(
            &unsafe_speaker_name,
            StagePlanetaryDestination::PenaconyDreamscape,
            DistributionProfile::Commercial,
            false,
        ),
        Err(TheaterPlayerError::SpoilerFirewallBreach { .. })
    ));

    let safe_narrator = sample_frame("narrator", "Narrator", true);
    let mapped = map_theater_frame_to_destination_cue(
        &safe_narrator,
        StagePlanetaryDestination::PenaconyDreamscape,
        DistributionProfile::Commercial,
        true,
    )
    .expect("safe narrator cue");
    let hook = mapped.narrator_cue.expect("commercial narrator hook");
    assert_eq!(hook.resolved_voice_id, CANONICAL_NARRATOR_FALLBACK_ID);
    assert!(hook.fallback_applied);
    assert!(mapped.reduced_motion_calm);
}

#[test]
fn stage3d_theater_player_source_tree_is_pure_ascii() {
    let sources = [
        ("bevy_plugin.rs", include_str!("../src/bevy_plugin.rs")),
        (
            "destination_cues.rs",
            include_str!("../src/destination_cues.rs"),
        ),
        ("lib.rs", include_str!("../src/lib.rs")),
        ("player.rs", include_str!("../src/player.rs")),
        (
            "pmx_stage_actor.rs",
            include_str!("../src/pmx_stage_actor.rs"),
        ),
        ("timeline.rs", include_str!("../src/timeline.rs")),
        (
            "weather_lighting_and_act_sync.rs",
            include_str!("../src/weather_lighting_and_act_sync.rs"),
        ),
    ];
    for (name, src) in sources {
        assert!(src.is_ascii(), "non-ASCII byte in src/{name}");
    }
}
