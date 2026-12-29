#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;

use ef_audio_director::{
    AudioBus, CANONICAL_NARRATOR_FALLBACK_ID, CombatMusicDirector, MAX_ACTIVE_CUES, MixerState,
    audio_cue_contains_spoiler, db_to_linear,
};

fn restricted_alias() -> String {
    let masked: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
    masked.iter().map(|b| char::from(b ^ 0x5A)).collect()
}

#[test]
fn audio_cue_spoiler_gate_blocks_rle_rlo_and_rli_reversed_tokens() {
    let alias = restricted_alias();
    let rev: String = alias.chars().rev().collect();
    for ctrl in ['\u{202B}', '\u{202E}', '\u{2067}'] {
        let sample = format!("{ctrl}{rev}\u{202C}");
        assert!(
            audio_cue_contains_spoiler(&sample, 0),
            "expected book 0 to block bidi control U+{:04X}",
            ctrl as u32
        );
        assert!(
            !audio_cue_contains_spoiler(&sample, 5),
            "expected book 5A+ to allow post-reveal token"
        );
    }
    assert!(!audio_cue_contains_spoiler("ost.jvi.combat_escalation", 0));
}

#[test]
fn mixer_caps_active_cues_and_sanitizes_db_to_linear() {
    let mut mixer = MixerState::new();
    for i in 0..(MAX_ACTIVE_CUES + 40) {
        mixer.trigger_cue(AudioBus::SfxCombat, format!("cue_{i}"), 500);
    }
    assert_eq!(mixer.total_active_cues(), MAX_ACTIVE_CUES);
    assert_eq!(mixer.active_cues()[0].cue_id, "cue_40");

    assert_eq!(db_to_linear(f32::NAN), 0.0);
    assert_eq!(db_to_linear(f32::NEG_INFINITY), 0.0);
    assert_eq!(db_to_linear(f32::INFINITY), 0.0);
    assert_eq!(db_to_linear(10_000.0), 0.0);
    assert!((db_to_linear(0.0) - 1.0).abs() < 1e-6);
    assert!((db_to_linear(-6.0) - 0.501_187_2).abs() < 1e-4);
}

#[test]
fn deserialized_music_director_with_zero_meter_never_panics() {
    let raw = r#"{
        "active_state": "duel_calm",
        "world_album": "hss",
        "bpm": 120,
        "beats_per_bar": 0,
        "total_millibeats": 2500,
        "phase_remainder": 0,
        "elapsed_ms": 1250,
        "transition_count": 0
    }"#;
    let director: CombatMusicDirector = serde_json::from_str(raw).expect("deserialize director");
    assert_eq!(director.bar_index(), 2);
    assert_eq!(director.bar_phase_millibeats(), 500);
    assert_eq!(director.beats_until_next_bar(), 1);
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
}

#[test]
fn audio_director_source_files_are_strictly_pure_ascii() {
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
