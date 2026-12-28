//! Extraction satchel, encounter loot, betrayal drop hook, and persistent
//! checksummed JSON profile serialization for PvPvE raids.

use std::collections::BTreeMap;

use ef_lapidary_extraction::{
    LearnedDesignId, LearnedDesignRecord, MasterIntaglioSchematicId, MasterIntaglioSchematicRecord,
    PlayerVault, RaidLossReason, RoughMineralLot, SatchelError, WipeOutcome,
};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Explicit schema version for [`ExtractionVaultProfileV1`] JSON snapshots.
pub const EXTRACTION_PROFILE_SCHEMA_V1: u32 = 1;

/// Maximum permitted raw JSON byte length for [`ExtractionVaultProfileV1::from_json`] (1 MiB).
pub const MAX_EXTRACTION_PROFILE_JSON_BYTES: usize = 1024 * 1024;

/// Errors emitted by PvPvE extraction satchel and profile snapshot operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ExtractionHookError {
    /// Referenced player seat has no registered vault in the extraction bag.
    #[error("no extraction vault registered for seat {0}")]
    VaultNotRegistered(PlayerId),
    /// Requested safe-pocket transfer failed.
    #[error("safe pocket transfer failed: {0}")]
    Satchel(#[from] SatchelError),
}

/// Errors emitted when serializing, loading, or verifying an
/// [`ExtractionVaultProfileV1`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ExtractionProfileError {
    /// Profile schema version does not match [`EXTRACTION_PROFILE_SCHEMA_V1`].
    #[error(
        "unsupported extraction profile schema version {found} (expected {EXTRACTION_PROFILE_SCHEMA_V1})"
    )]
    UnsupportedSchema { found: u32 },
    /// Stored FNV-1a checksum did not match recomputed canonical JSON bytes.
    #[error("extraction profile checksum mismatch: expected {expected:#018x}, found {found:#018x}")]
    ChecksumMismatch { expected: u64, found: u64 },
    /// Player identifier must be non-empty.
    #[error("extraction profile player_id must be non-empty")]
    EmptyPlayerId,
    /// Underlying JSON encoding or decoding failed.
    #[error("extraction profile json error: {0}")]
    Json(String),
}

/// Versioned, FNV-1a 64-bit checksummed persistent profile envelope wrapping a
/// [`PlayerVault`] for `SaveProfile`-compatible JSON roundtrips.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractionVaultProfileV1 {
    /// Explicit schema version (must equal [`EXTRACTION_PROFILE_SCHEMA_V1`]).
    pub schema_version: u32,
    /// Non-empty stable player identifier.
    pub player_id: String,
    /// Monotonic revision counter bumped on each commit.
    pub revision: u64,
    /// Authoritative persistent player vault (grimoire, satchel, decks, forged cards).
    pub vault: PlayerVault,
    /// FNV-1a 64-bit integrity checksum computed with this field zeroed.
    pub checksum_fnv1a64: u64,
}

impl ExtractionVaultProfileV1 {
    /// Constructs a freshly sealed [`ExtractionVaultProfileV1`].
    pub fn new(
        player_id: impl Into<String>,
        revision: u64,
        vault: PlayerVault,
    ) -> Result<Self, ExtractionProfileError> {
        let mut profile = Self {
            schema_version: EXTRACTION_PROFILE_SCHEMA_V1,
            player_id: player_id.into(),
            revision,
            vault,
            checksum_fnv1a64: 0,
        };
        profile.reseal()?;
        Ok(profile)
    }

    /// Recomputes and updates `checksum_fnv1a64` after validating invariants.
    pub fn reseal(&mut self) -> Result<u64, ExtractionProfileError> {
        self.validate_fields()?;
        let checksum = self.compute_checksum()?;
        self.checksum_fnv1a64 = checksum;
        Ok(checksum)
    }

