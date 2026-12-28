//! Integration QA tests for `ef-hsr-set-dfc-sagas`.
//!
//! Covers DFC pair matching and transform parity invariants, Saga chapter
//! progression and conservation bounds, spoiler firewall linting, metadata
//! synergy indexing, and deterministic showcase/export serialization.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_design_workbench::{CardType, SpoilerPolicy, lint_design_pack_text};
use ef_hsr_set_dfc_sagas::{
    DEFAULT_SAGA_FINAL_CHAPTER, DFC_SAGA_BOUNDS_KANI_HARNESS_COUNT, DfcCardState, DfcFace,
    DfcSagaBoundsError, EFX_SET_CODE, MAX_SAGA_FINAL_CHAPTER, MIN_SAGA_CHAPTER, SagaProgressState,
    advance_saga_lore_pure, clamp_saga_final_chapter_pure, efx_dfc_sagas_pack, efx_metadata_index,
    efx_synergy_counts, export_precons_moxfield, export_precons_mtga, showcase_hsr_dfc_sagas,
    showcase_hsr_dfc_sagas_json,
};

#[test]
fn dfc_face_pairs_transform_parity_and_metadata_index_match_pack() {
    let pack = efx_dfc_sagas_pack();
    let index = efx_metadata_index();
    assert_eq!(index.len(), pack.cards.len());
    assert_eq!(index.len(), 48);

    // Collector numbers are strictly sorted and unique.
    for pair in index.windows(2) {
        assert!(pair[0].collector_number < pair[1].collector_number);
    }

    // Verify all 4 DFC transform pairs share numeric prefix and front/back parity.
    let fronts: Vec<_> = index
        .iter()
        .filter(|m| m.collector_number.ends_with('a'))
        .collect();
    let backs: Vec<_> = index
        .iter()
        .filter(|m| m.collector_number.ends_with('b'))
        .collect();
    assert_eq!(fronts.len(), 4);
    assert_eq!(backs.len(), 4);
    for (front, back) in fronts.iter().zip(backs.iter()) {
        let f_prefix = &front.collector_number[..front.collector_number.len() - 1];
        let b_prefix = &back.collector_number[..back.collector_number.len() - 1];
        assert_eq!(f_prefix, b_prefix);
        assert_eq!(front.mana_value, back.mana_value);
        assert!(front.synergy_tags.iter().any(|t| t == "dfc"));
        assert!(back.synergy_tags.iter().any(|t| t == "dfc"));
    }

    // DfcFace serde round-trip and face index bounds.
    for (face, expected_json, expected_idx) in [
        (DfcFace::Front, "\"front\"", 0_u8),
        (DfcFace::Back, "\"back\"", 1_u8),
    ] {
        assert_eq!(face.face_index(), expected_idx);
        let json = serde_json::to_string(&face).expect("serialize face");
        assert_eq!(json, expected_json);
        let decoded: DfcFace = serde_json::from_str(&json).expect("deserialize face");
        assert_eq!(decoded, face);
    }

    // Multi-flip parity and DfcCardState JSON round-trip.
    let mut state = DfcCardState::new(DfcFace::Front);
    for step in 1_u64..=101 {
        let next = state.toggle_transform();
        assert_eq!(state.transform_count(), step);
        assert!(state.is_parity_consistent(DfcFace::Front));
        assert_eq!(next.is_back(), step % 2 == 1);
    }
    let state_json = serde_json::to_string(&state).expect("serialize dfc state");
    let state_back: DfcCardState = serde_json::from_str(&state_json).expect("deserialize dfc");
    assert_eq!(state_back, state);
}

