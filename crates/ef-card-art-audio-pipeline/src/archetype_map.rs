//! Typed pure-Rust loader and O(1) lowercase-normalized lookup helper for
//! `assets/art/archetype_card_art_map.json`.
//!
//! Parsing (`from_json_str`) is fully `wasm32`-safe. Filesystem loading
//! (`load_from_path`) is gated to non-WASM targets.

use std::collections::{BTreeMap, HashMap};
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::AssetPipelineError;
use crate::mirror::{validate_relative_path, validate_sha256_hex};

/// Expected schema version for `assets/art/archetype_card_art_map.json`.
pub const ARCHETYPE_ART_MAP_SCHEMA_VERSION: u32 = 1;

/// Verified commercial-safe original art asset reference inside [`ArchetypeArtMap`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchetypeArtEntry {
    /// Logical asset identifier matching `card_art_hydration_manifest.json`.
    pub asset_id: String,
    /// Whether this asset is cleared for `DistributionProfile::Commercial`.
    pub commercial_safe: bool,
    /// Provenance license tier (e.g. `"clean_room_original"`).
    pub license_tier: String,
    /// Lowercase 64-character SHA-256 hex digest.
    pub sha256: String,
    /// Asset slot classification (e.g. `"card_art_2d"`, `"tabletop_emblem"`).
    pub slot_kind: String,
    /// Safe repository-relative asset path.
    pub target_relpath: String,
}

/// Per-archetype card art mapping record inside [`ArchetypeArtMap`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchetypeArtRecord {
    /// Canonical snake_case archetype slug (e.g. `"cedh_turbo_ad_naus"`).
    pub archetype: String,
    /// Verified art entry for the archetype's lead commander.
    pub commander: ArchetypeArtEntry,
    /// Lead commander card name.
    pub commander_name: String,
    /// Default fallback art entry for unmapped cards in this archetype.
    pub default_slot_fallback: ArchetypeArtEntry,
    /// Human-readable display name.
    pub display_name: String,
    /// Signature card name -> verified art entry.
    pub signature_cards: BTreeMap<String, ArchetypeArtEntry>,
}

/// Raw serialized representation of `assets/art/archetype_card_art_map.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RawArchetypeArtMap {
    schema_version: u32,
    pipeline_name: String,
    all_commercial_safe: bool,
    archetype_count: usize,
    unique_mapped_card_count: usize,
    zero_missing_slots: bool,
    archetypes: Vec<ArchetypeArtRecord>,
    basic_lands: BTreeMap<String, ArchetypeArtEntry>,
    core_tokens: BTreeMap<String, ArchetypeArtEntry>,
    core_staples: BTreeMap<String, ArchetypeArtEntry>,
    role_fallbacks: BTreeMap<String, ArchetypeArtEntry>,
}

/// Typed archetype card-art catalog with O(1) lowercase-normalized lookup indices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchetypeArtMap {
    /// Schema version matching [`ARCHETYPE_ART_MAP_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Pipeline identifier.
    pub pipeline_name: String,
    /// `true` iff all entries are cleared for `DistributionProfile::Commercial`.
    pub all_commercial_safe: bool,
    /// Number of declared archetypes.
    pub archetype_count: usize,
    /// Number of unique mapped card names reported by the manifest generator.
    pub unique_mapped_card_count: usize,
    /// `true` iff zero slots are missing.
    pub zero_missing_slots: bool,
    /// Ordered archetype records.
    archetypes: Vec<ArchetypeArtRecord>,
    /// Normalized archetype slug -> index inside `archetypes`.
    archetype_index: HashMap<String, usize>,
    /// Normalized commander name -> art entry.
    commander_lookup: HashMap<String, ArchetypeArtEntry>,
    /// Normalized signature card name -> art entry.
    signature_lookup: HashMap<String, ArchetypeArtEntry>,
    /// Normalized basic land name -> art entry.
    basic_land_lookup: HashMap<String, ArchetypeArtEntry>,
    /// Normalized core token name -> art entry.
    token_lookup: HashMap<String, ArchetypeArtEntry>,
    /// Normalized core staple name -> art entry.
    staple_lookup: HashMap<String, ArchetypeArtEntry>,
    /// Normalized role name -> fallback art entry.
    role_fallback_lookup: HashMap<String, ArchetypeArtEntry>,
}

fn norm_key(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}

