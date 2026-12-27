// SPDX-License-Identifier: MIT
//! `Dev` vs fail-closed `Commercial` distribution gate for [`LfsManifestV1`].

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::manifest::{
    AssetSlotKind, LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID, LfsAssetEntry, LfsManifestV1,
    LicenseTier, ValidationIssue,
};

/// Distribution profile controlling asset licensing gate enforcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistributionProfile {
    /// Local development profile permitting placeholders and non-commercial clones
    /// with an itemized replacement report.
    Dev,
    /// Fail-closed commercial release profile rejecting integrity errors and any
    /// non-clean-room asset lacking a valid `CleanRoomOriginal` replacement or
    /// locked commercial narrator fallback UUID.
    Commercial,
}

impl DistributionProfile {
    /// Stable pure-ASCII label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dev => "dev",
            Self::Commercial => "commercial",
        }
    }
}

impl fmt::Display for DistributionProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Action taken for an individual asset slot entry during gate evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementAction {
    /// Asset is already clean-room original and approved.
    AllowedCleanRoom,
    /// Placeholder permitted in `Dev`, queued for clean-room replacement.
    AllowedDevPlaceholder,
    /// Non-commercial clone permitted in `Dev`, queued for fallback/replacement.
    AllowedDevClone,
    /// Voice stem routed to the locked commercial narrator fallback UUID.
    FallbackNarratorUuid,
    /// Non-voice slot routed to a verified `CleanRoomOriginal` replacement entry.
    RoutedCleanRoomReplacement,
    /// Entry failed the distribution gate.
    Blocked,
}

/// Per-entry gate outcome for itemized `Dev` replacement queues and `Commercial` audits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateEntryDecision {
    /// Slot identifier.
    pub slot_id: String,
    /// Slot domain kind.
    pub kind: AssetSlotKind,
    /// Source entry licensing tier.
    pub license_tier: LicenseTier,
    /// Content-addressed object SHA-256 digest.
    pub lfs_object_sha256: String,
    /// Object size in bytes.
    pub size_bytes: u64,
    /// Prompt or provenance reference identifier.
    pub prompt_ref_id: String,
    /// Configured replacement slot ID or commercial narrator fallback UUID.
    pub commercial_fallback_id: Option<String>,
    /// Whether this entry passes the selected profile.
    pub allowed: bool,
    /// Gate disposition action.
    pub action: ReplacementAction,
    /// Pure-ASCII rationale.
    pub reason: String,
}

/// Blocking failure emitted when an entry cannot pass the selected profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateBlocker {
    /// Blocking slot identifier.
    pub slot_id: String,
    /// Slot domain kind.
    pub kind: AssetSlotKind,
    /// Stable machine-readable blocker code.
    pub code: String,
    /// Pure-ASCII explanation.
    pub reason: String,
    /// Prompt or provenance reference to remediate this slot.
    pub prompt_ref_id: String,
}

/// Complete deterministic report produced by [`evaluate_distribution_gate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistributionGateReport {
    /// Manifest schema version.
    pub schema_version: u32,
    /// Evaluated distribution profile.
    pub profile: DistributionProfile,
    /// `true` iff zero blockers and zero integrity issues occurred.
    pub allowed: bool,
    /// Total entries evaluated.
    pub total_entries: usize,
    /// Count of `CleanRoomOriginal` entries.
    pub clean_room_count: usize,
    /// Count of `DevPlaceholderOnly` entries.
    pub dev_placeholder_count: usize,
    /// Count of `NonCommercialClone` entries.
    pub non_commercial_clone_count: usize,
    /// Count of entries routed to a locked fallback UUID or clean-room replacement.
    pub fallback_routed_count: usize,
    /// Count of entries still requiring clean-room replacement.
    pub replacement_required_count: usize,
    /// Count of gate blockers.
    pub blocker_count: usize,
    /// Deterministically sorted per-entry decisions.
    pub decisions: Vec<GateEntryDecision>,
    /// Deterministically sorted blockers (empty when `allowed == true`).
    pub blockers: Vec<GateBlocker>,
    /// Integrity/schema issues from [`LfsManifestV1::validate`].
    pub integrity_issues: Vec<ValidationIssue>,
}

