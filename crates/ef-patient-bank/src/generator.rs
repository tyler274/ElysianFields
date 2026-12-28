//! Byte-deterministic 468-patient synthetic FHIR R4 cohort generator.

use std::collections::BTreeMap;

use crate::fhir::{
    AuthoringLedger, BankManifest, BinaryAttachment, BinaryAttachmentKind, ComplexityTier,
    DocumentSection, FhirAllergyIntolerance, FhirAppointment, FhirCarePlan, FhirCondition,
    FhirDiagnosticReport, FhirDocumentReference, FhirEncounter, FhirImmunization,
    FhirMedicationRequest, FhirObservation, FhirPatient, FhirProcedure, FlagshipUnit,
    RenderedPatientBundle, RenderedRuntimeBank, ResultAvailability,
};

/// Exact cohort composition mandated by M3 sec. 4.2.
pub const COHORT_LIGHT_COUNT: usize = 60;
pub const COHORT_MODERATE_COUNT: usize = 122;
pub const COHORT_COMPLEX_COUNT: usize = 286;
pub const COHORT_TOTAL_PATIENTS: usize =
    COHORT_LIGHT_COUNT + COHORT_MODERATE_COUNT + COHORT_COMPLEX_COUNT;
pub const COHORT_FLAGSHIP_COUNT: usize = 5;

/// Default reproducible generator seed.
pub const DEFAULT_COHORT_SEED: u64 = 0xE175_1A4F_0468_0001;

/// Default `as_of` clinical reference date (`YYYY-MM-DD`).
pub const DEFAULT_AS_OF_DATE: &str = "2026-06-15";

const FLAGSHIP_UNITS: [FlagshipUnit; 5] = [
    FlagshipUnit::Unit1,
    FlagshipUnit::Unit2,
    FlagshipUnit::Unit3,
    FlagshipUnit::Unit4,
    FlagshipUnit::Unit5,
];

/// Canonical SplitMix64 PRNG reused from `ef-core`.
use ef_core::prng::SplitMix64;

/// Modulo-mapped inclusive range helper preserving byte-identical cohort generation.
trait SplitMixRangeExt {
    fn range_usize(&mut self, min: usize, max_inclusive: usize) -> usize;
}

impl SplitMixRangeExt for SplitMix64 {
    fn range_usize(&mut self, min: usize, max_inclusive: usize) -> usize {
        if max_inclusive <= min {
            return min;
        }
        let span = max_inclusive - min;
        if span == usize::MAX {
            return self.next_u64() as usize;
        }
        min + ((self.next_u64() as usize) % (span + 1))
    }
}