    /// Validates schema version, player ID, vault starter-deck floor, and checksum.
    pub fn verify(&self) -> Result<(), ExtractionProfileError> {
        self.validate_fields()?;
        let expected = self.compute_checksum()?;
        if self.checksum_fnv1a64 != expected {
            return Err(ExtractionProfileError::ChecksumMismatch {
                expected,
                found: self.checksum_fnv1a64,
            });
        }
        Ok(())
    }

    /// Serializes this verified profile to compact deterministic JSON.
    pub fn to_json(&self) -> Result<String, ExtractionProfileError> {
        self.verify()?;
        serde_json::to_string(self).map_err(|err| ExtractionProfileError::Json(err.to_string()))
    }

    /// Serializes this verified profile to human-readable JSON.
    pub fn to_pretty_json(&self) -> Result<String, ExtractionProfileError> {
        self.verify()?;
        serde_json::to_string_pretty(self)
            .map_err(|err| ExtractionProfileError::Json(err.to_string()))
    }

    /// Parses and strictly verifies a JSON snapshot. Fails closed on schema
    /// mismatch, empty player ID, or checksum tampering.
    pub fn from_json(json: &str) -> Result<Self, ExtractionProfileError> {
        if json.len() > MAX_EXTRACTION_PROFILE_JSON_BYTES {
            return Err(ExtractionProfileError::Json(format!(
                "extraction profile byte length {} exceeds limit {MAX_EXTRACTION_PROFILE_JSON_BYTES}",
                json.len()
            )));
        }
        let profile: Self = serde_json::from_str(json)
            .map_err(|err| ExtractionProfileError::Json(err.to_string()))?;
        profile.verify()?;
        Ok(profile)
    }

    fn validate_fields(&self) -> Result<(), ExtractionProfileError> {
        if self.schema_version != EXTRACTION_PROFILE_SCHEMA_V1 {
            return Err(ExtractionProfileError::UnsupportedSchema {
                found: self.schema_version,
            });
        }
        if self.player_id.trim().is_empty() {
            return Err(ExtractionProfileError::EmptyPlayerId);
        }
        if self.player_id.len() > 128
            || self
                .player_id
                .chars()
                .any(ef_core::spoiler_norm::is_control_or_invisible_char)
        {
            return Err(ExtractionProfileError::Json(
                "extraction profile player_id exceeds 128 bytes or contains control/format chars"
                    .to_owned(),
            ));
        }
        Ok(())
    }

    fn compute_checksum(&self) -> Result<u64, ExtractionProfileError> {
        let mut zeroed = self.clone();
        zeroed.checksum_fnv1a64 = 0;
        let canonical = serde_json::to_vec(&zeroed)
            .map_err(|err| ExtractionProfileError::Json(err.to_string()))?;
        Ok(fnv1a_64(&canonical))
    }
}

/// Loot awarded upon winning a PvPvE encounter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncounterLootBundle {
    /// Rough mineral lots placed into the unsecured `raid_satchel`.
    pub rough_minerals: Vec<RoughMineralLot>,
    /// Facet designs permanently learned into `LapidaryGrimoire`.
    pub learned_designs: Vec<LearnedDesignRecord>,
    /// Master Intaglio Schematics permanently learned into `LapidaryGrimoire`.
    pub intaglio_schematics: Vec<MasterIntaglioSchematicRecord>,
}

/// Deterministic summary of loot applied after an encounter win.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncounterLootReport {
    pub player: PlayerId,
    pub looted_mineral_ids: Vec<u64>,
    pub newly_learned_designs: Vec<LearnedDesignId>,
    pub newly_learned_schematics: Vec<MasterIntaglioSchematicId>,
}

/// Result of transferring secured loot after reaching an extraction zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafeExtractionReport {
    pub player: PlayerId,
    pub extracted_minerals: Vec<RoughMineralLot>,
    pub secured_stash_len: usize,
}

/// Result of resolving a wipe or raccoon betrayal against one victim vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BetrayalDropReport {
    pub victim: PlayerId,
    pub betrayer: Option<PlayerId>,
    pub outcome: WipeOutcome,
    pub transferred_to_betrayer: Vec<RoughMineralLot>,
    pub dropped_to_pool: Vec<RoughMineralLot>,
}

