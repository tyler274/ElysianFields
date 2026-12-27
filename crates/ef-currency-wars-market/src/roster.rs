//! Unit pool, shop offers, equipment synthesis, `1* -> 2* -> 3*` cascade Star-Merge,
//! and faction Bond synergies (Bronze / Silver / Gold).
//!
//! Pure integer arithmetic - zero floating-point values anywhere.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::economy::{level_odds, pick_cost_tier};
use crate::error::MarketError;
use crate::ledger::{Fnv1aHasher, MarketRng};

/// Standard number of shop offers presented per refresh.
pub const SHOP_SLOTS: usize = 5;

/// Base number of bench slots before expansion perks.
pub const BASE_BENCH_SLOTS: usize = 9;

/// Maximum synthesized equipment items held by a single unit.
pub const MAX_EQUIPMENT_SLOTS: usize = 3;

/// Base components available for synthesis crafting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EquipmentComponent {
    Blade,
    Aegis,
    Lens,
    Coin,
    Thread,
    Core,
}

impl EquipmentComponent {
    /// Canonical lowercase label for deterministic diagnostics and serialization.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Blade => "blade",
            Self::Aegis => "aegis",
            Self::Lens => "lens",
            Self::Coin => "coin",
            Self::Thread => "thread",
            Self::Core => "core",
        }
    }
}

/// Synthesized item crafted from two [`EquipmentComponent`] pieces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynthesizedItem {
    /// Recipe identifier (order-independent pair key).
    pub recipe_id: String,
    /// Display name.
    pub name: String,
    /// Flat integer attack bonus.
    pub attack_bonus: u32,
    /// Flat integer HP bonus.
    pub hp_bonus: u32,
    /// Flat integer gold-on-kill bonus.
    pub gold_bonus: u64,
}

/// Order-independent integer synthesis combining any two [`EquipmentComponent`] pieces.
#[must_use]
pub fn synthesize_components(a: EquipmentComponent, b: EquipmentComponent) -> SynthesizedItem {
    use EquipmentComponent::{Aegis, Blade, Coin, Core, Lens, Thread};
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let recipe_id = format!("{}+{}", lo.label(), hi.label());

    let (name, attack_bonus, hp_bonus, gold_bonus) = match (lo, hi) {
        (Blade, Blade) => ("Stellar Edge", 36, 0, 0),
        (Blade, Aegis) | (Aegis, Blade) => ("Vanguard Halberd", 18, 220, 0),
        (Blade, Lens) | (Lens, Blade) => ("Astral Scythe", 28, 60, 0),
        (Blade, Coin) | (Coin, Blade) => ("Bounty Ledger", 16, 40, 2),
        (Blade, Thread) | (Thread, Blade) => ("Quickdraw Saber", 24, 90, 0),
        (Blade, Core) | (Core, Blade) => ("Stellaron Greatsword", 32, 120, 0),
        (Aegis, Aegis) => ("Preservation Bulwark", 0, 520, 0),
        (Aegis, Lens) | (Lens, Aegis) => ("Tactical Barrier", 8, 320, 0),
        (Aegis, Coin) | (Coin, Aegis) => ("Vault Plate", 0, 300, 2),
        (Aegis, Thread) | (Thread, Aegis) => ("Silken Cuirass", 4, 340, 0),
        (Aegis, Core) | (Core, Aegis) => ("Aether Reactor", 12, 380, 0),
        (Lens, Lens) => ("Omniscient Monocle", 26, 40, 0),
        (Lens, Coin) | (Coin, Lens) => ("Arbitrage Compass", 12, 60, 3),
        (Lens, Thread) | (Thread, Lens) => ("Foresight Loom", 18, 120, 0),
        (Lens, Core) | (Core, Lens) => ("Erudition Prism", 30, 80, 0),
        (Coin, Coin) => ("Amber Crown", 0, 120, 4),
        (Coin, Thread) | (Thread, Coin) => ("Merchant Tapestry", 8, 140, 2),
        (Coin, Core) | (Core, Coin) => ("Dividend Engine", 10, 160, 3),
        (Thread, Thread) => ("Elation Ribbon", 14, 200, 1),
        (Thread, Core) | (Core, Thread) => ("Harmony Spindle", 18, 240, 0),
        (Core, Core) => ("Aeon Heart", 28, 280, 1),
    };

    SynthesizedItem {
        recipe_id,
        name: name.to_owned(),
        attack_bonus,
        hp_bonus,
        gold_bonus,
    }
}

