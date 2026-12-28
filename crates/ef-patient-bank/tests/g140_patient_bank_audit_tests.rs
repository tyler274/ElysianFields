//! Security, integrity, bounds, and determinism regression tests for `ef-patient-bank`.

#![forbid(unsafe_code)]

use ef_patient_bank::{
    BankValidationError, BinaryAttachment, BinaryAttachmentKind, DEFAULT_AS_OF_DATE,
    DEFAULT_COHORT_SEED, RuntimeBankLoader, extract_pdf_pages, fhir::MAX_PDF_EXTRACTED_PAGES,
    generate_synthetic_cohort, validate_rendered_bank,
};

#[test]
fn validator_catches_tampered_calendar_manifest_and_nan_observations() {
    let (mut bank, _) = generate_synthetic_cohort(DEFAULT_COHORT_SEED, DEFAULT_AS_OF_DATE);
    bank.calendar[0].status = "cancelled".to_owned();
    let errs = validate_rendered_bank(&bank).expect_err("tampered calendar must fail validation");
    assert!(errs.iter().any(|e| matches!(
        e,
        BankValidationError::ManifestDigestMismatch { path } if path == "calendar/appointments.json"
    )));

    let (mut bank_sha, _) = generate_synthetic_cohort(DEFAULT_COHORT_SEED, DEFAULT_AS_OF_DATE);
    bank_sha.manifest.bank_sha256 = "0".repeat(64);
    let errs = validate_rendered_bank(&bank_sha).expect_err("forged bank_sha256 must fail");
    assert!(errs.iter().any(|e| matches!(
        e,
        BankValidationError::ManifestDigestMismatch { path } if path == "manifest.json"
    )));

    let (mut bank_nan, _) = generate_synthetic_cohort(DEFAULT_COHORT_SEED, DEFAULT_AS_OF_DATE);
    let first = bank_nan
        .patients
        .values_mut()
        .next()
        .expect("non-empty cohort");
    for obs in &mut first.observations {
        if obs.loinc_code == "8480-6" || obs.loinc_code == "4548-4" {
            obs.value = f64::NAN;
        }
    }
    let errs = validate_rendered_bank(&bank_nan).expect_err("NaN observations must fail");
    assert!(
        errs.iter()
            .filter(|e| matches!(e, BankValidationError::PhysiologicalViolation { .. }))
            .count()
            >= 2
    );
}

#[test]
fn loader_detects_in_memory_bundle_mutation_even_with_stale_manifest_digest() {
    let (mut bank, _) = generate_synthetic_cohort(DEFAULT_COHORT_SEED, DEFAULT_AS_OF_DATE);
    let mut loader = RuntimeBankLoader::new();
    let first = loader.import_rendered_bank(&bank);
    assert_eq!(first.inserted_records, bank.patients.len());

    // Mutate one patient bundle without updating manifest.file_digests.
    let target_id = "syn-pt-0001";
    let bundle = bank.patients.get_mut(target_id).expect("target patient");
    bundle.patient.synthetic_display_name = "Mutated Cohort Chart 0001".to_owned();

    let second = loader.import_rendered_bank(&bank);
    assert_eq!(second.inserted_records, 0);
    assert_eq!(second.changed_records, 1);
    assert_eq!(second.unchanged_records, bank.patients.len() - 1);
    assert_eq!(
        loader
            .patient(target_id)
            .expect("loaded target")
            .patient
            .synthetic_display_name,
        "Mutated Cohort Chart 0001"
    );

    // Non-finite or inverted lab-range bounds return empty results.
    assert!(
        loader
            .patients_by_lab_range("2160-0", f64::NAN, 3.0, DEFAULT_AS_OF_DATE)
            .is_empty()
    );
    assert!(
        loader
            .patients_by_lab_range("2160-0", 3.0, 1.0, DEFAULT_AS_OF_DATE)
            .is_empty()
    );
}

#[test]
fn extract_pdf_pages_enforces_page_cap() {
    let mut raw = String::from("%PDF-1.4\n");
    for i in 1..=(MAX_PDF_EXTRACTED_PAGES + 25) {
        raw.push_str(&format!("%PAGE:{i}:line\n"));
    }
    let att = BinaryAttachment {
        attachment_id: "att-cap".to_owned(),
        content_type: "application/pdf".to_owned(),
        kind: BinaryAttachmentKind::ValidMultiPagePdf,
        bytes: raw.into_bytes(),
    };
    let pages = extract_pdf_pages(&att);
    assert_eq!(pages.len(), MAX_PDF_EXTRACTED_PAGES);
}