/// Evaluates `manifest` against `profile` (`Dev` allow vs `Commercial` fail-closed).
///
/// Integrity issues (invalid SHA-256, tampered pointer text, duplicate slot IDs,
/// size conflicts, or missing `VoiceStem` narrator fallback UUID) always fail
/// closed under both profiles.
#[must_use]
pub fn evaluate_distribution_gate(
    manifest: &LfsManifestV1,
    profile: DistributionProfile,
) -> DistributionGateReport {
    let canonical = manifest.canonicalized();
    let validation = canonical.validate();
    let integrity_issues = validation.issues;

    let clean_room_index: BTreeMap<&str, &LfsAssetEntry> = canonical
        .entries
        .iter()
        .filter(|entry| entry.license_tier == LicenseTier::CleanRoomOriginal)
        .map(|entry| (entry.slot_id.as_str(), entry))
        .collect();

    let mut clean_room_count = 0usize;
    let mut dev_placeholder_count = 0usize;
    let mut non_commercial_clone_count = 0usize;
    let mut fallback_routed_count = 0usize;
    let mut replacement_required_count = 0usize;
    let mut decisions = Vec::with_capacity(canonical.entries.len());
    let mut blockers = Vec::new();

    for entry in &canonical.entries {
        match entry.license_tier {
            LicenseTier::CleanRoomOriginal => clean_room_count += 1,
            LicenseTier::DevPlaceholderOnly => dev_placeholder_count += 1,
            LicenseTier::NonCommercialClone => non_commercial_clone_count += 1,
        }

        let decision = match (profile, entry.license_tier) {
            (_, LicenseTier::CleanRoomOriginal) => {
                if entry.kind == AssetSlotKind::VoiceStem
                    && entry.commercial_fallback_id.as_deref()
                        != Some(LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID)
                {
                    let reason = format!(
                        "voice_stem requires locked commercial narrator fallback UUID '{LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID}'"
                    );
                    blockers.push(GateBlocker {
                        slot_id: entry.slot_id.clone(),
                        kind: entry.kind,
                        code: "missing_narrator_fallback_uuid".to_owned(),
                        reason: reason.clone(),
                        prompt_ref_id: entry.prompt_ref_id.clone(),
                    });
                    make_decision(entry, false, ReplacementAction::Blocked, reason)
                } else {
                    make_decision(
                        entry,
                        true,
                        ReplacementAction::AllowedCleanRoom,
                        "clean-room original asset approved".to_owned(),
                    )
                }
            }
            (DistributionProfile::Dev, LicenseTier::DevPlaceholderOnly) => {
                replacement_required_count += 1;
                make_decision(
                    entry,
                    true,
                    ReplacementAction::AllowedDevPlaceholder,
                    format!(
                        "dev placeholder allowed; replace using prompt_ref_id '{}'",
                        entry.prompt_ref_id
                    ),
                )
            }
            (DistributionProfile::Dev, LicenseTier::NonCommercialClone) => {
                replacement_required_count += 1;
                make_decision(
                    entry,
                    true,
                    ReplacementAction::AllowedDevClone,
                    format!(
                        "non-commercial clone allowed in dev; replace using prompt_ref_id '{}'",
                        entry.prompt_ref_id
                    ),
                )
            }
            (
                DistributionProfile::Commercial,
                LicenseTier::DevPlaceholderOnly | LicenseTier::NonCommercialClone,
            ) => evaluate_commercial_non_clean_entry(
                entry,
                &clean_room_index,
                &mut fallback_routed_count,
                &mut blockers,
            ),
        };

        decisions.push(decision);
    }

    blockers.sort_by(|a, b| {
        a.slot_id
            .cmp(&b.slot_id)
            .then_with(|| a.code.cmp(&b.code))
            .then_with(|| a.reason.cmp(&b.reason))
    });

    let blocker_count = blockers.len();
    let allowed = blocker_count == 0 && integrity_issues.is_empty();

    DistributionGateReport {
        schema_version: canonical.schema_version,
        profile,
        allowed,
        total_entries: canonical.entries.len(),
        clean_room_count,
        dev_placeholder_count,
        non_commercial_clone_count,
        fallback_routed_count,
        replacement_required_count,
        blocker_count,
        decisions,
        blockers,
        integrity_issues,
    }
}

