//! Pure-Rust local card-art database cache, resolution/style preferences,
//! missing-art download plan builder (zero runtime HTTP), per-card printing
//! overrides, and fail-closed `Commercial` distribution gate.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::audio::DistributionProfile;
use crate::error::AssetPipelineError;
use crate::mirror::{sha256_hex, validate_relative_path, validate_sha256_hex};

/// Schema version for serialized [`CardArtDatabaseCache`] indexes.
pub const CARD_ART_CACHE_SCHEMA_VERSION: u32 = 1;

/// Minimum polite per-request delay enforced on generated download plans (ms).
pub const MIN_CARD_ART_DOWNLOAD_RATE_LIMIT_MS: u64 = 100;

/// Card art rendering and lookup strategy selectable live with zero restarts.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CardArtStylePreference {
    /// Use clean-room HSR AI-generated card artwork only.
    HsrGenerated,
    /// Use locally cached downloaded reference artwork (personal local play only).
    CachedReference,
    /// Prefer HSR AI-generated artwork and fall back to cached reference or procedural art.
    #[default]
    HybridHsrWithFallback,
    /// Render fully offline procedural artwork with zero external assets.
    ProceduralOffline,
}

impl CardArtStylePreference {
    /// Canonical ordered list of all style preferences.
    pub const ALL: [Self; 4] = [
        Self::HsrGenerated,
        Self::CachedReference,
        Self::HybridHsrWithFallback,
        Self::ProceduralOffline,
    ];

    /// Stable pure-ASCII snake_case identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HsrGenerated => "hsr_generated",
            Self::CachedReference => "cached_reference",
            Self::HybridHsrWithFallback => "hybrid_hsr_with_fallback",
            Self::ProceduralOffline => "procedural_offline",
        }
    }

    /// Short human-readable label for settings UI selectors.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::HsrGenerated => "HSR Generated",
            Self::CachedReference => "Cached Reference",
            Self::HybridHsrWithFallback => "Hybrid (HSR + Fallback)",
            Self::ProceduralOffline => "Procedural Offline",
        }
    }

    /// Returns `true` when cached reference art may be selected under `NonCommercial` play.
    #[must_use]
    pub const fn allows_reference_art(self) -> bool {
        matches!(self, Self::CachedReference | Self::HybridHsrWithFallback)
    }
}

impl fmt::Display for CardArtStylePreference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Runtime hot-swappable card-art source mode (zero restart required).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CardArtSourceMode {
    /// Clean-room original HSR artwork only (commercial-safe).
    #[default]
    OriginalHsr,
    /// Local reference card-art cache (non-commercial local play only; fails closed in Commercial).
    ReferenceCache,
    /// Built-in deterministic procedural fallback artwork (zero external assets).
    ProceduralFallback,
}

impl CardArtSourceMode {
    /// Canonical ordered list of all runtime source modes.
    pub const ALL: [Self; 3] = [
        Self::OriginalHsr,
        Self::ReferenceCache,
        Self::ProceduralFallback,
    ];

    /// Stable pure-ASCII snake_case identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OriginalHsr => "original_hsr",
            Self::ReferenceCache => "reference_cache",
            Self::ProceduralFallback => "procedural_fallback",
        }
    }

    /// Short human-readable label for Settings UI selectors.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OriginalHsr => "Original HSR",
            Self::ReferenceCache => "Reference Cache",
            Self::ProceduralFallback => "Procedural Fallback",
        }
    }

    /// Maps this runtime source mode to its corresponding [`CardArtStylePreference`].
    #[must_use]
    pub const fn to_style_preference(self) -> CardArtStylePreference {
        match self {
            Self::OriginalHsr => CardArtStylePreference::HsrGenerated,
            Self::ReferenceCache => CardArtStylePreference::CachedReference,
            Self::ProceduralFallback => CardArtStylePreference::ProceduralOffline,
        }
    }

    /// Maps a [`CardArtStylePreference`] back to the closest runtime [`CardArtSourceMode`].
    #[must_use]
    pub const fn from_style_preference(style: CardArtStylePreference) -> Self {
        match style {
            CardArtStylePreference::HsrGenerated
            | CardArtStylePreference::HybridHsrWithFallback => Self::OriginalHsr,
            CardArtStylePreference::CachedReference => Self::ReferenceCache,
            CardArtStylePreference::ProceduralOffline => Self::ProceduralFallback,
        }
    }
}

