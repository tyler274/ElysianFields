//! Versioned, tamper-evident save envelope with deterministic FNV-1a integrity
//! verification and lossless v1 -> v2 schema migration.

use ef_mtg_deckbuilder::{WildcardBalances, WildcardLedger};
use serde::{Deserialize, Serialize};

use crate::MetaProgressionError;
use crate::ascension::MAX_ASCENSION;
use crate::cosmetics::{
    ActiveLoadout, CosmeticItem, CosmeticKind, MetaProfile, default_cosmetic_catalog,
};
use crate::ladder::{LadderRating, MAX_MMR, MAX_RD, MIN_MMR, MIN_RD, RankTier};

/// Legacy meta-progression save schema version.
pub const SAVE_SCHEMA_VERSION_V1: u32 = 1;

/// Current meta-progression save schema version.
pub const SAVE_SCHEMA_VERSION_V2: u32 = 2;

/// Default schema version written by [`encode_meta_save`].
pub const CURRENT_SAVE_SCHEMA_VERSION: u32 = SAVE_SCHEMA_VERSION_V2;

const FNV1A_64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_64_PRIME: u64 = 0x0100_0000_01b3;
const MAX_META_SAVE_BYTES: usize = 256 * 1024;

/// Versioned tamper-evident persistence envelope wrapping a serialized JSON payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveEnvelope {
    /// Save schema version (`1` for legacy v1, `2` for current v2).
    pub schema_version: u32,
    /// Canonical JSON payload string for the schema version.
    pub payload_json: String,
    /// 64-bit FNV-1a digest binding both `schema_version` and `payload_json`.
    pub digest: u64,
}

/// Legacy v1 player meta-progression payload prior to division/pip ratings and loadouts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetaProfileV1 {
    /// Stable player identifier.
    pub player_id: String,
    /// Cosmetic shard currency balance.
    pub shards: u32,
    /// Player matchmaking rating.
    pub mmr: i32,
    /// Total ranked wins recorded under v1.
    pub wins: u32,
    /// Total ranked losses recorded under v1.
    pub losses: u32,
    /// Highest unlocked Ascension tier under v1.
    pub max_ascension: u8,
    /// Flat list of unlocked cosmetic identifiers.
    pub unlocked_cosmetic_ids: Vec<String>,
    /// Wildcard balances snapshot from v1.
    #[serde(default)]
    pub wildcards: WildcardBalances,
}

/// Computes a deterministic 64-bit FNV-1a digest over `schema_version` and `payload_json`.
#[must_use]
pub fn compute_envelope_digest(schema_version: u32, payload_json: &str) -> u64 {
    let mut hash = FNV1A_64_OFFSET_BASIS;
    for byte in schema_version.to_le_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV1A_64_PRIME);
    }
    hash ^= 0xff;
    hash = hash.wrapping_mul(FNV1A_64_PRIME);
    for byte in payload_json.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV1A_64_PRIME);
    }
    hash
}

/// Encodes a [`MetaProfile`] into a signed v2 [`SaveEnvelope`].
pub fn encode_meta_save(profile: &MetaProfile) -> Result<SaveEnvelope, MetaProgressionError> {
    let payload_json = serde_json::to_string(profile)
        .map_err(|err| MetaProgressionError::Serialization(err.to_string()))?;
    let digest = compute_envelope_digest(CURRENT_SAVE_SCHEMA_VERSION, &payload_json);
    Ok(SaveEnvelope {
        schema_version: CURRENT_SAVE_SCHEMA_VERSION,
        payload_json,
        digest,
    })
}

