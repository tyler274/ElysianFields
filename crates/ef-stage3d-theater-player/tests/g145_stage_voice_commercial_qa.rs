#![forbid(unsafe_code)]

use ef_audio_director::CANONICAL_NARRATOR_FALLBACK_ID;
use ef_stage3d_theater_player::{
    DistributionProfile, PlaybackSpeedMode, Stage3dTheaterPlayer, StageIntensityLayer,
    StagePlanetaryDestination, StageWorkKind, build_destination_cue_plan,
    is_stage_text_spoiler_safe_ascii, required_act_count, scrub_stage_caption_ascii,
    stage_caption_has_spoiler, stage_thunder_delay_ms,
};

fn gated_token() -> String {
    concat!("ni", "hi", "lux").to_owned()
}

#[test]
fn destination_text_gate_blocks_control_chars_and_obfuscated_spoilers() {
    let token = gated_token();
    let dotted = token
        .chars()
        .map(|c| c.to_string())
        .collect::<Vec<_>>()
        .join(".");
    let leet = "n1h1lux";

    assert!(!is_stage_text_spoiler_safe_ascii("clean\x07bell"));
    assert!(!is_stage_text_spoiler_safe_ascii("clean\x1b[31mred"));
    assert!(!is_stage_text_spoiler_safe_ascii("clean\x00nul"));
    assert!(!is_stage_text_spoiler_safe_ascii("clean\x7fdel"));
    assert!(!is_stage_text_spoiler_safe_ascii(&token));
    assert!(!is_stage_text_spoiler_safe_ascii(&dotted));
    assert!(!is_stage_text_spoiler_safe_ascii(leet));
    assert!(is_stage_text_spoiler_safe_ascii(
        "Curtain up across the quiet horizon."
    ));
}

#[test]
fn stage_caption_scrubber_blocks_bidi_and_invisible_early_book_leaks() {
    let token = gated_token();
    let zwsp = concat!("n\u{200B}i", "\u{200D}h\u{FEFF}", "ilux");
    let reversed: String = token.chars().rev().collect();
    let rtl_spoof = format!("\u{202E}{reversed}");

    assert!(stage_caption_has_spoiler(&token, 4));
    assert!(stage_caption_has_spoiler(zwsp, 1));
    assert!(stage_caption_has_spoiler(&rtl_spoof, 0));
    assert!(!stage_caption_has_spoiler(&token, 5));

    let (scrubbed, hit) = scrub_stage_caption_ascii(&rtl_spoof, 2);
    assert!(hit);
    assert!(scrubbed.is_ascii());
    assert!(!scrubbed.to_ascii_lowercase().contains(&token));
}

#[test]
fn commercial_destination_plans_lock_canonical_narrator_uuid() {
    for dest in StagePlanetaryDestination::ALL {
        let plan = build_destination_cue_plan(dest, DistributionProfile::Commercial, true)
            .expect("commercial calm plan");
        assert_eq!(plan.len(), StageIntensityLayer::ALL.len());
        for cue in plan {
            assert!(cue.spoiler_safe);
            assert!(cue.reduced_motion_calm);
            let hook = cue.narrator_cue.expect("narrator hook");
            assert_eq!(hook.resolved_voice_id, CANONICAL_NARRATOR_FALLBACK_ID);
            assert!(hook.fallback_applied);
            assert!(is_stage_text_spoiler_safe_ascii(&hook.cue_id));
            assert!(is_stage_text_spoiler_safe_ascii(&hook.subtitle_text));
        }
    }
}

#[test]
fn act_counts_and_thunder_delay_stay_bounded() {
    assert_eq!(required_act_count(StageWorkKind::MainBook), 5);
    assert_eq!(required_act_count(StageWorkKind::Novella), 1);
    assert_eq!(stage_thunder_delay_ms(0), 0);
    assert!(stage_thunder_delay_ms(u32::MAX) > 0);
    let delay_343 = stage_thunder_delay_ms(343);
    assert!((999..=1_001).contains(&delay_343));
}

#[test]
fn empty_theater_player_rejects_seek_and_select_without_panic() {
    let mut player = Stage3dTheaterPlayer::new(
        PlaybackSpeedMode::Normal1x,
        DistributionProfile::Commercial,
        1,
    );
    assert!(player.seek_ms(100).is_err());
    assert!(player.select_act(0).is_err());
    assert!(player.is_act_finished());
}
