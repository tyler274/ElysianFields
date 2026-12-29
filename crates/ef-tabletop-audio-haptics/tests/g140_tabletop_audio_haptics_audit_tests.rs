#![forbid(unsafe_code)]

use ef_tabletop_audio_haptics::{
    AudioHapticsError, MAX_DIRECTOR_JSON_BYTES, TabletopAudioEvent, TabletopAudioHapticsDirector,
};

#[test]
fn director_from_json_rejects_oversized_and_inconsistent_voice_caps() {
    let oversized = " ".repeat(MAX_DIRECTOR_JSON_BYTES + 1);
    let err = TabletopAudioHapticsDirector::from_json(&oversized)
        .expect_err("oversized director JSON must fail closed");
    assert!(matches!(err, AudioHapticsError::Serialization(_)));

    let mut director = TabletopAudioHapticsDirector::default();
    let _ = director
        .trigger(0, &TabletopAudioEvent::TurnStartChime)
        .expect("trigger ok");
    let json = director.to_json().expect("serialize ok");

    // Round-trip of valid state succeeds.
    let reloaded = TabletopAudioHapticsDirector::from_json(&json).expect("reload ok");
    assert_eq!(reloaded.digest_fnv1a64(), director.digest_fnv1a64());

    // Tampering governor.max_simultaneous_voices out of sync with config fails closed.
    let mut val: serde_json::Value = serde_json::from_str(&json).expect("parse json");
    val["governor"]["max_simultaneous_voices"] = serde_json::json!(999);
    let mismatched = serde_json::to_string(&val).expect("re-serialize");
    assert!(matches!(
        TabletopAudioHapticsDirector::from_json(&mismatched),
        Err(AudioHapticsError::Serialization(_))
    ));
}