/// Verifies `envelope`'s integrity digest and decodes it into a current [`MetaProfile`].
///
/// Legacy v1 envelopes are automatically migrated via [`migrate_v1_to_v2`]. Any
/// digest mismatch, malformed JSON payload, or unsupported schema version fails closed.
pub fn decode_and_verify_meta_save(
    envelope: &SaveEnvelope,
) -> Result<MetaProfile, MetaProgressionError> {
    if envelope.payload_json.len() > MAX_META_SAVE_BYTES {
        return Err(MetaProgressionError::Serialization(format!(
            "save payload {} bytes exceeds max {} bytes",
            envelope.payload_json.len(),
            MAX_META_SAVE_BYTES
        )));
    }
    let computed = compute_envelope_digest(envelope.schema_version, &envelope.payload_json);
    if computed != envelope.digest {
        return Err(MetaProgressionError::SaveDigestMismatch {
            expected: envelope.digest,
            actual: computed,
        });
    }

    match envelope.schema_version {
        SAVE_SCHEMA_VERSION_V1 => {
            let v1: MetaProfileV1 = serde_json::from_str(&envelope.payload_json)
                .map_err(|err| MetaProgressionError::Serialization(err.to_string()))?;
            Ok(migrate_v1_to_v2(&v1))
        }
        SAVE_SCHEMA_VERSION_V2 => {
            let mut profile: MetaProfile = serde_json::from_str(&envelope.payload_json)
                .map_err(|err| MetaProgressionError::Serialization(err.to_string()))?;
            if profile.max_ascension > MAX_ASCENSION {
                return Err(MetaProgressionError::InvalidAscensionLevel {
                    level: profile.max_ascension,
                    max: MAX_ASCENSION,
                });
            }
            profile.player_id = strip_control_and_invisible_meta(&profile.player_id);
            profile
                .cosmetics
                .retain(|id, _| !id.trim().is_empty() && !has_control_or_invisible_meta(id));
            profile.ladder.mmr = profile.ladder.mmr.clamp(MIN_MMR, MAX_MMR);
            profile.ladder.rd = profile.ladder.rd.clamp(MIN_RD, MAX_RD);
            profile.ladder.division = match profile.ladder.tier {
                RankTier::Mythic => RankTier::HIGHEST_DIVISION,
                _ => profile
                    .ladder
                    .division
                    .clamp(RankTier::HIGHEST_DIVISION, RankTier::FLOOR_DIVISION),
            };
            profile.ladder.pips = profile.ladder.pips.min(RankTier::PIPS_PER_DIVISION - 1);
            Ok(profile)
        }
        other => Err(MetaProgressionError::UnsupportedSchemaVersion { version: other }),
    }
}

/// Migrates a legacy [`MetaProfileV1`] payload to the current v2 [`MetaProfile`]
/// while preserving shards, wildcards, match records, Ascension tier, and unlocked cosmetics.
#[must_use]
pub fn migrate_v1_to_v2(v1: &MetaProfileV1) -> MetaProfile {
    let clamped_mmr = v1.mmr.clamp(MIN_MMR, MAX_MMR);
    let (tier, division) = RankTier::tier_and_division_for_mmr(clamped_mmr);
    let ladder = LadderRating {
        mmr: clamped_mmr,
        rd: MAX_RD / 2,
        wins: v1.wins,
        losses: v1.losses,
        tier,
        division,
        pips: 0,
    };

    let mut cosmetics = default_cosmetic_catalog();
    for raw_id in &v1.unlocked_cosmetic_ids {
        let id = raw_id.trim();
        if id.is_empty() || has_control_or_invisible_meta(id) {
            continue;
        }
        if let Some(item) = cosmetics.get_mut(id) {
            item.unlocked = true;
        } else {
            // Preserve custom/retired cosmetic unlocks so zero progression is lost.
            cosmetics.insert(
                id.to_owned(),
                CosmeticItem {
                    id: id.to_owned(),
                    kind: CosmeticKind::AvatarFrame,
                    name: format!("Legacy Cosmetic ({id})"),
                    shard_cost: 0,
                    unlocked: true,
                },
            );
        }
    }

    let max_ascension = if v1.max_ascension > MAX_ASCENSION {
        MAX_ASCENSION
    } else {
        v1.max_ascension
    };

    MetaProfile {
        player_id: strip_control_and_invisible_meta(&v1.player_id),
        shards: v1.shards,
        wildcards: WildcardLedger::new(v1.wildcards),
        ladder,
        max_ascension,
        cosmetics,
        loadout: ActiveLoadout::default(),
    }
}

fn is_control_or_invisible_meta(ch: char) -> bool {
    let code = ch as u32;
    ch.is_control()
        || matches!(
            code,
            0x00AD
                | 0x061C
                | 0x180E
                | 0x200B..=0x200F
                | 0x202A..=0x202E
                | 0x2060..=0x2069
                | 0xFEFF
        )
}

fn has_control_or_invisible_meta(s: &str) -> bool {
    s.chars().any(is_control_or_invisible_meta)
}

fn strip_control_and_invisible_meta(s: &str) -> String {
    s.chars()
        .filter(|&ch| !is_control_or_invisible_meta(ch))
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Verifies a v1 [`SaveEnvelope`] and re-encodes it as a freshly digested v2 [`SaveEnvelope`].
pub fn migrate_envelope_v1_to_v2(
    envelope: &SaveEnvelope,
) -> Result<SaveEnvelope, MetaProgressionError> {
    if envelope.schema_version != SAVE_SCHEMA_VERSION_V1 {
        return Err(MetaProgressionError::UnsupportedSchemaVersion {
            version: envelope.schema_version,
        });
    }
    let profile = decode_and_verify_meta_save(envelope)?;
    encode_meta_save(&profile)
}
