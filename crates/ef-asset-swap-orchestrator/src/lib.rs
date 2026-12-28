#![forbid(unsafe_code)]
//! Pure-Rust unified asset pipeline manifest linker.
//!
//! Bridges three offline-first crates into a single character swap manifest:
//! - `ef-hoyo-model-catalog` (offline mirrored PMX rig references and franchises),
//! - `ef-wiki-voice-catalog` (multi-wiki cloned and commercial-safe voice profiles),
//! - `ef-asset-prompt-forge` (clean-room replacement prompt briefs and lifecycle gates).
//!
//! In `Dev` mode, mirrored PMX models and `NonCommercial` wiki-cloned voices are
//! permitted with structured advisory counts. In `Commercial` mode, the gate
//! fails closed if any character's model, art, music, or voice asset has not
//! reached `CleanRoomFinal` / `Commercial`-clean state, retains a temporary
//! mirror source reference, fails clean-room text linting, or lacks the locked
//! commercial narrator fallback UUID (`00613a3b-6460-4b4c-81df-13b06418310e`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod swap_rollback_and_slot_bounds;
pub use swap_rollback_and_slot_bounds::{
    AssetSwapSlot, BoundedAssetSwapTable, MAX_SWAP_SLOTS_CAP, SWAP_BOUNDS_KANI_HARNESS_COUNT,
    SwapBoundsError, SwapSlotCommitOutcome, clamp_swap_slot_cap_pure, count_reserved_slots_pure,
    execute_atomic_swap_pure, release_swap_slot_pure, reserve_swap_slot_pure,
};

pub use ef_asset_prompt_forge::{
    AssetDomain, AssetLifecycleRecord, AssetLifecycleRegistry, AssetOriginState,
    BuildDistributionMode, COMMERCIAL_NARRATOR_FALLBACK_UUID, ReplacementBrief,
    SwapReadinessReport, is_valid_sha256_hex, lint_text_clean_room, starter_replacement_briefs,
};
pub use ef_hoyo_model_catalog::{
    CatalogEntry, CatalogError, CatalogIndexOptions, DEFAULT_MIRROR_ROOT, GameId,
    HoyoverseCatalogIndex, index_mirror, normalize_viewer_slug,
};
pub use ef_wiki_voice_catalog::{
    AuditSeverity, COMMERCIAL_FALLBACK_NARRATOR_ASCII_NAME, COMMERCIAL_FALLBACK_NARRATOR_UUID,
    CatalogAuditReport, DistributionProfile, VoiceCastEntry, VoiceCatalogManifest, VoiceSourceKind,
    WikiFranchise, audit_catalog, to_ascii_display,
};

/// Schema version stamped into every emitted [`SwapPlanReport`].
pub const UNIFIED_MANIFEST_SCHEMA_VERSION: u32 = 1;

/// Locked canonical commercial narrator fallback UUID enforced across all voices.
pub const LOCKED_NARRATOR_FALLBACK_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Cross-domain asset slot categories evaluated by the unified distribution gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetSlotDomain {
    /// 3D character rig and PMX/clean-room model slot.
    Model3D,
    /// 2D card/splash art, garment material preset, or arena environment slot.
    Art,
    /// Three-layer adaptive music stem slot.
    Music,
    /// Character voice profile (cloned wiki voice or commercial designed voice).
    Voice,
}

impl AssetSlotDomain {
    /// Canonical ordered list of all four unified audit domains.
    pub const ALL: [Self; 4] = [Self::Model3D, Self::Art, Self::Music, Self::Voice];

    /// Stable pure-ASCII label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Model3D => "model_3d",
            Self::Art => "art",
            Self::Music => "music",
            Self::Voice => "voice",
        }
    }
}

impl fmt::Display for AssetSlotDomain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Offline link state between a character record and the local PMX model mirror.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CharacterAssetLinkStatus {
    /// Not yet linked against an offline mirror catalog index.
    Unlinked,
    /// Resolved to an existing local `.pmx` asset inside the offline mirror.
    MirrorLinked,
    /// Catalog lookup attempted, but no matching `.pmx` file was present offline.
    MissingInMirror,
    /// Replaced by a finalized clean-room model (`temporary_source_ref` cleared).
    CleanRoomReplaced,
}

impl CharacterAssetLinkStatus {
    /// Stable pure-ASCII label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unlinked => "unlinked",
            Self::MirrorLinked => "mirror_linked",
            Self::MissingInMirror => "missing_in_mirror",
            Self::CleanRoomReplaced => "clean_room_replaced",
        }
    }
}

impl fmt::Display for CharacterAssetLinkStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Offline mirrored PMX rig reference and replacement lifecycle metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MirrorModelLink {
    /// Source franchise in the offline Phoshco model mirror.
    pub game: GameId,
    /// Relaxed viewer slug used to look up the offline dev placeholder rig.
    pub mirror_slug: String,
    /// Resolved display name from the offline mirror (dev metadata only).
    pub entry_name: Option<String>,
    /// Local read-only path to the `.pmx` file when present offline.
    pub pmx_path: Option<String>,
    /// Whether the referenced `.pmx` file exists on disk.
    pub pmx_exists: bool,
    /// Optional `.pmx` file size in bytes.
    pub pmx_byte_len: Option<u64>,
    /// Optional lowercase SHA-256 hex digest of the `.pmx` file.
    pub pmx_sha256: Option<String>,
    /// Whether a companion portrait image exists in the offline mirror.
    pub portrait_exists: bool,
    /// Offline link status.
    pub link_status: CharacterAssetLinkStatus,
    /// Replacement lifecycle stage (`TemporaryMirror -> GeneratedCandidate -> CleanRoomFinal`).
    pub lifecycle_state: AssetOriginState,
    /// Optional prompt pack ID driving clean-room model replacement.
    pub prompt_pack_id: Option<String>,
    /// Temporary mirror source ref (must be `None` in `CleanRoomFinal`).
    pub temporary_source_ref: Option<String>,
    /// Approved clean-room final artifact path or key.
    pub final_artifact_ref: Option<String>,
    /// Lowercase 64-char SHA-256 hex digest of the clean-room final model.
    pub final_sha256: Option<String>,
}

/// Linked art, garment material, arena, or music stem asset tied to a character.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionAssetSlot {
    /// Stable asset ID matching `ef-asset-prompt-forge`.
    pub asset_id: String,
    /// Human-readable clean-room asset title.
    pub title: String,
    /// Prompt forge domain.
    pub domain: AssetDomain,
    /// Prompt pack identifier (`pp-<asset_id>-v1`).
    pub prompt_pack_id: String,
    /// Replacement lifecycle state.
    pub lifecycle_state: AssetOriginState,
    /// Temporary mirror source ref (must be `None` in `CleanRoomFinal`).
    pub temporary_source_ref: Option<String>,
    /// Approved clean-room final artifact ref.
    pub final_artifact_ref: Option<String>,
    /// Lowercase 64-char SHA-256 hex digest of the final artifact.
    pub final_sha256: Option<String>,
}

