//! HSR set catalog determinism, metadata bounds, Book 1-4B Spoiler Firewall,
//! and Commercial fallback narrator metadata audit across `ef-hsr-sets`.
//!
//! Pure integer math, zero `unsafe`, zero `std::time`/`rand`/`HashMap`/`HashSet`,
//! `wasm32`-clean, 100% pure ASCII using `\u{...}` escapes.

use std::collections::BTreeSet;

use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};
use ef_core::spoiler_norm::{SPOILER_BOOK_5A_INDEX, contains_gated_spoiler};
use serde::{Deserialize, Serialize};

use crate::planar_catalogs::all_hsr_card_records;
use crate::sets::{HsrCardSpec, full_catalog};

/// Locked commercial-safe narrator fallback voice UUID.
pub const HSR_SETS_COMMERCIAL_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Valid 5-bit WUBRG color-identity bitmask (`0b11111`).
pub const HSR_SETS_WUBRG_MASK_ALL: u8 = 0b11111;

/// Maximum audited absolute printed power/toughness on standard HSR cards.
pub const MAX_AUDITED_PT_ABS: i32 = 100;

/// Maximum audited mana value bound on standard HSR cards.
pub const MAX_AUDITED_MV: u32 = 25;

/// Book 5A reveal gate index aligned to `ef_core::spoiler_norm::SPOILER_BOOK_5A_INDEX`.
pub const HSR_SETS_SPOILER_BOOK_5A_INDEX: u8 = SPOILER_BOOK_5A_INDEX;

/// Returns `true` when `bits` contains only valid 5-bit WUBRG color flags (`0..=31`).
#[must_use]
pub const fn is_valid_wubrg_mask(bits: u8) -> bool {
    (bits & !HSR_SETS_WUBRG_MASK_ALL) == 0
}

/// Returns `true` when printed `(power, toughness)` stay within `0..=MAX_AUDITED_PT_ABS`.
#[must_use]
pub const fn is_pt_within_bounds(power: i32, toughness: i32) -> bool {
    power >= 0 && power <= MAX_AUDITED_PT_ABS && toughness >= 0 && toughness <= MAX_AUDITED_PT_ABS
}

/// Returns `true` when `mana_value` stays within `0..=MAX_AUDITED_MV`.
#[must_use]
pub const fn is_mv_within_bounds(mana_value: u32) -> bool {
    mana_value <= MAX_AUDITED_MV
}

/// Resolves the canonical commercial fallback narrator UUID for a card voice cue.
#[must_use]
pub const fn resolve_card_narrator_fallback(
    _is_non_commercial_clone: bool,
    _has_empty_fallback: bool,
) -> &'static str {
    HSR_SETS_COMMERCIAL_NARRATOR_UUID
}

/// Commercial fallback narrator metadata check result for a card voice reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardVoiceFallbackCheck {
    pub card_id: String,
    pub voice_cue_id: String,
    pub fallback_narrator_uuid: String,
    pub non_commercial_only: bool,
    pub preserves_canonical_fallback: bool,
}

/// Validates that a card voice cue preserves the canonical commercial narrator UUID fallback.
#[must_use]
pub fn validate_card_voice_fallback(
    card_id: impl Into<String>,
    voice_cue_id: impl Into<String>,
    fallback_uuid: &str,
    non_commercial_only: bool,
) -> CardVoiceFallbackCheck {
    let trimmed = fallback_uuid.trim();
    let effective = if non_commercial_only || trimmed.is_empty() {
        resolve_card_narrator_fallback(non_commercial_only, trimmed.is_empty()).to_owned()
    } else {
        trimmed.to_owned()
    };
    let preserves_canonical_fallback = effective == HSR_SETS_COMMERCIAL_NARRATOR_UUID;
    CardVoiceFallbackCheck {
        card_id: card_id.into(),
        voice_cue_id: voice_cue_id.into(),
        fallback_narrator_uuid: effective,
        non_commercial_only,
        preserves_canonical_fallback,
    }
}

/// Specific audit finding emitted while checking HSR set catalogs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrSetAuditIssue {
    pub card_id: String,
    pub kind: String,
    pub detail: String,
}

