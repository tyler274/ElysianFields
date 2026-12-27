//! Core domain types for extractable rough minerals, permanent learned
//! lapidary designs, extraction satchels/safe pockets, and card provenance.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ascendancy::{AscendancyGrade, MaterialTier};

/// Default number of safe-pocket slots guaranteed per extraction satchel.
pub const MAX_DEFAULT_SAFE_POCKET: usize = 2;
/// Hard upper bound on safe-pocket capacity to preserve extraction risk.
pub const MAX_SAFE_POCKET_CAPACITY: usize = 4;

/// Twelve real mineral species aligned with the optical profiles in
/// `bevy-gemcut-core` without introducing a crate dependency edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MineralSpecies {
    Diamond,
    Corundum,
    Quartz,
    Emerald,
    Garnet,
    Zircon,
    Sphene,
    Moissanite,
    Yag,
    CubicZirconia,
    Tourmaline,
    Tanzanite,
}

impl MineralSpecies {
    /// Returns a canonical lowercase display slug for the species.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Diamond => "diamond",
            Self::Corundum => "corundum",
            Self::Quartz => "quartz",
            Self::Emerald => "emerald",
            Self::Garnet => "garnet",
            Self::Zircon => "zircon",
            Self::Sphene => "sphene",
            Self::Moissanite => "moissanite",
            Self::Yag => "yag",
            Self::CubicZirconia => "cubic_zirconia",
            Self::Tourmaline => "tourmaline",
            Self::Tanzanite => "tanzanite",
        }
    }
}

/// Quality grade of an uncut rough mineral lot recovered from a raid or duel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MineralGrade {
    Low,
    Standard,
    Fine,
    Specimen,
    Imperial,
}

impl MineralGrade {
    /// Maps a rough mineral grade to its corresponding crafting `MaterialTier`.
    #[must_use]
    pub const fn material_tier(self) -> MaterialTier {
        match self {
            Self::Low => MaterialTier::Common,
            Self::Standard => MaterialTier::Uncommon,
            Self::Fine => MaterialTier::Rare,
            Self::Specimen => MaterialTier::Mythic,
            Self::Imperial => MaterialTier::Relic,
        }
    }
}

/// An extractable rough mineral lot. Carat weight is stored in fixed-point
/// hundredths of a carat (`100` = `1.00 ct`) for cross-platform determinism.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoughMineralLot {
    pub id: u64,
    pub species: MineralSpecies,
    pub grade: MineralGrade,
    pub carat_centi: u32,
    pub origin_zone: String,
}

impl RoughMineralLot {
    /// Constructs a new rough mineral lot.
    #[must_use]
    pub fn new(
        id: u64,
        species: MineralSpecies,
        grade: MineralGrade,
        carat_centi: u32,
        origin_zone: impl Into<String>,
    ) -> Self {
        Self {
            id,
            species,
            grade,
            carat_centi,
            origin_zone: origin_zone.into(),
        }
    }
}

/// Strongly typed identifier for a permanently learned lapidary design.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LearnedDesignId(pub u64);

/// Metadata for a permanently unlocked lapidary facet design.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnedDesignRecord {
    pub id: LearnedDesignId,
    pub name: String,
    pub symmetry_fold: u8,
    pub target_tier: MaterialTier,
    pub acquired_tick: u64,
}

impl LearnedDesignRecord {
    /// Creates a new learned design record.
    #[must_use]
    pub fn new(
        id: LearnedDesignId,
        name: impl Into<String>,
        symmetry_fold: u8,
        target_tier: MaterialTier,
        acquired_tick: u64,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            symmetry_fold: symmetry_fold.max(1),
            target_tier,
            acquired_tick,
        }
    }
}

/// Strongly typed identifier for a permanently learned Master Intaglio Schematic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct MasterIntaglioSchematicId(pub u64);