/// Merge rank of a roster unit (`1*`, `2*`, or `3*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum StarRank {
    /// Base recruited copy.
    One,
    /// Merged from three `1*` copies.
    Two,
    /// Merged from three `2*` copies (`9` base copies total).
    Three,
}

impl StarRank {
    /// Returns the next higher rank, or `None` for `3*`.
    #[must_use]
    pub const fn next_rank(self) -> Option<Self> {
        match self {
            Self::One => Some(Self::Two),
            Self::Two => Some(Self::Three),
            Self::Three => None,
        }
    }

    /// Number of base `1*` copies represented by this star rank.
    #[must_use]
    pub const fn copies_equivalent(self) -> u32 {
        match self {
            Self::One => 1,
            Self::Two => 3,
            Self::Three => 9,
        }
    }

    /// Integer percentage stat scaling applied to unit base attack and HP.
    #[must_use]
    pub const fn stat_multiplier_pct(self) -> u32 {
        match self {
            Self::One => 100,
            Self::Two => 180,
            Self::Three => 320,
        }
    }

    /// Exact integer sell value paid out from the bank when liquidating a unit.
    #[must_use]
    pub const fn sell_value(base_cost: u8, star: Self) -> u64 {
        let cost = base_cost as u64;
        let copies = star.copies_equivalent() as u64;
        match star {
            Self::One => cost,
            Self::Two | Self::Three => {
                let raw = cost * copies;
                if cost > 1 { raw - 1 } else { raw }
            }
        }
    }
}

/// Placement of a roster unit on a player's board or bench.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum UnitPosition {
    /// Frontline deployed unit (counts toward bonds and deployment cap).
    OnField,
    /// Backline deployed unit (counts toward bonds and deployment cap).
    OffField,
    /// Reserve unit excluded from bonds and deployment cap.
    Bench,
}

impl UnitPosition {
    /// Returns `true` when the unit is actively deployed.
    #[must_use]
    pub const fn is_deployed(self) -> bool {
        matches!(self, Self::OnField | Self::OffField)
    }

    /// Priority when choosing which unit survives a Star-Merge (`OnField > OffField > Bench`).
    const fn merge_priority(self) -> u8 {
        match self {
            Self::OnField => 0,
            Self::OffField => 1,
            Self::Bench => 2,
        }
    }
}

/// Faction bond traits evaluated across unique deployed units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BondTrait {
    AstralExpress,
    StellaronHunters,
    Ipc,
    XianzhouAlliance,
    FamilyOfPenacony,
    ChrysosHeirs,
    MaskedFools,
    GeniusSociety,
}

impl BondTrait {
    /// Canonical ordered list of all eight factions.
    pub const ALL: [Self; 8] = [
        Self::AstralExpress,
        Self::StellaronHunters,
        Self::Ipc,
        Self::XianzhouAlliance,
        Self::FamilyOfPenacony,
        Self::ChrysosHeirs,
        Self::MaskedFools,
        Self::GeniusSociety,
    ];
}

/// Activation tier unlocked by unique deployed units sharing a faction bond.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BondTier {
    /// Fewer than `2` unique deployed units.
    Inactive,
    /// `2..=3` unique deployed units.
    Bronze,
    /// `4..=5` unique deployed units.
    Silver,
    /// `6+` unique deployed units.
    Gold,
}

impl BondTier {
    /// Maps unique deployed unit count to its `2 / 4 / 6` faction bond tier.
    #[must_use]
    pub const fn from_count(count: usize) -> Self {
        match count {
            0..=1 => Self::Inactive,
            2..=3 => Self::Bronze,
            4..=5 => Self::Silver,
            _ => Self::Gold,
        }
    }

    /// Next unique unit count required to upgrade this tier, or `None` at `Gold`.
    #[must_use]
    pub const fn next_threshold(self) -> Option<usize> {
        match self {
            Self::Inactive => Some(2),
            Self::Bronze => Some(4),
            Self::Silver => Some(6),
            Self::Gold => None,
        }
    }