impl fmt::Display for CardArtSourceMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Cached card art resolution tier.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CardArtResolution {
    /// Compact thumbnail art (`146x204`).
    Small,
    /// Standard tabletop card art (`488x680`).
    #[default]
    Normal,
    /// High-resolution inspector art (`672x936`).
    Large,
    /// Full-frame borderless art crop (`626x457`).
    ArtCrop,
}

impl CardArtResolution {
    /// Canonical ordered list of all resolution tiers.
    pub const ALL: [Self; 4] = [Self::Small, Self::Normal, Self::Large, Self::ArtCrop];

    /// Stable pure-ASCII snake_case identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Normal => "normal",
            Self::Large => "large",
            Self::ArtCrop => "art_crop",
        }
    }

    /// Canonical `[width, height]` pixel dimensions.
    #[must_use]
    pub const fn dimensions(self) -> [u32; 2] {
        match self {
            Self::Small => [146, 204],
            Self::Normal => [488, 680],
            Self::Large => [672, 936],
            Self::ArtCrop => [626, 457],
        }
    }

    /// Approximate uncompressed RGBA atlas byte footprint per card.
    #[must_use]
    pub const fn estimated_atlas_bytes_per_card(self) -> u64 {
        let [w, h] = self.dimensions();
        (w as u64).saturating_mul(h as u64).saturating_mul(4)
    }
}

impl fmt::Display for CardArtResolution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Provenance origin assigned to every cached card-art record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtOrigin {
    /// Externally downloaded reference art cached locally for personal play only.
    ReferenceDownloaded,
    /// Clean-room original HSR-styled artwork produced by the regeneration forge.
    HsrAiGenerated,
    /// User-supplied custom local card-art pack (personal play only unless cleared).
    CustomPlayerPack,
    /// Built-in deterministic procedural fallback artwork.
    ProceduralFallback,
}

impl ArtOrigin {
    /// Stable pure-ASCII snake_case identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReferenceDownloaded => "reference_downloaded",
            Self::HsrAiGenerated => "hsr_ai_generated",
            Self::CustomPlayerPack => "custom_player_pack",
            Self::ProceduralFallback => "procedural_fallback",
        }
    }

    /// Returns `true` iff this origin is allowed in `DistributionProfile::Commercial`.
    #[must_use]
    pub const fn is_commercial_allowed(self) -> bool {
        matches!(self, Self::HsrAiGenerated | Self::ProceduralFallback)
    }
}

impl fmt::Display for ArtOrigin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Normalizes a card name into a deterministic lowercase pure-ASCII lookup token.
#[must_use]
pub fn normalize_card_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_space = false;
        } else if (ch.is_ascii_whitespace() || ch == '-' || ch == '_') && !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    while out.ends_with(' ') {
        let _ = out.pop();
    }
    out
}

/// Composite lookup key indexing a cached card-art entry.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CardArtCacheKey {
    /// Normalized lowercase ASCII card name.
    pub card_name_norm: String,
    /// Lowercase set code (e.g. `"blb"`, `"hbl"`).
    pub set_code: String,
    /// Collector number string (e.g. `"42"`, `"101a"`).
    pub collector_number: String,
    /// Face index (`0` for front/single face, `1` for back face of DFCs).
    pub face_idx: u8,
    /// Cached image resolution tier.
    pub resolution: CardArtResolution,
}