/// Linked voice profile bridging `ef-wiki-voice-catalog` with replacement lifecycle state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinkedVoiceProfile {
    /// Dual-profile cast entry (`WikiCloned` / `DesignedFallback` / `LicensedPreset`).
    pub cast_entry: VoiceCastEntry,
    /// Clean-room replacement lifecycle state.
    pub lifecycle_state: AssetOriginState,
    /// Optional prompt pack identifier for clean-room voice design.
    pub prompt_pack_id: Option<String>,
    /// Temporary mirror source ref (must be `None` in `CleanRoomFinal`).
    pub temporary_source_ref: Option<String>,
    /// Approved clean-room final voice artifact ref.
    pub final_artifact_ref: Option<String>,
    /// Lowercase 64-char SHA-256 hex digest of the final voice artifact.
    pub final_sha256: Option<String>,
}

/// Reference linking a character record to an `ef-asset-prompt-forge` brief.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptBriefLink {
    /// `ReplacementBrief::asset_id`.
    pub asset_id: String,
    /// Stable prompt pack ID (`pp-<asset_id>-v1`).
    pub prompt_pack_id: String,
    /// Prompt forge domain covered by the brief.
    pub domain: AssetDomain,
    /// Clean-room archetype tag.
    pub archetype_tag: String,
    /// Clean-room original title.
    pub clean_room_title: String,
}

/// Single character entry unifying offline PMX rig, dual-profile voice, companion
/// art/music slots, and clean-room replacement prompt briefs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnifiedCharacterAssetRecord {
    /// Stable clean-room character ID (e.g., `"glacial-commander"`).
    pub character_id: String,
    /// Original clean-room display name (must pass trademark/spoiler lint).
    pub clean_room_name: String,
    /// Original clean-room archetype tag.
    pub archetype_tag: String,
    /// Offline model mirror franchise.
    pub franchise: GameId,
    /// Voice wiki franchise.
    pub wiki_franchise: WikiFranchise,
    /// Linked offline PMX model reference and replacement state.
    pub model: MirrorModelLink,
    /// Linked wiki-cloned / commercial-designed voice profile.
    pub voice: LinkedVoiceProfile,
    /// Linked 2D art, garment material, and arena slots.
    pub art_slots: Vec<CompanionAssetSlot>,
    /// Linked three-layer adaptive music stem slots.
    pub music_slots: Vec<CompanionAssetSlot>,
    /// Clean-room replacement prompt briefs linked to this character.
    pub prompt_briefs: Vec<PromptBriefLink>,
}

/// Per-domain rollup counts within [`SwapPlanReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainReadinessSummary {
    pub domain: AssetSlotDomain,
    pub total: usize,
    pub temporary_mirror: usize,
    pub generated_candidate: usize,
    pub clean_room_final: usize,
    pub blocked: usize,
}

/// Per-character audit summary inside [`SwapPlanReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterSwapSummary {
    pub character_id: String,
    pub clean_room_name: String,
    pub franchise: GameId,
    pub mirror_slug: String,
    pub model_state: AssetOriginState,
    pub model_link_status: CharacterAssetLinkStatus,
    pub voice_source_kind: VoiceSourceKind,
    pub voice_state: AssetOriginState,
    pub voice_commercial_fallback_ok: bool,
    pub art_final_count: usize,
    pub art_total_count: usize,
    pub music_final_count: usize,
    pub music_total_count: usize,
    pub prompt_brief_count: usize,
    pub commercial_ready: bool,
    pub blocker_count: usize,
}

/// Blocking item preventing `Commercial` distribution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwapBlockingItem {
    pub character_id: String,
    pub clean_room_name: String,
    pub domain: AssetSlotDomain,
    pub asset_id: String,
    pub code: String,
    pub reason: String,
}

/// Summary statistics from an offline `link-mirror` pass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MirrorLinkStats {
    pub mirror_root: String,
    pub indexed_entries: usize,
    pub linked_count: usize,
    pub missing_count: usize,
    pub preserved_clean_room_count: usize,
    pub missing_catalogs: Vec<String>,
}

/// Complete cross-domain audit report emitted by [`UnifiedAssetSwapRegistry`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwapPlanReport {
    pub schema_version: u32,
    pub mode: BuildDistributionMode,
    pub voice_profile: DistributionProfile,
    pub allowed: bool,
    pub total_characters: usize,
    pub commercial_ready_characters: usize,
    pub mirrored_pmx_count: usize,
    pub linked_mirror_pmx_present_count: usize,
    pub cloned_voice_count: usize,
    pub non_commercial_voice_count: usize,
    pub missing_narrator_fallback_count: usize,
    pub missing_design_prompt_count: usize,
    pub unfinalized_model_count: usize,
    pub unfinalized_art_count: usize,
    pub unfinalized_music_count: usize,
    pub unfinalized_voice_count: usize,
    pub lingering_mirror_ref_count: usize,
    pub total_prompt_briefs: usize,
    pub domain_summaries: Vec<DomainReadinessSummary>,
    pub characters: Vec<CharacterSwapSummary>,
    pub advisories: Vec<String>,
    pub blocking_items: Vec<SwapBlockingItem>,
    pub missing_catalogs: Vec<String>,
    pub voice_audit_report: CatalogAuditReport,
    pub lifecycle_readiness: SwapReadinessReport,
}

/// Typed errors returned by `ef-asset-swap-orchestrator`.
#[derive(Debug, Error)]
pub enum OrchestratorError {
    /// Character identifier was empty or whitespace-only.
    #[error("character_id must not be empty")]
    EmptyCharacterId,

    /// Duplicate character identifier in the registry.
    #[error("character_id '{0}' is already registered")]
    DuplicateCharacterId(String),

    /// Unknown character identifier requested for update.
    #[error("unknown character_id '{0}'")]
    UnknownCharacterId(String),

    /// Clean-room field failed trademark or spoiler linting.
    #[error("clean-room lint violation in {field} for '{character_id}': {detail}")]
    CleanRoomViolation {
        character_id: String,
        field: &'static str,
        detail: String,
    },