/// Applies an encounter win bundle to a single [`PlayerVault`]: rough minerals
/// enter the unsecured `raid_satchel`, while learned designs and Master
/// Intaglio Schematics are permanently added to `LapidaryGrimoire`.
pub fn award_encounter_loot_to_vault(
    player: PlayerId,
    vault: &mut PlayerVault,
    bundle: EncounterLootBundle,
) -> EncounterLootReport {
    let mut looted_mineral_ids = Vec::with_capacity(bundle.rough_minerals.len());
    for lot in bundle.rough_minerals {
        looted_mineral_ids.push(lot.id);
        vault.satchel.loot_to_satchel(lot);
    }

    let mut newly_learned_designs = Vec::new();
    for design in bundle.learned_designs {
        let id = design.id;
        if vault.learn_design(design) {
            newly_learned_designs.push(id);
        }
    }

    let mut newly_learned_schematics = Vec::new();
    for schematic in bundle.intaglio_schematics {
        let id = schematic.id;
        if vault.learn_intaglio_schematic(schematic) {
            newly_learned_schematics.push(id);
        }
    }

    EncounterLootReport {
        player,
        looted_mineral_ids,
        newly_learned_designs,
        newly_learned_schematics,
    }
}

/// Applies a raccoon betrayal wipe directly to a victim vault, transferring
/// ONLY unsecured `raid_satchel` rough minerals to the optional betrayer's
/// raid satchel (or returning them as pool drops when no betrayer vault is
/// supplied). Safe-pocket items, learned designs, master intaglio schematics,
/// secured stash, and soulbound starter decks are guaranteed untouched.
pub fn apply_betrayal_wipe_to_vault(
    victim: PlayerId,
    victim_vault: &mut PlayerVault,
    betrayer: Option<(PlayerId, &mut PlayerVault)>,
    reason: RaidLossReason,
) -> BetrayalDropReport {
    let outcome = victim_vault.handle_raid_wipe(reason);
    let dropped = outcome.dropped_minerals.clone();
    match betrayer {
        Some((betrayer_id, betrayer_vault)) => {
            for lot in &dropped {
                betrayer_vault.satchel.loot_to_satchel(lot.clone());
            }
            BetrayalDropReport {
                victim,
                betrayer: Some(betrayer_id),
                outcome,
                transferred_to_betrayer: dropped,
                dropped_to_pool: Vec::new(),
            }
        }
        None => BetrayalDropReport {
            victim,
            betrayer: None,
            outcome,
            transferred_to_betrayer: Vec::new(),
            dropped_to_pool: dropped,
        },
    }
}

/// Per-raid extraction bag tracking seated players' [`PlayerVault`]s and any
/// unclaimed unsecured rough minerals dropped during wipes or betrayals.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PvPvEExtractionBag {
    vaults: BTreeMap<PlayerId, PlayerVault>,
    dropped_loot_pool: Vec<RoughMineralLot>,
}

impl PvPvEExtractionBag {
    /// Creates an empty extraction bag.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers or replaces the vault bound to `seat`.
    pub fn register_vault(&mut self, seat: PlayerId, vault: PlayerVault) {
        let _ = self.vaults.insert(seat, vault);
    }

    /// Read-only view of all seat IDs registered in this bag.
    #[must_use]
    pub fn seat_ids(&self) -> Vec<PlayerId> {
        self.vaults.keys().copied().collect()
    }

    /// Read-only access to the vault registered for `seat`.
    #[must_use]
    pub fn vault(&self, seat: PlayerId) -> Option<&PlayerVault> {
        self.vaults.get(&seat)
    }

    /// Mutable access to the vault registered for `seat`.
    #[must_use]
    pub fn vault_mut(&mut self, seat: PlayerId) -> Option<&mut PlayerVault> {
        self.vaults.get_mut(&seat)
    }

    /// Read-only slice of unsecured mineral lots dropped to the open raid pool.
    #[must_use]
    pub fn dropped_loot_pool(&self) -> &[RoughMineralLot] {
        &self.dropped_loot_pool
    }