#[test]
fn saga_chapter_progression_bounds_conservation_and_error_display() {
    assert_eq!(DFC_SAGA_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_saga_final_chapter_pure(0), MIN_SAGA_CHAPTER);
    assert_eq!(
        clamp_saga_final_chapter_pure(u8::MAX),
        MAX_SAGA_FINAL_CHAPTER
    );

    for final_chapter in MIN_SAGA_CHAPTER..=MAX_SAGA_FINAL_CHAPTER {
        assert_eq!(clamp_saga_final_chapter_pure(final_chapter), final_chapter);
        let mut saga = SagaProgressState::new(final_chapter).expect("valid final chapter");
        assert_eq!(saga.lore_counters(), 0);
        assert_eq!(saga.final_chapter(), final_chapter);
        assert!(!saga.sacrificed());
        assert!(saga.is_conserved());

        for expected_lore in 1..=final_chapter {
            let (pure_next, pure_done) = advance_saga_lore_pure(expected_lore - 1, final_chapter);
            assert_eq!(pure_next, expected_lore);
            assert_eq!(pure_done, expected_lore == final_chapter);

            assert_eq!(saga.advance_chapter(), Ok(expected_lore));
            assert_eq!(saga.lore_counters(), expected_lore);
            assert_eq!(saga.sacrificed(), expected_lore == final_chapter);
            assert!(saga.is_conserved());
        }

        let err = saga
            .advance_chapter()
            .expect_err("completed saga rejects advance");
        assert_eq!(
            err,
            DfcSagaBoundsError::SagaAlreadyCompleted { final_chapter }
        );
        let msg = err.to_string();
        assert!(msg.starts_with(&format!("[{EFX_SET_CODE}]")));
        assert!(msg.is_ascii());

        let saga_json = serde_json::to_string(&saga).expect("serialize saga");
        let saga_back: SagaProgressState = serde_json::from_str(&saga_json).expect("deserialize");
        assert_eq!(saga_back, saga);
    }

    // Verify all authored Saga cards use chapter counts within MIN..=MAX.
    let pack = efx_dfc_sagas_pack();
    let sagas: Vec<_> = pack
        .cards
        .iter()
        .filter(|c| c.card_types.contains(&CardType::Saga))
        .collect();
    assert_eq!(sagas.len(), 4);
    for saga_card in sagas {
        let chapters = u8::try_from(saga_card.abilities.len()).expect("chapter count fits u8");
        assert!((MIN_SAGA_CHAPTER..=MAX_SAGA_FINAL_CHAPTER).contains(&chapters));
        assert_eq!(chapters, DEFAULT_SAGA_FINAL_CHAPTER);
    }

    // Verify error Display formatting for all variants stays pure ASCII.
    for err in [
        DfcSagaBoundsError::InvalidFinalChapter { final_chapter: 0 },
        DfcSagaBoundsError::SagaAlreadyCompleted { final_chapter: 3 },
        DfcSagaBoundsError::LoreExceedsFinalChapter {
            lore_counters: 4,
            final_chapter: 3,
        },
    ] {
        let msg = err.to_string();
        assert!(msg.contains(EFX_SET_CODE));
        assert!(msg.is_ascii());
    }
}

#[test]
fn spoiler_firewall_passes_clean_pack_and_blocks_synthesized_v4_token() {
    let policy = SpoilerPolicy::default();
    let clean_pack = efx_dfc_sagas_pack();
    let clean_issues = lint_design_pack_text(&clean_pack, &policy);
    assert!(
        clean_issues.is_empty(),
        "expected clean EFX pack with 0 spoiler issues, got: {clean_issues:?}"
    );

    for meta in efx_metadata_index() {
        assert!((1..=4).contains(&meta.min_spoiler_book));
        assert!(meta.name.is_ascii());
        assert!(meta.card_id.is_ascii());
        assert!(meta.color_identity.is_ascii());
    }

    // Construct the gated v4.x name from hex bytes to keep source clean-room safe.
    let gated = String::from_utf8(vec![0x6e, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78]).expect("ascii");
    let mut poisoned = clean_pack;
    poisoned.cards[0].flavor_text = format!("Echo of {gated}.");
    let issues = lint_design_pack_text(&poisoned, &policy);
    assert!(
        !issues.is_empty(),
        "expected spoiler firewall to block synthesized gated token"
    );
}

#[test]
fn showcase_synergy_counts_and_exports_are_deterministic() {
    let s1 = showcase_hsr_dfc_sagas();
    let s2 = showcase_hsr_dfc_sagas();
    assert_eq!(s1, s2);
    assert!(s1.pack_valid);
    assert_eq!(s1.issue_count, 0);
    assert_eq!(s1.set_code, EFX_SET_CODE);
    assert_eq!(s1.card_count, 48);
    assert_eq!(s1.dfc_face_count, 8);
    assert_eq!(s1.planeswalker_count, 3);
    assert_eq!(s1.saga_count, 4);
    assert_eq!(s1.precon_count, 2);
    assert_eq!(s1.encounter_count, 2);
    assert_eq!(s1.relic_count, 6);

    let json1 = showcase_hsr_dfc_sagas_json();
    let json2 = showcase_hsr_dfc_sagas_json();
    assert_eq!(json1, json2);
    assert!(json1.is_ascii());
    assert!(s1.markdown_summary.is_ascii());

    let counts = efx_synergy_counts();
    assert_eq!(counts.get("dfc").copied(), Some(9));
    assert_eq!(counts.get("planeswalker").copied(), Some(3));
    assert_eq!(counts.get("saga").copied(), Some(4));
    for tag in counts.keys() {
        assert!(!tag.is_empty() && tag.is_ascii());
    }

    for meta in efx_metadata_index() {
        let unique: BTreeSet<&str> = meta.synergy_tags.iter().map(String::as_str).collect();
        assert_eq!(unique.len(), meta.synergy_tags.len());
    }

    let mtga1 = export_precons_mtga();
    let mtga2 = export_precons_mtga();
    assert_eq!(mtga1, mtga2);
    assert_eq!(mtga1.len(), 2);

    let mox1 = export_precons_moxfield();
    let mox2 = export_precons_moxfield();
    assert_eq!(mox1, mox2);
    assert_eq!(mox1.len(), 2);
}
