//! G143.9 QA regression tests for `ef-hsr-sets` covering:
//! - Complete set counts and unique IDs across HSS, Jarilo-VI, Penacony (Set 1 & Set 2),
//!   Xianzhou Luofu, and Amphoreus.
//! - WUBRG color-identity validity, pure-ASCII display normalization, Book 1-4B Spoiler
//!   Firewall (`audit_all_hsr_sets`), and deterministic audit/draft digests.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_hsr_sets::{
    ALL_HSR_RECORDS_SIZE, AMPHOREUS_SET_SIZE, DraftConfig, HERTA_SPACE_STATION_SET_SIZE,
    JARILO_VI_SET_SIZE, PENACONY_SET_SIZE, PENACONY_SET2_SIZE, PLANAR_EXPANSION_SIZE,
    XIANZHOU_LUOFU_SET_SIZE, all_hsr_card_records, all_planar_expansion_records, amphoreus_set,
    ascii_safe_display_text, audit_all_hsr_sets, full_catalog, herta_space_station_set,
    is_valid_wubrg_mask, jarilo_vi_set, penacony_full_set, penacony_set2, planar_expansion_stats,
    simulate_penacony_draft_with_config, xianzhou_luofu_set,
};

#[test]
fn hsr_sets_sizes_unique_ids_and_planar_expansion_partition() {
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

    let all_records = all_hsr_card_records();
    assert_eq!(all_records.len(), ALL_HSR_RECORDS_SIZE);

    let mut seen_ids = BTreeSet::new();
    for rec in &all_records {
        assert!(
            seen_ids.insert(rec.spec.id.as_str()),
            "duplicate HSR record id: {}",
            rec.spec.id
        );
    }

    let stats = planar_expansion_stats();
    assert_eq!(stats.total_cards, ALL_HSR_RECORDS_SIZE);
}

#[test]
fn hsr_sets_color_identity_ascii_display_and_spoiler_firewall() {
    for spec in full_catalog() {
        assert!(is_valid_wubrg_mask(spec.color_identity.bits()));
        assert!(ascii_safe_display_text(&spec.name).is_ascii());
        assert!(ascii_safe_display_text(&spec.rules_summary).is_ascii());
        if let Some(ref ult) = spec.ultimate {
            assert!(ascii_safe_display_text(&ult.signature_name).is_ascii());
        }
        if let Some(ref saga) = spec.boss_saga {
            for phase in &saga.phases {
                assert!(ascii_safe_display_text(&phase.title).is_ascii());
            }
        }
    }

    let a1 = audit_all_hsr_sets();
    let a2 = audit_all_hsr_sets();
    assert_eq!(a1, a2);
    assert!(a1.all_clean);
    assert_eq!(a1.duplicate_ids, 0);
    assert_eq!(a1.empty_metadata_hits, 0);
    assert_eq!(a1.invalid_ci_hits, 0);
    assert_eq!(a1.out_of_bounds_stat_hits, 0);
    assert_eq!(a1.spoiler_hits, 0);
    assert_eq!(a1.digest_hex, a2.digest_hex);
}

#[test]
fn penacony_draft_config_bounds_and_deterministic_pod_report() {
    let bad = DraftConfig {
        seat_count: 0,
        ..DraftConfig::default()
    };
    assert!(simulate_penacony_draft_with_config(42, bad).is_err());

    let cfg = DraftConfig::default();
    let d1 = simulate_penacony_draft_with_config(42, cfg).expect("draft 1");
    let d2 = simulate_penacony_draft_with_config(42, cfg).expect("draft 2");
    assert_eq!(d1, d2);
    assert_eq!(d1.seats.len(), cfg.seat_count);
}
