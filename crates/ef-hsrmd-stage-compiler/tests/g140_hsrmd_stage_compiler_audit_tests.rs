#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;

use ef_hsrmd_stage_compiler::{
    FRAME_NARRATOR_VOICE_ID, HsrmdCompileOptions, HsrmdCompilerError,
    audit_compiled_act_spoiler_firewall, compile_hsrmd_to_stage, contains_restricted_alias,
    parse_hsrmd,
};
use ef_stage3d_core::DistributionProfile;
use ef_stage3d_theater_player::{PlaybackSpeedMode, WorldAlbum};

fn restricted_alias() -> String {
    let masked: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
    masked.iter().map(|b| char::from(b ^ 0x5A)).collect()
}

fn minimal_script(volume_id: &str, body: &str) -> String {
    format!(
        "---\nvolume_id: \"{volume_id}\"\nchapter_id: \"CH-AUDIT\"\nact_number: 1\nact_title: \"Audit Act\"\npov: \"stelle\"\n---\n\n{body}\n"
    )
}

#[test]
fn spoiler_firewall_blocks_obfuscated_and_bidi_reversed_aliases() {
    let alias = restricted_alias();
    let reversed: String = alias.chars().rev().collect();
    let split_dots = alias
        .chars()
        .map(|c| c.to_string())
        .collect::<Vec<_>>()
        .join(".");
    let zero_width = format!(
        "{}\u{200B}{}\u{FEFF}{}",
        &alias[..2],
        &alias[2..5],
        &alias[5..]
    );
    let combining = format!("{}\u{0301}{}", &alias[..3], &alias[3..]);
    let fullwidth: String = alias
        .chars()
        .map(|c| char::from_u32(c as u32 + 0xFEE0).unwrap_or(c))
        .collect();
    let leetspeak = alias.replace('i', "1");
    let stretched = format!("n{}x", alias[1..6].replace('i', "ii"));
    let cyrillic_homoglyph = alias
        .replace('i', "\u{0456}")
        .replace('u', "\u{0438}")
        .replace('x', "\u{0445}");
    let greek_homoglyph = alias.replace('i', "\u{03B9}").replace('x', "\u{03C7}");
    let rle_rev = format!("\u{202B}{reversed}\u{202C}");
    let rlo_rev = format!("\u{202E}{reversed}\u{202C}");
    let rli_rev = format!("\u{2067}{reversed}\u{2069}");

    let variants = [
        ("exact", alias.clone()),
        ("split_dots", split_dots),
        ("zero_width", zero_width),
        ("combining", combining),
        ("fullwidth", fullwidth),
        ("leetspeak", leetspeak),
        ("stretched", stretched),
        ("cyrillic_homoglyph", cyrillic_homoglyph),
        ("greek_homoglyph", greek_homoglyph),
        ("rle_reversed", rle_rev),
        ("rlo_reversed", rlo_rev),
        ("rli_reversed", rli_rev),
    ];

    for (label, sample) in &variants {
        assert!(
            contains_restricted_alias(sample, &[]),
            "expected obfuscation `{label}` to be blocked"
        );
        let script = minimal_script("book-01", &format!("A rumor spoke of {sample}."));
        let err = compile_hsrmd_to_stage(&script, &HsrmdCompileOptions::default())
            .expect_err("early volume must reject obfuscated alias");
        assert!(
            matches!(err, HsrmdCompilerError::SpoilerFirewallViolation { .. }),
            "expected SpoilerFirewallViolation for `{label}`, got {err:?}"
        );
    }

    assert!(!contains_restricted_alias(
        "The Astral Express glides past Jarilo-VI.",
        &[]
    ));

    let late_script = minimal_script("book-05a", &format!("The archive named {alias}."));
    assert!(compile_hsrmd_to_stage(&late_script, &HsrmdCompileOptions::default()).is_ok());
}