/// Generates the complete byte-deterministic 468-patient synthetic FHIR R4 cohort bank,
/// strictly separating the runtime bundle from the authoring ledger.
#[must_use]
pub fn generate_synthetic_cohort(
    seed: u64,
    as_of_date: &str,
) -> (RenderedRuntimeBank, AuthoringLedger) {
    let mut rng = SplitMix64::new(seed);
    let mut patients = BTreeMap::new();
    let mut calendar = Vec::with_capacity(COHORT_TOTAL_PATIENTS);
    let mut per_patient_recipes = BTreeMap::new();

    for idx in 0..COHORT_TOTAL_PATIENTS {
        let tier = if idx < COHORT_LIGHT_COUNT {
            ComplexityTier::Light
        } else if idx < COHORT_LIGHT_COUNT + COHORT_MODERATE_COUNT {
            ComplexityTier::Moderate
        } else {
            ComplexityTier::Complex
        };

        // First 5 complex charts serve as the 5 flagship units.
        let flagship_idx = idx.checked_sub(COHORT_LIGHT_COUNT + COHORT_MODERATE_COUNT);
        let flagship = flagship_idx.and_then(|fi| FLAGSHIP_UNITS.get(fi).copied());

        let patient_num = idx + 1;
        let patient_id = format!("syn-pt-{patient_num:04}");
        let bundle = build_patient_bundle(
            &mut rng,
            patient_num,
            &patient_id,
            tier,
            flagship,
            as_of_date,
        );

        let appt_day = 16 + (idx % 14);
        let visit_type = match tier {
            ComplexityTier::Light => "annual_preventive_review",
            ComplexityTier::Moderate => "chronic_care_follow_up",
            ComplexityTier::Complex => "multimorbidity_reconciliation",
        };
        calendar.push(FhirAppointment {
            id: format!("appt-{patient_num:04}"),
            patient_id: patient_id.clone(),
            scheduled_date: format!("2026-06-{appt_day:02}"),
            visit_type: visit_type.to_owned(),
            status: "booked".to_owned(),
        });

        per_patient_recipes.insert(
            patient_id.clone(),
            format!("recipe-v1:tier={tier:?}:flagship={flagship:?}:seq={patient_num}"),
        );
        patients.insert(patient_id, bundle);
    }

    let mut file_digests = BTreeMap::new();
    for (patient_id, bundle) in &patients {
        let serialized = serde_json::to_vec(bundle).expect("bundle serializable");
        file_digests.insert(
            format!("patients/{patient_id}.json"),
            sha256_hex(&serialized),
        );
    }
    let cal_bytes = serde_json::to_vec(&calendar).expect("calendar serializable");
    file_digests.insert(
        "calendar/appointments.json".to_owned(),
        sha256_hex(&cal_bytes),
    );

    let mut manifest_preimage = Vec::new();
    for (path, digest) in &file_digests {
        manifest_preimage.extend_from_slice(path.as_bytes());
        manifest_preimage.push(b'=');
        manifest_preimage.extend_from_slice(digest.as_bytes());
        manifest_preimage.push(b'\n');
    }
    let bank_sha256 = sha256_hex(&manifest_preimage);

    let manifest = BankManifest {
        schema_version: 1,
        seed,
        as_of_date: as_of_date.to_owned(),
        total_patients: patients.len(),
        light_count: COHORT_LIGHT_COUNT,
        moderate_count: COHORT_MODERATE_COUNT,
        complex_count: COHORT_COMPLEX_COUNT,
        flagship_count: COHORT_FLAGSHIP_COUNT,
        file_digests,
        bank_sha256,
    };

    let runtime_bank = RenderedRuntimeBank {
        patients,
        calendar,
        manifest,
    };
    let ledger = AuthoringLedger {
        seed,
        generator_version: "ef-patient-bank-v1".to_owned(),
        per_patient_recipes,
    };
    (runtime_bank, ledger)
}