    /// Integer percentage combat power bonus granted by this bond tier.
    #[must_use]
    pub const fn power_bonus_pct(self) -> u32 {
        match self {
            Self::Inactive => 0,
            Self::Bronze => 15,
            Self::Silver => 35,
            Self::Gold => 70,
        }
    }

    /// Integer basis-point shield bonus (`10_000 = 100%`).
    #[must_use]
    pub const fn shield_bonus_bps(self) -> u32 {
        match self {
            Self::Inactive => 0,
            Self::Bronze => 800,
            Self::Silver => 1_800,
            Self::Gold => 3_500,
        }
    }
}

/// Evaluated status of a single faction bond across a player's deployed units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BondStatus {
    /// Faction trait evaluated.
    pub faction: BondTrait,
    /// Number of unique deployed `unit_id`s carrying this trait.
    pub unique_deployed_count: usize,
    /// Resolved activation tier (`Inactive`, `Bronze`, `Silver`, `Gold`).
    pub tier: BondTier,
    /// Next unique unit count threshold, if not yet `Gold`.
    pub next_threshold: Option<usize>,
    /// Integer power bonus percentage unlocked.
    pub power_bonus_pct: u32,
    /// Integer shield bonus in basis points unlocked.
    pub shield_bonus_bps: u32,
}

/// Static blueprint for a recruitable unit in the shop and auction pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitTemplate {
    /// Canonical identifier used for Star-Merging and unique bond counting.
    pub unit_id: String,
    /// Display name.
    pub name: String,
    /// Cost tier (`1..=5`).
    pub cost: u8,
    /// Faction bonds granted when deployed.
    pub traits: Vec<BondTrait>,
    /// Base `1*` integer attack stat.
    pub base_attack: u32,
    /// Base `1*` integer HP stat.
    pub base_hp: u32,
}

/// Concrete owned unit instance on a player's board or bench.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RosterUnit {
    /// Monotonic board-local instance identifier.
    pub instance_id: u64,
    /// Template identifier matching [`UnitTemplate::unit_id`].
    pub unit_id: String,
    /// Display name.
    pub name: String,
    /// Cost tier (`1..=5`).
    pub cost: u8,
    /// Current merge rank (`1*`, `2*`, or `3*`).
    pub star: StarRank,
    /// Current placement (`OnField`, `OffField`, or `Bench`).
    pub position: UnitPosition,
    /// Faction traits.
    pub traits: Vec<BondTrait>,
    /// Base `1*` attack retained for deterministic recomputation on merge.
    pub base_attack: u32,
    /// Base `1*` HP retained for deterministic recomputation on merge.
    pub base_hp: u32,
    /// Scaled integer attack incorporating star rank and equipped items.
    pub effective_attack: u32,
    /// Scaled integer HP incorporating star rank and equipped items.
    pub effective_hp: u32,
    /// Equipped synthesized items (capped at [`MAX_EQUIPMENT_SLOTS`]).
    pub equipment: Vec<SynthesizedItem>,
}

impl RosterUnit {
    /// Recomputes `effective_attack` and `effective_hp` using pure integer arithmetic.
    pub fn recompute_stats(&mut self) {
        let mult = self.star.stat_multiplier_pct();
        let item_atk = self
            .equipment
            .iter()
            .fold(0u32, |acc, i| acc.saturating_add(i.attack_bonus));
        let item_hp = self
            .equipment
            .iter()
            .fold(0u32, |acc, i| acc.saturating_add(i.hp_bonus));
        self.effective_attack = self
            .base_attack
            .saturating_mul(mult)
            .saturating_div(100)
            .saturating_add(item_atk);
        self.effective_hp = self
            .base_hp
            .saturating_mul(mult)
            .saturating_div(100)
            .saturating_add(item_hp);
    }
}

/// Single offer slot presented inside a player's shop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShopOffer {
    /// Zero-based shop slot index (`0..SHOP_SLOTS`).
    pub slot: usize,
    /// Unit template offered.
    pub unit: UnitTemplate,
    /// Whether this slot has already been purchased.
    pub sold: bool,
}

