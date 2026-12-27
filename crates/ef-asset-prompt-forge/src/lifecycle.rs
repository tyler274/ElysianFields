#![forbid(unsafe_code)]
//! Asset swap lifecycle registry and clean-room commercial release gate.
//!
//! Tracks every replaceable asset across the strict progression
//! `TemporaryMirror -> GeneratedCandidate -> CleanRoomFinal`. Commercial
//! builds fail closed whenever any asset remains unfinalized or retains a
//! temporary mirror source reference, while Dev builds permit temporary
//! mirrored assets freely with structured advisories.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Provenance stage of an asset in the clean-room replacement lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetOriginState {
    /// Local temporary mirrored placeholder permitted only in Dev builds.
    TemporaryMirror,
    /// Clean-room generated candidate awaiting art/audio/legal sign-off.
    GeneratedCandidate,
    /// Approved clean-room final artifact cleared for Commercial shipping.
    CleanRoomFinal,
}

impl AssetOriginState {
    /// Returns true if transitioning from `self` to `next` follows the allowed
    /// forward lifecycle (`TemporaryMirror -> GeneratedCandidate -> CleanRoomFinal`).
    #[must_use]
    pub const fn can_promote_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::TemporaryMirror, Self::GeneratedCandidate)
                | (Self::GeneratedCandidate, Self::GeneratedCandidate)
                | (Self::GeneratedCandidate, Self::CleanRoomFinal)
        )
    }

    /// Stable machine-readable label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TemporaryMirror => "temporary_mirror",
            Self::GeneratedCandidate => "generated_candidate",
            Self::CleanRoomFinal => "clean_room_final",
        }
    }
}

impl fmt::Display for AssetOriginState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Asset production domain covered by the prompt forge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetDomain {
    /// 2D card frame illustrations and wide splash artwork.
    CardArt2D,
    /// 3D character models, orthographic turnarounds, and secondary-motion rigs.
    CharacterModel3D,
    /// Physically parameterized garment, hosiery, lace, and sheer-sleeve material presets.
    GarmentMaterialPreset,
    /// 3D tabletop arenas, vista skyboxes, and playmat surroundings.
    EnvironmentArena3D,
    /// Three-layer adaptive music stem tracks (exploration, combat, climax).
    MusicStemTrack,
    /// Commercial-safe OmniVoice design profiles preserving narrator fallback UUID.
    VoiceDesignProfile,
}

impl AssetDomain {
    /// Canonical ordered list of all six supported asset domains.
    pub const ALL: [Self; 6] = [
        Self::CardArt2D,
        Self::CharacterModel3D,
        Self::GarmentMaterialPreset,
        Self::EnvironmentArena3D,
        Self::MusicStemTrack,
        Self::VoiceDesignProfile,
    ];

    /// Stable machine-readable label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CardArt2D => "card_art_2d",
            Self::CharacterModel3D => "character_model_3d",
            Self::GarmentMaterialPreset => "garment_material_preset",
            Self::EnvironmentArena3D => "environment_arena_3d",
            Self::MusicStemTrack => "music_stem_track",
            Self::VoiceDesignProfile => "voice_design_profile",
        }
    }
}

impl fmt::Display for AssetDomain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Target build profile governing the clean-room asset gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildDistributionMode {
    /// Internal development builds may ship temporary mirrored assets.
    Dev,
    /// Commercial builds fail closed if any non-final or mirrored asset remains.
    Commercial,
}

impl BuildDistributionMode {
    /// Stable machine-readable label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dev => "dev",
            Self::Commercial => "commercial",
        }
    }
}

impl fmt::Display for BuildDistributionMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Single asset slot tracked inside [`AssetLifecycleRegistry`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetLifecycleRecord {
    /// Unique stable identifier for the replaceable asset slot.
    pub asset_id: String,
    /// Original human-readable title (clean-room safe).
    pub title: String,
    /// Production domain of the asset.
    pub domain: AssetDomain,
    /// Current lifecycle provenance state.
    pub state: AssetOriginState,
    /// Optional local placeholder path/key while unfinalized (must be `None` in `CleanRoomFinal`).
    pub temporary_source_ref: Option<String>,
    /// Candidate artifact reference produced from the prompt pack.
    pub candidate_artifact_ref: Option<String>,
    /// Approved clean-room final artifact reference.
    pub final_artifact_ref: Option<String>,
    /// Lowercase 64-character SHA-256 hex digest of the final artifact.
    pub final_sha256: Option<String>,
    /// Prompt pack ID used to generate replacement candidates.
    pub prompt_pack_id: String,
    /// Audit note summarizing the most recent transition.
    pub notes: String,
}

/// Per-domain breakdown counts inside [`SwapReadinessReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainReadinessCount {
    pub domain: AssetDomain,
    pub total: usize,
    pub temporary_mirror: usize,
    pub generated_candidate: usize,
    pub clean_room_final: usize,
}

