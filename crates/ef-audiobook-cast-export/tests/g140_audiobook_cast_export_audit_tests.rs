#![forbid(unsafe_code)]

use ef_audio_playback_bridge::{CastManifestEntry, HsrAudioManifestBundle};
use ef_audiobook_cast_export::{
    AudiobookExportError, CANONICAL_NARRATOR_NAME, CANONICAL_NARRATOR_UUID, DistributionProfile,
    ExportPronunciationLexicon, export_studio_snapshot, validate_narrator_lock,
};

#[test]
fn narrator_lock_rejects_duplicate_narrator_entries() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let mut cast: Vec<CastManifestEntry> = bundle.cast.values().cloned().collect();
    validate_narrator_lock(&cast).expect("valid canonical narrator");

    cast.push(CastManifestEntry {
        id: "narrator".to_owned(),
        canonical_name: "Rogue Narrator".to_owned(),
        voice_id: "deadbeef-0000-0000-0000-000000000099".to_owned(),
        voice_type: "cloned".to_owned(),
        non_commercial_only: true,
        design_prompt: String::new(),
        fallback_voice_id: CANONICAL_NARRATOR_UUID.to_owned(),
        fallback_voice_name: CANONICAL_NARRATOR_NAME.to_owned(),
        style: "rogue".to_owned(),
        avatar_path: None,
    });
    assert!(matches!(
        validate_narrator_lock(&cast),
        Err(AudiobookExportError::InvalidManifest { .. })
    ));
}

#[test]
fn snapshot_validate_blocks_cue_voice_leak_traversal_and_non_finite_fields() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let base = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("baseline commercial snapshot");
    base.validate().expect("baseline validates");

    let mut bad_path = base.clone();
    bad_path.cast_manifest[0].offline_asset_path = Some("../../secret.voicebox.zip".to_owned());
    bad_path.manifest_sha256 = bad_path.compute_payload_sha256().expect("hash");
    assert!(matches!(
        bad_path.validate(),
        Err(AudiobookExportError::InvalidManifest { .. })
    ));

    let mut bad_cue_voice = base.clone();
    bad_cue_voice.chapter_cues[0].resolved_voice_id =
        "deadbeef-0000-0000-0000-000000000001".to_owned();
    bad_cue_voice.manifest_sha256 = bad_cue_voice.compute_payload_sha256().expect("hash");
    assert!(matches!(
        bad_cue_voice.validate(),
        Err(AudiobookExportError::InvalidCue { .. })
    ));

    let mut bad_pan = base.clone();
    bad_pan.chapter_cues[0].stereo_pan = 2.5;
    bad_pan.manifest_sha256 = bad_pan.compute_payload_sha256().expect("hash");
    assert!(matches!(
        bad_pan.validate(),
        Err(AudiobookExportError::InvalidCue { .. })
    ));

    let mut bad_stem = base;
    bad_stem.stem_track_cues[0].duck_db = 3.0;
    bad_stem.manifest_sha256 = bad_stem.compute_payload_sha256().expect("hash");
    assert!(matches!(
        bad_stem.validate(),
        Err(AudiobookExportError::InvalidCue { .. })
    ));
}

#[test]
fn canonical_narrator_and_lexicon_preserve_exact_unicode_values() {
    assert_eq!(
        CANONICAL_NARRATOR_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert_eq!(CANONICAL_NARRATOR_NAME, "Aha \u{00b7} Calibre narrator");
    let lex = ExportPronunciationLexicon::canonical();
    let aeon = lex.get("Aeon").expect("Aeon entry present");
    assert_eq!(aeon.ipa, "/\u{02c8}i\u{02d0}.\u{0252}n/");
}