/// Recorded event emitted for each 3-of-a-kind Star-Merge step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeEvent {
    /// Template ID of the merged unit.
    pub unit_id: String,
    /// Rank consumed (`One` or `Two`).
    pub from_star: StarRank,
    /// Rank produced (`Two` or `Three`).
    pub to_star: StarRank,
    /// Instance ID retained after merging.
    pub survivor_id: u64,
    /// Two consumed instance IDs.
    pub consumed_ids: [u64; 2],
    /// Cascade depth (`1` for initial merge, `2` for chained `2*->3*` merge).
    pub cascade_depth: u8,
    /// Any synthesized items moved to the board stash because slots exceeded [`MAX_EQUIPMENT_SLOTS`].
    pub overflowed_items: usize,
}

/// Outcome returned after buying a shop offer (or granting an auction lot unit).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurchaseResult {
    /// Surviving unit instance ID after any cascade merges.
    pub unit_instance_id: u64,
    /// Final star rank of the surviving unit.
    pub final_star: StarRank,
    /// Ordered list of 3-to-1 merge events executed.
    pub merges: Vec<MergeEvent>,
    /// Gold debited from wallet to bank (`0` for won auction grant post-settlement).
    pub gold_paid: u64,
}

/// Default pool copy count per cost tier for a 4-player pod.
#[must_use]
pub const fn default_copies_for_tier(cost: u8) -> u32 {
    match cost {
        1 => 22,
        2 => 20,
        3 => 17,
        4 => 12,
        _ => 10,
    }
}

/// Finite shared unit pool across all seats in a pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedUnitPool {
    templates: BTreeMap<String, UnitTemplate>,
    remaining: BTreeMap<String, u32>,
}

impl SharedUnitPool {
    /// Initializes a shared pool with default per-tier copy counts.
    #[must_use]
    pub fn from_templates(templates: Vec<UnitTemplate>) -> Self {
        let mut template_map = BTreeMap::new();
        let mut remaining = BTreeMap::new();
        for tpl in templates {
            let count = default_copies_for_tier(tpl.cost);
            let id = tpl.unit_id.clone();
            let _ = remaining.insert(id.clone(), count);
            let _ = template_map.insert(id, tpl);
        }
        Self {
            templates: template_map,
            remaining,
        }
    }

    /// Initializes the built-in balanced 24-unit pool.
    #[must_use]
    pub fn default_pod_pool() -> Self {
        Self::from_templates(default_unit_pool())
    }

    /// Returns `true` when the pool has no registered unit templates.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.templates.is_empty()
    }

    /// Number of remaining copies of `unit_id`.
    #[must_use]
    pub fn remaining_copies(&self, unit_id: &str) -> u32 {
        self.remaining.get(unit_id).copied().unwrap_or(0)
    }

    /// Looks up a template by `unit_id`.
    #[must_use]
    pub fn template(&self, unit_id: &str) -> Option<&UnitTemplate> {
        self.templates.get(unit_id)
    }

    /// All templates sorted deterministically by `unit_id`.
    #[must_use]
    pub fn templates(&self) -> Vec<&UnitTemplate> {
        self.templates.values().collect()
    }

    /// Reserves one copy of `unit_id` from the shared pool.
    pub fn take_copy(&mut self, unit_id: &str) -> Result<UnitTemplate, MarketError> {
        let count =
            self.remaining
                .get_mut(unit_id)
                .ok_or_else(|| MarketError::UnitPoolDepleted {
                    unit_id: unit_id.to_owned(),
                })?;
        if *count == 0 {
            return Err(MarketError::UnitPoolDepleted {
                unit_id: unit_id.to_owned(),
            });
        }
        *count -= 1;
        self.templates
            .get(unit_id)
            .cloned()
            .ok_or_else(|| MarketError::UnitPoolDepleted {
                unit_id: unit_id.to_owned(),
            })
    }

    /// Returns `copies` of `unit_id` back to the shared pool (e.g., on unit sell).
    pub fn return_copies(&mut self, unit_id: &str, copies: u32) {
        if let Some(count) = self.remaining.get_mut(unit_id) {
            *count = count.saturating_add(copies);
        }
    }

    /// Deterministically samples an available unit for `target_cost`, falling back to any
    /// available tier if the target tier is depleted.
    pub fn sample_offer(&self, target_cost: u8, rng: &mut MarketRng) -> Option<UnitTemplate> {
        let tier_candidates: Vec<&UnitTemplate> = self
            .templates
            .values()
            .filter(|tpl| tpl.cost == target_cost && self.remaining_copies(&tpl.unit_id) > 0)
            .collect();
        if !tier_candidates.is_empty() {
            let idx = rng.gen_range(tier_candidates.len());
            return Some(tier_candidates[idx].clone());
        }

        let fallback: Vec<&UnitTemplate> = self
            .templates
            .values()
            .filter(|tpl| self.remaining_copies(&tpl.unit_id) > 0)
            .collect();
        if fallback.is_empty() {
            None
        } else {
            let idx = rng.gen_range(fallback.len());
            Some(fallback[idx].clone())
        }
    }
}

