//! Wave G142.24 QA tests for `ef-hsrmd-stage-compiler`:
//! - Early-volume (Books 1-4B, novellas, specials) Spoiler Firewall blocking
//!   plain and obfuscated restricted aliases in prose, front-matter, captions,
//!   and boss-phase markers.
//! - All 13 canonical OmniVoice tags and 7 stage-performance tags.
//! - 5-Act Main Book / 1-Act Novella cue bounds, UTF-8 byte caps, and
//!   deterministic compilation across `Normal1x`, `Turbo2x`, and `SkipInstant`.

#![forbid(unsafe_code)]

use ef_hsrmd_stage_compiler::{
    CANONICAL_OMNIVOICE_TAGS, FRAME_NARRATOR_VOICE_ID, HsrmdCompileOptions, HsrmdCompilerError,
    MAX_DIALOGUE_LINE_BYTES, MAX_MAIN_BOOK_ACTS, NOVELLA_EXACT_ACTS, OmniVoiceTag,
    OmniVoiceTagKind, STAGE_PERFORMANCE_TAGS, StageCueBoundsError, StageCueCursor,
    StageGranularity, classify_volume_book_ordinal, compile_hsrmd_to_stage,
    contains_restricted_alias, infer_world_album, is_early_spoiler_firewalled_volume, parse_hsrmd,
    showcase_hsrmd_script, validate_act_count_pure, validate_cue_order_step_pure,
    validate_dialogue_line,
};
use ef_stage3d_core::DistributionProfile;
use ef_stage3d_theater_player::{PlaybackSpeedMode, WorldAlbum};

const EXPECTED_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

fn restricted_alias() -> String {
    ["Ni", "hi", "lux"].concat()
}

#[test]
fn early_volumes_block_obfuscated_alias_in_prose_frontmatter_and_captions() {
    for vol in [
        "book-01", "book-02", "book-03", "book-04b", "n1-1", "n4-1", "nc1",
    ] {
        assert_eq!(
            is_early_spoiler_firewalled_volume(vol),
            Ok(true),
            "expected firewall active for {vol}"
        );
    }
    for late_vol in ["book-05a", "book-05b"] {
        assert_eq!(
            is_early_spoiler_firewalled_volume(late_vol),
            Ok(false),
            "expected firewall inactive for {late_vol}"
        );
    }
    assert!(matches!(
        classify_volume_book_ordinal("unknown-vol-99"),
        Err(HsrmdCompilerError::UnknownVolume { .. })
    ));

    let alias = restricted_alias();
    let zw_split = ["Ni", "\u{200B}", "hi", "\u{200B}", "lux"].concat();
    let leet = ["N1", "h!", "lux"].concat();
    let cyrillic = ["N", "\u{0456}", "h", "\u{0456}", "lux"].concat();
    let stretched = ["Nii", "hhii", "luux"].concat();
    let rtl_reversed: String = std::iter::once('\u{202E}')
        .chain(alias.chars().rev())
        .collect();

    for variant in [
        &alias,
        &zw_split,
        &leet,
        &cyrillic,
        &stretched,
        &rtl_reversed,
    ] {
        assert!(
            contains_restricted_alias(variant, &[]),
            "expected restricted alias detection for variant"
        );
    }

    let opts = HsrmdCompileOptions::default();

    // Leak in frontmatter epigraph fails closed.
    let epigraph_leak = format!(
        "---\nvolume_id: book-01\nact_number: 1\ntitle: Clean\nepigraph: \"{alias}\"\n---\nA quiet hall.\n"
    );
    assert!(matches!(
        compile_hsrmd_to_stage(&epigraph_leak, &opts),
        Err(HsrmdCompilerError::SpoilerFirewallViolation { .. })
    ));

    // Leak in dramatis_personae_note fails closed.
    let dp_leak = format!(
        "---\nvolume_id: book-03\nact_number: 2\ntitle: Clean\ndramatis_personae_note: \"See {zw_split}\"\n---\nA quiet hall.\n"
    );
    assert!(matches!(
        compile_hsrmd_to_stage(&dp_leak, &opts),
        Err(HsrmdCompilerError::SpoilerFirewallViolation { .. })
    ));

    // Leak in standalone @caption fails closed.
    let caption_leak = format!(
        "---\nvolume_id: book-04b\nact_number: 5\ntitle: Clean\n---\n<!-- @caption: {leet} enters -->\nSilence.\n"
    );
    assert!(matches!(
        compile_hsrmd_to_stage(&caption_leak, &opts),
        Err(HsrmdCompilerError::SpoilerFirewallViolation { .. })
    ));

    // Leak in @boss_phase detail fails closed.
    let boss_leak = format!(
        "---\nvolume_id: n2-1\nact_number: 1\ntitle: Clean\n---\n<!-- @boss_phase: phase=2 detail=\"{stretched}\" -->\nSteel rings out.\n"
    );
    assert!(matches!(
        compile_hsrmd_to_stage(&boss_leak, &opts),
        Err(HsrmdCompilerError::SpoilerFirewallViolation { .. })
    ));

    // Book 5A permits late-v4.x reveal cleanly.
    let book5_reveal = format!(
        "---\nvolume_id: book-05a\nact_number: 1\ntitle: Reveal\n---\nThe mask slips: {alias}.\n"
    );
    let compiled = compile_hsrmd_to_stage(&book5_reveal, &opts).expect("book-05a allows reveal");
    assert!(!compiled.spoiler_report.firewall_active);
    assert!(compiled.spoiler_report.passed);
}