    /// Offline model mirror indexing failed.
    #[error("mirror catalog error: {0}")]
    Catalog(#[from] CatalogError),

    /// Prompt forge lifecycle error.
    #[error("lifecycle error: {0}")]
    Lifecycle(#[from] ef_asset_prompt_forge::LifecycleError),

    /// `Commercial` gate rejected one or more blocking cross-domain items.
    #[error("commercial swap gate blocked by {blocking_count} item(s): {summary}")]
    CommercialGateBlocked {
        blocking_count: usize,
        summary: String,
    },

    /// JSON serialization error.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Maps a [`BuildDistributionMode`] to its matching voice [`DistributionProfile`].
#[must_use]
pub const fn voice_profile_for_mode(mode: BuildDistributionMode) -> DistributionProfile {
    match mode {
        BuildDistributionMode::Dev => DistributionProfile::NonCommercial,
        BuildDistributionMode::Commercial => DistributionProfile::Commercial,
    }
}

/// Maps a [`GameId`] to its corresponding [`WikiFranchise`] when one exists.
#[must_use]
pub const fn wiki_franchise_for_game(game: GameId) -> Option<WikiFranchise> {
    match game {
        GameId::Hsr => Some(WikiFranchise::HonkaiStarRail),
        GameId::Genshin => Some(WikiFranchise::GenshinImpact),
        GameId::Zzz => Some(WikiFranchise::ZenlessZoneZero),
        GameId::WutheringWaves => Some(WikiFranchise::WutheringWaves),
        GameId::Hna => None,
    }
}

/// Deterministic ordered registry linking characters across model, voice, art,
/// music, and clean-room prompt forge domains.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UnifiedAssetSwapRegistry {
    records: BTreeMap<String, UnifiedCharacterAssetRecord>,
    #[serde(default)]
    last_missing_catalogs: Vec<String>,
}

impl UnifiedAssetSwapRegistry {
    /// Creates an empty unified registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a character asset record after checking unique ID invariants.
    pub fn register(
        &mut self,
        record: UnifiedCharacterAssetRecord,
    ) -> Result<(), OrchestratorError> {
        if record.character_id.trim().is_empty() {
            return Err(OrchestratorError::EmptyCharacterId);
        }
        let lower_id = record.character_id.to_ascii_lowercase();
        if record.character_id.contains("..")
            || record.character_id.contains('/')
            || record.character_id.contains('\\')
            || record.character_id.chars().any(|ch| {
                ch.is_control()
                    || matches!(
                        ch as u32,
                        0x00AD
                            | 0x061C
                            | 0x180E
                            | 0x200B..=0x200F
                            | 0x202A..=0x202E
                            | 0x2060..=0x2069
                            | 0xFEFF
                    )
            })
            || record.character_id.chars().any(|ch| {
                matches!(
                    ch,
                    '\u{2044}'
                        | '\u{2215}'
                        | '\u{2216}'
                        | '\u{29F5}'
                        | '\u{FE68}'
                        | '\u{FF0F}'
                        | '\u{FF3C}'
                )
            })
            || lower_id.contains("%2e")
            || lower_id.contains("%2f")
            || lower_id.contains("%5c")
            || lower_id.contains("%00")
            || lower_id.contains("%25")
            || lower_id.contains("%3a")
            || lower_id.contains("%40")
        {
            return Err(OrchestratorError::CleanRoomViolation {
                character_id: record.character_id,
                field: "character_id",
                detail: "character_id must not contain path separators, '..', control chars, or encoded traversal sequences"
                    .to_owned(),
            });
        }
        if self.records.contains_key(&record.character_id) {
            return Err(OrchestratorError::DuplicateCharacterId(record.character_id));
        }
        let _prev = self.records.insert(record.character_id.clone(), record);
        Ok(())
    }

    /// Looks up a character record by `character_id`.
    #[must_use]
    pub fn get(&self, character_id: &str) -> Option<&UnifiedCharacterAssetRecord> {
        self.records.get(character_id)
    }

    /// Looks up a mutable character record by `character_id`.
    pub fn get_mut(&mut self, character_id: &str) -> Option<&mut UnifiedCharacterAssetRecord> {
        self.records.get_mut(character_id)
    }

    /// Iterates records in deterministic lexicographic `character_id` order.
    pub fn records(&self) -> impl Iterator<Item = &UnifiedCharacterAssetRecord> {
        self.records.values()
    }

    /// Returns the number of registered characters.
    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// Returns `true` when zero characters are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Links every non-finalized character model against a pre-indexed offline
    /// [`HoyoverseCatalogIndex`] strictly in memory (zero network or disk I/O).
    pub fn link_against_index(&mut self, index: &HoyoverseCatalogIndex) -> MirrorLinkStats {
        let mut linked_count = 0usize;
        let mut missing_count = 0usize;
        let mut preserved_clean_room_count = 0usize;

        for record in self.records.values_mut() {
            if record.model.lifecycle_state == AssetOriginState::CleanRoomFinal {
                record.model.link_status = CharacterAssetLinkStatus::CleanRoomReplaced;
                preserved_clean_room_count += 1;
                continue;
            }

            let needle = normalize_viewer_slug(&record.model.mirror_slug);
            let game_entries = index.find_by_game(record.franchise);
            let matched = if needle.is_empty() {
                None
            } else {
                game_entries
                    .iter()
                    .copied()
                    .find(|entry| !entry.is_skin && entry.slug == needle)
                    .or_else(|| {
                        game_entries
                            .iter()
                            .copied()
                            .find(|entry| !entry.is_skin && entry.matches_query(&needle))
                    })
                    .or_else(|| {
                        game_entries
                            .iter()
                            .copied()
                            .find(|entry| entry.matches_query(&needle))
                    })
            };

            match matched {
                Some(entry) => {
                    record.model.entry_name = Some(entry.name.clone());
                    record.model.pmx_path = entry.pmx.path.clone();
                    record.model.pmx_exists = entry.pmx.exists;
                    record.model.pmx_byte_len = entry.pmx.byte_len;
                    record.model.pmx_sha256 = entry.pmx.sha256.clone();
                    record.model.portrait_exists = entry.portrait.exists;
                    if entry.pmx.exists {
                        record.model.link_status = CharacterAssetLinkStatus::MirrorLinked;
                        if record.model.temporary_source_ref.is_none() {
                            record.model.temporary_source_ref =
                                Some(format!("mirror://{}/{}", record.franchise.as_str(), needle));
                        }
                        linked_count += 1;
                    } else {
                        record.model.link_status = CharacterAssetLinkStatus::MissingInMirror;
                        missing_count += 1;
                    }
                }
                None => {
                    record.model.entry_name = None;
                    record.model.pmx_path = None;
                    record.model.pmx_exists = false;
                    record.model.pmx_byte_len = None;
                    record.model.pmx_sha256 = None;
                    record.model.portrait_exists = false;
                    record.model.link_status = CharacterAssetLinkStatus::MissingInMirror;
                    missing_count += 1;
                }
            }
        }

        self.last_missing_catalogs = index.missing_catalogs.clone();

        MirrorLinkStats {
            mirror_root: index.mirror_root.clone(),
            indexed_entries: index.entries.len(),
            linked_count,
            missing_count,
            preserved_clean_room_count,
            missing_catalogs: index.missing_catalogs.clone(),
        }
    }

    /// Indexes `mirror_root` strictly read-only offline and links all characters.
    pub fn link_against_mirror(
        &mut self,
        mirror_root: &Path,
        options: CatalogIndexOptions,
    ) -> Result<MirrorLinkStats, OrchestratorError> {
        let index = index_mirror(mirror_root, options)?;
        Ok(self.link_against_index(&index))
    }

    /// Builds a [`VoiceCatalogManifest`] view over all linked character voices.
    #[must_use]
    pub fn build_voice_manifest(&self) -> VoiceCatalogManifest {
        let entries = self
            .records
            .values()
            .map(|record| record.voice.cast_entry.clone())
            .collect();
        VoiceCatalogManifest {
            schema_version: 1,
            entries,
        }
    }

    /// Builds an [`AssetLifecycleRegistry`] view across all model, art, music,
    /// and voice slots tracked in this unified registry.
    pub fn build_lifecycle_registry(&self) -> Result<AssetLifecycleRegistry, OrchestratorError> {
        let mut reg = AssetLifecycleRegistry::new();

        for record in self.records.values() {
            let model_asset_id = format!("{}-model", record.character_id);
            let model_pack_id = record
                .model
                .prompt_pack_id
                .clone()
                .unwrap_or_else(|| format!("pp-{model_asset_id}-v1"));
            let model_candidate = (record.model.lifecycle_state
                == AssetOriginState::GeneratedCandidate)
                .then(|| format!("cand://{model_asset_id}"));
            reg.register(AssetLifecycleRecord {
                asset_id: model_asset_id,
                title: record.clean_room_name.clone(),
                domain: AssetDomain::CharacterModel3D,
                state: record.model.lifecycle_state,
                temporary_source_ref: record.model.temporary_source_ref.clone(),
                candidate_artifact_ref: model_candidate,
                final_artifact_ref: record.model.final_artifact_ref.clone(),
                final_sha256: record.model.final_sha256.clone(),
                prompt_pack_id: model_pack_id,
                notes: format!("linked model slot ({})", record.model.link_status),
            })?;

            for slot in record.art_slots.iter().chain(record.music_slots.iter()) {
                let candidate_ref = (slot.lifecycle_state == AssetOriginState::GeneratedCandidate)
                    .then(|| format!("cand://{}", slot.asset_id));
                reg.register(AssetLifecycleRecord {
                    asset_id: slot.asset_id.clone(),
                    title: slot.title.clone(),
                    domain: slot.domain,
                    state: slot.lifecycle_state,
                    temporary_source_ref: slot.temporary_source_ref.clone(),
                    candidate_artifact_ref: candidate_ref,
                    final_artifact_ref: slot.final_artifact_ref.clone(),
                    final_sha256: slot.final_sha256.clone(),
                    prompt_pack_id: slot.prompt_pack_id.clone(),
                    notes: format!("linked companion slot for {}", record.character_id),
                })?;
            }

            let voice_asset_id = format!("{}-voice", record.character_id);
            let voice_pack_id = record
                .voice
                .prompt_pack_id
                .clone()
                .unwrap_or_else(|| format!("pp-{voice_asset_id}-v1"));
            let voice_candidate = (record.voice.lifecycle_state
                == AssetOriginState::GeneratedCandidate)
                .then(|| format!("cand://{voice_asset_id}"));
            reg.register(AssetLifecycleRecord {
                asset_id: voice_asset_id,
                title: format!("{} (Voice)", record.clean_room_name),
                domain: AssetDomain::VoiceDesignProfile,
                state: record.voice.lifecycle_state,
                temporary_source_ref: record.voice.temporary_source_ref.clone(),
                candidate_artifact_ref: voice_candidate,
                final_artifact_ref: record.voice.final_artifact_ref.clone(),
                final_sha256: record.voice.final_sha256.clone(),
                prompt_pack_id: voice_pack_id,
                notes: format!(
                    "linked voice slot ({:?})",
                    record.voice.cast_entry.source_kind
                ),
            })?;
        }

        Ok(reg)
    }

    /// Evaluates the unified cross-domain distribution gate for `mode`.
    #[must_use]
    pub fn evaluate(&self, mode: BuildDistributionMode) -> SwapPlanReport {
        let voice_profile = voice_profile_for_mode(mode);
        let voice_manifest = self.build_voice_manifest();
        let voice_audit_report = audit_catalog(&voice_manifest, voice_profile);
        let (lifecycle_readiness, lifecycle_build_error) = match self.build_lifecycle_registry() {
            Ok(reg) => (reg.readiness_report(), None),
            Err(err) => (
                AssetLifecycleRegistry::new().readiness_report(),
                Some(err.to_string()),
            ),
        };

        let mut domain_counts: BTreeMap<AssetSlotDomain, (usize, usize, usize, usize, usize)> =
            BTreeMap::new();
        for domain in AssetSlotDomain::ALL {
            let _prev = domain_counts.insert(domain, (0, 0, 0, 0, 0));
        }

        let mut characters = Vec::with_capacity(self.records.len());
        let mut blocking_items = Vec::new();
        if let Some(detail) = lifecycle_build_error {
            blocking_items.push(SwapBlockingItem {
                character_id: "registry".to_owned(),
                clean_room_name: "Registry".to_owned(),
                domain: AssetSlotDomain::Model3D,
                asset_id: "lifecycle-registry".to_owned(),
                code: "lifecycle_registry_error".to_owned(),
                reason: to_ascii_display(&detail),
            });
        }
        let mut advisories = Vec::new();

        let mut commercial_ready_characters = 0usize;
        let mut mirrored_pmx_count = 0usize;
        let mut linked_mirror_pmx_present_count = 0usize;
        let mut cloned_voice_count = 0usize;
        let mut non_commercial_voice_count = 0usize;
        let mut missing_narrator_fallback_count = 0usize;
        let mut missing_design_prompt_count = 0usize;
        let mut unfinalized_model_count = 0usize;
        let mut unfinalized_art_count = 0usize;
        let mut unfinalized_music_count = 0usize;
        let mut unfinalized_voice_count = 0usize;
        let mut lingering_mirror_ref_count = 0usize;
        let mut total_prompt_briefs = 0usize;

        for record in self.records.values() {
            let char_blocker_start = blocking_items.len();
            total_prompt_briefs += record.prompt_briefs.len();

            // Clean-room check on original names and archetypes.
            let name_violations = lint_text_clean_room("clean_room_name", &record.clean_room_name);
            if let Some(violation) = name_violations.first() {
                blocking_items.push(SwapBlockingItem {
                    character_id: record.character_id.clone(),
                    clean_room_name: to_ascii_display(&record.clean_room_name),
                    domain: AssetSlotDomain::Art,
                    asset_id: format!("{}-identity", record.character_id),
                    code: "clean_room_name_violation".to_owned(),
                    reason: format!(
                        "clean_room_name contains blocked term '{}'",
                        to_ascii_display(&violation.matched_term)
                    ),
                });
            }
            let arch_violations = lint_text_clean_room("archetype_tag", &record.archetype_tag);
            if let Some(violation) = arch_violations.first() {
                blocking_items.push(SwapBlockingItem {
                    character_id: record.character_id.clone(),
                    clean_room_name: to_ascii_display(&record.clean_room_name),
                    domain: AssetSlotDomain::Art,
                    asset_id: format!("{}-archetype", record.character_id),
                    code: "clean_room_archetype_violation".to_owned(),
                    reason: format!(
                        "archetype_tag contains blocked term '{}'",
                        to_ascii_display(&violation.matched_term)
                    ),
                });
            }

            // --- Model 3D slot ---
            if record.model.pmx_exists {
                linked_mirror_pmx_present_count += 1;
            }
            if record.model.lifecycle_state == AssetOriginState::TemporaryMirror
                || record.model.temporary_source_ref.is_some()
            {
                mirrored_pmx_count += 1;
            }
            if check_lifecycle_slot(
                &mut domain_counts,
                &mut blocking_items,
                &mut lingering_mirror_ref_count,
                record,
                AssetSlotDomain::Model3D,
                &format!("{}-model", record.character_id),
                record.model.lifecycle_state,
                &record.model.temporary_source_ref,
                &record.model.final_artifact_ref,
                &record.model.final_sha256,
            ) {
                unfinalized_model_count += 1;
            }

            // --- Art slots (CardArt2D, GarmentMaterialPreset, EnvironmentArena3D) ---
            let mut art_final_count = 0usize;
            for slot in &record.art_slots {
                if check_lifecycle_slot(
                    &mut domain_counts,
                    &mut blocking_items,
                    &mut lingering_mirror_ref_count,
                    record,
                    AssetSlotDomain::Art,
                    &slot.asset_id,
                    slot.lifecycle_state,
                    &slot.temporary_source_ref,
                    &slot.final_artifact_ref,
                    &slot.final_sha256,
                ) {
                    unfinalized_art_count += 1;
                } else {
                    art_final_count += 1;
                }
            }

            // --- Music stem slots ---
            let mut music_final_count = 0usize;
            for slot in &record.music_slots {
                if check_lifecycle_slot(
                    &mut domain_counts,
                    &mut blocking_items,
                    &mut lingering_mirror_ref_count,
                    record,
                    AssetSlotDomain::Music,
                    &slot.asset_id,
                    slot.lifecycle_state,
                    &slot.temporary_source_ref,
                    &slot.final_artifact_ref,
                    &slot.final_sha256,
                ) {
                    unfinalized_music_count += 1;
                } else {
                    music_final_count += 1;
                }
            }

            // --- Voice slot ---
            let voice_entry = &record.voice.cast_entry;
            let is_cloned = voice_entry.source_kind == VoiceSourceKind::WikiCloned;
            let is_non_commercial = voice_entry.non_commercial_only;
            if is_cloned {
                cloned_voice_count += 1;
            }
            if is_non_commercial || is_cloned {
                non_commercial_voice_count += 1;
            }

            let fallback_ok = voice_entry.commercial_fallback_uuid == LOCKED_NARRATOR_FALLBACK_UUID
                && voice_entry.commercial_fallback_uuid == COMMERCIAL_FALLBACK_NARRATOR_UUID
                && voice_entry.commercial_fallback_uuid == COMMERCIAL_NARRATOR_FALLBACK_UUID;
            if !fallback_ok {
                missing_narrator_fallback_count += 1;
            }
            let prompt_ok = !voice_entry.design_prompt.trim().is_empty();
            if !prompt_ok {
                missing_design_prompt_count += 1;
            }

            let voice_before = blocking_items.len();
            let voice_lifecycle_blocked = check_lifecycle_slot(
                &mut domain_counts,
                &mut blocking_items,
                &mut lingering_mirror_ref_count,
                record,
                AssetSlotDomain::Voice,
                &format!("{}-voice", record.character_id),
                record.voice.lifecycle_state,
                &record.voice.temporary_source_ref,
                &record.voice.final_artifact_ref,
                &record.voice.final_sha256,
            );
            let mut voice_extra_blocked = false;

            if is_cloned && !voice_entry.non_commercial_only {
                voice_extra_blocked = true;
                blocking_items.push(SwapBlockingItem {
                    character_id: record.character_id.clone(),
                    clean_room_name: to_ascii_display(&record.clean_room_name),
                    domain: AssetSlotDomain::Voice,
                    asset_id: format!("{}-voice", record.character_id),
                    code: "cloned_voice_missing_non_commercial_flag".to_owned(),
                    reason: "wiki-cloned voice must set non_commercial_only=true".to_owned(),
                });
            }
            if is_cloned || is_non_commercial {
                voice_extra_blocked = true;
                blocking_items.push(SwapBlockingItem {
                    character_id: record.character_id.clone(),
                    clean_room_name: to_ascii_display(&record.clean_room_name),
                    domain: AssetSlotDomain::Voice,
                    asset_id: format!("{}-voice", record.character_id),
                    code: "commercial_cloned_voice_blocked".to_owned(),
                    reason: format!(
                        "voice is {:?} (non_commercial_only={}); replace with commercial design or {} ({})",
                        voice_entry.source_kind,
                        voice_entry.non_commercial_only,
                        COMMERCIAL_FALLBACK_NARRATOR_ASCII_NAME,
                        LOCKED_NARRATOR_FALLBACK_UUID
                    ),
                });
            }
            if !fallback_ok {
                voice_extra_blocked = true;
                blocking_items.push(SwapBlockingItem {
                    character_id: record.character_id.clone(),
                    clean_room_name: to_ascii_display(&record.clean_room_name),
                    domain: AssetSlotDomain::Voice,
                    asset_id: format!("{}-voice", record.character_id),
                    code: "invalid_narrator_fallback_uuid".to_owned(),
                    reason: format!(
                        "commercial_fallback_uuid '{}' does not match locked UUID {}",
                        to_ascii_display(&voice_entry.commercial_fallback_uuid),
                        LOCKED_NARRATOR_FALLBACK_UUID
                    ),
                });
            }
            if !prompt_ok {
                voice_extra_blocked = true;
                blocking_items.push(SwapBlockingItem {
                    character_id: record.character_id.clone(),
                    clean_room_name: to_ascii_display(&record.clean_room_name),
                    domain: AssetSlotDomain::Voice,
                    asset_id: format!("{}-voice", record.character_id),
                    code: "missing_voice_design_prompt".to_owned(),
                    reason: "voice entry is missing a non-empty design_prompt".to_owned(),
                });
            }

            if voice_extra_blocked
                && !voice_lifecycle_blocked
                && let Some(entry) = domain_counts.get_mut(&AssetSlotDomain::Voice)
            {
                entry.4 += 1;
            }
            if blocking_items.len() > voice_before {
                unfinalized_voice_count += 1;
            }

            let blocker_count = blocking_items.len() - char_blocker_start;
            let commercial_ready = blocker_count == 0;
            if commercial_ready {
                commercial_ready_characters += 1;
            }

            characters.push(CharacterSwapSummary {
                character_id: record.character_id.clone(),
                clean_room_name: to_ascii_display(&record.clean_room_name),
                franchise: record.franchise,
                mirror_slug: to_ascii_display(&record.model.mirror_slug),
                model_state: record.model.lifecycle_state,
                model_link_status: record.model.link_status,
                voice_source_kind: voice_entry.source_kind,
                voice_state: record.voice.lifecycle_state,
                voice_commercial_fallback_ok: fallback_ok,
                art_final_count,
                art_total_count: record.art_slots.len(),
                music_final_count,
                music_total_count: record.music_slots.len(),
                prompt_brief_count: record.prompt_briefs.len(),
                commercial_ready,
                blocker_count,
            });
        }

        let domain_summaries = domain_counts
            .into_iter()
            .map(
                |(
                    domain,
                    (total, temporary_mirror, generated_candidate, clean_room_final, blocked),
                )| {
                    DomainReadinessSummary {
                        domain,
                        total,
                        temporary_mirror,
                        generated_candidate,
                        clean_room_final,
                        blocked,
                    }
                },
            )
            .collect();

        // Populate mode-appropriate advisories.
        let allowed = match mode {
            BuildDistributionMode::Dev => {
                if mirrored_pmx_count > 0 {
                    advisories.push(format!(
                        "dev mode allows {mirrored_pmx_count} temporary mirrored PMX model(s)"
                    ));
                }
                if non_commercial_voice_count > 0 {
                    advisories.push(format!(
                        "dev mode allows {non_commercial_voice_count} non-commercial/cloned wiki voice(s)"
                    ));
                }
                if unfinalized_art_count > 0 {
                    advisories.push(format!(
                        "dev mode allows {unfinalized_art_count} unfinalized art slot(s)"
                    ));
                }
                if unfinalized_music_count > 0 {
                    advisories.push(format!(
                        "dev mode allows {unfinalized_music_count} unfinalized music stem slot(s)"
                    ));
                }
                if missing_narrator_fallback_count > 0 {
                    advisories.push(format!(
                        "warning: {missing_narrator_fallback_count} voice(s) lack locked narrator fallback UUID {LOCKED_NARRATOR_FALLBACK_UUID}"
                    ));
                }
                if missing_design_prompt_count > 0 {
                    advisories.push(format!(
                        "warning: {missing_design_prompt_count} voice(s) lack a non-empty design_prompt"
                    ));
                }
                true
            }
            BuildDistributionMode::Commercial => {
                let voice_errors = voice_audit_report
                    .findings
                    .iter()
                    .filter(|f| f.severity == AuditSeverity::Error)
                    .count();
                let is_ok = blocking_items.is_empty() && voice_audit_report.ok && voice_errors == 0;
                if !is_ok {
                    advisories.push(format!(
                        "commercial gate blocked by {} cross-domain item(s) ({} voice audit error(s))",
                        blocking_items.len(),
                        voice_errors
                    ));
                }
                is_ok
            }
        };

        SwapPlanReport {
            schema_version: UNIFIED_MANIFEST_SCHEMA_VERSION,
            mode,
            voice_profile,
            allowed,
            total_characters: self.records.len(),
            commercial_ready_characters,
            mirrored_pmx_count,
            linked_mirror_pmx_present_count,
            cloned_voice_count,
            non_commercial_voice_count,
            missing_narrator_fallback_count,
            missing_design_prompt_count,
            unfinalized_model_count,
            unfinalized_art_count,
            unfinalized_music_count,
            unfinalized_voice_count,
            lingering_mirror_ref_count,
            total_prompt_briefs,
            domain_summaries,
            characters,
            advisories,
            blocking_items,
            missing_catalogs: self.last_missing_catalogs.clone(),
            voice_audit_report,
            lifecycle_readiness,
        }
    }

    /// Enforces the cross-domain distribution gate, returning an error in
    /// `Commercial` mode when any asset or voice fails clean-room checks.
    pub fn enforce(
        &self,
        mode: BuildDistributionMode,
    ) -> Result<SwapPlanReport, OrchestratorError> {
        let report = self.evaluate(mode);
        if report.allowed {
            return Ok(report);
        }
        let summary = report
            .blocking_items
            .iter()
            .take(6)
            .map(|item| format!("{}[{}]:{}", item.asset_id, item.domain, item.code))
            .collect::<Vec<_>>()
            .join(", ");
        Err(OrchestratorError::CommercialGateBlocked {
            blocking_count: report.blocking_items.len(),
            summary,
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn check_lifecycle_slot(
    domain_counts: &mut BTreeMap<AssetSlotDomain, (usize, usize, usize, usize, usize)>,
    blocking_items: &mut Vec<SwapBlockingItem>,
    lingering_mirror_ref_count: &mut usize,
    record: &UnifiedCharacterAssetRecord,
    domain: AssetSlotDomain,
    asset_id: &str,
    state: AssetOriginState,
    temporary_source_ref: &Option<String>,
    final_artifact_ref: &Option<String>,
    final_sha256: &Option<String>,
) -> bool {
    let counts = domain_counts.entry(domain).or_insert((0, 0, 0, 0, 0));
    counts.0 += 1;

    match state {
        AssetOriginState::TemporaryMirror => {
            counts.1 += 1;
            counts.4 += 1;
            blocking_items.push(SwapBlockingItem {
                character_id: record.character_id.clone(),
                clean_room_name: to_ascii_display(&record.clean_room_name),
                domain,
                asset_id: asset_id.to_owned(),
                code: "temporary_mirror_unswapped".to_owned(),
                reason: "asset remains in temporary_mirror state".to_owned(),
            });
            true
        }
        AssetOriginState::GeneratedCandidate => {
            counts.2 += 1;
            counts.4 += 1;
            blocking_items.push(SwapBlockingItem {
                character_id: record.character_id.clone(),
                clean_room_name: to_ascii_display(&record.clean_room_name),
                domain,
                asset_id: asset_id.to_owned(),
                code: "candidate_unfinalized".to_owned(),
                reason: "asset is generated_candidate awaiting clean_room_final approval"
                    .to_owned(),
            });
            true
        }
        AssetOriginState::CleanRoomFinal => {
            counts.3 += 1;
            let mut slot_blocked = false;
            if temporary_source_ref.is_some() {
                *lingering_mirror_ref_count += 1;
                slot_blocked = true;
                blocking_items.push(SwapBlockingItem {
                    character_id: record.character_id.clone(),
                    clean_room_name: to_ascii_display(&record.clean_room_name),
                    domain,
                    asset_id: asset_id.to_owned(),
                    code: "lingering_temporary_source_ref".to_owned(),
                    reason: "clean_room_final slot still carries temporary_source_ref".to_owned(),
                });
            }
            let has_final_ref = final_artifact_ref
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty());
            if !has_final_ref {
                slot_blocked = true;
                blocking_items.push(SwapBlockingItem {
                    character_id: record.character_id.clone(),
                    clean_room_name: to_ascii_display(&record.clean_room_name),
                    domain,
                    asset_id: asset_id.to_owned(),
                    code: "missing_final_artifact_ref".to_owned(),
                    reason: "clean_room_final slot is missing final_artifact_ref".to_owned(),
                });
            }
            let sha_ok = final_sha256.as_deref().is_some_and(is_valid_sha256_hex);
            if !sha_ok {
                slot_blocked = true;
                blocking_items.push(SwapBlockingItem {
                    character_id: record.character_id.clone(),
                    clean_room_name: to_ascii_display(&record.clean_room_name),
                    domain,
                    asset_id: asset_id.to_owned(),
                    code: "invalid_final_sha256".to_owned(),
                    reason: "clean_room_final slot is missing a valid 64-char lowercase SHA-256 hex digest"
                        .to_owned(),
                });
            }
            if slot_blocked {
                counts.4 += 1;
            }
            slot_blocked
        }
    }
}

/// Formats a [`SwapPlanReport`] as deterministic pure-ASCII text.
#[must_use]
pub fn format_swap_plan_text(report: &SwapPlanReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Unified Asset Swap Audit (schema=v{}, mode={}, voice_profile={}, allowed={})\n",
        report.schema_version, report.mode, report.voice_profile, report.allowed
    ));
    out.push_str(&format!(
        "Characters: {}/{} commercial-ready | Prompt briefs linked: {}\n",
        report.commercial_ready_characters, report.total_characters, report.total_prompt_briefs
    ));
    out.push_str(&format!(
        "Mirrored PMX: {} (present offline: {}) | Cloned voices: {} | Non-commercial voices: {}\n",
        report.mirrored_pmx_count,
        report.linked_mirror_pmx_present_count,
        report.cloned_voice_count,
        report.non_commercial_voice_count
    ));
    out.push_str(&format!(
        "Missing narrator fallback UUID: {} | Missing design_prompt: {} | Lingering mirror refs: {}\n",
        report.missing_narrator_fallback_count,
        report.missing_design_prompt_count,
        report.lingering_mirror_ref_count
    ));
    out.push_str(&format!(
        "Locked narrator fallback UUID: {LOCKED_NARRATOR_FALLBACK_UUID}\n"
    ));
    out.push_str("By domain:\n");
    for row in &report.domain_summaries {
        out.push_str(&format!(
            "- [{}] total={} mirror={} candidate={} final={} blocked={}\n",
            row.domain,
            row.total,
            row.temporary_mirror,
            row.generated_candidate,
            row.clean_room_final,
            row.blocked
        ));
    }
    if !report.advisories.is_empty() {
        out.push_str("Advisories:\n");
        for advisory in &report.advisories {
            out.push_str(&format!("- {}\n", to_ascii_display(advisory)));
        }
    }
    if !report.blocking_items.is_empty() {
        out.push_str(&format!(
            "Blocking items ({}):\n",
            report.blocking_items.len()
        ));
        for item in &report.blocking_items {
            out.push_str(&format!(
                "- [{}] {} / {} ({}): {}\n",
                item.domain,
                to_ascii_display(&item.character_id),
                to_ascii_display(&item.asset_id),
                to_ascii_display(&item.code),
                to_ascii_display(&item.reason)
            ));
        }
    }
    if !report.missing_catalogs.is_empty() {
        out.push_str("Missing mirror catalogs:\n");
        for cat in &report.missing_catalogs {
            out.push_str(&format!("- {}\n", to_ascii_display(cat)));
        }
    }
    out
}

/// Formats offline mirror linking results together with the resulting swap audit.
#[must_use]
pub fn format_mirror_link_text(stats: &MirrorLinkStats, report: &SwapPlanReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Offline Mirror Link (root={}, indexed_entries={}, linked={}, missing={}, preserved_final={})\n",
        to_ascii_display(&stats.mirror_root),
        stats.indexed_entries,
        stats.linked_count,
        stats.missing_count,
        stats.preserved_clean_room_count
    ));
    out.push_str("Character links:\n");
    for ch in &report.characters {
        out.push_str(&format!(
            "- {} [{}] slug={} link={} model={} voice={:?}/{} fallback_ok={}\n",
            to_ascii_display(&ch.character_id),
            ch.franchise.as_str(),
            to_ascii_display(&ch.mirror_slug),
            ch.model_link_status,
            ch.model_state,
            ch.voice_source_kind,
            ch.voice_state,
            ch.voice_commercial_fallback_ok
        ));
    }
    if !stats.missing_catalogs.is_empty() {
        out.push_str("Missing mirror catalogs:\n");
        for cat in &stats.missing_catalogs {
            out.push_str(&format!("- {}\n", to_ascii_display(cat)));
        }
    }
    out
}

struct StarterSeedSpec {
    character_id: &'static str,
    clean_room_name: &'static str,
    archetype_tag: &'static str,
    franchise: GameId,
    mirror_slug: &'static str,
    design_prompt: &'static str,
    brief_ids: &'static [&'static str],
}