/// Asset blocking a Commercial release gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockingAssetEntry {
    pub asset_id: String,
    pub title: String,
    pub domain: AssetDomain,
    pub state: AssetOriginState,
    pub reason: String,
}

/// Deterministic swap-readiness report produced by [`AssetLifecycleRegistry`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwapReadinessReport {
    pub total_assets: usize,
    pub temporary_mirror_count: usize,
    pub generated_candidate_count: usize,
    pub clean_room_final_count: usize,
    pub lingering_mirror_ref_count: usize,
    pub swap_completion_ratio: f64,
    pub ready_for_commercial: bool,
    pub by_domain: Vec<DomainReadinessCount>,
    pub blocking_assets: Vec<BlockingAssetEntry>,
}

/// Outcome of evaluating a build mode against the lifecycle registry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReleaseGateEvaluation {
    pub mode: BuildDistributionMode,
    pub allowed: bool,
    pub advisories: Vec<String>,
    pub report: SwapReadinessReport,
}

/// Typed errors returned by lifecycle registration, transitions, and release gates.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum LifecycleError {
    #[error("asset_id must not be empty")]
    EmptyAssetId,
    #[error("prompt_pack_id for asset '{0}' must not be empty")]
    EmptyPromptPackId(String),
    #[error("asset_id '{0}' is already registered")]
    DuplicateAssetId(String),
    #[error("unknown asset_id '{0}'")]
    UnknownAssetId(String),
    #[error("invalid lifecycle transition for '{asset_id}': {from} -> {to}")]
    InvalidTransition {
        asset_id: String,
        from: AssetOriginState,
        to: AssetOriginState,
    },
    #[error("missing required artifact reference for '{asset_id}' in state {state}")]
    MissingArtifactRef {
        asset_id: String,
        state: AssetOriginState,
    },
    #[error(
        "invalid SHA-256 digest for '{asset_id}': expected 64 lowercase hex chars, got '{value}'"
    )]
    InvalidSha256 { asset_id: String, value: String },
    #[error("commercial clean-room gate failed: {blocking_count} asset(s) blocked ({summary})")]
    CommercialGateFailed {
        blocking_count: usize,
        summary: String,
    },
}

/// Deterministic ordered registry tracking asset clean-room swap lifecycles.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AssetLifecycleRegistry {
    records: BTreeMap<String, AssetLifecycleRecord>,
}

impl AssetLifecycleRegistry {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a new asset record after validating identifiers and state invariants.
    pub fn register(&mut self, record: AssetLifecycleRecord) -> Result<(), LifecycleError> {
        if record.asset_id.trim().is_empty() {
            return Err(LifecycleError::EmptyAssetId);
        }
        if record.prompt_pack_id.trim().is_empty() {
            return Err(LifecycleError::EmptyPromptPackId(record.asset_id));
        }
        if self.records.contains_key(&record.asset_id) {
            return Err(LifecycleError::DuplicateAssetId(record.asset_id));
        }
        match record.state {
            AssetOriginState::TemporaryMirror => {}
            AssetOriginState::GeneratedCandidate => {
                if is_blank_opt(&record.candidate_artifact_ref) {
                    return Err(LifecycleError::MissingArtifactRef {
                        asset_id: record.asset_id,
                        state: record.state,
                    });
                }
            }
            AssetOriginState::CleanRoomFinal => {
                if is_blank_opt(&record.final_artifact_ref) {
                    return Err(LifecycleError::MissingArtifactRef {
                        asset_id: record.asset_id,
                        state: record.state,
                    });
                }
                let digest = record.final_sha256.as_deref().unwrap_or("");
                if !is_valid_sha256_hex(digest) {
                    return Err(LifecycleError::InvalidSha256 {
                        asset_id: record.asset_id,
                        value: digest.to_owned(),
                    });
                }
            }
        }
        let _inserted = self.records.insert(record.asset_id.clone(), record);
        Ok(())
    }

    /// Returns a reference to an asset record by ID.
    #[must_use]
    pub fn get(&self, asset_id: &str) -> Option<&AssetLifecycleRecord> {
        self.records.get(asset_id)
    }