#[test]
fn canonical_omnivoice_and_stage_tags_parse_and_strip_cleanly() {
    assert_eq!(CANONICAL_OMNIVOICE_TAGS.len(), 13);
    assert_eq!(STAGE_PERFORMANCE_TAGS.len(), 7);

    for slug in CANONICAL_OMNIVOICE_TAGS {
        let upper = format!("[{}]", slug.to_ascii_uppercase().replace('-', "_"));
        let parsed = OmniVoiceTag::parse(&upper).expect("canonical tag parses");
        assert_eq!(parsed.slug, slug);
        assert_eq!(parsed.token, format!("[{slug}]"));
        assert_eq!(parsed.kind, OmniVoiceTagKind::CanonicalOmniVoice);
    }
    for slug in STAGE_PERFORMANCE_TAGS {
        let parsed = OmniVoiceTag::parse(&format!("[{slug}]")).expect("stage tag parses");
        assert_eq!(parsed.slug, slug);
        assert_eq!(parsed.kind, OmniVoiceTagKind::StagePerformance);
    }
    assert!(OmniVoiceTag::parse("[not-a-real-tag]").is_none());

    let script = "\
---
volume_id: book-01
act_number: 1
title: Tag Strip Test
---
<!-- @nv: [sigh] -->
<!-- @dir: speaker=stelle mood=neutral pace=normal intensity=0 -->
[laughter] Well, that worked. [pause]
";
    let doc = parse_hsrmd(script).expect("tag script parses");
    let turn = &doc.turns[0];
    assert_eq!(turn.clean_text, "Well, that worked.");
    assert!(turn.omnivoice_text.contains("[laughter]"));
    assert!(turn.omnivoice_text.contains("[pause]"));
    assert!(turn.nv_tags.iter().any(|t| t.slug == "sigh"));
    assert!(turn.nv_tags.iter().any(|t| t.slug == "laughter"));
    assert!(turn.nv_tags.iter().any(|t| t.slug == "pause"));

    let bad_nv = "\
---
volume_id: book-01
act_number: 1
title: Bad NV
---
<!-- @nv: [made-up-tag] -->
Hello.
";
    assert!(matches!(
        parse_hsrmd(bad_nv),
        Err(HsrmdCompilerError::InvalidOmniVoiceTag { .. })
    ));
}