const STARTER_SEEDS: &[StarterSeedSpec] = &[
    StarterSeedSpec {
        character_id: "cosmic-conductor",
        clean_room_name: "Vesper Aurelian",
        archetype_tag: "cosmic conductor",
        franchise: GameId::Hsr,
        mirror_slug: "sunday",
        design_prompt: "Original resonant baritone male voice, composed ceremonial warmth, steady unhurried cadence, clean studio neutrality.",
        brief_ids: &["cosmic-conductor-art", "astral-terminus-arena"],
    },
    StarterSeedSpec {
        character_id: "glacial-commander",
        clean_room_name: "Seraphine Kald",
        archetype_tag: "glacial commander",
        franchise: GameId::Hsr,
        mirror_slug: "bronya",
        design_prompt: "Original clear mezzo-soprano female voice, crisp disciplined diction, calm leadership poise, studio close-mic clarity.",
        brief_ids: &["glacial-commander-art"],
    },
    StarterSeedSpec {
        character_id: "fortune-weaver",
        clean_room_name: "Selene Omen",
        archetype_tag: "fortune weaver",
        franchise: GameId::Hsr,
        mirror_slug: "blackswan",
        design_prompt: "Original velvety alto female voice, languid enigmatic cadence, warm subtle breathiness, intimate condenser capture.",
        brief_ids: &["fortune-weaver-art"],
    },
    StarterSeedSpec {
        character_id: "velvet-strategist",
        clean_room_name: "Marquisette Noir",
        archetype_tag: "velvet strategist",
        franchise: GameId::Hsr,
        mirror_slug: "kafka",
        design_prompt: "Original smooth contralto female voice, poised unhurried irony, controlled low resonance, crisp consonant finish.",
        brief_ids: &["velvet-strategist-rig"],
    },
    StarterSeedSpec {
        character_id: "armored-ember-knight",
        clean_room_name: "Ignis Vara",
        archetype_tag: "armored ember knight",
        franchise: GameId::Hsr,
        mirror_slug: "firefly",
        design_prompt: "Original bright earnest soprano-mezzo female voice, determined clear projection, gentle warmth in quiet lines.",
        brief_ids: &["armored-ember-knight-rig"],
    },
    StarterSeedSpec {
        character_id: "crimson-abyssal-blade",
        clean_room_name: "Nyxira Veyl",
        archetype_tag: "crimson abyssal blade",
        franchise: GameId::Genshin,
        mirror_slug: "skirk",
        design_prompt: "Original cool austere alto female voice, clipped economical phrasing, quiet razor focus, zero theatrical excess.",
        brief_ids: &["crimson-abyssal-blade-rig"],
    },
    StarterSeedSpec {
        character_id: "automaton-envoy",
        clean_room_name: "Cadenza-04",
        archetype_tag: "automaton envoy",
        franchise: GameId::Genshin,
        mirror_slug: "sandrone",
        design_prompt: "Original brisk porcelain-crisp mezzo female voice, precise rhythmic cadence, subtle imperious detachment.",
        brief_ids: &["automaton-envoy-rig"],
    },
    StarterSeedSpec {
        character_id: "doll-savant",
        clean_room_name: "Porcelaine Seventh",
        archetype_tag: "doll savant",
        franchise: GameId::Hsr,
        mirror_slug: "herta",
        design_prompt: "Original nimble bright alto female voice, brisk analytical cadence, dry amused impatience, clean forward articulation.",
        brief_ids: &["doll-savant-garment"],
    },
    StarterSeedSpec {
        character_id: "lace-confectioner",
        clean_room_name: "Mireille Choux",
        archetype_tag: "lace-cuff confectioner",
        franchise: GameId::Genshin,
        mirror_slug: "escoffier",
        design_prompt: "Original crisp spirited mezzo female voice, animated precise diction, brisk culinary authority with warm humor.",
        brief_ids: &["lace-confectioner-garment"],
    },
    StarterSeedSpec {
        character_id: "urban-tactician",
        clean_room_name: "Kestrel Vane",
        archetype_tag: "urban ether tactician",
        franchise: GameId::Zzz,
        mirror_slug: "yixuan",
        design_prompt: "Original crisp mezzo female voice, alert conversational pacing, dry understated wit, confident tactical callouts.",
        brief_ids: &["urban-tactician-garment", "urban-tactician-voice"],
    },
    StarterSeedSpec {
        character_id: "dawn-champion",
        clean_room_name: "Solaris Champion",
        archetype_tag: "dawn champion",
        franchise: GameId::Hsr,
        mirror_slug: "phainon",
        design_prompt: "Original steady heroic tenor-baritone male voice, earnest forward energy, clean dramatic clarity without strain.",
        brief_ids: &["dawn-champion-arena", "dawn-champion-theme"],
    },
    StarterSeedSpec {
        character_id: "golden-oracle",
        clean_room_name: "Aurelia Threadweaver",
        archetype_tag: "golden-thread oracle",
        franchise: GameId::Hsr,
        mirror_slug: "aglaea",
        design_prompt: "Original serene alto female voice, warm velvet resonance, unhurried regal phrasing, crisp studio close-mic clarity.",
        brief_ids: &["golden-oracle-theme", "golden-oracle-voice"],
    },
];

