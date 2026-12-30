#![forbid(unsafe_code)]
//! Integration tests for the clean-room HSR card-art regeneration prompt planner.

use ef_asset_prompt_forge::{
    CardArtReferenceInput, HSR_AI_GENERATED_ORIGIN_TAG, ManaColorTag, cosmic_motif_for_color,
    plan_hsr_card_art_batch, plan_hsr_card_art_regen_job, sha256_hex,
};

#[test]
fn cosmic_motifs_cover_wubrgc_and_regen_batch_is_deterministic_clean_room() {
    for color in [
        ManaColorTag::W,
        ManaColorTag::U,
        ManaColorTag::B,
        ManaColorTag::R,
        ManaColorTag::G,
        ManaColorTag::C,
    ] {
        let motif = cosmic_motif_for_color(color);
        assert!(!motif.path_archetype.is_empty());
        assert!(!motif.world_setting.is_empty());
        assert!(motif.palette_hex.len() >= 2);
    }

    let inputs = vec![
        CardArtReferenceInput {
            card_name_norm: "aegis sentinel".to_owned(),
            set_code: "hbl".to_owned(),
            collector_number: "12".to_owned(),
            face_idx: 0,
            resolution: "normal".to_owned(),
            reference_sha256: sha256_hex(b"ref-aegis"),
            display_name: "Aegis Sentinel".to_owned(),
            color_identity: vec![ManaColorTag::W, ManaColorTag::U],
            type_line: "Artifact Creature - Construct".to_owned(),
            oracle_keywords: vec!["Vigilance".to_owned(), "Ward 2".to_owned()],
            composition_notes: "diagonal shield silhouette with glowing skyline".to_owned(),
        },
        CardArtReferenceInput {
            card_name_norm: "ember forge striker".to_owned(),
            set_code: "hbl".to_owned(),
            collector_number: "88".to_owned(),
            face_idx: 0,
            resolution: "large".to_owned(),
            reference_sha256: sha256_hex(b"ref-ember"),
            display_name: "Ember Forge Striker".to_owned(),
            color_identity: vec![ManaColorTag::R],
            type_line: "Creature - Artificer".to_owned(),
            oracle_keywords: vec!["Haste".to_owned()],
            composition_notes: String::new(),
        },
    ];

    let batch_a = plan_hsr_card_art_batch(&inputs, "batch-g149-01").expect("batch a");
    let batch_b = plan_hsr_card_art_batch(&inputs, "batch-g149-01").expect("batch b");
    assert_eq!(batch_a, batch_b);
    assert_eq!(batch_a.total_jobs, 2);
    assert_eq!(batch_a.clean_room_pass_count, 2);
    assert!(
        batch_a
            .jobs
            .iter()
            .all(|j| j.output_origin == HSR_AI_GENERATED_ORIGIN_TAG
                && j.output_cache_key.ends_with(HSR_AI_GENERATED_ORIGIN_TAG)
                && j.clean_room_lint_ok)
    );
    assert_eq!(batch_a.registered_outputs.len(), 2);
}

#[test]
fn regen_job_rejects_bad_sha256_and_blocked_clean_room_terms() {
    let bad_hash = CardArtReferenceInput {
        card_name_norm: "test card".to_owned(),
        set_code: "tst".to_owned(),
        collector_number: "1".to_owned(),
        face_idx: 0,
        resolution: "normal".to_owned(),
        reference_sha256: "not-a-sha256".to_owned(),
        display_name: "Test Card".to_owned(),
        color_identity: vec![],
        type_line: "Sorcery".to_owned(),
        oracle_keywords: vec![],
        composition_notes: String::new(),
    };
    assert!(plan_hsr_card_art_regen_job(&bad_hash).is_err());

    let blocked_term = CardArtReferenceInput {
        card_name_norm: "blocked sample".to_owned(),
        set_code: "tst".to_owned(),
        collector_number: "2".to_owned(),
        face_idx: 0,
        resolution: "normal".to_owned(),
        reference_sha256: sha256_hex(b"blocked"),
        display_name: "Honkai Relic".to_owned(),
        color_identity: vec![ManaColorTag::B],
        type_line: "Artifact".to_owned(),
        oracle_keywords: vec![],
        composition_notes: String::new(),
    };
    assert!(plan_hsr_card_art_regen_job(&blocked_term).is_err());
}