impl CardArtCacheKey {
    /// Builds a normalized cache key.
    #[must_use]
    pub fn new(
        card_name: &str,
        set_code: &str,
        collector_number: &str,
        face_idx: u8,
        resolution: CardArtResolution,
    ) -> Self {
        Self {
            card_name_norm: normalize_card_name(card_name),
            set_code: set_code.trim().to_ascii_lowercase(),
            collector_number: collector_number.trim().to_ascii_lowercase(),
            face_idx,
            resolution,
        }
    }

    /// Formats the deterministic `BTreeMap` storage key string.
    #[must_use]
    pub fn to_storage_key(&self) -> String {
        format!(
            "{}|{}|{}|f{}|{}",
            self.card_name_norm,
            self.set_code,
            self.collector_number,
            self.face_idx,
            self.resolution.as_str()
        )
    }

    /// Formats the canonical printing identifier (`"<set_code>:<collector_number>"`).
    #[must_use]
    pub fn printing_id(&self) -> String {
        format!("{}:{}", self.set_code, self.collector_number)
    }
}

/// Single content-addressed entry stored inside [`CardArtDatabaseCache`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardArtCacheEntry {
    /// Composite lookup key.
    pub key: CardArtCacheKey,
    /// Provenance origin controlling Commercial vs NonCommercial eligibility.
    pub origin: ArtOrigin,
    /// Lowercase 64-character SHA-256 hex digest.
    pub sha256: String,
    /// Exact payload byte size.
    pub byte_len: u64,
    /// Safe relative cache path (never an absolute filesystem path).
    pub relative_path: String,
    /// MIME type (e.g. `"image/png"`, `"image/webp"`).
    pub mime_type: String,
    /// Whether the entry's SHA-256 digest was verified against local bytes.
    pub verified: bool,
    /// Optional composition notes forwarded to the HSR AI art regeneration forge.
    pub composition_notes: Option<String>,
}

/// Missing card-art work item queued for offline import or planned hydration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissingArtRequest {
    /// Missing composite cache key.
    pub key: CardArtCacheKey,
    /// Optional oracle or external reference identifier.
    pub oracle_id: Option<String>,
    /// Queue priority (`0` = highest).
    pub priority: u8,
    /// Pure-ASCII reason this entry is queued.
    pub reason: String,
}

/// Source descriptor for building an offline import or resumable bulk download plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtHydrationSource {
    /// Resumable HTTPS bulk/API source specification (metadata only; never executed here).
    RemoteBulkTemplate {
        /// URL template using `{set_code}`, `{collector_number}`, `{resolution}` placeholders.
        url_template: String,
    },
    /// Local read-only directory path relative to the cache root or archive mirror.
    LocalDirectory {
        /// Safe relative directory label.
        relative_dir: String,
    },
    /// Local archive bundle (e.g., `.zip` or `.tar` prepared offline).
    LocalArchive {
        /// Safe relative archive label.
        relative_archive: String,
    },
}

/// Single planned item inside [`CardArtDownloadPlan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardArtDownloadPlanItem {
    /// Target cache key.
    pub key: CardArtCacheKey,
    /// Deterministic storage key.
    pub storage_key: String,
    /// Expanded source URI/path descriptor (never fetched at runtime).
    pub source_locator: String,
    /// Target cache-relative path.
    pub target_relative_path: String,
    /// Queue priority.
    pub priority: u8,
    /// Indicates whether existing partial files may be resumed.
    pub resumable: bool,
}

/// Offline-generated resumable download/import plan with polite rate limiting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardArtDownloadPlan {
    /// Schema version matching [`CARD_ART_CACHE_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Hydration source descriptor.
    pub source: ArtHydrationSource,
    /// Enforced polite delay between sequential requests (`>= 100` ms).
    pub rate_limit_ms: u64,
    /// Whether partial downloads/imports resume by skipping verified SHA-256 entries.
    pub supports_resume: bool,
    /// Guaranteed `true`: this library never performs runtime HTTP calls.
    pub zero_runtime_http: bool,
    /// Estimated total wall time in milliseconds at the configured rate limit.
    pub estimated_min_duration_ms: u64,
    /// Ordered work items.
    pub items: Vec<CardArtDownloadPlanItem>,
}