/// Builds the deterministic starter [`UnifiedAssetSwapRegistry`] linking all 16
/// `ef-asset-prompt-forge` starter replacement briefs to 12 archetype entries
/// ready for offline PMX mirror linking and Dev/Commercial auditing.
pub fn starter_unified_registry() -> Result<UnifiedAssetSwapRegistry, OrchestratorError> {
    let briefs_map: BTreeMap<String, ReplacementBrief> = starter_replacement_briefs()
        .into_iter()
        .map(|brief| (brief.asset_id.clone(), brief))
        .collect();

    let mut registry = UnifiedAssetSwapRegistry::new();
    let mut linked_brief_ids = BTreeSet::new();

    for seed in STARTER_SEEDS {
        let name_violations = lint_text_clean_room("clean_room_name", seed.clean_room_name);
        if let Some(violation) = name_violations.first() {
            return Err(OrchestratorError::CleanRoomViolation {
                character_id: seed.character_id.to_owned(),
                field: "clean_room_name",
                detail: violation.matched_term.clone(),
            });
        }

        let wiki_franchise =
            wiki_franchise_for_game(seed.franchise).unwrap_or(WikiFranchise::HonkaiStarRail);

        let mut model_prompt_pack_id = None;
        let mut voice_prompt_pack_id = None;
        let mut art_slots = Vec::new();
        let mut music_slots = Vec::new();
        let mut prompt_briefs = Vec::new();

        for &brief_id in seed.brief_ids {
            if let Some(brief) = briefs_map.get(brief_id) {
                let pack_id = format!("pp-{}-v1", brief.asset_id);
                let _inserted = linked_brief_ids.insert(brief.asset_id.clone());
                prompt_briefs.push(PromptBriefLink {
                    asset_id: brief.asset_id.clone(),
                    prompt_pack_id: pack_id.clone(),
                    domain: brief.domain,
                    archetype_tag: brief.archetype_tag.clone(),
                    clean_room_title: brief.title.clone(),
                });

                match brief.domain {
                    AssetDomain::CharacterModel3D => {
                        model_prompt_pack_id = Some(pack_id);
                    }
                    AssetDomain::VoiceDesignProfile => {
                        voice_prompt_pack_id = Some(pack_id);
                    }
                    AssetDomain::CardArt2D
                    | AssetDomain::GarmentMaterialPreset
                    | AssetDomain::EnvironmentArena3D => {
                        art_slots.push(CompanionAssetSlot {
                            asset_id: brief.asset_id.clone(),
                            title: brief.title.clone(),
                            domain: brief.domain,
                            prompt_pack_id: pack_id,
                            lifecycle_state: brief.initial_state,
                            temporary_source_ref: brief.temporary_source_ref.clone(),
                            final_artifact_ref: None,
                            final_sha256: None,
                        });
                    }
                    AssetDomain::MusicStemTrack => {
                        music_slots.push(CompanionAssetSlot {
                            asset_id: brief.asset_id.clone(),
                            title: brief.title.clone(),
                            domain: brief.domain,
                            prompt_pack_id: pack_id,
                            lifecycle_state: brief.initial_state,
                            temporary_source_ref: brief.temporary_source_ref.clone(),
                            final_artifact_ref: None,
                            final_sha256: None,
                        });
                    }
                }
            }
        }

        let record = UnifiedCharacterAssetRecord {
            character_id: seed.character_id.to_owned(),
            clean_room_name: seed.clean_room_name.to_owned(),
            archetype_tag: seed.archetype_tag.to_owned(),
            franchise: seed.franchise,
            wiki_franchise,
            model: MirrorModelLink {
                game: seed.franchise,
                mirror_slug: seed.mirror_slug.to_owned(),
                entry_name: None,
                pmx_path: None,
                pmx_exists: false,
                pmx_byte_len: None,
                pmx_sha256: None,
                portrait_exists: false,
                link_status: CharacterAssetLinkStatus::Unlinked,
                lifecycle_state: AssetOriginState::TemporaryMirror,
                prompt_pack_id: model_prompt_pack_id,
                temporary_source_ref: Some(format!(
                    "mirror://{}/{}",
                    seed.franchise.as_str(),
                    seed.mirror_slug
                )),
                final_artifact_ref: None,
                final_sha256: None,
            },
            voice: LinkedVoiceProfile {
                cast_entry: VoiceCastEntry {
                    speaker_id: seed.character_id.to_owned(),
                    display_name: seed.clean_room_name.to_owned(),
                    franchise: wiki_franchise,
                    source_kind: VoiceSourceKind::WikiCloned,
                    non_commercial_only: true,
                    voice_id: None,
                    design_prompt: seed.design_prompt.to_owned(),
                    commercial_fallback_uuid: LOCKED_NARRATOR_FALLBACK_UUID.to_owned(),
                    clips: Vec::new(),
                },
                lifecycle_state: AssetOriginState::TemporaryMirror,
                prompt_pack_id: voice_prompt_pack_id,
                temporary_source_ref: Some(format!(
                    "mirror://dev/voices/{}_placeholder",
                    seed.character_id.replace('-', "_")
                )),
                final_artifact_ref: None,
                final_sha256: None,
            },
            art_slots,
            music_slots,
            prompt_briefs,
        };

        registry.register(record)?;
    }

    debug_assert_eq!(linked_brief_ids.len(), briefs_map.len());
    Ok(registry)
}
