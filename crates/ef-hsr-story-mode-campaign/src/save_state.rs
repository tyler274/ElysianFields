//! Serializable, FNV-1a 64-bit checksummed `CampaignSaveState` compatible with
//! `SaveProfileV1` JSON persistence.

use std::collections::{BTreeMap, BTreeSet};

use ef_design_workbench::fnv1a_64;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::catalog::{CAMPAIGN_CHAPTER_COUNT, PlanetaryChapterId};
use crate::session::CampaignError;

/// Current JSON schema version for [`CampaignSaveState`].
pub const CAMPAIGN_SAVE_SCHEMA_V1: u32 = 1;

/// Maximum serialized JSON payload accepted during load (`64 KiB`).
pub const MAX_CAMPAIGN_SAVE_BYTES: usize = 64 * 1024;

/// Maximum UTF-8 byte length permitted for `player_id`.
pub const MAX_PLAYER_ID_BYTES: usize = 128;

/// Bitmask covering the 6 canonical planetary chapter clear bits (`bits 0..6`).
pub const CAMPAIGN_CLEAR_VALID_MASK: u32 = (1_u32 << CAMPAIGN_CHAPTER_COUNT) - 1;

/// Checksummed campaign progression record designed for seamless JSON embedding
/// alongside `SaveProfileV1` (`campaign_clear_bitset`, `unlocked_decks`,
/// `unlocked_cosmetics`, `revision`, and `checksum_fnv1a64`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignSaveState {
    /// Explicit schema version (must equal [`CAMPAIGN_SAVE_SCHEMA_V1`]).
    pub schema_version: u32,
    /// Stable non-empty player identifier.
    pub player_id: String,
    /// Clear bitset matching `SaveProfileV1::campaign_clear_bitset` (`bits 0..6`).
    pub campaign_clear_bitset: u32,
    /// Cleared individual story node IDs across all 18 nodes.
    pub cleared_node_ids: BTreeSet<String>,
    /// Unlocked deck preset / precon IDs (matches `SaveProfileV1::unlocked_decks`).
    pub unlocked_decks: BTreeSet<String>,
    /// Unlocked signature card definition IDs earned from cleared chapters.
    pub unlocked_card_ids: BTreeSet<String>,
    /// Unlocked bonus relic IDs earned from cleared chapters.
    pub unlocked_relic_ids: BTreeSet<String>,
    /// Unlocked cosmetic IDs (matches `SaveProfileV1::unlocked_cosmetics`).
    pub unlocked_cosmetics: BTreeSet<String>,
    /// Earned Cosmic Fragments currency balance.
    pub cosmic_fragments: u32,
    /// Replay count per cleared chapter slug.
    pub chapter_clear_counts: BTreeMap<String, u32>,
    /// Best (lowest) turn count achieved when defeating each chapter boss.
    pub chapter_best_turns: BTreeMap<String, u32>,
    /// Last active planetary chapter selected by the player.
    pub active_chapter: PlanetaryChapterId,
    /// Monotonic revision bumped on every progression write.
    pub revision: u64,
    /// FNV-1a 64-bit integrity checksum over canonical JSON (with checksum zeroed).
    pub checksum_fnv1a64: u64,
}

impl CampaignSaveState {
    /// Creates a fresh, sealed save state for `player_id`.
    pub fn new_default(player_id: impl Into<String>) -> Result<Self, CampaignError> {
        let player_id = player_id.into();
        validate_player_id(&player_id)?;

        let mut unlocked_decks = BTreeSet::new();
        unlocked_decks.insert("starter-astral-express".to_owned());

        let mut state = Self {
            schema_version: CAMPAIGN_SAVE_SCHEMA_V1,
            player_id,
            campaign_clear_bitset: 0,
            cleared_node_ids: BTreeSet::new(),
            unlocked_decks,
            unlocked_card_ids: BTreeSet::new(),
            unlocked_relic_ids: BTreeSet::new(),
            unlocked_cosmetics: BTreeSet::new(),
            cosmic_fragments: 0,
            chapter_clear_counts: BTreeMap::new(),
            chapter_best_turns: BTreeMap::new(),
            active_chapter: PlanetaryChapterId::HertaSpaceStation,
            revision: 0,
            checksum_fnv1a64: 0,
        };
        let _ = state.reseal()?;
        Ok(state)
    }

    /// Returns `true` when `chapter` is marked cleared in `campaign_clear_bitset`.
    #[must_use]
    pub const fn is_chapter_cleared(&self, chapter: PlanetaryChapterId) -> bool {
        (self.campaign_clear_bitset & chapter.clear_bit()) != 0
    }