/// Outcome of resolving a card face under a selected style preference and profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardArtResolutionOutcome {
    /// Requested storage key.
    pub requested_key: String,
    /// Effective style applied after Commercial profile enforcement.
    pub effective_style: CardArtStylePreference,
    /// Matched cached entry when available and permitted.
    pub entry: Option<CardArtCacheEntry>,
    /// True when the resolver fell back to deterministic procedural rendering.
    pub used_procedural_fallback: bool,
    /// True when `Commercial` mode filtered out a `ReferenceDownloaded` / `CustomPlayerPack` entry.
    pub commercial_blocked_reference: bool,
    /// Pure-ASCII rationale.
    pub reason: String,
}

/// Blocking entry reported by [`CardArtDatabaseCache::evaluate_commercial_gate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardArtCommercialBlocker {
    /// Storage key of the rejected cache entry.
    pub storage_key: String,
    /// Origin that caused rejection.
    pub origin: ArtOrigin,
    /// Machine-readable blocker code.
    pub code: String,
    /// Pure-ASCII explanation.
    pub reason: String,
}

/// Gate report evaluating a [`CardArtDatabaseCache`] against a [`DistributionProfile`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardArtCommercialGateReport {
    /// Evaluated distribution profile.
    pub profile: DistributionProfile,
    /// `true` iff zero blockers occurred.
    pub allowed: bool,
    /// Total cache entries inspected.
    pub total_entries: usize,
    /// Count of permitted entries.
    pub allowed_count: usize,
    /// Count of rejected entries (always `0` for `NonCommercial`).
    pub blocker_count: usize,
    /// Sorted list of blocking items.
    pub blockers: Vec<CardArtCommercialBlocker>,
}

/// Coverage breakdown for Settings UI and diagnostics panels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardArtCacheCoverageSummary {
    /// Total requested card-art slots inspected.
    pub total_slots: usize,
    /// Slots satisfied by any cached entry.
    pub cached_count: usize,
    /// Cached HSR AI-generated entries.
    pub hsr_generated_count: usize,
    /// Cached reference downloaded entries.
    pub reference_count: usize,
    /// Cached custom player pack entries.
    pub custom_pack_count: usize,
    /// Cached procedural fallback entries.
    pub procedural_fallback_count: usize,
    /// Requested slots currently absent from the cache.
    pub missing_count: usize,
    /// Total byte size across stored cache entries.
    pub total_bytes: u64,
    /// Integer coverage percentage (`0..=100`).
    pub coverage_pct: u8,
}

/// Deterministic JSON-serializable local card-art index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardArtDatabaseCache {
    /// Schema version (`CARD_ART_CACHE_SCHEMA_VERSION == 1`).
    pub schema_version: u32,
    /// Active art style preference for local lookups.
    pub active_style: CardArtStylePreference,
    /// Active resolution tier preference.
    pub active_resolution: CardArtResolution,
    /// Sorted content-addressed cache entries keyed by [`CardArtCacheKey::to_storage_key`].
    pub entries: BTreeMap<String, CardArtCacheEntry>,
    /// Per-card printing override mapping `card_name_norm` -> `"<set_code>:<collector_number>"`.
    #[serde(default)]
    pub preferred_printing_by_card: BTreeMap<String, String>,
}

impl Default for CardArtDatabaseCache {
    fn default() -> Self {
        Self::new()
    }
}

impl CardArtDatabaseCache {
    /// Creates an empty deterministic card-art database cache.
    #[must_use]
    pub fn new() -> Self {
        Self {
            schema_version: CARD_ART_CACHE_SCHEMA_VERSION,
            active_style: CardArtStylePreference::default(),
            active_resolution: CardArtResolution::default(),
            entries: BTreeMap::new(),
            preferred_printing_by_card: BTreeMap::new(),
        }
    }