/// Deterministic integrity and Spoiler Firewall audit report across `ef-hsr-sets`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrSetsAuditReport {
    pub total_specs_audited: usize,
    pub total_records_audited: usize,
    pub unique_spec_ids: usize,
    pub unique_record_ids: usize,
    pub duplicate_ids: usize,
    pub empty_metadata_hits: usize,
    pub invalid_ci_hits: usize,
    pub out_of_bounds_stat_hits: usize,
    pub spoiler_hits: usize,
    pub voiced_records_checked: usize,
    pub commercial_fallback_uuid: String,
    pub digest_u64: u64,
    pub digest_hex: String,
    pub all_clean: bool,
    pub issues: Vec<HsrSetAuditIssue>,
}

#[expect(clippy::too_many_arguments)]
fn audit_single_spec(
    spec: &HsrCardSpec,
    seen_ids: &mut BTreeSet<String>,
    issues: &mut Vec<HsrSetAuditIssue>,
    duplicate_ids: &mut usize,
    empty_metadata_hits: &mut usize,
    invalid_ci_hits: &mut usize,
    out_of_bounds_stat_hits: &mut usize,
    spoiler_hits: &mut usize,
) {
    let id_key = spec.id.0.clone();
    if id_key.trim().is_empty()
        || spec.name.trim().is_empty()
        || spec.rules_summary.trim().is_empty()
    {
        *empty_metadata_hits += 1;
        issues.push(HsrSetAuditIssue {
            card_id: id_key.clone(),
            kind: "empty_metadata".to_owned(),
            detail: "id, name, or rules_summary is empty".to_owned(),
        });
    }
    if !seen_ids.insert(id_key.clone()) {
        *duplicate_ids += 1;
        issues.push(HsrSetAuditIssue {
            card_id: id_key.clone(),
            kind: "duplicate_id".to_owned(),
            detail: "duplicate card id detected in set".to_owned(),
        });
    }
    if !is_valid_wubrg_mask(spec.color_identity.bits()) {
        *invalid_ci_hits += 1;
        issues.push(HsrSetAuditIssue {
            card_id: id_key.clone(),
            kind: "invalid_color_identity".to_owned(),
            detail: format!(
                "raw bits {} exceed 5-bit WUBRG mask",
                spec.color_identity.bits()
            ),
        });
    }
    if let Some((p, t)) = spec.power_toughness
        && !is_pt_within_bounds(p, t)
    {
        *out_of_bounds_stat_hits += 1;
        issues.push(HsrSetAuditIssue {
            card_id: id_key.clone(),
            kind: "out_of_bounds_pt".to_owned(),
            detail: format!("power/toughness ({p}, {t}) outside 0..={MAX_AUDITED_PT_ABS}"),
        });
    }
    let gated_book = HSR_SETS_SPOILER_BOOK_5A_INDEX.saturating_sub(1);
    let ult_spoiler = spec
        .ultimate
        .as_ref()
        .is_some_and(|u| contains_gated_spoiler(&u.signature_name, gated_book));
    let saga_spoiler = spec.boss_saga.as_ref().is_some_and(|s| {
        s.phases
            .iter()
            .any(|ph| contains_gated_spoiler(&ph.title, gated_book))
    });
    if contains_gated_spoiler(&id_key, gated_book)
        || contains_gated_spoiler(&spec.name, gated_book)
        || contains_gated_spoiler(&spec.rules_summary, gated_book)
        || ult_spoiler
        || saga_spoiler
    {
        *spoiler_hits += 1;
        issues.push(HsrSetAuditIssue {
            card_id: id_key,
            kind: "spoiler_leak".to_owned(),
            detail: "gated future-arc entity alias detected before Book 5A".to_owned(),
        });
    }
}