fn validate_entry(label: &str, entry: &ArchetypeArtEntry) -> Result<(), AssetPipelineError> {
    if entry.asset_id.trim().is_empty() {
        return Err(AssetPipelineError::InvalidPath {
            path: label.to_owned(),
            reason: "empty asset_id".to_owned(),
        });
    }
    validate_sha256_hex(&entry.asset_id, &entry.sha256)?;
    validate_relative_path(&entry.target_relpath)?;
    Ok(())
}

impl ArchetypeArtMap {
    /// Parses and validates an [`ArchetypeArtMap`] from JSON text (fully `wasm32`-safe).
    pub fn from_json_str(raw: &str) -> Result<Self, AssetPipelineError> {
        let parsed: RawArchetypeArtMap =
            serde_json::from_str(raw).map_err(|source| AssetPipelineError::Serialization {
                context: "archetype_art_map_deserialize",
                source,
            })?;
        if parsed.schema_version != ARCHETYPE_ART_MAP_SCHEMA_VERSION {
            return Err(AssetPipelineError::InvalidPath {
                path: "archetype_card_art_map.schema_version".to_owned(),
                reason: format!(
                    "unsupported schema_version {} (expected {ARCHETYPE_ART_MAP_SCHEMA_VERSION})",
                    parsed.schema_version
                ),
            });
        }
        if parsed.archetypes.is_empty() {
            return Err(AssetPipelineError::InvalidPath {
                path: "archetype_card_art_map.archetypes".to_owned(),
                reason: "archetypes list must not be empty".to_owned(),
            });
        }
        if parsed.archetypes.len() != parsed.archetype_count {
            return Err(AssetPipelineError::InvalidPath {
                path: "archetype_card_art_map.archetype_count".to_owned(),
                reason: format!(
                    "archetype_count {} does not match archetypes.len() {}",
                    parsed.archetype_count,
                    parsed.archetypes.len()
                ),
            });
        }

        let mut archetype_index = HashMap::with_capacity(parsed.archetypes.len());
        let mut commander_lookup = HashMap::with_capacity(parsed.archetypes.len());
        let mut signature_lookup = HashMap::new();

        for (idx, record) in parsed.archetypes.iter().enumerate() {
            let slug = norm_key(&record.archetype);
            if slug.is_empty() {
                return Err(AssetPipelineError::InvalidPath {
                    path: "archetype_card_art_map.archetype".to_owned(),
                    reason: "empty archetype slug".to_owned(),
                });
            }
            if archetype_index.insert(slug.clone(), idx).is_some() {
                return Err(AssetPipelineError::DuplicateAssetEntry {
                    asset_id: format!("archetype:{slug}"),
                });
            }
            validate_entry(&format!("{slug}.commander"), &record.commander)?;
            validate_entry(
                &format!("{slug}.default_slot_fallback"),
                &record.default_slot_fallback,
            )?;
            let _ =
                commander_lookup.insert(norm_key(&record.commander_name), record.commander.clone());
            for (card_name, entry) in &record.signature_cards {
                validate_entry(&format!("{slug}.{card_name}"), entry)?;
                let _ = signature_lookup.insert(norm_key(card_name), entry.clone());
            }
        }

        let mut basic_land_lookup = HashMap::with_capacity(parsed.basic_lands.len());
        for (name, entry) in &parsed.basic_lands {
            validate_entry(&format!("basic_lands.{name}"), entry)?;
            let _ = basic_land_lookup.insert(norm_key(name), entry.clone());
        }

        let mut token_lookup = HashMap::with_capacity(parsed.core_tokens.len());
        for (name, entry) in &parsed.core_tokens {
            validate_entry(&format!("core_tokens.{name}"), entry)?;
            let _ = token_lookup.insert(norm_key(name), entry.clone());
        }

        let mut staple_lookup = HashMap::with_capacity(parsed.core_staples.len());
        for (name, entry) in &parsed.core_staples {
            validate_entry(&format!("core_staples.{name}"), entry)?;
            let _ = staple_lookup.insert(norm_key(name), entry.clone());
        }

        let mut role_fallback_lookup = HashMap::with_capacity(parsed.role_fallbacks.len());
        for (role, entry) in &parsed.role_fallbacks {
            validate_entry(&format!("role_fallbacks.{role}"), entry)?;
            let _ = role_fallback_lookup.insert(norm_key(role), entry.clone());
        }

        Ok(Self {
            schema_version: parsed.schema_version,
            pipeline_name: parsed.pipeline_name,
            all_commercial_safe: parsed.all_commercial_safe,
            archetype_count: parsed.archetype_count,
            unique_mapped_card_count: parsed.unique_mapped_card_count,
            zero_missing_slots: parsed.zero_missing_slots,
            archetypes: parsed.archetypes,
            archetype_index,
            commander_lookup,
            signature_lookup,
            basic_land_lookup,
            token_lookup,
            staple_lookup,
            role_fallback_lookup,
        })
    }