#[test]
fn spoiler_firewall_scans_metadata_tracks_speakers_and_compiled_beats() {
    let alias = restricted_alias();

    let chapter_id_leak = format!(
        "---\nvolume_id: \"book-02\"\nchapter_id: \"CH-{alias}\"\nact_number: 1\nact_title: \"Gate\"\npov: \"stelle\"\n---\n\nSnow falls.\n"
    );
    assert!(matches!(
        compile_hsrmd_to_stage(&chapter_id_leak, &HsrmdCompileOptions::default()),
        Err(HsrmdCompilerError::SpoilerFirewallViolation { .. })
    ));

    let location_leak = format!(
        "---\nvolume_id: \"book-02\"\nchapter_id: \"CH-01\"\nact_number: 1\nact_title: \"Gate\"\npov: \"stelle\"\nlocation: \"hall_{alias}\"\n---\n\nSnow falls.\n"
    );
    assert!(matches!(
        compile_hsrmd_to_stage(&location_leak, &HsrmdCompileOptions::default()),
        Err(HsrmdCompilerError::SpoilerFirewallViolation { .. })
    ));

    let speaker_leak = minimal_script(
        "book-03",
        &format!("<!-- @dir: speaker={alias} mood=neutral -->\nQuiet line."),
    );
    assert!(matches!(
        compile_hsrmd_to_stage(&speaker_leak, &HsrmdCompileOptions::default()),
        Err(HsrmdCompilerError::SpoilerFirewallViolation { .. })
    ));

    let track_leak = minimal_script(
        "book-04b",
        &format!(
            "<!-- @sfx: id=sfx_{alias}_boom -->\n<!-- @boss_phase: phase=2 track=ost.{alias}.theme -->\nAlarm sounds."
        ),
    );
    assert!(matches!(
        compile_hsrmd_to_stage(&track_leak, &HsrmdCompileOptions::default()),
        Err(HsrmdCompilerError::SpoilerFirewallViolation { .. })
    ));

    let clean = minimal_script("book-01", "Clean opening beat.");
    let mut compiled =
        compile_hsrmd_to_stage(&clean, &HsrmdCompileOptions::default()).expect("clean compile");
    compiled.stage3d_act.beats[0].omnivoice_performance_text = Some(format!("[sigh] {alias}"));
    assert!(matches!(
        audit_compiled_act_spoiler_firewall(&compiled.stage3d_act, &[]),
        Err(HsrmdCompilerError::SpoilerFirewallViolation { .. })
    ));
}

#[test]
fn parser_rejects_overflowing_scene_id_and_non_finite_stereo_pan() {
    let overflow_scene = minimal_script(
        "book-01",
        "<!-- @scene: id=99999999999999999999 title=\"Overflow\" -->\nLine.",
    );
    assert!(matches!(
        parse_hsrmd(&overflow_scene),
        Err(HsrmdCompilerError::InvalidDirective { .. })
    ));

    for bad_pan in ["NaN", "inf", "-inf", "1.5", "-1.1"] {
        let script = minimal_script(
            "book-01",
            &format!("<!-- @dir: speaker=stelle stereo_pan={bad_pan} -->\nLine."),
        );
        assert!(
            matches!(
                parse_hsrmd(&script),
                Err(HsrmdCompilerError::InvalidStereoPan { .. })
            ),
            "expected InvalidStereoPan for stereo_pan={bad_pan}"
        );
    }
}

#[test]
fn commercial_narrator_uuid_and_zero_ms_skip_invariant_hold() {
    assert_eq!(
        FRAME_NARRATOR_VOICE_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    let script = minimal_script(
        "book-01",
        "<!-- @dir: speaker=stelle mood=neutral pace=normal intensity=0 -->\nChecking the rail.",
    );
    let compiled = compile_hsrmd_to_stage(
        &script,
        &HsrmdCompileOptions {
            speed_mode: PlaybackSpeedMode::SkipInstant,
            distribution_profile: DistributionProfile::Commercial,
            max_unlocked_book: 1,
            world_album: Some(WorldAlbum::Hss),
            extra_forbidden_hashes: Vec::new(),
        },
    )
    .expect("skip+commercial compile");
    assert_eq!(compiled.narrator_voice_id, FRAME_NARRATOR_VOICE_ID);
    assert_eq!(compiled.total_duration_ms, 0);
    assert_eq!(compiled.blocking_duration_ms, 0);
    assert!(compiled.theater_timeline.commercial_gate_report.passed);
}

#[test]
fn compiler_source_files_are_strictly_pure_ascii() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let entries = fs::read_dir(&src_dir).expect("read src dir");
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let content = fs::read_to_string(&path).expect("read rs source");
            assert!(
                content.is_ascii(),
                "non-ASCII byte detected in {}",
                path.display()
            );
        }
    }
}