    /// Inserts an entry after validating its SHA-256 hex digest and safe relative path.
    pub fn insert(&mut self, entry: CardArtCacheEntry) -> Result<String, AssetPipelineError> {
        let storage_key = entry.key.to_storage_key();
        validate_sha256_hex(&storage_key, &entry.sha256)?;
        validate_relative_path(&entry.relative_path)?;
        let _ = self.entries.insert(storage_key.clone(), entry);
        Ok(storage_key)
    }

    /// Looks up an entry by composite cache key.
    #[must_use]
    pub fn get(&self, key: &CardArtCacheKey) -> Option<&CardArtCacheEntry> {
        self.entries.get(&key.to_storage_key())
    }

    /// Removes an entry by composite cache key.
    pub fn remove(&mut self, key: &CardArtCacheKey) -> Option<CardArtCacheEntry> {
        self.entries.remove(&key.to_storage_key())
    }

    /// Records a per-card printing override (`"<set_code>:<collector_number>"`).
    pub fn set_preferred_printing(&mut self, card_name: &str, set_code: &str, collector_num: &str) {
        let norm = normalize_card_name(card_name);
        let printing = format!(
            "{}:{}",
            set_code.trim().to_ascii_lowercase(),
            collector_num.trim().to_ascii_lowercase()
        );
        let _ = self.preferred_printing_by_card.insert(norm, printing);
    }

    /// Returns the configured printing override (`"<set_code>:<collector_number>"`) if set.
    #[must_use]
    pub fn preferred_printing(&self, card_name: &str) -> Option<&str> {
        let norm = normalize_card_name(card_name);
        self.preferred_printing_by_card
            .get(&norm)
            .map(String::as_str)
    }

    /// Verifies raw local payload bytes against a cached entry's SHA-256 digest.
    /// Marks `entry.verified = true` when matched, or fails closed on mismatch.
    pub fn verify_entry_bytes(
        &mut self,
        key: &CardArtCacheKey,
        bytes: &[u8],
    ) -> Result<bool, AssetPipelineError> {
        let storage_key = key.to_storage_key();
        let entry = self.entries.get_mut(&storage_key).ok_or_else(|| {
            AssetPipelineError::MissingOfflineAsset {
                asset_id: storage_key.clone(),
                expected_sha256: "unspecified".to_owned(),
                mirror_path: "card_art_cache".to_owned(),
            }
        })?;
        let actual = sha256_hex(bytes);
        if actual != entry.sha256 {
            entry.verified = false;
            return Err(AssetPipelineError::Sha256Mismatch {
                asset_id: storage_key,
                expected: entry.sha256.clone(),
                actual,
            });
        }
        entry.verified = true;
        Ok(true)
    }

    /// Checks that every stored entry carries a valid lowercase 64-char SHA-256 digest.
    pub fn verify_all_digests(&self) -> Result<usize, AssetPipelineError> {
        for (storage_key, entry) in &self.entries {
            validate_sha256_hex(storage_key, &entry.sha256)?;
            validate_relative_path(&entry.relative_path)?;
        }
        Ok(self.entries.len())
    }

    /// Returns the active runtime [`CardArtSourceMode`].
    #[must_use]
    pub const fn active_source_mode(&self) -> CardArtSourceMode {
        CardArtSourceMode::from_style_preference(self.active_style)
    }

    /// Hot-swaps the active runtime [`CardArtSourceMode`] with zero restart.
    pub fn set_source_mode(&mut self, mode: CardArtSourceMode) {
        self.active_style = mode.to_style_preference();
    }

    /// Resolves card art for a runtime [`CardArtSourceMode`] under `profile`.
    #[must_use]
    pub fn resolve_for_source_mode(
        &self,
        key: &CardArtCacheKey,
        mode: CardArtSourceMode,
        profile: DistributionProfile,
    ) -> CardArtResolutionOutcome {
        self.resolve_for_style(key, mode.to_style_preference(), profile)
    }

