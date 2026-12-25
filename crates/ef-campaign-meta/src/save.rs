//! Deterministic FNV-1a checksummed campaign save-file serialization.

use serde::{Deserialize, Serialize};

use crate::CampaignMetaError;
use crate::progression::CampaignState;

/// Supported campaign save-file envelope schema version.
pub const CAMPAIGN_SAVE_SCHEMA_VERSION: &str = "1.0";

const FNV1A_64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_64_PRIME: u64 = 0x0100_0000_01b3;

/// Checksummed persistence envelope wrapping a [`CampaignState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignSaveFile {
    /// Save-file schema version (`"1.0"`).
    pub schema_version: String,
    /// Persistent campaign progression payload.
    pub state: CampaignState,
    /// 64-bit FNV-1a checksum computed over `state`.
    pub checksum_fnv1a: u64,
}

/// Computes a deterministic 64-bit FNV-1a checksum over every field of `state`.
#[must_use]
pub fn fnv1a_state_checksum(state: &CampaignState) -> u64 {
    let mut hasher = Fnv1a64::new();

    hasher.write_u64(state.completed_chapters.len() as u64);
    for chapter_id in &state.completed_chapters {
        hasher.write_str(chapter_id);
    }

    hasher.write_u64(state.completed_worlds.len() as u64);
    for world in &state.completed_worlds {
        hasher.write_byte(world.checksum_tag());
    }

    hasher.write_u64(state.unlocked_aspects.len() as u64);
    for aspect in &state.unlocked_aspects {
        hasher.write_byte(aspect.checksum_tag());
    }

    hasher.write_byte(state.current_world.checksum_tag());
    hasher.write_byte(state.active_aspect.checksum_tag());
    hasher.write_u64(state.total_stage3d_acts_unlocked as u64);

    hasher.finish()
}

/// Serializes `state` inside a schema-tagged, FNV-1a checksummed JSON envelope.
pub fn save_campaign_json(state: &CampaignState) -> Result<String, CampaignMetaError> {
    let save = CampaignSaveFile {
        schema_version: CAMPAIGN_SAVE_SCHEMA_VERSION.to_owned(),
        state: state.clone(),
        checksum_fnv1a: fnv1a_state_checksum(state),
    };
    serde_json::to_string_pretty(&save)
        .map_err(|err| CampaignMetaError::Serialization(err.to_string()))
}

/// Parses and verifies a checksummed campaign save JSON envelope.
///
/// Fails closed on malformed JSON, unsupported `schema_version`, or any
/// FNV-1a checksum mismatch.
pub fn load_and_verify_campaign_json(json: &str) -> Result<CampaignState, CampaignMetaError> {
    let save: CampaignSaveFile = serde_json::from_str(json)
        .map_err(|err| CampaignMetaError::Serialization(err.to_string()))?;

    if save.schema_version != CAMPAIGN_SAVE_SCHEMA_VERSION {
        return Err(CampaignMetaError::UnsupportedSaveSchema {
            expected: CAMPAIGN_SAVE_SCHEMA_VERSION,
            actual: save.schema_version,
        });
    }

    let computed = fnv1a_state_checksum(&save.state);
    if computed != save.checksum_fnv1a {
        return Err(CampaignMetaError::ChecksumMismatch {
            expected: save.checksum_fnv1a,
            actual: computed,
        });
    }

    Ok(save.state)
}

struct Fnv1a64(u64);

impl Fnv1a64 {
    const fn new() -> Self {
        Self(FNV1A_64_OFFSET_BASIS)
    }

    fn write_byte(&mut self, byte: u8) {
        self.0 ^= u64::from(byte);
        self.0 = self.0.wrapping_mul(FNV1A_64_PRIME);
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_byte(byte);
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    fn write_str(&mut self, text: &str) {
        self.write_u64(text.len() as u64);
        self.write_bytes(text.as_bytes());
    }

    const fn finish(self) -> u64 {
        self.0
    }
}