    /// Awards encounter victory loot to `seat`.
    pub fn award_encounter_loot(
        &mut self,
        seat: PlayerId,
        bundle: EncounterLootBundle,
    ) -> Result<EncounterLootReport, ExtractionHookError> {
        let vault = self
            .vaults
            .get_mut(&seat)
            .ok_or(ExtractionHookError::VaultNotRegistered(seat))?;
        Ok(award_encounter_loot_to_vault(seat, vault, bundle))
    }

    /// Moves an unsecured rough mineral lot from `raid_satchel` into the
    /// wipe-protected `safe_pocket` for `seat`.
    pub fn move_to_safe_pocket(
        &mut self,
        seat: PlayerId,
        lot_id: u64,
    ) -> Result<(), ExtractionHookError> {
        let vault = self
            .vaults
            .get_mut(&seat)
            .ok_or(ExtractionHookError::VaultNotRegistered(seat))?;
        vault.satchel.move_satchel_to_safe_pocket(lot_id)?;
        Ok(())
    }

    /// Safely extracts both `raid_satchel` and `safe_pocket` lots into `seat`'s
    /// persistent `secured_stash`.
    pub fn extract_safely(
        &mut self,
        seat: PlayerId,
    ) -> Result<SafeExtractionReport, ExtractionHookError> {
        let vault = self
            .vaults
            .get_mut(&seat)
            .ok_or(ExtractionHookError::VaultNotRegistered(seat))?;
        let extracted_minerals = vault.satchel.extract();
        let secured_stash_len = vault.satchel.secured_stash().len();
        Ok(SafeExtractionReport {
            player: seat,
            extracted_minerals,
            secured_stash_len,
        })
    }

    /// Resolves a wipe or raccoon betrayal for `victim`.
    ///
    /// Only unsecured `raid_satchel` rough minerals drop. When `betrayer` is
    /// `Some(id)` and registered in this bag (and distinct from `victim`),
    /// dropped lots move into the betrayer's unsecured `raid_satchel`. Otherwise
    /// they enter `self.dropped_loot_pool`.
    pub fn resolve_raid_wipe(
        &mut self,
        victim: PlayerId,
        reason: RaidLossReason,
        betrayer: Option<PlayerId>,
    ) -> Result<BetrayalDropReport, ExtractionHookError> {
        let Some(victim_vault) = self.vaults.get_mut(&victim) else {
            return Err(ExtractionHookError::VaultNotRegistered(victim));
        };
        let outcome = victim_vault.handle_raid_wipe(reason);
        let dropped = outcome.dropped_minerals.clone();

        if let Some(betrayer_id) = betrayer
            && betrayer_id != victim
            && let Some(betrayer_vault) = self.vaults.get_mut(&betrayer_id)
        {
            for lot in &dropped {
                betrayer_vault.satchel.loot_to_satchel(lot.clone());
            }
            return Ok(BetrayalDropReport {
                victim,
                betrayer: Some(betrayer_id),
                outcome,
                transferred_to_betrayer: dropped,
                dropped_to_pool: Vec::new(),
            });
        }

        self.dropped_loot_pool.extend(dropped.iter().cloned());
        Ok(BetrayalDropReport {
            victim,
            betrayer,
            outcome,
            transferred_to_betrayer: Vec::new(),
            dropped_to_pool: dropped,
        })
    }

    /// Builds a checksummed [`ExtractionVaultProfileV1`] snapshot for `seat`.
    pub fn snapshot_profile(
        &self,
        seat: PlayerId,
        revision: u64,
    ) -> Result<ExtractionVaultProfileV1, ExtractionProfileError> {
        let Some(vault) = self.vaults.get(&seat) else {
            return Err(ExtractionProfileError::Json(format!(
                "no vault registered for seat {seat}"
            )));
        };
        ExtractionVaultProfileV1::new(vault.owner_id.clone(), revision, vault.clone())
    }
}

use ef_core::digest::fnv1a_64;