    /// Resolves card art according to `style`, per-card printing overrides, and
    /// fail-closed `DistributionProfile::Commercial` enforcement.
    #[must_use]
    pub fn resolve_for_style(
        &self,
        key: &CardArtCacheKey,
        style: CardArtStylePreference,
        profile: DistributionProfile,
    ) -> CardArtResolutionOutcome {
        let norm_name = normalize_card_name(&key.card_name_norm);
        let (eff_set, eff_col) = if let Some(override_printing) = self
            .preferred_printing_by_card
            .get(&norm_name)
            .and_then(|p| p.split_once(':'))
        {
            (override_printing.0, override_printing.1)
        } else {
            (key.set_code.as_str(), key.collector_number.as_str())
        };
        let face_idx = key.face_idx;
        let resolution = key.resolution;
        let requested_key =
            CardArtCacheKey::new(&norm_name, eff_set, eff_col, face_idx, resolution);
        let storage_key = requested_key.to_storage_key();

        if style == CardArtStylePreference::ProceduralOffline {
            return CardArtResolutionOutcome {
                requested_key: storage_key,
                effective_style: style,
                entry: None,
                used_procedural_fallback: true,
                commercial_blocked_reference: false,
                reason: "procedural_offline mode selected".to_owned(),
            };
        }

        let is_commercial = profile == DistributionProfile::Commercial;
        let find_origin = |target: ArtOrigin| -> Option<&CardArtCacheEntry> {
            self.entries
                .get(&storage_key)
                .filter(|entry| entry.origin == target)
                .or_else(|| {
                    self.entries.values().find(|entry| {
                        entry.key.card_name_norm == norm_name
                            && entry.key.face_idx == face_idx
                            && entry.key.resolution == resolution
                            && entry.origin == target
                    })
                })
        };

        let mut blocked_ref = false;
        let candidates: &[ArtOrigin] = match style {
            CardArtStylePreference::HsrGenerated => &[ArtOrigin::HsrAiGenerated],
            CardArtStylePreference::CachedReference => {
                &[ArtOrigin::ReferenceDownloaded, ArtOrigin::CustomPlayerPack]
            }
            CardArtStylePreference::HybridHsrWithFallback => &[
                ArtOrigin::HsrAiGenerated,
                ArtOrigin::ReferenceDownloaded,
                ArtOrigin::CustomPlayerPack,
                ArtOrigin::ProceduralFallback,
            ],
            CardArtStylePreference::ProceduralOffline => &[],
        };

        for origin in candidates {
            if let Some(found) = find_origin(*origin) {
                if is_commercial && !origin.is_commercial_allowed() {
                    blocked_ref = true;
                    continue;
                }
                return CardArtResolutionOutcome {
                    requested_key: storage_key,
                    effective_style: style,
                    entry: Some(found.clone()),
                    used_procedural_fallback: *origin == ArtOrigin::ProceduralFallback,
                    commercial_blocked_reference: blocked_ref,
                    reason: format!("resolved cached entry with origin '{}'", origin.as_str()),
                };
            }
        }

        let reason = if blocked_ref {
            "commercial profile blocked non-commercial reference art; fell back to procedural"
        } else {
            "no permitted cached art found; fell back to procedural"
        };

        CardArtResolutionOutcome {
            requested_key: storage_key,
            effective_style: style,
            entry: None,
            used_procedural_fallback: true,
            commercial_blocked_reference: blocked_ref,
            reason: reason.to_owned(),
        }
    }

    /// Generates a deterministic deduplicated queue of missing card-art keys.
    #[must_use]
    pub fn missing_art_queue(&self, required_keys: &[CardArtCacheKey]) -> Vec<MissingArtRequest> {
        let mut seen = BTreeSet::new();
        let mut queue = Vec::new();
        for key in required_keys {
            let storage_key = key.to_storage_key();
            if self.entries.contains_key(&storage_key) || !seen.insert(storage_key) {
                continue;
            }
            queue.push(MissingArtRequest {
                key: key.clone(),
                oracle_id: None,
                priority: match key.resolution {
                    CardArtResolution::Normal => 0,
                    CardArtResolution::Small => 1,
                    CardArtResolution::Large => 2,
                    CardArtResolution::ArtCrop => 3,
                },
                reason: "absent from local card-art cache".to_owned(),
            });
        }
        queue.sort_by(|a, b| a.priority.cmp(&b.priority).then_with(|| a.key.cmp(&b.key)));
        queue
    }