    /// Loads and validates an [`ArchetypeArtMap`] from a local JSON file (non-WASM only).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_from_path(path: &Path) -> Result<Self, AssetPipelineError> {
        let raw = fs::read_to_string(path).map_err(|err| AssetPipelineError::InvalidPath {
            path: path.to_string_lossy().into_owned(),
            reason: format!("failed to read archetype art map: {err}"),
        })?;
        Self::from_json_str(&raw)
    }

    /// Returns all parsed archetype records in manifest order.
    #[must_use]
    pub fn archetypes(&self) -> &[ArchetypeArtRecord] {
        &self.archetypes
    }

    /// O(1) case-insensitive lookup of an archetype record by slug.
    #[must_use]
    pub fn archetype(&self, slug: &str) -> Option<&ArchetypeArtRecord> {
        let &idx = self.archetype_index.get(&norm_key(slug))?;
        self.archetypes.get(idx)
    }

    /// O(1) case-insensitive lookup for a lead commander card name.
    #[must_use]
    pub fn lookup_commander(&self, name: &str) -> Option<&ArchetypeArtEntry> {
        self.commander_lookup.get(&norm_key(name))
    }

    /// O(1) case-insensitive lookup for a signature card name.
    #[must_use]
    pub fn lookup_signature_card(&self, name: &str) -> Option<&ArchetypeArtEntry> {
        self.signature_lookup.get(&norm_key(name))
    }

    /// O(1) case-insensitive lookup for a basic land name.
    #[must_use]
    pub fn lookup_basic_land(&self, name: &str) -> Option<&ArchetypeArtEntry> {
        self.basic_land_lookup.get(&norm_key(name))
    }

    /// O(1) case-insensitive lookup for a core token name.
    #[must_use]
    pub fn lookup_token(&self, name: &str) -> Option<&ArchetypeArtEntry> {
        self.token_lookup.get(&norm_key(name))
    }

    /// O(1) case-insensitive lookup for a core staple card name.
    #[must_use]
    pub fn lookup_staple(&self, name: &str) -> Option<&ArchetypeArtEntry> {
        self.staple_lookup.get(&norm_key(name))
    }

    /// O(1) case-insensitive lookup for an archetype's default fallback entry.
    #[must_use]
    pub fn lookup_archetype_default(&self, slug: &str) -> Option<&ArchetypeArtEntry> {
        self.archetype(slug).map(|r| &r.default_slot_fallback)
    }

    /// O(1) case-insensitive lookup for a card-role fallback entry.
    #[must_use]
    pub fn lookup_role_fallback(&self, role: &str) -> Option<&ArchetypeArtEntry> {
        self.role_fallback_lookup.get(&norm_key(role))
    }

    /// Deterministic O(1) multi-tier resolution across:
    /// 1. Lead commander name
    /// 2. Signature card name
    /// 3. Core staple name
    /// 4. Basic land name
    /// 5. Core token name
    /// 6. Optional archetype default fallback
    /// 7. Optional role fallback
    /// 8. `"default"` role fallback
    #[must_use]
    pub fn resolve_card(
        &self,
        card_name: &str,
        archetype_slug: Option<&str>,
        role: Option<&str>,
    ) -> Option<&ArchetypeArtEntry> {
        self.lookup_commander(card_name)
            .or_else(|| self.lookup_signature_card(card_name))
            .or_else(|| self.lookup_staple(card_name))
            .or_else(|| self.lookup_basic_land(card_name))
            .or_else(|| self.lookup_token(card_name))
            .or_else(|| archetype_slug.and_then(|s| self.lookup_archetype_default(s)))
            .or_else(|| role.and_then(|r| self.lookup_role_fallback(r)))
            .or_else(|| self.lookup_role_fallback("default"))
    }
}
