#![forbid(unsafe_code)]
//! Integration tests for Commercial replacement prompt coverage audit across
//! `Art2D`, `Model3D`, `MusicStem`, and `VoiceCast`.

use ef_asset_prompt_forge::{
    CommercialParityError, PARITY_AUDIT_KANI_HARNESS_COUNT, PARITY_COVERAGE_FULL_BPS,
    ParityAssetClass, PlaceholderParityRecord, audit_commercial_replacement_parity,
    compute_coverage_bps_pure,
};

fn full_covered_set() -> Vec<PlaceholderParityRecord> {
    vec![
        PlaceholderParityRecord {
            asset_id: "art_card_01".to_owned(),
            asset_class: ParityAssetClass::Art2D,
            is_placeholder: true,
            replacement_prompt: Some(
                "Original oil-painted brass astrolabe illuminated by cold blue starlight."
                    .to_owned(),
            ),
            non_commercial_only: false,
        },
        PlaceholderParityRecord {
            asset_id: "model_hero_01".to_owned(),
            asset_class: ParityAssetClass::Model3D,
            is_placeholder: true,
            replacement_prompt: Some(
                "Original stylized cel-shaded lantern bearer silhouette with velvet cloak."
                    .to_owned(),
            ),
            non_commercial_only: false,
        },
        PlaceholderParityRecord {
            asset_id: "music_boss_01".to_owned(),
            asset_class: ParityAssetClass::MusicStem,
            is_placeholder: true,
            replacement_prompt: Some(
                "Original chamber strings and glass percussion boss motif in D minor.".to_owned(),
            ),
            non_commercial_only: false,
        },
        PlaceholderParityRecord {
            asset_id: "voice_narrator_01".to_owned(),
            asset_class: ParityAssetClass::VoiceCast,
            is_placeholder: false,
            replacement_prompt: None,
            non_commercial_only: false,
        },
    ]
}

#[test]
fn commercial_parity_audit_passes_and_is_order_independent() {
    assert_eq!(PARITY_AUDIT_KANI_HARNESS_COUNT, 2);
    let forward = full_covered_set();
    let mut reversed = forward.clone();
    reversed.reverse();

    let r1 = audit_commercial_replacement_parity(&forward).expect("full parity passes");
    let r2 = audit_commercial_replacement_parity(&reversed).expect("reversed order passes");
    assert_eq!(r1, r2);
    assert!(r1.commercial_release_ready);
    assert_eq!(r1.total_assets, 4);
    assert_eq!(r1.total_placeholders, 3);
    assert_eq!(r1.covered_placeholders, 3);
    assert_eq!(r1.overall_coverage_bps, PARITY_COVERAGE_FULL_BPS);
    assert_eq!(r1.digest_hex.len(), 16);
    assert_eq!(compute_coverage_bps_pure(1, 2), 5_000);
    assert_eq!(compute_coverage_bps_pure(0, 0), PARITY_COVERAGE_FULL_BPS);
}

#[test]
fn commercial_parity_audit_fails_closed_on_missing_non_ascii_spoiler_and_non_commercial() {
    let mut missing = full_covered_set();
    missing[2].replacement_prompt = None;
    assert_eq!(
        audit_commercial_replacement_parity(&missing),
        Err(CommercialParityError::MissingReplacementPrompt {
            asset_id: "music_boss_01".to_owned(),
            asset_class: ParityAssetClass::MusicStem,
        })
    );

    let mut non_ascii = full_covered_set();
    non_ascii[0].replacement_prompt = Some("Invalid \u{2014} em-dash prompt.".to_owned());
    assert!(matches!(
        audit_commercial_replacement_parity(&non_ascii),
        Err(CommercialParityError::InvalidReplacementPrompt { .. })
    ));

    let mut spoiler = full_covered_set();
    spoiler[1].replacement_prompt =
        Some(format!("Portrait referencing {}", concat!("ni", "hilux")));
    assert!(matches!(
        audit_commercial_replacement_parity(&spoiler),
        Err(CommercialParityError::SpoilerViolation { .. })
    ));

    let mut non_comm = full_covered_set();
    non_comm[3].non_commercial_only = true;
    assert_eq!(
        audit_commercial_replacement_parity(&non_comm),
        Err(CommercialParityError::NonCommercialOnlyRemaining {
            asset_id: "voice_narrator_01".to_owned(),
        })
    );

    let mut dup = full_covered_set();
    dup.push(dup[0].clone());
    assert_eq!(
        audit_commercial_replacement_parity(&dup),
        Err(CommercialParityError::DuplicateAssetId {
            asset_id: "art_card_01".to_owned(),
        })
    );
}