/// Per-seat shop offers, roster units, equipment stashes, and Star-Merge logic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerBoard {
    /// Current shop offers (`0..=SHOP_SLOTS`).
    pub offers: Vec<ShopOffer>,
    /// Owned roster units across field and bench.
    pub units: Vec<RosterUnit>,
    /// Uncombined base crafting components owned by this seat.
    pub component_stash: Vec<EquipmentComponent>,
    /// Synthesized items waiting in stash (including merge overflow).
    pub equipment_stash: Vec<SynthesizedItem>,
    next_instance_id: u64,
}

impl Default for PlayerBoard {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerBoard {
    /// Creates an empty player board.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            offers: Vec::new(),
            units: Vec::new(),
            component_stash: Vec::new(),
            equipment_stash: Vec::new(),
            next_instance_id: 1,
        }
    }

    /// Number of units currently occupying bench slots.
    #[must_use]
    pub fn bench_count(&self) -> usize {
        self.units
            .iter()
            .filter(|u| u.position == UnitPosition::Bench)
            .count()
    }

    /// Number of units currently deployed (`OnField + OffField`).
    #[must_use]
    pub fn deployed_count(&self) -> usize {
        self.units
            .iter()
            .filter(|u| u.position.is_deployed())
            .count()
    }

    /// Rolls up to [`SHOP_SLOTS`] offers according to [`level_odds`].
    pub fn roll_offers(
        &mut self,
        level: u8,
        pool: &SharedUnitPool,
        rng: &mut MarketRng,
    ) -> Result<(), MarketError> {
        if pool.templates.is_empty() {
            return Err(MarketError::EmptyUnitPool);
        }
        let odds = level_odds(level);
        self.offers.clear();
        for slot in 0..SHOP_SLOTS {
            let roll = rng.gen_range(100) as u8;
            let cost_tier = pick_cost_tier(roll, odds);
            let Some(unit) = pool.sample_offer(cost_tier, rng) else {
                break;
            };
            self.offers.push(ShopOffer {
                slot,
                unit,
                sold: false,
            });
        }
        Ok(())
    }

    /// Checks whether buying/granting `unit_id` can fit on bench or immediately trigger a merge.
    #[must_use]
    pub fn can_accept_unit(&self, unit_id: &str, bench_capacity: usize) -> bool {
        if self.bench_count() < bench_capacity {
            return true;
        }
        let one_star_count = self
            .units
            .iter()
            .filter(|u| u.unit_id == unit_id && u.star == StarRank::One)
            .count();
        one_star_count >= 2
    }

    /// Adds a `1*` copy of `template` to the bench and runs full cascade `1*->2*->3*` merging.
    pub fn grant_unit_and_merge(
        &mut self,
        template: UnitTemplate,
        bench_capacity: usize,
        gold_paid: u64,
    ) -> Result<PurchaseResult, MarketError> {
        if !self.can_accept_unit(&template.unit_id, bench_capacity) {
            return Err(MarketError::BenchFull {
                capacity: bench_capacity,
            });
        }

        let new_id = self.allocate_instance_id();
        let mut unit = RosterUnit {
            instance_id: new_id,
            unit_id: template.unit_id.clone(),
            name: template.name,
            cost: template.cost,
            star: StarRank::One,
            position: UnitPosition::Bench,
            traits: template.traits,
            base_attack: template.base_attack,
            base_hp: template.base_hp,
            effective_attack: template.base_attack,
            effective_hp: template.base_hp,
            equipment: Vec::new(),
        };
        unit.recompute_stats();
        self.units.push(unit);

        let (survivor_id, final_star, merges) = self.auto_merge_unit(&template.unit_id, new_id);
        Ok(PurchaseResult {
            unit_instance_id: survivor_id,
            final_star,
            merges,
            gold_paid,
        })
    }

    /// Moves a unit between `OnField`, `OffField`, and `Bench`, enforcing deployment cap.
    pub fn move_unit(
        &mut self,
        instance_id: u64,
        target: UnitPosition,
        max_deployed: usize,
        bench_capacity: usize,
    ) -> Result<(), MarketError> {
        let Some(idx) = self.units.iter().position(|u| u.instance_id == instance_id) else {
            return Err(MarketError::UnitNotFound { instance_id });
        };
        let current = self.units[idx].position;
        if current == target {
            return Ok(());
        }
        if !current.is_deployed() && target.is_deployed() && self.deployed_count() >= max_deployed {
            return Err(MarketError::DeploymentCapReached {
                capacity: max_deployed,
            });
        }
        if current != UnitPosition::Bench
            && target == UnitPosition::Bench
            && self.bench_count() >= bench_capacity
        {
            return Err(MarketError::BenchFull {
                capacity: bench_capacity,
            });
        }
        self.units[idx].position = target;
        Ok(())
    }

    /// Equips a synthesized item onto a unit, recomputing integer stats.
    pub fn equip_item(
        &mut self,
        instance_id: u64,
        item: SynthesizedItem,
    ) -> Result<(), MarketError> {
        let Some(unit) = self.units.iter_mut().find(|u| u.instance_id == instance_id) else {
            return Err(MarketError::UnitNotFound { instance_id });
        };
        if unit.equipment.len() >= MAX_EQUIPMENT_SLOTS {
            return Err(MarketError::InvalidConfig(format!(
                "unit {instance_id} already has {MAX_EQUIPMENT_SLOTS} items"
            )));
        }
        unit.equipment.push(item);
        unit.recompute_stats();
        Ok(())
    }

    /// Removes a unit from the board, returning any equipped items into `equipment_stash`.
    pub fn remove_unit(&mut self, instance_id: u64) -> Result<RosterUnit, MarketError> {
        let Some(idx) = self.units.iter().position(|u| u.instance_id == instance_id) else {
            return Err(MarketError::UnitNotFound { instance_id });
        };
        let mut removed = self.units.remove(idx);
        self.equipment_stash.append(&mut removed.equipment);
        Ok(removed)
    }

    /// Evaluates active faction bonds across unique deployed units.
    #[must_use]
    pub fn active_bonds(&self) -> BTreeMap<BondTrait, BondStatus> {
        evaluate_bonds(&self.units)
    }

    /// Feeds board state deterministically into an FNV-1a hasher.
    pub fn hash_into(&self, hasher: &mut Fnv1aHasher) {
        hasher.write_u64(self.units.len() as u64);
        for unit in &self.units {
            hasher.write_u64(unit.instance_id);
            hasher.write_str(&unit.unit_id);
            hasher.write_u8(match unit.star {
                StarRank::One => 1,
                StarRank::Two => 2,
                StarRank::Three => 3,
            });
            hasher.write_u8(match unit.position {
                UnitPosition::OnField => 0,
                UnitPosition::OffField => 1,
                UnitPosition::Bench => 2,
            });
            hasher.write_u32(unit.effective_attack);
            hasher.write_u32(unit.effective_hp);
            hasher.write_u64(unit.equipment.len() as u64);
        }
        hasher.write_u64(self.offers.len() as u64);
        for offer in &self.offers {
            hasher.write_str(&offer.unit.unit_id);
            hasher.write_u8(u8::from(offer.sold));
        }
        hasher.write_u64(self.component_stash.len() as u64);
        hasher.write_u64(self.equipment_stash.len() as u64);
    }

    fn allocate_instance_id(&mut self) -> u64 {
        let id = self.next_instance_id;
        self.next_instance_id = self.next_instance_id.saturating_add(1);
        id
    }

    fn auto_merge_unit(
        &mut self,
        unit_id: &str,
        fallback_id: u64,
    ) -> (u64, StarRank, Vec<MergeEvent>) {
        let mut merges = Vec::new();
        let mut survivor_id = fallback_id;
        let mut final_star = StarRank::One;
        let mut cascade_depth = 0u8;

        'cascade: loop {
            for rank in [StarRank::One, StarRank::Two] {
                let Some(next_rank) = rank.next_rank() else {
                    continue;
                };
                let mut matching_indices: Vec<usize> = self
                    .units
                    .iter()
                    .enumerate()
                    .filter(|(_, u)| u.unit_id == unit_id && u.star == rank)
                    .map(|(idx, _)| idx)
                    .collect();
                if matching_indices.len() < 3 {
                    continue;
                }

                // Prefer deployed units over bench units, then lowest instance ID.
                matching_indices.sort_by_key(|&idx| {
                    let u = &self.units[idx];
                    (u.position.merge_priority(), u.instance_id)
                });

                let keep_idx = matching_indices[0];
                let drop_a = matching_indices[1];
                let drop_b = matching_indices[2];
                let consumed_ids = [
                    self.units[drop_a].instance_id,
                    self.units[drop_b].instance_id,
                ];

                let mut combined_items = std::mem::take(&mut self.units[keep_idx].equipment);
                combined_items.extend(std::mem::take(&mut self.units[drop_a].equipment));
                combined_items.extend(std::mem::take(&mut self.units[drop_b].equipment));

                let mut overflowed_items = 0usize;
                if combined_items.len() > MAX_EQUIPMENT_SLOTS {
                    let overflow = combined_items.split_off(MAX_EQUIPMENT_SLOTS);
                    overflowed_items = overflow.len();
                    self.equipment_stash.extend(overflow);
                }

                self.units[keep_idx].equipment = combined_items;
                self.units[keep_idx].star = next_rank;
                self.units[keep_idx].recompute_stats();

                survivor_id = self.units[keep_idx].instance_id;
                final_star = next_rank;
                cascade_depth = cascade_depth.saturating_add(1);

                merges.push(MergeEvent {
                    unit_id: unit_id.to_owned(),
                    from_star: rank,
                    to_star: next_rank,
                    survivor_id,
                    consumed_ids,
                    cascade_depth,
                    overflowed_items,
                });

                let (hi, lo) = if drop_a > drop_b {
                    (drop_a, drop_b)
                } else {
                    (drop_b, drop_a)
                };
                let _ = self.units.remove(hi);
                let _ = self.units.remove(lo);
                continue 'cascade;
            }
            break;
        }

        (survivor_id, final_star, merges)
    }
}