#[test]
fn act_granularity_cue_monotonicity_and_dialogue_line_utf8_bounds() {
    assert_eq!(
        validate_act_count_pure(0, StageGranularity::MainBook).ok(),
        None
    );
    assert_eq!(
        validate_act_count_pure(MAX_MAIN_BOOK_ACTS + 1, StageGranularity::MainBook).ok(),
        None
    );
    for act in 1..=MAX_MAIN_BOOK_ACTS {
        assert_eq!(
            validate_act_count_pure(act, StageGranularity::MainBook),
            Ok(act)
        );
    }
    assert_eq!(
        validate_act_count_pure(NOVELLA_EXACT_ACTS, StageGranularity::Novella),
        Ok(NOVELLA_EXACT_ACTS)
    );
    assert!(matches!(
        validate_act_count_pure(0, StageGranularity::Novella),
        Err(StageCueBoundsError::InvalidActCount { .. })
    ));
    assert!(matches!(
        validate_act_count_pure(2, StageGranularity::Novella),
        Err(StageCueBoundsError::InvalidActCount { .. })
    ));

    let a1_s0_l9 = StageCueCursor {
        act: 1,
        scene: 0,
        line: 9,
    };
    let a1_s1_l0 = StageCueCursor {
        act: 1,
        scene: 1,
        line: 0,
    };
    let a2_s0_l0 = StageCueCursor {
        act: 2,
        scene: 0,
        line: 0,
    };
    assert_eq!(
        validate_cue_order_step_pure(a1_s0_l9, a1_s1_l0, StageGranularity::MainBook),
        Ok(a1_s1_l0)
    );
    assert_eq!(
        validate_cue_order_step_pure(a1_s1_l0, a2_s0_l0, StageGranularity::MainBook),
        Ok(a2_s0_l0)
    );
    assert!(matches!(
        validate_cue_order_step_pure(a1_s1_l0, a2_s0_l0, StageGranularity::Novella),
        Err(StageCueBoundsError::InvalidActCount { .. })
    ));

    // Exact MAX_DIALOGUE_LINE_BYTES passes; +1 byte (and oversized UTF-8) fails closed.
    let exact = "x".repeat(MAX_DIALOGUE_LINE_BYTES);
    assert_eq!(
        validate_dialogue_line(&exact, MAX_DIALOGUE_LINE_BYTES),
        Ok(MAX_DIALOGUE_LINE_BYTES)
    );
    let over = "\u{00e9}".repeat((MAX_DIALOGUE_LINE_BYTES / 2) + 1);
    assert!(matches!(
        validate_dialogue_line(&over, MAX_DIALOGUE_LINE_BYTES),
        Err(StageCueBoundsError::DialogueLineTooLong { .. })
    ));
}

#[test]
fn speed_modes_world_albums_and_commercial_narrator_lock_are_deterministic() {
    assert_eq!(FRAME_NARRATOR_VOICE_ID, EXPECTED_NARRATOR_UUID);
    assert_eq!(infer_world_album("book-01", None), WorldAlbum::Hss);
    assert_eq!(infer_world_album("book-02", None), WorldAlbum::Jvi);
    assert_eq!(infer_world_album("book-03", None), WorldAlbum::Xlu);
    assert_eq!(infer_world_album("book-04b", None), WorldAlbum::Pnc);
    assert_eq!(infer_world_album("book-05b", None), WorldAlbum::Amp);
    assert_eq!(infer_world_album("nc1", None), WorldAlbum::Hss);

    let script = showcase_hsrmd_script();
    let normal = compile_hsrmd_to_stage(
        script,
        &HsrmdCompileOptions {
            speed_mode: PlaybackSpeedMode::Normal1x,
            distribution_profile: DistributionProfile::Commercial,
            ..HsrmdCompileOptions::default()
        },
    )
    .expect("normal commercial compile");
    let normal_repeat = compile_hsrmd_to_stage(
        script,
        &HsrmdCompileOptions {
            speed_mode: PlaybackSpeedMode::Normal1x,
            distribution_profile: DistributionProfile::Commercial,
            ..HsrmdCompileOptions::default()
        },
    )
    .expect("normal commercial repeat");
    let turbo = compile_hsrmd_to_stage(
        script,
        &HsrmdCompileOptions {
            speed_mode: PlaybackSpeedMode::Turbo2x,
            distribution_profile: DistributionProfile::Commercial,
            ..HsrmdCompileOptions::default()
        },
    )
    .expect("turbo commercial compile");
    let skip = compile_hsrmd_to_stage(
        script,
        &HsrmdCompileOptions {
            speed_mode: PlaybackSpeedMode::SkipInstant,
            distribution_profile: DistributionProfile::Commercial,
            ..HsrmdCompileOptions::default()
        },
    )
    .expect("skip commercial compile");

    assert_eq!(normal.digest, normal_repeat.digest);
    assert_eq!(normal.narrator_voice_id, EXPECTED_NARRATOR_UUID);
    assert_eq!(normal.stage3d_act.narrator_persona, "aeon_aha");
    assert!(!contains_restricted_alias(
        &normal.stage3d_act.narrator_persona,
        &[]
    ));
    assert_eq!(skip.total_duration_ms, 0);
    assert_eq!(skip.blocking_duration_ms, 0);
    assert!(turbo.total_duration_ms <= normal.total_duration_ms);
    assert_ne!(normal.digest, turbo.digest);
    assert_ne!(normal.digest, skip.digest);
}