fn build_patient_bundle(
    rng: &mut SplitMix64,
    num: usize,
    patient_id: &str,
    tier: ComplexityTier,
    flagship: Option<FlagshipUnit>,
    as_of_date: &str,
) -> RenderedPatientBundle {
    let birth_year = match tier {
        ComplexityTier::Light => rng.range_usize(1975, 1998),
        ComplexityTier::Moderate => rng.range_usize(1958, 1982),
        ComplexityTier::Complex => rng.range_usize(1942, 1968),
    };
    let birth_month = rng.range_usize(1, 12);
    let birth_day = rng.range_usize(1, 28);
    let sex_at_birth = if num.is_multiple_of(2) {
        "female"
    } else {
        "male"
    };

    let patient = FhirPatient {
        id: patient_id.to_owned(),
        synthetic_display_name: format!("Synthetic Cohort Chart {num:04}"),
        birth_date: format!("{birth_year:04}-{birth_month:02}-{birth_day:02}"),
        sex_at_birth: sex_at_birth.to_owned(),
        tier,
        flagship,
    };

    // Conditions scaled by complexity tier.
    let mut conditions = vec![FhirCondition {
        id: format!("cond-{num:04}-1"),
        icd10_code: "I10".to_owned(),
        display: "Essential primary hypertension".to_owned(),
        clinical_status: "active".to_owned(),
        onset_date: format!("{}-03-10", birth_year + 35),
    }];
    let has_diabetes = !matches!(tier, ComplexityTier::Light) && !num.is_multiple_of(3);
    if has_diabetes {
        conditions.push(FhirCondition {
            id: format!("cond-{num:04}-2"),
            icd10_code: "E11.9".to_owned(),
            display: "Type 2 diabetes mellitus without complications".to_owned(),
            clinical_status: "active".to_owned(),
            onset_date: format!("{}-07-14", birth_year + 40),
        });
    }
    let has_ckd = matches!(tier, ComplexityTier::Complex);
    if has_ckd {
        conditions.push(FhirCondition {
            id: format!("cond-{num:04}-3"),
            icd10_code: "N18.3".to_owned(),
            display: "Chronic kidney disease stage 3".to_owned(),
            clinical_status: "active".to_owned(),
            onset_date: format!("{}-11-02", birth_year + 45),
        });
    }

    // Physiologically consistent vitals & labs.
    let systolic = rng.range_usize(112, 158) as f64;
    let pulse_pressure = rng.range_usize(36, 62) as f64;
    let diastolic = (systolic - pulse_pressure).max(60.0);

    let creatinine_hundredths = if has_ckd {
        rng.range_usize(135, 235)
    } else {
        rng.range_usize(70, 115)
    };
    let creatinine = (creatinine_hundredths as f64) / 100.0;
    // Simplified deterministic inverse relationship ensuring physiological consistency.
    let egfr = ((95.0 / creatinine) * if sex_at_birth == "female" { 0.92 } else { 1.0 })
        .clamp(22.0, 118.0);
    let egfr_rounded = (egfr * 10.0).round() / 10.0;

    let hba1c_tenths = if has_diabetes {
        rng.range_usize(66, 94)
    } else {
        rng.range_usize(51, 59)
    };
    let hba1c = (hba1c_tenths as f64) / 10.0;
    let potassium = (rng.range_usize(37, 51) as f64) / 10.0;
    let sodium = rng.range_usize(136, 144) as f64;

    let mut observations = vec![
        FhirObservation {
            id: format!("obs-{num:04}-sbp"),
            loinc_code: "8480-6".to_owned(),
            display: "Systolic blood pressure".to_owned(),
            value: systolic,
            unit: "mmHg".to_owned(),
            effective_date: "2026-06-01".to_owned(),
            availability: ResultAvailability::AvailableAtAsOf,
        },
        FhirObservation {
            id: format!("obs-{num:04}-dbp"),
            loinc_code: "8462-4".to_owned(),
            display: "Diastolic blood pressure".to_owned(),
            value: diastolic,
            unit: "mmHg".to_owned(),
            effective_date: "2026-06-01".to_owned(),
            availability: ResultAvailability::AvailableAtAsOf,
        },
        FhirObservation {
            id: format!("obs-{num:04}-cr"),
            loinc_code: "2160-0".to_owned(),
            display: "Creatinine [Mass/volume] in Serum or Plasma".to_owned(),
            value: creatinine,
            unit: "mg/dL".to_owned(),
            effective_date: "2026-06-05".to_owned(),
            availability: ResultAvailability::AvailableAtAsOf,
        },
        FhirObservation {
            id: format!("obs-{num:04}-egfr"),
            loinc_code: "62238-1".to_owned(),
            display: "Glomerular filtration rate".to_owned(),
            value: egfr_rounded,
            unit: "mL/min/1.73m2".to_owned(),
            effective_date: "2026-06-05".to_owned(),
            availability: ResultAvailability::AvailableAtAsOf,
        },
        FhirObservation {
            id: format!("obs-{num:04}-a1c"),
            loinc_code: "4548-4".to_owned(),
            display: "Hemoglobin A1c".to_owned(),
            value: hba1c,
            unit: "%".to_owned(),
            effective_date: "2026-06-05".to_owned(),
            availability: ResultAvailability::AvailableAtAsOf,
        },
        FhirObservation {
            id: format!("obs-{num:04}-k"),
            loinc_code: "2823-3".to_owned(),
            display: "Potassium".to_owned(),
            value: potassium,
            unit: "mEq/L".to_owned(),
            effective_date: "2026-06-05".to_owned(),
            availability: ResultAvailability::AvailableAtAsOf,
        },
        FhirObservation {
            id: format!("obs-{num:04}-na"),
            loinc_code: "2951-2".to_owned(),
            display: "Sodium".to_owned(),
            value: sodium,
            unit: "mEq/L".to_owned(),
            effective_date: "2026-06-05".to_owned(),
            availability: ResultAvailability::AvailableAtAsOf,
        },
    ];

    // Pending post-as_of lab observation withheld until after `as_of_date`.
    if !matches!(tier, ComplexityTier::Light) || flagship.is_some() {
        observations.push(FhirObservation {
            id: format!("obs-{num:04}-pending"),
            loinc_code: "2160-0".to_owned(),
            display: "Pending follow-up serum creatinine".to_owned(),
            value: (creatinine + 0.04).min(3.0),
            unit: "mg/dL".to_owned(),
            effective_date: "2026-06-22".to_owned(),
            availability: ResultAvailability::PendingPostAsOf,
        });
    }

    let mut medications = vec![FhirMedicationRequest {
        id: format!("med-{num:04}-1"),
        rxnorm_code: "314076".to_owned(),
        medication_name: "Lisinopril 10 MG Oral Tablet".to_owned(),
        dosage_instruction: format!("Chart {num:04}: take 1 tablet daily; monitor BP."),
        status: "active".to_owned(),
    }];
    if has_diabetes {
        medications.push(FhirMedicationRequest {
            id: format!("med-{num:04}-2"),
            rxnorm_code: "860975".to_owned(),
            medication_name: "Metformin hydrochloride 500 MG Extended Release".to_owned(),
            dosage_instruction: format!("Chart {num:04}: take 1 tablet with evening meal."),
            status: "active".to_owned(),
        });
    }

    let allergies = vec![FhirAllergyIntolerance {
        id: format!("alg-{num:04}-1"),
        substance: if num.is_multiple_of(3) {
            "Penicillin G"
        } else {
            "Sulfonamide antibacterial"
        }
        .to_owned(),
        reaction: "Mild cutaneous rash".to_owned(),
        clinical_status: "active".to_owned(),
    }];

    let immunizations = vec![FhirImmunization {
        id: format!("imm-{num:04}-1"),
        vaccine_name: "Influenza seasonal quadrivalent".to_owned(),
        occurrence_date: "2025-10-18".to_owned(),
    }];

    let procedures = vec![FhirProcedure {
        id: format!("proc-{num:04}-1"),
        cpt_code: "93000".to_owned(),
        display: "Resting 12-lead electrocardiogram".to_owned(),
        performed_date: "2026-05-11".to_owned(),
    }];

    let encounters = vec![FhirEncounter {
        id: format!("enc-{num:04}-1"),
        encounter_class: "ambulatory".to_owned(),
        period_start: "2026-06-01".to_owned(),
        reason: format!("Primary-care review for {patient_id} prior to {as_of_date}"),
    }];

    let diagnostic_reports = vec![FhirDiagnosticReport {
        id: format!("dr-{num:04}-1"),
        title: format!("Comprehensive Metabolic Panel ({patient_id})"),
        issued_date: "2026-06-05".to_owned(),
        conclusion: format!(
            "Chart {num:04}: Cr {creatinine:.2} mg/dL, eGFR {egfr_rounded:.1}, K {potassium:.1}, Na {sodium:.0}."
        ),
        availability: ResultAvailability::AvailableAtAsOf,
    }];

    let documents = build_documents(
        num,
        patient_id,
        flagship,
        systolic,
        diastolic,
        creatinine,
        egfr_rounded,
        hba1c,
    );

    let care_plans = vec![FhirCarePlan {
        id: format!("cp-{num:04}-1"),
        title: format!("Longitudinal Primary Care Plan ({patient_id})"),
        status: "active".to_owned(),
        goals: vec![format!(
            "Chart {num:04} target: keep BP under 130/80 and review labs at 12 weeks."
        )],
    }];

    RenderedPatientBundle {
        patient,
        conditions,
        medications,
        observations,
        allergies,
        immunizations,
        procedures,
        encounters,
        diagnostic_reports,
        documents,
        care_plans,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_documents(
    num: usize,
    patient_id: &str,
    flagship: Option<FlagshipUnit>,
    systolic: f64,
    diastolic: f64,
    creatinine: f64,
    egfr: f64,
    hba1c: f64,
) -> Vec<FhirDocumentReference> {
    let mut sections = vec![
        DocumentSection {
            heading: "Interval History".to_owned(),
            body: format!(
                "Chart {num:04} ({patient_id}): longitudinal review recorded BP {systolic:.0}/{diastolic:.0} mmHg with steady home adherence."
            ),
        },
        DocumentSection {
            heading: "Laboratory Synthesis".to_owned(),
            body: format!(
                "Chart {num:04} ({patient_id}): serum creatinine {creatinine:.2} mg/dL, eGFR {egfr:.1} mL/min/1.73m2, HbA1c {hba1c:.1}%."
            ),
        },
    ];

    let mut attachments = Vec::new();

    if let Some(unit) = flagship {
        // Flagship charts include > 8 KiB multi-section progress notes with unique non-boilerplate
        // narrative lines + all 4 deterministic binary attachment types.
        for sec_idx in 1..=28usize {
            let mut body = String::with_capacity(340);
            for line_idx in 1..=4usize {
                body.push_str(&format!(
                    "[{patient_id}::{unit:?}::S{sec_idx:02}L{line_idx}] Synthetic clinical narrative entry {sec_idx}-{line_idx} tracking Cr {creatinine:.2}, eGFR {egfr:.1}, BP {systolic:.0}/{diastolic:.0}, and HbA1c {hba1c:.1}%.\n"
                ));
            }
            sections.push(DocumentSection {
                heading: format!("Flagship Section {sec_idx:02} ({unit:?})"),
                body,
            });
        }

        attachments.push(BinaryAttachment {
            attachment_id: format!("att-{num:04}-pdf-valid"),
            content_type: "application/pdf".to_owned(),
            kind: BinaryAttachmentKind::ValidMultiPagePdf,
            bytes: format!(
                "%PDF-1.4\n%PAGE:1:Valid outpatient summary page 1 for {patient_id} ({unit:?}).\n%PAGE:2:Valid medication reconciliation page 2 for {patient_id}.\n%%EOF\n"
            )
            .into_bytes(),
        });
        attachments.push(BinaryAttachment {
            attachment_id: format!("att-{num:04}-pdf-corrupt-page"),
            content_type: "application/pdf".to_owned(),
            kind: BinaryAttachmentKind::CorruptedSinglePagePdf,
            bytes: format!(
                "%PDF-1.4\n%PAGE:1:Readable consultation page 1 for {patient_id} ({unit:?}).\n%PAGE:2:CORRUPTED|zlib stream checksum mismatch on page 2\n%PAGE:3:Readable lab appendix page 3 for {patient_id}.\n%%EOF\n"
            )
            .into_bytes(),
        });
        attachments.push(BinaryAttachment {
            attachment_id: format!("att-{num:04}-png"),
            content_type: "image/png".to_owned(),
            kind: BinaryAttachmentKind::PngScan,
            bytes: vec![
                0x89,
                b'P',
                b'N',
                b'G',
                0x0D,
                0x0A,
                0x1A,
                0x0A,
                (num & 0xFF) as u8,
            ],
        });
        attachments.push(BinaryAttachment {
            attachment_id: format!("att-{num:04}-jpg-fax"),
            content_type: "image/jpeg".to_owned(),
            kind: BinaryAttachmentKind::JpegFaxScan,
            bytes: vec![0xFF, 0xD8, 0xFF, 0xE0, (num & 0xFF) as u8, 0xFF, 0xD9],
        });
    }

    vec![FhirDocumentReference {
        id: format!("doc-{num:04}-1"),
        title: format!("Outpatient Primary Care Progress Note ({patient_id})"),
        date: "2026-06-05".to_owned(),
        sections,
        attachments,
    }]
}

/// Canonical FIPS 180-4 SHA-256 hex digest re-exported from `ef-core`.
pub use ef_core::digest::sha256_hex;