/// Evaluates `2 / 4 / 6` faction bond tiers across unique deployed (`OnField | OffField`) units.
///
/// Bench units and duplicate copies sharing the same `unit_id` are excluded from double-counting.
#[must_use]
pub fn evaluate_bonds(units: &[RosterUnit]) -> BTreeMap<BondTrait, BondStatus> {
    let mut unique_by_trait: BTreeMap<BondTrait, BTreeSet<&str>> = BTreeMap::new();
    for unit in units {
        if !unit.position.is_deployed() {
            continue;
        }
        for &faction in &unit.traits {
            let _ = unique_by_trait
                .entry(faction)
                .or_default()
                .insert(unit.unit_id.as_str());
        }
    }

    unique_by_trait
        .into_iter()
        .map(|(faction, ids)| {
            let unique_deployed_count = ids.len();
            let tier = BondTier::from_count(unique_deployed_count);
            (
                faction,
                BondStatus {
                    faction,
                    unique_deployed_count,
                    tier,
                    next_threshold: tier.next_threshold(),
                    power_bonus_pct: tier.power_bonus_pct(),
                    shield_bonus_bps: tier.shield_bonus_bps(),
                },
            )
        })
        .collect()
}

fn tpl(
    unit_id: &str,
    name: &str,
    cost: u8,
    traits: [BondTrait; 2],
    base_attack: u32,
    base_hp: u32,
) -> UnitTemplate {
    UnitTemplate {
        unit_id: unit_id.to_owned(),
        name: name.to_owned(),
        cost,
        traits: traits.to_vec(),
        base_attack,
        base_hp,
    }
}

