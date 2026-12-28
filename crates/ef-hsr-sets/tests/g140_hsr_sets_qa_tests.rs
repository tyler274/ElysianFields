#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::collections::BTreeSet;

use ef_core::spoiler_norm::contains_gated_spoiler;
use ef_hsr_sets::{
    ALL_HSR_RECORDS_SIZE, AMPHOREUS_SET_SIZE, DraftConfig, HERTA_SPACE_STATION_SET_SIZE,
    HSR_SETS_COMMERCIAL_NARRATOR_UUID, HSR_SETS_SPOILER_BOOK_5A_INDEX, HSR_SETS_WUBRG_MASK_ALL,
    HsrSetsAuditReport, JARILO_VI_SET_SIZE, MAX_AUDITED_MV, MAX_AUDITED_PT_ABS,
    PENACONY_DRAFT_DECK_SIZE, PENACONY_DRAFT_LEFTOVER_CARDS, PENACONY_DRAFT_SEAT_COUNT,
    PENACONY_SET_SIZE, PENACONY_SET2_SIZE, PLANAR_EXPANSION_SIZE, PlanarSetId,
    XIANZHOU_LUOFU_SET_SIZE, all_hsr_card_records, all_planar_expansion_records, amphoreus_set,
    ascii_safe_display_text, audit_all_hsr_sets, full_catalog, herta_space_station_set,
    is_mv_within_bounds, is_pt_within_bounds, is_valid_wubrg_mask, jarilo_vi_set,
    penacony_full_set, penacony_set_stats, penacony_set2, planar_expansion_stats,
    records_for_planar_set, simulate_penacony_draft, simulate_penacony_draft_with_config,
    validate_card_voice_fallback, xianzhou_luofu_set,
};

fn gated_probe_token() -> String {
    String::from_utf8(vec![110, 105, 104, 105, 108, 117, 120]).expect("valid ascii")
}

#[test]
fn master_set_registry_sizes_uniqueness_and_planar_partition() {
    assert_eq!(
        herta_space_station_set().len(),
        HERTA_SPACE_STATION_SET_SIZE
    );
    assert_eq!(jarilo_vi_set().len(), JARILO_VI_SET_SIZE);
    assert_eq!(penacony_full_set().len(), PENACONY_SET_SIZE);
    assert_eq!(penacony_set2().len(), PENACONY_SET2_SIZE);
    assert_eq!(xianzhou_luofu_set().len(), XIANZHOU_LUOFU_SET_SIZE);
    assert_eq!(amphoreus_set().len(), AMPHOREUS_SET_SIZE);
    assert_eq!(all_planar_expansion_records().len(), PLANAR_EXPANSION_SIZE);
    assert_eq!(all_hsr_card_records().len(), ALL_HSR_RECORDS_SIZE);

    // Every PlanarSetId partitions all_hsr_card_records() with zero overlap.
    let mut union_ids = BTreeSet::new();
    let mut sum_counts = 0usize;
    for set_id in PlanarSetId::ALL {
        let records = records_for_planar_set(set_id);
        assert!(!records.is_empty());
        sum_counts += records.len();
        for rec in &records {
            assert!(
                union_ids.insert(rec.spec.id.0.clone()),
                "duplicate card id across PlanarSetId partitions: {}",
                rec.spec.id.0
            );
        }
    }
    assert_eq!(sum_counts, ALL_HSR_RECORDS_SIZE);
    assert_eq!(union_ids.len(), ALL_HSR_RECORDS_SIZE);

    // full_catalog() matches unique spec IDs from audit_all_hsr_sets().
    let catalog = full_catalog();
    let catalog_ids: BTreeSet<&str> = catalog.iter().map(|s| s.id.0.as_str()).collect();
    assert_eq!(catalog_ids.len(), catalog.len());
    let report = audit_all_hsr_sets();
    assert_eq!(report.unique_spec_ids, catalog.len());
}