/// Metadata for a permanently unlocked Master Intaglio Schematic used to carve
/// reverse-pavilion character busts and Essex crystal masterworks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasterIntaglioSchematicRecord {
    pub id: MasterIntaglioSchematicId,
    pub name: String,
    pub subject_slug: String,
    pub min_grade: AscendancyGrade,
    pub essex_capable: bool,
    pub acquired_tick: u64,
}

impl MasterIntaglioSchematicRecord {
    /// Creates a new Master Intaglio Schematic record.
    #[must_use]
    pub fn new(
        id: MasterIntaglioSchematicId,
        name: impl Into<String>,
        subject_slug: impl Into<String>,
        min_grade: AscendancyGrade,
        essex_capable: bool,
        acquired_tick: u64,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            subject_slug: subject_slug.into(),
            min_grade,
            essex_capable,
            acquired_tick,
        }
    }
}

/// Monotonic, append-only permanent archive of learned lapidary designs and
/// Master Intaglio Schematics.
///
/// By construction this type exposes zero removal, clear, drain, or overwrite
/// methods. Once a design or schematic is recorded, it remains present across
/// raid wipes, betrayals, defeats, and ante losses.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LapidaryGrimoire {
    designs: BTreeMap<LearnedDesignId, LearnedDesignRecord>,
    #[serde(default)]
    intaglio_schematics: BTreeMap<MasterIntaglioSchematicId, MasterIntaglioSchematicRecord>,
}

impl LapidaryGrimoire {
    /// Creates an empty grimoire.
    #[must_use]
    pub fn new() -> Self {
        Self {
            designs: BTreeMap::new(),
            intaglio_schematics: BTreeMap::new(),
        }
    }

    /// Permanently learns a design if it is not already present.
    ///
    /// Returns `true` when newly inserted and `false` when already known.
    /// Existing records are never overwritten or removed.
    pub fn learn(&mut self, record: LearnedDesignRecord) -> bool {
        if self.designs.contains_key(&record.id) {
            return false;
        }
        let _ = self.designs.insert(record.id, record);
        true
    }

    /// Permanently learns a Master Intaglio Schematic if it is not already
    /// present. Returns `true` when newly inserted and `false` when already
    /// known. Existing records are never overwritten or removed.
    pub fn learn_intaglio_schematic(&mut self, record: MasterIntaglioSchematicRecord) -> bool {
        if self.intaglio_schematics.contains_key(&record.id) {
            return false;
        }
        let _ = self.intaglio_schematics.insert(record.id, record);
        true
    }

    /// Returns `true` if `id` has been permanently learned.
    #[must_use]
    pub fn contains(&self, id: LearnedDesignId) -> bool {
        self.designs.contains_key(&id)
    }

    /// Returns `true` if Master Intaglio Schematic `id` has been permanently learned.
    #[must_use]
    pub fn contains_intaglio_schematic(&self, id: MasterIntaglioSchematicId) -> bool {
        self.intaglio_schematics.contains_key(&id)
    }

    /// Fetches a permanently learned design record by ID.
    #[must_use]
    pub fn get(&self, id: LearnedDesignId) -> Option<&LearnedDesignRecord> {
        self.designs.get(&id)
    }

    /// Fetches a permanently learned Master Intaglio Schematic by ID.
    #[must_use]
    pub fn get_intaglio_schematic(
        &self,
        id: MasterIntaglioSchematicId,
    ) -> Option<&MasterIntaglioSchematicRecord> {
        self.intaglio_schematics.get(&id)
    }

    /// Returns the total number of learned designs.
    #[must_use]
    pub fn len(&self) -> usize {
        self.designs.len()
    }

    /// Returns the total number of learned Master Intaglio Schematics.
    #[must_use]
    pub fn intaglio_schematic_len(&self) -> usize {
        self.intaglio_schematics.len()
    }

