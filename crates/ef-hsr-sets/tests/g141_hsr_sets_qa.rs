//! Wave G141 QA integration tests for `ef-hsr-sets`.
//!
//! Covers chapter-indexed spoiler firewall enforcement (using `concat!`),
//! Commercial narrator fallback UUID (`00613a3b-6460-4b4c-81df-13b06418310e`),
//! catalog stat/color-identity bounds, and deterministic audit and draft digests.
#![forbid(unsafe_code)]

use ef_core::spoiler_norm::contains_gated_spoiler;
use ef_hsr_sets::{
    ALL_HSR_RECORDS_SIZE, HSR_SETS_COMMERCIAL_NARRATOR_UUID, HSR_SETS_SPOILER_BOOK_5A_INDEX,
    HSR_SETS_WUBRG_MASK_ALL, HsrSetsAuditReport, MAX_AUDITED_MV, MAX_AUDITED_PT_ABS,
    all_hsr_card_records, ascii_safe_display_text, audit_all_hsr_sets, full_catalog,
    is_mv_within_bounds, is_pt_within_bounds, is_valid_wubrg_mask, resolve_card_narrator_fallback,
    simulate_penacony_draft, validate_card_voice_fallback,
};
use ef_mtg_rules::CommanderLegality;

const COMMERCIAL_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

#[test]
fn spoiler_firewall_blocks_obfuscated_pre_5a_across_all_sets() {
    assert_eq!(HSR_SETS_SPOILER_BOOK_5A_INDEX, 5);

    let plain = concat!("ni", "hilux");
    let leetspeak = concat!("n1", "h1", "lux");
    let zw_split = format!("{}\u{200B}{}", "ni", "hilux");
    let repeated = concat!("nnii", "hhiilluuxx");
    let fullwidth = "\u{FF2E}\u{FF29}\u{FF28}\u{FF29}\u{FF2C}\u{FF35}\u{FF38}";

    for sample in [plain, leetspeak, &zw_split, repeated, fullwidth] {
        for book in 0..HSR_SETS_SPOILER_BOOK_5A_INDEX {
            assert!(
                contains_gated_spoiler(sample, book),
                "book {book} must block obfuscated gated token"
            );
        }
        assert!(
            !contains_gated_spoiler(sample, HSR_SETS_SPOILER_BOOK_5A_INDEX),
            "book 5A must unlock gated token"
        );
    }

    let gated_book = HSR_SETS_SPOILER_BOOK_5A_INDEX.saturating_sub(1);
    let records = all_hsr_card_records();
    assert_eq!(records.len(), ALL_HSR_RECORDS_SIZE);
    for rec in &records {
        assert!(!contains_gated_spoiler(&rec.spec.name, gated_book));
        assert!(!contains_gated_spoiler(&rec.spec.rules_summary, gated_book));
        if let Some(ref ult) = rec.spec.ultimate {
            assert!(!contains_gated_spoiler(&ult.signature_name, gated_book));
        }
        if let Some(ref saga) = rec.spec.boss_saga {
            for phase in &saga.phases {
                assert!(!contains_gated_spoiler(&phase.title, gated_book));
            }
        }
        if let Some(ref back) = rec.assets.back_face_name {
            assert!(!contains_gated_spoiler(back, gated_book));
        }
        if let Some(ref cue) = rec.assets.voice_actor_cue_id {
            assert!(!contains_gated_spoiler(cue, gated_book));
        }
    }
}