    /// Builds an offline resumable download/import plan enforcing `rate_limit_ms >= 100`.
    /// Never performs any network or filesystem I/O.
    #[must_use]
    pub fn build_resumable_download_plan(
        &self,
        missing: &[MissingArtRequest],
        source: ArtHydrationSource,
        requested_rate_limit_ms: u64,
    ) -> CardArtDownloadPlan {
        let rate_limit_ms = requested_rate_limit_ms.max(MIN_CARD_ART_DOWNLOAD_RATE_LIMIT_MS);
        let mut items = Vec::with_capacity(missing.len());

        for req in missing {
            let storage_key = req.key.to_storage_key();
            if let Some(existing) = self.entries.get(&storage_key)
                && existing.verified
            {
                continue;
            }
            let target_relative_path = format!(
                "card_art_cache/{}/{}/{}_f{}.png",
                req.key.resolution.as_str(),
                req.key.set_code,
                req.key.collector_number,
                req.key.face_idx
            );
            let source_locator = match &source {
                ArtHydrationSource::RemoteBulkTemplate { url_template } => url_template
                    .replace("{set_code}", &req.key.set_code)
                    .replace("{collector_number}", &req.key.collector_number)
                    .replace("{resolution}", req.key.resolution.as_str()),
                ArtHydrationSource::LocalDirectory { relative_dir } => format!(
                    "{}/{}/{}_f{}_{}.png",
                    relative_dir.trim_end_matches('/'),
                    req.key.set_code,
                    req.key.collector_number,
                    req.key.face_idx,
                    req.key.resolution.as_str()
                ),
                ArtHydrationSource::LocalArchive { relative_archive } => format!(
                    "{}#/{}/{}_f{}_{}.png",
                    relative_archive,
                    req.key.set_code,
                    req.key.collector_number,
                    req.key.face_idx,
                    req.key.resolution.as_str()
                ),
            };
            items.push(CardArtDownloadPlanItem {
                key: req.key.clone(),
                storage_key,
                source_locator,
                target_relative_path,
                priority: req.priority,
                resumable: true,
            });
        }

        let estimated_min_duration_ms = (items.len() as u64).saturating_mul(rate_limit_ms);
        CardArtDownloadPlan {
            schema_version: CARD_ART_CACHE_SCHEMA_VERSION,
            source,
            rate_limit_ms,
            supports_resume: true,
            zero_runtime_http: true,
            estimated_min_duration_ms,
            items,
        }
    }

    /// Computes cache coverage metrics across `required_keys` (or stored entries if empty).
    #[must_use]
    pub fn coverage_summary(
        &self,
        required_keys: &[CardArtCacheKey],
    ) -> CardArtCacheCoverageSummary {
        let mut hsr_generated_count = 0usize;
        let mut reference_count = 0usize;
        let mut custom_pack_count = 0usize;
        let mut procedural_fallback_count = 0usize;
        let mut total_bytes = 0u64;

        for entry in self.entries.values() {
            match entry.origin {
                ArtOrigin::HsrAiGenerated => hsr_generated_count += 1,
                ArtOrigin::ReferenceDownloaded => reference_count += 1,
                ArtOrigin::CustomPlayerPack => custom_pack_count += 1,
                ArtOrigin::ProceduralFallback => procedural_fallback_count += 1,
            }
            total_bytes = total_bytes.saturating_add(entry.byte_len);
        }

        let (total_slots, cached_count, missing_count) = if required_keys.is_empty() {
            let n = self.entries.len();
            (n, n, 0)
        } else {
            let unique_required: BTreeSet<String> = required_keys
                .iter()
                .map(CardArtCacheKey::to_storage_key)
                .collect();
            let hit = unique_required
                .iter()
                .filter(|key| self.entries.contains_key(*key))
                .count();
            let total = unique_required.len();
            (total, hit, total.saturating_sub(hit))
        };

        let coverage_pct = cached_count
            .saturating_mul(100)
            .checked_div(total_slots)
            .map_or(100, |pct| pct.min(100) as u8);

        CardArtCacheCoverageSummary {
            total_slots,
            cached_count,
            hsr_generated_count,
            reference_count,
            custom_pack_count,
            procedural_fallback_count,
            missing_count,
            total_bytes,
            coverage_pct,
        }
    }