fn evaluate_commercial_non_clean_entry(
    entry: &LfsAssetEntry,
    clean_room_index: &BTreeMap<&str, &LfsAssetEntry>,
    fallback_routed_count: &mut usize,
    blockers: &mut Vec<GateBlocker>,
) -> GateEntryDecision {
    if entry.kind == AssetSlotKind::VoiceStem {
        if entry.commercial_fallback_id.as_deref() == Some(LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID)
        {
            *fallback_routed_count += 1;
            return make_decision(
                entry,
                true,
                ReplacementAction::FallbackNarratorUuid,
                format!(
                    "{} voice routed to locked commercial narrator fallback UUID '{LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID}'",
                    entry.license_tier
                ),
            );
        }
        let reason = format!(
            "{} voice_stem lacks locked commercial narrator fallback UUID '{LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID}'",
            entry.license_tier
        );
        blockers.push(GateBlocker {
            slot_id: entry.slot_id.clone(),
            kind: entry.kind,
            code: "missing_narrator_fallback_uuid".to_owned(),
            reason: reason.clone(),
            prompt_ref_id: entry.prompt_ref_id.clone(),
        });
        return make_decision(entry, false, ReplacementAction::Blocked, reason);
    }

    match entry.commercial_fallback_id.as_deref() {
        Some(target_slot_id) => {
            if let Some(target) = clean_room_index.get(target_slot_id) {
                if target.kind == entry.kind {
                    *fallback_routed_count += 1;
                    make_decision(
                        entry,
                        true,
                        ReplacementAction::RoutedCleanRoomReplacement,
                        format!(
                            "{} slot routed to clean-room replacement '{target_slot_id}'",
                            entry.license_tier
                        ),
                    )
                } else {
                    let reason = format!(
                        "{} replacement '{target_slot_id}' has kind '{}', expected '{}'",
                        entry.license_tier, target.kind, entry.kind
                    );
                    blockers.push(GateBlocker {
                        slot_id: entry.slot_id.clone(),
                        kind: entry.kind,
                        code: "replacement_kind_mismatch".to_owned(),
                        reason: reason.clone(),
                        prompt_ref_id: entry.prompt_ref_id.clone(),
                    });
                    make_decision(entry, false, ReplacementAction::Blocked, reason)
                }
            } else {
                let reason = format!(
                    "{} commercial_fallback_id '{target_slot_id}' does not reference a CleanRoomOriginal entry in this manifest",
                    entry.license_tier
                );
                blockers.push(GateBlocker {
                    slot_id: entry.slot_id.clone(),
                    kind: entry.kind,
                    code: "invalid_clean_room_replacement".to_owned(),
                    reason: reason.clone(),
                    prompt_ref_id: entry.prompt_ref_id.clone(),
                });
                make_decision(entry, false, ReplacementAction::Blocked, reason)
            }
        }
        None => {
            let reason = format!(
                "{} slot lacks a CleanRoomOriginal replacement (remediate via prompt_ref_id '{}')",
                entry.license_tier, entry.prompt_ref_id
            );
            blockers.push(GateBlocker {
                slot_id: entry.slot_id.clone(),
                kind: entry.kind,
                code: "missing_clean_room_replacement".to_owned(),
                reason: reason.clone(),
                prompt_ref_id: entry.prompt_ref_id.clone(),
            });
            make_decision(entry, false, ReplacementAction::Blocked, reason)
        }
    }
}

fn make_decision(
    entry: &LfsAssetEntry,
    allowed: bool,
    action: ReplacementAction,
    reason: String,
) -> GateEntryDecision {
    GateEntryDecision {
        slot_id: entry.slot_id.clone(),
        kind: entry.kind,
        license_tier: entry.license_tier,
        lfs_object_sha256: entry.lfs_object_sha256.clone(),
        size_bytes: entry.size_bytes,
        prompt_ref_id: entry.prompt_ref_id.clone(),
        commercial_fallback_id: entry.commercial_fallback_id.clone(),
        allowed,
        action,
        reason,
    }
}