    /// Returns `true` if no designs have been learned yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.designs.is_empty()
    }

    /// Returns `true` when at least one Essex-capable Master Intaglio Schematic
    /// has been permanently learned.
    #[must_use]
    pub fn has_essex_capable_schematic(&self) -> bool {
        self.intaglio_schematics.values().any(|s| s.essex_capable)
    }

    /// Returns a sorted snapshot of all learned design IDs.
    #[must_use]
    pub fn ids(&self) -> Vec<LearnedDesignId> {
        self.designs.keys().copied().collect()
    }

    /// Returns a sorted snapshot of all learned Master Intaglio Schematic IDs.
    #[must_use]
    pub fn intaglio_schematic_ids(&self) -> Vec<MasterIntaglioSchematicId> {
        self.intaglio_schematics.keys().copied().collect()
    }

    /// Iterates over all learned design records in deterministic ID order.
    pub fn records(&self) -> impl Iterator<Item = &LearnedDesignRecord> {
        self.designs.values()
    }

    /// Iterates over all learned Master Intaglio Schematics in deterministic ID order.
    pub fn intaglio_schematics(&self) -> impl Iterator<Item = &MasterIntaglioSchematicRecord> {
        self.intaglio_schematics.values()
    }

    /// Returns `true` when every design ID and Master Intaglio Schematic ID in
    /// `earlier` is still present in `self`.
    #[must_use]
    pub fn is_superset_of(&self, earlier: &Self) -> bool {
        earlier.designs.keys().all(|id| self.contains(*id))
            && earlier
                .intaglio_schematics
                .keys()
                .all(|id| self.contains_intaglio_schematic(*id))
    }
}

/// Errors returned by [`ExtractionSatchel`] operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SatchelError {
    #[error("rough mineral lot {lot_id} was not found in the expected container")]
    LotNotFound { lot_id: u64 },
    #[error("safe pocket is full (capacity {capacity})")]
    SafePocketFull { capacity: usize },
}

/// Three-tier mineral storage separating secured stash lots, at-risk raid
/// satchel lots, and fixed-capacity safe-pocket slots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractionSatchel {
    secured_stash: Vec<RoughMineralLot>,
    raid_satchel: Vec<RoughMineralLot>,
    safe_pocket: Vec<RoughMineralLot>,
    safe_pocket_capacity: usize,
}

impl Default for ExtractionSatchel {
    fn default() -> Self {
        Self::new(MAX_DEFAULT_SAFE_POCKET)
    }
}

impl ExtractionSatchel {
    /// Creates an empty satchel with safe-pocket capacity clamped to
    /// `MAX_SAFE_POCKET_CAPACITY`.
    #[must_use]
    pub fn new(safe_pocket_capacity: usize) -> Self {
        Self {
            secured_stash: Vec::new(),
            raid_satchel: Vec::new(),
            safe_pocket: Vec::new(),
            safe_pocket_capacity: safe_pocket_capacity.min(MAX_SAFE_POCKET_CAPACITY),
        }
    }

    /// Creates an empty satchel using [`MAX_DEFAULT_SAFE_POCKET`].
    #[must_use]
    pub fn with_default_pocket() -> Self {
        Self::default()
    }

    /// Adds a freshly looted rough mineral to the unsecured raid satchel.
    pub fn loot_to_satchel(&mut self, lot: RoughMineralLot) {
        self.raid_satchel.push(lot);
    }

    /// Adds an already-secured mineral directly to the permanent stash.
    pub fn deposit_secured(&mut self, lot: RoughMineralLot) {
        self.secured_stash.push(lot);
    }

    /// Moves a lot from the unsecured raid satchel into the safe pocket.
    pub fn move_satchel_to_safe_pocket(&mut self, lot_id: u64) -> Result<(), SatchelError> {
        if self.safe_pocket.len() >= self.safe_pocket_capacity {
            return Err(SatchelError::SafePocketFull {
                capacity: self.safe_pocket_capacity,
            });
        }
        let pos = self
            .raid_satchel
            .iter()
            .position(|lot| lot.id == lot_id)
            .ok_or(SatchelError::LotNotFound { lot_id })?;
        let lot = self.raid_satchel.remove(pos);
        self.safe_pocket.push(lot);
        Ok(())
    }