#[test]
fn ascii_display_normalization_bounds_and_voice_fallback_guards() {
    assert!(matches!(
        ascii_safe_display_text("Plain ASCII Title"),
        Cow::Borrowed("Plain ASCII Title")
    ));
    let rich = "A\u{2014}B\u{2013}C \u{2018}x\u{2019} \u{201C}y\u{201D} \u{00B7} 2\u{00D7}3 \u{2192} \u{2190} \u{2026}\u{00A0}\u{2603}";
    let normalized = ascii_safe_display_text(rich);
    assert!(normalized.is_ascii());
    assert_eq!(normalized.as_ref(), "A-B-C 'x' \"y\" | 2x3 -> <- ... ?");

    // Extreme bound checks.
    assert!(is_valid_wubrg_mask(0));
    assert!(is_valid_wubrg_mask(HSR_SETS_WUBRG_MASK_ALL));
    assert!(!is_valid_wubrg_mask(HSR_SETS_WUBRG_MASK_ALL + 1));
    assert!(!is_valid_wubrg_mask(u8::MAX));

    assert!(is_pt_within_bounds(0, 0));
    assert!(is_pt_within_bounds(MAX_AUDITED_PT_ABS, MAX_AUDITED_PT_ABS));
    assert!(!is_pt_within_bounds(i32::MIN, 0));
    assert!(!is_pt_within_bounds(0, i32::MAX));
    assert!(is_mv_within_bounds(0));
    assert!(is_mv_within_bounds(MAX_AUDITED_MV));
    assert!(!is_mv_within_bounds(MAX_AUDITED_MV + 1));
    assert!(!is_mv_within_bounds(u32::MAX));

    // Voice fallback enforcement for blank, cloned, and overridden UUIDs.
    let blank = validate_card_voice_fallback("hsr.march", "cue.march.1", "   ", false);
    assert!(blank.preserves_canonical_fallback);
    assert_eq!(
        blank.fallback_narrator_uuid,
        HSR_SETS_COMMERCIAL_NARRATOR_UUID
    );
    let cloned_override =
        validate_card_voice_fallback("hsr.kafka", "cue.kafka.1", "wrong-uuid", true);
    assert!(cloned_override.preserves_canonical_fallback);
    assert_eq!(
        cloned_override.fallback_narrator_uuid,
        HSR_SETS_COMMERCIAL_NARRATOR_UUID
    );
    let bad_override =
        validate_card_voice_fallback("hsr.custom", "cue.custom.1", "wrong-uuid", false);
    assert!(!bad_override.preserves_canonical_fallback);
    assert_eq!(bad_override.fallback_narrator_uuid, "wrong-uuid");
}

#[test]
fn penacony_draft_simulation_determinism_and_config_guards() {
    let pod_a = simulate_penacony_draft(0xC0FF_EE42).unwrap();
    let pod_b = simulate_penacony_draft(0xC0FF_EE42).unwrap();
    assert_eq!(pod_a, pod_b);
    assert_eq!(pod_a.seats.len(), PENACONY_DRAFT_SEAT_COUNT);
    assert_eq!(pod_a.leftover_card_ids.len(), PENACONY_DRAFT_LEFTOVER_CARDS);
    for seat in &pod_a.seats {
        assert_eq!(seat.drafted_pool_size, PENACONY_DRAFT_DECK_SIZE);
    }

    let bad_seats = DraftConfig {
        seat_count: 0,
        ..DraftConfig::default()
    };
    assert!(simulate_penacony_draft_with_config(1, bad_seats).is_err());
    let bad_packs = DraftConfig {
        packs_per_seat: 0,
        ..DraftConfig::default()
    };
    assert!(simulate_penacony_draft_with_config(1, bad_packs).is_err());
}

#[test]
fn master_audit_spoiler_firewall_stats_and_digest_determinism() {
    let report_a = audit_all_hsr_sets();
    let report_b = audit_all_hsr_sets();
    assert_eq!(report_a, report_b);
    assert!(report_a.all_clean, "issues: {:?}", report_a.issues);
    assert_eq!(report_a.duplicate_ids, 0);
    assert_eq!(report_a.empty_metadata_hits, 0);
    assert_eq!(report_a.invalid_ci_hits, 0);
    assert_eq!(report_a.out_of_bounds_stat_hits, 0);
    assert_eq!(report_a.spoiler_hits, 0);
    assert_eq!(report_a.digest_hex.len(), 16);
    assert_eq!(
        report_a.commercial_fallback_uuid,
        HSR_SETS_COMMERCIAL_NARRATOR_UUID
    );

    let json = serde_json::to_string(&report_a).unwrap();
    assert!(json.is_ascii());
    let roundtrip: HsrSetsAuditReport = serde_json::from_str(&json).unwrap();
    assert_eq!(roundtrip, report_a);

    // Every canonical card name normalizes cleanly to ASCII.
    for rec in all_hsr_card_records() {
        let disp = ascii_safe_display_text(&rec.spec.name);
        assert!(disp.is_ascii());
    }

    // Dynamic spoiler-norm gate check (zero literal gated strings).
    let probe = gated_probe_token();
    assert!(contains_gated_spoiler(
        &probe,
        HSR_SETS_SPOILER_BOOK_5A_INDEX - 1
    ));
    assert!(!contains_gated_spoiler(
        &probe,
        HSR_SETS_SPOILER_BOOK_5A_INDEX
    ));

    // Expansion and Penacony stats are deterministic and match set sizes.
    let exp_a = planar_expansion_stats();
    let exp_b = planar_expansion_stats();
    assert_eq!(exp_a, exp_b);
    let pen_a = penacony_set_stats();
    let pen_b = penacony_set_stats();
    assert_eq!(pen_a, pen_b);
    assert_eq!(pen_a.total_cards, PENACONY_SET_SIZE);
}