    /// Iterates all asset records in deterministic lexicographic `asset_id` order.
    pub fn records(&self) -> impl Iterator<Item = &AssetLifecycleRecord> {
        self.records.values()
    }

    /// Returns the number of registered assets.
    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// Returns true if no assets are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Promotes a `TemporaryMirror` (or re-rolls an existing `GeneratedCandidate`)
    /// to `GeneratedCandidate`.
    pub fn promote_to_candidate(
        &mut self,
        asset_id: &str,
        candidate_artifact_ref: impl Into<String>,
        note: impl Into<String>,
    ) -> Result<(), LifecycleError> {
        let candidate_ref = candidate_artifact_ref.into();
        if candidate_ref.trim().is_empty() {
            return Err(LifecycleError::MissingArtifactRef {
                asset_id: asset_id.to_owned(),
                state: AssetOriginState::GeneratedCandidate,
            });
        }
        let record = self
            .records
            .get_mut(asset_id)
            .ok_or_else(|| LifecycleError::UnknownAssetId(asset_id.to_owned()))?;
        if !record
            .state
            .can_promote_to(AssetOriginState::GeneratedCandidate)
        {
            return Err(LifecycleError::InvalidTransition {
                asset_id: asset_id.to_owned(),
                from: record.state,
                to: AssetOriginState::GeneratedCandidate,
            });
        }
        record.state = AssetOriginState::GeneratedCandidate;
        record.candidate_artifact_ref = Some(candidate_ref);
        record.notes = note.into();
        Ok(())
    }

    /// Explicitly reverts a rejected `GeneratedCandidate` back to `TemporaryMirror`.
    pub fn reject_candidate_to_mirror(
        &mut self,
        asset_id: &str,
        note: impl Into<String>,
    ) -> Result<(), LifecycleError> {
        let record = self
            .records
            .get_mut(asset_id)
            .ok_or_else(|| LifecycleError::UnknownAssetId(asset_id.to_owned()))?;
        if record.state != AssetOriginState::GeneratedCandidate {
            return Err(LifecycleError::InvalidTransition {
                asset_id: asset_id.to_owned(),
                from: record.state,
                to: AssetOriginState::TemporaryMirror,
            });
        }
        record.state = AssetOriginState::TemporaryMirror;
        record.candidate_artifact_ref = None;
        record.notes = note.into();
        Ok(())
    }

    /// Finalizes a `GeneratedCandidate` into `CleanRoomFinal`, validating its
    /// artifact path and SHA-256 digest and clearing any temporary mirror reference.
    pub fn finalize_clean_room(
        &mut self,
        asset_id: &str,
        final_artifact_ref: impl Into<String>,
        final_sha256: impl Into<String>,
        note: impl Into<String>,
    ) -> Result<(), LifecycleError> {
        let final_ref = final_artifact_ref.into();
        if final_ref.trim().is_empty() {
            return Err(LifecycleError::MissingArtifactRef {
                asset_id: asset_id.to_owned(),
                state: AssetOriginState::CleanRoomFinal,
            });
        }
        let sha256 = final_sha256.into();
        if !is_valid_sha256_hex(&sha256) {
            return Err(LifecycleError::InvalidSha256 {
                asset_id: asset_id.to_owned(),
                value: sha256,
            });
        }
        let record = self
            .records
            .get_mut(asset_id)
            .ok_or_else(|| LifecycleError::UnknownAssetId(asset_id.to_owned()))?;
        if !record
            .state
            .can_promote_to(AssetOriginState::CleanRoomFinal)
        {
            return Err(LifecycleError::InvalidTransition {
                asset_id: asset_id.to_owned(),
                from: record.state,
                to: AssetOriginState::CleanRoomFinal,
            });
        }
        record.state = AssetOriginState::CleanRoomFinal;
        record.temporary_source_ref = None;
        record.final_artifact_ref = Some(final_ref);
        record.final_sha256 = Some(sha256);
        record.notes = note.into();
        Ok(())
    }