/// Built-in balanced 24-unit pool covering tiers `1..=5` and 6 unique units per faction.
#[must_use]
pub fn default_unit_pool() -> Vec<UnitTemplate> {
    use BondTrait::{
        AstralExpress, ChrysosHeirs, FamilyOfPenacony, GeniusSociety, Ipc, MaskedFools,
        StellaronHunters, XianzhouAlliance,
    };

    vec![
        // Tier 1
        tpl(
            "march_7th",
            "March 7th",
            1,
            [AstralExpress, XianzhouAlliance],
            45,
            520,
        ),
        tpl(
            "dan_heng",
            "Dan Heng",
            1,
            [AstralExpress, XianzhouAlliance],
            58,
            460,
        ),
        tpl("herta", "Herta", 1, [GeniusSociety, Ipc], 52, 470),
        tpl("asta", "Asta", 1, [GeniusSociety, AstralExpress], 48, 490),
        tpl(
            "sampo",
            "Sampo",
            1,
            [MaskedFools, StellaronHunters],
            55,
            480,
        ),
        tpl(
            "misha",
            "Misha",
            1,
            [FamilyOfPenacony, AstralExpress],
            50,
            500,
        ),
        // Tier 2
        tpl(
            "qingque",
            "Qingque",
            2,
            [XianzhouAlliance, MaskedFools],
            72,
            610,
        ),
        tpl(
            "gallagher",
            "Gallagher",
            2,
            [FamilyOfPenacony, StellaronHunters],
            62,
            720,
        ),
        tpl(
            "stelle",
            "Stelle",
            2,
            [AstralExpress, ChrysosHeirs],
            68,
            700,
        ),
        tpl("topaz", "Topaz", 2, [Ipc, MaskedFools], 74, 620),
        tpl(
            "firefly",
            "Firefly",
            2,
            [StellaronHunters, ChrysosHeirs],
            78,
            640,
        ),
        tpl("screwllum", "Screwllum", 2, [GeniusSociety, Ipc], 66, 680),
        // Tier 3
        tpl("welt", "Welt", 3, [AstralExpress, GeniusSociety], 86, 820),
        tpl(
            "jing_yuan",
            "Jing Yuan",
            3,
            [XianzhouAlliance, GeniusSociety],
            92,
            840,
        ),
        tpl(
            "aventurine",
            "Aventurine",
            3,
            [Ipc, FamilyOfPenacony],
            80,
            960,
        ),
        tpl(
            "silver_wolf",
            "Silver Wolf",
            3,
            [StellaronHunters, MaskedFools],
            94,
            760,
        ),
        tpl(
            "sunday",
            "Sunday",
            3,
            [FamilyOfPenacony, ChrysosHeirs],
            84,
            880,
        ),
        // Tier 4
        tpl(
            "sparkle",
            "Sparkle",
            4,
            [MaskedFools, FamilyOfPenacony],
            106,
            980,
        ),
        tpl("kafka", "Kafka", 4, [StellaronHunters, Ipc], 116, 940),
        tpl(
            "feixiao",
            "Feixiao",
            4,
            [XianzhouAlliance, ChrysosHeirs],
            122,
            1_020,
        ),
        tpl(
            "robin",
            "Robin",
            4,
            [FamilyOfPenacony, MaskedFools],
            98,
            1_060,
        ),
        tpl(
            "aglaea",
            "Aglaea",
            4,
            [ChrysosHeirs, XianzhouAlliance],
            114,
            1_000,
        ),
        // Tier 5
        tpl("blade", "Blade", 5, [StellaronHunters, Ipc], 144, 1_360),
        tpl(
            "ruan_mei",
            "Ruan Mei",
            5,
            [GeniusSociety, ChrysosHeirs],
            132,
            1_280,
        ),
    ]
}