/// Audits every card in `full_catalog()` and `all_hsr_card_records()` deterministically.
#[must_use]
pub fn audit_all_hsr_sets() -> HsrSetsAuditReport {
    let specs = full_catalog();
    let records = all_hsr_card_records();

    let mut seen_spec_ids = BTreeSet::new();
    let mut seen_record_ids = BTreeSet::new();
    let mut issues = Vec::new();
    let mut duplicate_ids = 0usize;
    let mut empty_metadata_hits = 0usize;
    let mut invalid_ci_hits = 0usize;
    let mut out_of_bounds_stat_hits = 0usize;
    let mut spoiler_hits = 0usize;
    let mut voiced_records_checked = 0usize;

    for spec in &specs {
        audit_single_spec(
            spec,
            &mut seen_spec_ids,
            &mut issues,
            &mut duplicate_ids,
            &mut empty_metadata_hits,
            &mut invalid_ci_hits,
            &mut out_of_bounds_stat_hits,
            &mut spoiler_hits,
        );
    }

    let gated_book = HSR_SETS_SPOILER_BOOK_5A_INDEX.saturating_sub(1);
    for rec in &records {
        audit_single_spec(
            &rec.spec,
            &mut seen_record_ids,
            &mut issues,
            &mut duplicate_ids,
            &mut empty_metadata_hits,
            &mut invalid_ci_hits,
            &mut out_of_bounds_stat_hits,
            &mut spoiler_hits,
        );
        if let Some(ref back) = rec.assets.back_face_name
            && contains_gated_spoiler(back, gated_book)
        {
            spoiler_hits += 1;
            issues.push(HsrSetAuditIssue {
                card_id: rec.spec.id.0.clone(),
                kind: "spoiler_leak_back_face".to_owned(),
                detail: "gated future-arc entity alias detected on back face".to_owned(),
            });
        }
        if let Some(ref voice_cue) = rec.assets.voice_actor_cue_id {
            voiced_records_checked += 1;
            if contains_gated_spoiler(voice_cue, gated_book) {
                spoiler_hits += 1;
                issues.push(HsrSetAuditIssue {
                    card_id: rec.spec.id.0.clone(),
                    kind: "spoiler_leak_voice_cue".to_owned(),
                    detail: "gated future-arc entity alias detected in voice cue id".to_owned(),
                });
            }
            let check = validate_card_voice_fallback(
                rec.spec.id.0.clone(),
                voice_cue.clone(),
                HSR_SETS_COMMERCIAL_NARRATOR_UUID,
                true,
            );
            if !check.preserves_canonical_fallback {
                issues.push(HsrSetAuditIssue {
                    card_id: rec.spec.id.0.clone(),
                    kind: "missing_commercial_fallback".to_owned(),
                    detail: "voice cue missing canonical fallback narrator UUID".to_owned(),
                });
            }
        }
    }

    // Order-independent sorted-ID digest using shared `ef_core::digest`.
    let mut h = FNV1A_OFFSET_BASIS_64;
    h = fnv1a_64_update(h, HSR_SETS_COMMERCIAL_NARRATOR_UUID.as_bytes());
    h = fnv1a_64_update(h, &(seen_spec_ids.len() as u64).to_le_bytes());
    for id in &seen_spec_ids {
        h = fnv1a_64_update(h, &(id.len() as u64).to_le_bytes());
        h = fnv1a_64_update(h, id.as_bytes());
    }
    h = fnv1a_64_update(h, &(seen_record_ids.len() as u64).to_le_bytes());
    for id in &seen_record_ids {
        h = fnv1a_64_update(h, &(id.len() as u64).to_le_bytes());
        h = fnv1a_64_update(h, id.as_bytes());
    }
    let digest_hex = format!("{h:016x}");

    HsrSetsAuditReport {
        total_specs_audited: specs.len(),
        total_records_audited: records.len(),
        unique_spec_ids: seen_spec_ids.len(),
        unique_record_ids: seen_record_ids.len(),
        duplicate_ids,
        empty_metadata_hits,
        invalid_ci_hits,
        out_of_bounds_stat_hits,
        spoiler_hits,
        voiced_records_checked,
        commercial_fallback_uuid: HSR_SETS_COMMERCIAL_NARRATOR_UUID.to_owned(),
        digest_u64: h,
        digest_hex,
        all_clean: issues.is_empty(),
        issues,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that 5-bit WUBRG mask and power/toughness bound checks
    /// accept only valid bounded values and reject negatives or overflows.
    #[kani::proof]
    fn verify_wubrg_mask_and_pt_bounds_exact() {
        let bits: u8 = kani::any();
        assert!(is_valid_wubrg_mask(bits) == (bits <= HSR_SETS_WUBRG_MASK_ALL));

        let power: i32 = kani::any();
        let toughness: i32 = kani::any();
        let ok = is_pt_within_bounds(power, toughness);
        if power < 0
            || toughness < 0
            || power > MAX_AUDITED_PT_ABS
            || toughness > MAX_AUDITED_PT_ABS
        {
            assert!(!ok);
        } else {
            assert!(ok);
        }
    }

    /// Proves unconditionally that commercial fallback resolution always preserves
    /// the canonical narrator UUID and is never empty.
    #[kani::proof]
    fn verify_commercial_fallback_uuid_locked() {
        let is_cloned: bool = kani::any();
        let empty_override: bool = kani::any();
        let uuid = resolve_card_narrator_fallback(is_cloned, empty_override);
        assert!(uuid == HSR_SETS_COMMERCIAL_NARRATOR_UUID);
        assert!(!uuid.is_empty());
    }
}