    /// Moves a lot from the safe pocket back into the unsecured raid satchel.
    pub fn move_safe_pocket_to_satchel(&mut self, lot_id: u64) -> Result<(), SatchelError> {
        let pos = self
            .safe_pocket
            .iter()
            .position(|lot| lot.id == lot_id)
            .ok_or(SatchelError::LotNotFound { lot_id })?;
        let lot = self.safe_pocket.remove(pos);
        self.raid_satchel.push(lot);
        Ok(())
    }

    /// Safely extracts all lots from both the raid satchel and the safe pocket
    /// into the secured stash, returning the newly extracted lots.
    pub fn extract(&mut self) -> Vec<RoughMineralLot> {
        let mut extracted = Vec::with_capacity(
            self.raid_satchel
                .len()
                .saturating_add(self.safe_pocket.len()),
        );
        extracted.append(&mut self.raid_satchel);
        extracted.append(&mut self.safe_pocket);
        self.secured_stash.extend(extracted.iter().cloned());
        extracted
    }

    /// Resolves a raid wipe, defeat, or betrayal event.
    ///
    /// Only unsecured `raid_satchel` lots are dropped and returned for looting.
    /// Both `safe_pocket` and `secured_stash` remain intact.
    pub fn wipe_and_drop(&mut self) -> Vec<RoughMineralLot> {
        std::mem::take(&mut self.raid_satchel)
    }

    /// Consumes a secured mineral lot from `secured_stash` for crafting at the
    /// Lapidary Bench. Unsecured raid-satchel lots cannot be consumed directly.
    pub fn consume_secured(&mut self, lot_id: u64) -> Result<RoughMineralLot, SatchelError> {
        let pos = self
            .secured_stash
            .iter()
            .position(|lot| lot.id == lot_id)
            .ok_or(SatchelError::LotNotFound { lot_id })?;
        Ok(self.secured_stash.remove(pos))
    }

    /// Read-only view of safely extracted minerals available for forging.
    #[must_use]
    pub fn secured_stash(&self) -> &[RoughMineralLot] {
        &self.secured_stash
    }

    /// Read-only view of unsecured minerals currently at risk in the raid.
    #[must_use]
    pub fn raid_satchel(&self) -> &[RoughMineralLot] {
        &self.raid_satchel
    }

    /// Read-only view of protected minerals stored in the safe pocket.
    #[must_use]
    pub fn safe_pocket(&self) -> &[RoughMineralLot] {
        &self.safe_pocket
    }

    /// Configured safe-pocket slot cap (always `<= MAX_SAFE_POCKET_CAPACITY`).
    #[must_use]
    pub const fn safe_pocket_capacity(&self) -> usize {
        self.safe_pocket_capacity
    }

    /// Remaining open slots in the safe pocket.
    #[must_use]
    pub fn safe_pocket_remaining(&self) -> usize {
        self.safe_pocket_capacity
            .saturating_sub(self.safe_pocket.len())
    }
}

/// Ownership provenance governing transferability, ante eligibility, and
/// tournament format normalization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardProvenance {
    /// Starter deck floor card. Mathematically immune to ante, trade, theft,
    /// betrayal, drop, or sacrifice.
    SoulboundStarter,
    /// Non-starter card earned through play. Eligible for trade and opt-in
    /// ante provided the owner's legal starter deck floor remains `>= 1`.
    EarnedTradable,
    /// Gem-forged variant created at the Lapidary Bench from a secured rough
    /// mineral and a permanently learned design.
    ForgedVariant,
}

/// Transfer-like actions guarded by card provenance rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferAction {
    AnteWager,
    Trade,
    Theft,
    BetrayalDrop,
    RaidWipeDrop,
    Sacrifice,
}