    /// Evaluates the strict `DistributionProfile::Commercial` fail-closed gate.
    ///
    /// - `NonCommercial` (personal local play): permits all 4 origins.
    /// - `Commercial`: permits only `HsrAiGenerated` and `ProceduralFallback`
    ///   with valid SHA-256 digests, rejecting `ReferenceDownloaded` and
    ///   `CustomPlayerPack`.
    #[must_use]
    pub fn evaluate_commercial_gate(
        &self,
        profile: DistributionProfile,
    ) -> CardArtCommercialGateReport {
        let mut allowed_count = 0usize;
        let mut blockers = Vec::new();

        for (storage_key, entry) in &self.entries {
            if profile == DistributionProfile::NonCommercial {
                allowed_count += 1;
                continue;
            }
            match entry.origin {
                ArtOrigin::HsrAiGenerated | ArtOrigin::ProceduralFallback => {
                    if !entry.verified && entry.origin == ArtOrigin::HsrAiGenerated {
                        blockers.push(CardArtCommercialBlocker {
                            storage_key: storage_key.clone(),
                            origin: entry.origin,
                            code: "unverified_sha256".to_owned(),
                            reason: "commercial HSR generated art must pass SHA-256 verification"
                                .to_owned(),
                        });
                    } else {
                        allowed_count += 1;
                    }
                }
                ArtOrigin::ReferenceDownloaded => {
                    blockers.push(CardArtCommercialBlocker {
                        storage_key: storage_key.clone(),
                        origin: entry.origin,
                        code: "reference_art_forbidden_commercial".to_owned(),
                        reason: "downloaded reference art is restricted to personal local play"
                            .to_owned(),
                    });
                }
                ArtOrigin::CustomPlayerPack => {
                    blockers.push(CardArtCommercialBlocker {
                        storage_key: storage_key.clone(),
                        origin: entry.origin,
                        code: "custom_pack_unlicensed_commercial".to_owned(),
                        reason: "custom player packs require commercial licensing before shipping"
                            .to_owned(),
                    });
                }
            }
        }

        let blocker_count = blockers.len();
        CardArtCommercialGateReport {
            profile,
            allowed: blocker_count == 0,
            total_entries: self.entries.len(),
            allowed_count,
            blocker_count,
            blockers,
        }
    }

    /// Serializes the cache index to deterministic pretty JSON.
    pub fn to_json_pretty(&self) -> Result<String, AssetPipelineError> {
        serde_json::to_string_pretty(self).map_err(|source| AssetPipelineError::Serialization {
            context: "card_art_cache_serialize",
            source,
        })
    }

    /// Deserializes a cache index from JSON, validating schema version and digests.
    pub fn from_json_str(raw: &str) -> Result<Self, AssetPipelineError> {
        let parsed: Self =
            serde_json::from_str(raw).map_err(|source| AssetPipelineError::Serialization {
                context: "card_art_cache_deserialize",
                source,
            })?;
        if parsed.schema_version != CARD_ART_CACHE_SCHEMA_VERSION {
            return Err(AssetPipelineError::InvalidPath {
                path: "card_art_cache.schema_version".to_owned(),
                reason: format!(
                    "unsupported schema_version {} (expected {CARD_ART_CACHE_SCHEMA_VERSION})",
                    parsed.schema_version
                ),
            });
        }
        let _ = parsed.verify_all_digests()?;
        Ok(parsed)
    }
}