    /// Number of planetary chapters cleared (`0..=6`).
    #[must_use]
    pub const fn cleared_chapter_count(&self) -> u32 {
        (self.campaign_clear_bitset & CAMPAIGN_CLEAR_VALID_MASK).count_ones()
    }

    /// Marks `chapter` as cleared in `campaign_clear_bitset`.
    pub fn mark_chapter_cleared(&mut self, chapter: PlanetaryChapterId) {
        self.campaign_clear_bitset |= chapter.clear_bit();
    }

    /// Computes the deterministic FNV-1a 64-bit checksum with `checksum_fnv1a64` zeroed.
    pub fn compute_checksum(&self) -> Result<u64, CampaignError> {
        let mut canonical = self.clone();
        canonical.checksum_fnv1a64 = 0;
        let bytes = serde_json::to_vec(&canonical)
            .map_err(|e| CampaignError::InvalidSave(format!("json encode failed: {e}")))?;
        Ok(fnv1a_64(&bytes))
    }

    /// Recomputes and stores `checksum_fnv1a64`, returning the new checksum.
    pub fn reseal(&mut self) -> Result<u64, CampaignError> {
        let sum = self.compute_checksum()?;
        self.checksum_fnv1a64 = sum;
        Ok(sum)
    }

    /// Validates schema version, field invariants, and integrity checksum.
    pub fn verify(&self) -> Result<(), CampaignError> {
        if self.schema_version != CAMPAIGN_SAVE_SCHEMA_V1 {
            return Err(CampaignError::InvalidSave(format!(
                "unsupported schema_version {} (expected {CAMPAIGN_SAVE_SCHEMA_V1})",
                self.schema_version
            )));
        }
        validate_player_id(&self.player_id)?;
        if (self.campaign_clear_bitset & !CAMPAIGN_CLEAR_VALID_MASK) != 0 {
            return Err(CampaignError::InvalidSave(format!(
                "unexpected high bits set in campaign_clear_bitset: {:#x}",
                self.campaign_clear_bitset
            )));
        }
        let expected = self.compute_checksum()?;
        if self.checksum_fnv1a64 != expected {
            return Err(CampaignError::ChecksumMismatch {
                expected,
                actual: self.checksum_fnv1a64,
            });
        }
        Ok(())
    }