impl CardProvenance {
    /// Returns `true` when this provenance is unlosable starter-deck stock.
    #[must_use]
    pub const fn is_soulbound(self) -> bool {
        matches!(self, Self::SoulboundStarter)
    }

    /// Returns `true` when this provenance may ever leave a player's vault
    /// under explicit rules.
    #[must_use]
    pub const fn is_transferable(self) -> bool {
        !self.is_soulbound()
    }

    /// Returns `true` for cards forged at the Lapidary Bench.
    #[must_use]
    pub const fn is_forged(self) -> bool {
        matches!(self, Self::ForgedVariant)
    }

    /// Checks whether `action` is legally permitted for a card with this
    /// provenance. `SoulboundStarter` returns `false` for every action.
    #[must_use]
    pub const fn allows_action(self, action: TransferAction) -> bool {
        let _ = action;
        !self.is_soulbound()
    }
}

/// A concrete card instance held in a player's vault or offered as an ante stake.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedCard {
    pub instance_id: u64,
    pub base_card_id: String,
    pub provenance: CardProvenance,
    pub starter_deck_id: Option<u64>,
    pub forged_grade: Option<AscendancyGrade>,
}

impl OwnedCard {
    /// Creates a new owned card instance.
    #[must_use]
    pub fn new(
        instance_id: u64,
        base_card_id: impl Into<String>,
        provenance: CardProvenance,
        starter_deck_id: Option<u64>,
        forged_grade: Option<AscendancyGrade>,
    ) -> Self {
        Self {
            instance_id,
            base_card_id: base_card_id.into(),
            provenance,
            starter_deck_id,
            forged_grade,
        }
    }

    /// Convenience constructor for an unlosable starter-deck card.
    #[must_use]
    pub fn soulbound_starter(
        instance_id: u64,
        base_card_id: impl Into<String>,
        starter_deck_id: u64,
    ) -> Self {
        Self::new(
            instance_id,
            base_card_id,
            CardProvenance::SoulboundStarter,
            Some(starter_deck_id),
            None,
        )
    }

    /// Convenience constructor for a transferable earned card.
    #[must_use]
    pub fn earned_tradable(instance_id: u64, base_card_id: impl Into<String>) -> Self {
        Self::new(
            instance_id,
            base_card_id,
            CardProvenance::EarnedTradable,
            None,
            None,
        )
    }

    /// Returns `true` when this card is soulbound starter stock.
    #[must_use]
    pub const fn is_soulbound(&self) -> bool {
        self.provenance.is_soulbound()
    }

    /// Returns `true` when this card may be staked in an opt-in ante proposal.
    #[must_use]
    pub const fn can_be_wagered(&self) -> bool {
        self.provenance.allows_action(TransferAction::AnteWager)
    }

    /// Returns `true` when this card may be traded to another player.
    #[must_use]
    pub const fn can_be_traded(&self) -> bool {
        self.provenance.allows_action(TransferAction::Trade)
    }

    /// Returns `true` when this card could drop on raid wipe or betrayal.
    #[must_use]
    pub const fn can_be_dropped(&self) -> bool {
        self.provenance.allows_action(TransferAction::BetrayalDrop)
    }
}

/// Type of extraction encounter being executed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractionZoneKind {
    Solo,
    CoOp,
    PvPvE,
}

/// Cause of an unsuccessful raid ending in a satchel wipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaidLossReason {
    Defeat,
    EnvironmentalWipe,
    RaccoonBetrayal,
    ExtractionTimeout,
}

/// Summary emitted after resolving a raid wipe against a player vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WipeOutcome {
    pub reason: RaidLossReason,
    pub dropped_minerals: Vec<RoughMineralLot>,
    pub preserved_safe_pocket_count: usize,
    pub preserved_secured_count: usize,
    pub preserved_design_count: usize,
    pub preserved_soulbound_card_count: usize,
    pub legal_starter_deck_count: usize,
}