    /// Computes a deterministic swap-readiness report over all registered assets.
    #[must_use]
    pub fn readiness_report(&self) -> SwapReadinessReport {
        let mut temporary_mirror_count = 0usize;
        let mut generated_candidate_count = 0usize;
        let mut clean_room_final_count = 0usize;
        let mut lingering_mirror_ref_count = 0usize;
        let mut blocking_assets = Vec::new();
        let mut domain_map: BTreeMap<AssetDomain, (usize, usize, usize, usize)> = BTreeMap::new();

        for domain in AssetDomain::ALL {
            let _prev = domain_map.insert(domain, (0, 0, 0, 0));
        }

        for record in self.records.values() {
            let entry = domain_map.entry(record.domain).or_insert((0, 0, 0, 0));
            entry.0 += 1;

            match record.state {
                AssetOriginState::TemporaryMirror => {
                    temporary_mirror_count += 1;
                    entry.1 += 1;
                    blocking_assets.push(BlockingAssetEntry {
                        asset_id: record.asset_id.clone(),
                        title: record.title.clone(),
                        domain: record.domain,
                        state: record.state,
                        reason: "unswapped temporary mirror placeholder".to_owned(),
                    });
                }
                AssetOriginState::GeneratedCandidate => {
                    generated_candidate_count += 1;
                    entry.2 += 1;
                    blocking_assets.push(BlockingAssetEntry {
                        asset_id: record.asset_id.clone(),
                        title: record.title.clone(),
                        domain: record.domain,
                        state: record.state,
                        reason: "candidate awaiting clean-room final approval".to_owned(),
                    });
                }
                AssetOriginState::CleanRoomFinal => {
                    clean_room_final_count += 1;
                    entry.3 += 1;
                    if record.temporary_source_ref.is_some() {
                        lingering_mirror_ref_count += 1;
                        blocking_assets.push(BlockingAssetEntry {
                            asset_id: record.asset_id.clone(),
                            title: record.title.clone(),
                            domain: record.domain,
                            state: record.state,
                            reason: "clean_room_final record still carries temporary_source_ref"
                                .to_owned(),
                        });
                    }
                }
            }
        }

        let total_assets = self.records.len();
        let swap_completion_ratio = if total_assets == 0 {
            1.0
        } else {
            clean_room_final_count as f64 / total_assets as f64
        };
        let by_domain = domain_map
            .into_iter()
            .map(
                |(domain, (total, temporary_mirror, generated_candidate, clean_room_final))| {
                    DomainReadinessCount {
                        domain,
                        total,
                        temporary_mirror,
                        generated_candidate,
                        clean_room_final,
                    }
                },
            )
            .collect();

        let ready_for_commercial = blocking_assets.is_empty();

        SwapReadinessReport {
            total_assets,
            temporary_mirror_count,
            generated_candidate_count,
            clean_room_final_count,
            lingering_mirror_ref_count,
            swap_completion_ratio,
            ready_for_commercial,
            by_domain,
            blocking_assets,
        }
    }

    /// Evaluates release readiness for `mode` without returning an error.
    #[must_use]
    pub fn evaluate_release_gate(&self, mode: BuildDistributionMode) -> ReleaseGateEvaluation {
        let report = self.readiness_report();
        let mut advisories = Vec::new();
        let allowed = match mode {
            BuildDistributionMode::Dev => {
                if report.temporary_mirror_count > 0 {
                    advisories.push(format!(
                        "dev mode allows {} temporary mirror asset(s)",
                        report.temporary_mirror_count
                    ));
                }
                if report.generated_candidate_count > 0 {
                    advisories.push(format!(
                        "dev mode allows {} pending candidate asset(s)",
                        report.generated_candidate_count
                    ));
                }
                true
            }
            BuildDistributionMode::Commercial => {
                if !report.ready_for_commercial {
                    advisories.push(format!(
                        "commercial build blocked by {} non-final or tainted asset(s)",
                        report.blocking_assets.len()
                    ));
                }
                report.ready_for_commercial
            }
        };

        ReleaseGateEvaluation {
            mode,
            allowed,
            advisories,
            report,
        }
    }

    /// Enforces the clean-room release gate, failing closed for `Commercial`
    /// builds whenever any asset is not strictly `CleanRoomFinal`.
    pub fn enforce_release_gate(
        &self,
        mode: BuildDistributionMode,
    ) -> Result<SwapReadinessReport, LifecycleError> {
        let eval = self.evaluate_release_gate(mode);
        if eval.allowed {
            return Ok(eval.report);
        }
        let summary = eval
            .report
            .blocking_assets
            .iter()
            .take(6)
            .map(|entry| format!("{}[{}]", entry.asset_id, entry.state))
            .collect::<Vec<_>>()
            .join(", ");
        Err(LifecycleError::CommercialGateFailed {
            blocking_count: eval.report.blocking_assets.len(),
            summary,
        })
    }
}

fn is_blank_opt(value: &Option<String>) -> bool {
    value.as_deref().is_none_or(|s| s.trim().is_empty())
}

/// Validates a lowercase 64-character hexadecimal SHA-256 digest.
#[must_use]
pub fn is_valid_sha256_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