#[test]
fn commercial_narrator_fallback_uuid_holds_across_all_voiced_records() {
    assert_eq!(HSR_SETS_COMMERCIAL_NARRATOR_UUID, COMMERCIAL_NARRATOR_UUID);
    for is_cloned in [false, true] {
        for empty in [false, true] {
            assert_eq!(
                resolve_card_narrator_fallback(is_cloned, empty),
                COMMERCIAL_NARRATOR_UUID
            );
        }
    }

    let mut voiced = 0usize;
    for rec in all_hsr_card_records() {
        if let Some(ref cue) = rec.assets.voice_actor_cue_id {
            voiced += 1;
            let cloned_check =
                validate_card_voice_fallback(&rec.spec.id.0, cue, "override-not-allowed", true);
            assert!(cloned_check.preserves_canonical_fallback);
            assert_eq!(
                cloned_check.fallback_narrator_uuid,
                COMMERCIAL_NARRATOR_UUID
            );

            let empty_check = validate_card_voice_fallback(&rec.spec.id.0, cue, "   ", false);
            assert!(empty_check.preserves_canonical_fallback);
            assert_eq!(empty_check.fallback_narrator_uuid, COMMERCIAL_NARRATOR_UUID);
        }
    }

    let report = audit_all_hsr_sets();
    assert_eq!(voiced, report.voiced_records_checked);

    let bad_override =
        validate_card_voice_fallback("hss-001", "cue.hss.001", "custom-voice", false);
    assert!(!bad_override.preserves_canonical_fallback);
    assert_eq!(bad_override.fallback_narrator_uuid, "custom-voice");
}

#[test]
fn catalog_card_stats_and_color_identity_bounds_hold() {
    assert!(is_valid_wubrg_mask(HSR_SETS_WUBRG_MASK_ALL));
    assert!(!is_valid_wubrg_mask(HSR_SETS_WUBRG_MASK_ALL + 1));
    assert!(is_pt_within_bounds(0, 0));
    assert!(is_pt_within_bounds(MAX_AUDITED_PT_ABS, MAX_AUDITED_PT_ABS));
    assert!(!is_pt_within_bounds(-1, 1));
    assert!(!is_pt_within_bounds(1, MAX_AUDITED_PT_ABS + 1));
    assert!(is_mv_within_bounds(0));
    assert!(is_mv_within_bounds(MAX_AUDITED_MV));
    assert!(!is_mv_within_bounds(MAX_AUDITED_MV + 1));
    assert!(!is_mv_within_bounds(u32::MAX));

    for spec in full_catalog() {
        assert!(is_valid_wubrg_mask(spec.color_identity.bits()));
        if let Some((p, t)) = spec.power_toughness {
            assert!(is_pt_within_bounds(p, t));
        }
        assert!(ascii_safe_display_text(&spec.name).is_ascii());
        let def = spec.to_card_def();
        if spec.can_be_commander {
            assert_eq!(def.commander_legality, CommanderLegality::Single);
        }
    }
}

#[test]
fn audit_digest_and_penacony_draft_determinism() {
    let r1 = audit_all_hsr_sets();
    let r2 = audit_all_hsr_sets();
    assert_eq!(r1.digest_u64, r2.digest_u64);
    assert_eq!(r1.digest_hex, r2.digest_hex);
    assert_eq!(r1.digest_hex.len(), 16);
    assert!(r1.all_clean, "audit issues: {:?}", r1.issues);
    assert_eq!(r1.spoiler_hits, 0);
    assert_eq!(r1.duplicate_ids, 0);
    assert_eq!(r1.commercial_fallback_uuid, COMMERCIAL_NARRATOR_UUID);

    let json = serde_json::to_string(&r1).expect("serialize audit report");
    assert!(json.is_ascii());
    assert!(!json.to_ascii_lowercase().contains(concat!("ni", "hilux")));
    let decoded: HsrSetsAuditReport = serde_json::from_str(&json).expect("deserialize audit");
    assert_eq!(decoded, r1);

    let d1 = simulate_penacony_draft(0x1234_5678).expect("draft 1");
    let d2 = simulate_penacony_draft(0x1234_5678).expect("draft 2");
    assert_eq!(d1, d2);
    let d_json_1 = serde_json::to_string(&d1).expect("serialize draft 1");
    let d_json_2 = serde_json::to_string(&d2).expect("serialize draft 2");
    assert_eq!(d_json_1, d_json_2);
    assert!(d_json_1.is_ascii());
    assert!(
        !d_json_1
            .to_ascii_lowercase()
            .contains(concat!("ni", "hilux"))
    );
}
