//! G146.32 E2E QA suite for `ef-voice-cast-bridge`:
//! - Fail-closed Commercial voice gating with mandatory canonical narrator UUID
//! - Design-prompt ASCII bounds and Book 1-4B subtitle spoiler firewall

#![forbid(unsafe_code)]

use ef_stage3d_core::DistributionProfile;
use ef_voice_cast_bridge::commercial_fallback_and_spoiler_audit::{
    CastAuditEntry, audit_cast_entry_commercial_and_spoiler,
};
use ef_voice_cast_bridge::manifest::DEFAULT_FALLBACK_NARRATOR_ID;

#[test]
fn commercial_gate_enforces_canonical_narrator_fallback_and_spoiler_audit() {
    assert_eq!(
        DEFAULT_FALLBACK_NARRATOR_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let entry = CastAuditEntry {
        speaker_id: "stelle".to_owned(),
        voice_id: "wiki-ogg-stelle".to_owned(),
        is_ogg_cloned: true,
        non_commercial_only: true,
        fallback_narrator_uuid: DEFAULT_FALLBACK_NARRATOR_ID.to_owned(),
        design_prompt: "grounded deadpan alto voice with calm steady cadence".to_owned(),
        subtitle_lines: vec!["Check the trash can again.".to_owned()],
    };
    let ok = audit_cast_entry_commercial_and_spoiler(DistributionProfile::Commercial, 1, &entry)
        .expect("commercial fallback succeeds");
    assert!(ok.fallback_applied);
    assert_eq!(ok.effective_voice_id, DEFAULT_FALLBACK_NARRATOR_ID);

    let mut bad_uuid = entry.clone();
    bad_uuid.fallback_narrator_uuid = "11111111-1111-4111-8111-111111111111".to_owned();
    assert!(
        audit_cast_entry_commercial_and_spoiler(DistributionProfile::Commercial, 1, &bad_uuid)
            .is_err()
    );

    let mut bad_sub = entry;
    bad_sub.subtitle_lines = vec![format!("{}\u{200b}{}\u{202e}{}", "ni", "hi", "lux")];
    assert!(
        audit_cast_entry_commercial_and_spoiler(DistributionProfile::Commercial, 1, &bad_sub)
            .is_err()
    );
}
