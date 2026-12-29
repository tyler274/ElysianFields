//! Integration tests for commercial fallback, design_prompt, and Book 1-4B spoiler audit.

use ef_voice_cast_bridge::{
    CAST_AUDIT_KANI_HARNESS_COUNT, CastAuditEntry, CastAuditError, CastRouteKind,
    DEFAULT_FALLBACK_NARRATOR_ID, DistributionProfile, audit_cast_batch,
    audit_cast_entry_commercial_and_spoiler,
};

fn base_entry() -> CastAuditEntry {
    CastAuditEntry {
        speaker_id: "stelle".to_owned(),
        voice_id: "wiki-clone-stelle-ogg".to_owned(),
        is_ogg_cloned: true,
        non_commercial_only: true,
        fallback_narrator_uuid: DEFAULT_FALLBACK_NARRATOR_ID.to_owned(),
        design_prompt: "grounded deadpan alto, calm dry cadence, studio clarity".to_owned(),
        subtitle_lines: vec!["The Stellaron hums softly.".to_owned()],
    }
}

#[test]
fn commercial_gate_enforces_canonical_narrator_fallback_and_design_prompt() {
    let entry = base_entry();
    let commercial =
        audit_cast_entry_commercial_and_spoiler(DistributionProfile::Commercial, 1, &entry)
            .expect("canonical narrator fallback passes Commercial gate");
    assert!(commercial.fallback_applied);
    assert_eq!(
        commercial.route_kind,
        CastRouteKind::CommercialNarratorFallback
    );
    assert_eq!(commercial.effective_voice_id, DEFAULT_FALLBACK_NARRATOR_ID);

    let repeat =
        audit_cast_entry_commercial_and_spoiler(DistributionProfile::Commercial, 1, &entry)
            .expect("deterministic repeat");
    assert_eq!(commercial.audit_digest_hex, repeat.audit_digest_hex);

    let mut wrong_fallback = entry.clone();
    wrong_fallback.fallback_narrator_uuid = "11111111-2222-3333-4444-555555555555".to_owned();
    assert_eq!(
        audit_cast_entry_commercial_and_spoiler(
            DistributionProfile::Commercial,
            1,
            &wrong_fallback
        ),
        Err(CastAuditError::CommercialFallbackRequired {
            speaker_id: "stelle".to_owned(),
        })
    );

    let non_comm =
        audit_cast_entry_commercial_and_spoiler(DistributionProfile::NonCommercial, 1, &entry)
            .expect("non-commercial allows cloned voice");
    assert!(!non_comm.fallback_applied);
    assert_eq!(non_comm.effective_voice_id, "wiki-clone-stelle-ogg");

    let mut empty_prompt = entry;
    empty_prompt.design_prompt = "   ".to_owned();
    assert!(matches!(
        audit_cast_entry_commercial_and_spoiler(DistributionProfile::Commercial, 1, &empty_prompt),
        Err(CastAuditError::InvalidDesignPrompt { .. })
    ));
    assert_eq!(CAST_AUDIT_KANI_HARNESS_COUNT, 2);
}

#[test]
fn book_1_to_4b_blocks_spoiler_while_book_5a_unlocks() {
    let mut entry = base_entry();
    let gated_alias = concat!("ni", "hilux");
    entry.subtitle_lines = vec![format!("A whisper of {gated_alias} echoes.")];

    assert_eq!(
        audit_cast_entry_commercial_and_spoiler(DistributionProfile::Commercial, 4, &entry),
        Err(CastAuditError::SpoilerLeakInSubtitle {
            speaker_id: "stelle".to_owned(),
            book_index: 4,
            line_index: 0,
        })
    );

    let unlocked = audit_cast_batch(DistributionProfile::Commercial, 5, &[entry])
        .expect("Book 5A unlocks late-book narrator name");
    assert_eq!(unlocked.len(), 1);
    assert_eq!(unlocked[0].subtitle_lines_checked, 1);
}
