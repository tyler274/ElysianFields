#![forbid(unsafe_code)]
//! Regression tests from the G140 audit of `ef-stem-mixer-hud`.

use ef_stem_mixer_hud::{
    DuckEngineState, FULL_PERMILLE, GAIN_MIN_CDB, MAX_MIXER_JSON_BYTES, StemChannel,
    StemMixerError, StemMixerHud, VoiceStemBinding,
};

#[test]
fn from_json_rejects_oversized_payload_and_bad_start_permille_and_mismatched_keys() {
    let oversized = " ".repeat(MAX_MIXER_JSON_BYTES + 1);
    assert!(matches!(
        StemMixerHud::from_json(&oversized),
        Err(StemMixerError::InvalidState { .. })
    ));

    let mut mixer = StemMixerHud::new();
    mixer
        .register_voice_binding(VoiceStemBinding::native(
            "voice.safe",
            StemChannel::Voice,
            "Safe",
            "voice-id-safe",
        ))
        .expect("register binding");
    let valid_json = mixer.to_json().expect("serialize valid mixer");

    let mut bad_start: serde_json::Value = serde_json::from_str(&valid_json).expect("parse json");
    bad_start["duck"]["start_permille"] = serde_json::json!(1_500);
    let bad_start_json = serde_json::to_string(&bad_start).expect("encode bad start");
    assert!(matches!(
        StemMixerHud::from_json(&bad_start_json),
        Err(StemMixerError::InvalidState { .. })
    ));

    let mut bad_key: serde_json::Value = serde_json::from_str(&valid_json).expect("parse json");
    bad_key["voice_bindings"]["voice.safe"]["stem_id"] = serde_json::json!("voice.spoofed");
    let bad_key_json = serde_json::to_string(&bad_key).expect("encode bad key");
    assert!(matches!(
        StemMixerHud::from_json(&bad_key_json),
        Err(StemMixerError::InvalidState { .. })
    ));
}

#[test]
fn duck_engine_clamps_tampered_deserialized_permille_and_attenuation() {
    let raw = r#"{
        "enabled": true,
        "attenuation_cdb": -2147483648,
        "fade_ms": 100,
        "trigger": "VoiceActive",
        "depth_permille": 65535,
        "target_permille": 65535,
        "elapsed_ms": 50,
        "start_permille": 65535
    }"#;
    let mut duck: DuckEngineState = serde_json::from_str(raw).expect("deserialize tampered duck");
    assert_eq!(duck.offset_cdb_for(StemChannel::Music), GAIN_MIN_CDB);
    assert_eq!(duck.offset_cdb_for(StemChannel::Voice), 0);

    duck.depth_permille = 0;
    duck.advance_ms(25, false);
    assert!(duck.depth_permille <= FULL_PERMILLE);
}