    /// Serializes this save state as verified, deterministic pretty JSON.
    pub fn to_json_pretty(&self) -> Result<String, CampaignError> {
        self.verify()?;
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| CampaignError::InvalidSave(format!("json encode failed: {e}")))?;
        if json.len() > MAX_CAMPAIGN_SAVE_BYTES {
            return Err(CampaignError::InvalidSave(format!(
                "serialized save ({} bytes) exceeds limit ({MAX_CAMPAIGN_SAVE_BYTES})",
                json.len()
            )));
        }
        Ok(json)
    }

    /// Parses and strictly verifies a JSON-encoded [`CampaignSaveState`].
    pub fn from_json_verified(raw: &str) -> Result<Self, CampaignError> {
        if raw.len() > MAX_CAMPAIGN_SAVE_BYTES {
            return Err(CampaignError::InvalidSave(format!(
                "payload ({} bytes) exceeds limit ({MAX_CAMPAIGN_SAVE_BYTES})",
                raw.len()
            )));
        }
        let state: Self = serde_json::from_str(raw)
            .map_err(|e| CampaignError::InvalidSave(format!("json decode failed: {e}")))?;
        state.verify()?;
        Ok(state)
    }

    /// Merges this campaign's progression fields into a `SaveProfileV1` JSON object,
    /// preserving all other profile fields and resealing the profile's FNV-1a checksum.
    pub fn merge_into_save_profile_json(
        &self,
        profile_json: &str,
    ) -> Result<String, CampaignError> {
        self.verify()?;
        if profile_json.len() > MAX_CAMPAIGN_SAVE_BYTES {
            return Err(CampaignError::InvalidSave(format!(
                "profile payload ({} bytes) exceeds limit ({MAX_CAMPAIGN_SAVE_BYTES})",
                profile_json.len()
            )));
        }
        let mut root: Value = serde_json::from_str(profile_json)
            .map_err(|e| CampaignError::InvalidSave(format!("profile json decode failed: {e}")))?;
        let obj = root.as_object_mut().ok_or_else(|| {
            CampaignError::InvalidSave("profile json must be an object".to_owned())
        })?;

        let existing_bits = obj
            .get("campaign_clear_bitset")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or(0)
            & CAMPAIGN_CLEAR_VALID_MASK;
        obj.insert(
            "campaign_clear_bitset".to_owned(),
            Value::from(existing_bits | (self.campaign_clear_bitset & CAMPAIGN_CLEAR_VALID_MASK)),
        );

        merge_string_set_field(obj, "unlocked_decks", &self.unlocked_decks);
        merge_string_set_field(obj, "unlocked_cosmetics", &self.unlocked_cosmetics);

        let rev = obj.get("revision").and_then(Value::as_u64).unwrap_or(0);
        obj.insert("revision".to_owned(), Value::from(rev.max(self.revision)));
        obj.insert("checksum_fnv1a64".to_owned(), Value::from(0_u64));

        let canonical_bytes = serde_json::to_vec(&root).map_err(|e| {
            CampaignError::InvalidSave(format!("profile canonical encode failed: {e}"))
        })?;
        let checksum = fnv1a_64(&canonical_bytes);
        if let Some(obj) = root.as_object_mut() {
            obj.insert("checksum_fnv1a64".to_owned(), Value::from(checksum));
        }

        serde_json::to_string_pretty(&root)
            .map_err(|e| CampaignError::InvalidSave(format!("profile json encode failed: {e}")))
    }

    /// Reconstructs a baseline [`CampaignSaveState`] from the shared fields of a
    /// `SaveProfileV1` JSON document (`player_id`, `campaign_clear_bitset`,
    /// `unlocked_decks`, `unlocked_cosmetics`, `revision`).
    pub fn import_from_save_profile_json(profile_json: &str) -> Result<Self, CampaignError> {
        if profile_json.len() > MAX_CAMPAIGN_SAVE_BYTES {
            return Err(CampaignError::InvalidSave(format!(
                "profile payload ({} bytes) exceeds limit ({MAX_CAMPAIGN_SAVE_BYTES})",
                profile_json.len()
            )));
        }
        let root: Value = serde_json::from_str(profile_json)
            .map_err(|e| CampaignError::InvalidSave(format!("profile json decode failed: {e}")))?;
        let obj = root.as_object().ok_or_else(|| {
            CampaignError::InvalidSave("profile json must be an object".to_owned())
        })?;
        let player_id = obj
            .get("player_id")
            .and_then(Value::as_str)
            .ok_or_else(|| CampaignError::InvalidSave("profile missing player_id".to_owned()))?;

        let mut state = Self::new_default(player_id)?;
        let bits = obj
            .get("campaign_clear_bitset")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or(0);
        state.campaign_clear_bitset = bits & CAMPAIGN_CLEAR_VALID_MASK;
        read_string_set_field(obj, "unlocked_decks", &mut state.unlocked_decks);
        read_string_set_field(obj, "unlocked_cosmetics", &mut state.unlocked_cosmetics);
        state.revision = obj.get("revision").and_then(Value::as_u64).unwrap_or(0);
        let _ = state.reseal()?;
        Ok(state)
    }
}

fn validate_player_id(player_id: &str) -> Result<(), CampaignError> {
    if player_id.trim().is_empty() {
        return Err(CampaignError::InvalidSave(
            "player_id must not be empty".to_owned(),
        ));
    }
    if player_id.len() > MAX_PLAYER_ID_BYTES {
        return Err(CampaignError::InvalidSave(format!(
            "player_id length {} exceeds limit ({MAX_PLAYER_ID_BYTES})",
            player_id.len()
        )));
    }
    if player_id.chars().any(char::is_control) {
        return Err(CampaignError::InvalidSave(
            "player_id must not contain control characters".to_owned(),
        ));
    }
    Ok(())
}

fn merge_string_set_field(
    obj: &mut serde_json::Map<String, Value>,
    key: &str,
    additions: &BTreeSet<String>,
) {
    let mut merged = BTreeSet::new();
    if let Some(arr) = obj.get(key).and_then(Value::as_array) {
        for item in arr {
            if let Some(s) = item.as_str() {
                merged.insert(s.to_owned());
            }
        }
    }
    for s in additions {
        merged.insert(s.clone());
    }
    let values: Vec<Value> = merged.into_iter().map(Value::String).collect();
    obj.insert(key.to_owned(), Value::Array(values));
}

fn read_string_set_field(
    obj: &serde_json::Map<String, Value>,
    key: &str,
    target: &mut BTreeSet<String>,
) {
    if let Some(arr) = obj.get(key).and_then(Value::as_array) {
        for item in arr {
            if let Some(s) = item.as_str() {
                target.insert(s.to_owned());
            }
        }
    }
}
