//! Deterministic RNG, shop rolling, automatic star merging, equipment limits, and bond evaluation.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::economy::{EconomyWallet, ShopLockState, level_odds};
use crate::equipment::{MAX_EQUIPMENT_SLOTS, SynthesizedEquipment};
use crate::error::CurrencyError;

/// Number of offers displayed in a standard shop roll.
pub const SHOP_SLOTS: usize = 5;

/// Gold cost of a non-free shop refresh.
pub const ROLL_COST_GOLD: u32 = 2;

/// Base number of bench slots before investment strategy bonuses.
pub const BASE_BENCH_SLOTS: usize = 9;

/// Deterministic SplitMix64 pseudorandom number generator for reproducible runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrencyRng {
    state: u64,
}

impl CurrencyRng {
    /// Initializes the generator with an explicit seed.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Advances the SplitMix64 state and returns the next 64-bit output.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Returns a deterministic index in `0..upper` (or `0` when `upper <= 1`).
    pub fn gen_range(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            return 0;
        }
        (self.next_u64() % (upper as u64)) as usize
    }
}

/// Merge rank of a roster unit (`1-star`, `2-star`, or `3-star`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum StarRank {
    /// Base recruited unit rank.
    One,
    /// Merged from three `1-star` copies.
    Two,
    /// Merged from three `2-star` copies.
    Three,
}

impl StarRank {
    /// Returns the next merge rank, or `None` for `3-star`.
    #[must_use]
    pub const fn next_rank(self) -> Option<Self> {
        match self {
            Self::One => Some(Self::Two),
            Self::Two => Some(Self::Three),
            Self::Three => None,
        }
    }
}

/// Placement of a roster unit on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum UnitPosition {
    /// Active frontline unit contributing to combat and bonds.
    OnField,
    /// Active backline support unit contributing to combat and bonds.
    OffField,
    /// Reserve unit excluded from active bond evaluation.
    Bench,
}

impl UnitPosition {
    /// Returns `true` when the unit counts as actively deployed for bond checks.
    #[must_use]
    pub const fn is_deployed(self) -> bool {
        matches!(self, Self::OnField | Self::OffField)
    }

    /// Priority ordering when selecting which unit position survives a star merge.
    const fn merge_priority(self) -> u8 {
        match self {
            Self::OnField => 0,
            Self::OffField => 1,
            Self::Bench => 2,
        }
    }
}

/// Faction and origin bond traits counted across unique deployed units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BondTrait {
    /// Astral Express crew.
    AstralExpress,
    /// Stellaron Hunters operatives.
    StellaronHunters,
    /// Interastral Peace Corporation delegates.
    Ipc,
    /// Xianzhou Alliance defenders.
    XianzhouAlliance,
    /// Family of Penacony hosts.
    FamilyOfPenacony,
    /// Chrysos Heirs champions.
    ChrysosHeirs,
    /// Masked Fools tricksters.
    MaskedFools,
    /// Genius Society scholars.
    GeniusSociety,
}

impl BondTrait {
    /// Canonical list of all eight bond traits.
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

/// Static blueprint describing a recruitable unit in the shop pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitTemplate {
    /// Canonical identifier used for star-merging and unique bond counting.
    pub unit_id: String,
    /// Display name.
    pub name: String,
    /// Gold cost tier (`1..=5`).
    pub cost: u8,
    /// Bond traits associated with this unit.
    pub traits: Vec<BondTrait>,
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
    /// Gold cost tier (`1..=5`).
    pub cost: u8,
    /// Current star rank.
    pub star: StarRank,
    /// Current placement on the board or bench.
    pub position: UnitPosition,
    /// Bond traits carried by this unit.
    pub traits: Vec<BondTrait>,
    /// Synthesized items equipped (capped at [`MAX_EQUIPMENT_SLOTS`]).
    pub equipment: Vec<SynthesizedEquipment>,
}

/// Availability state of a shop offer slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OfferState {
    /// Offer may be purchased.
    Available,
    /// Offer has already been bought.
    Sold,
}

/// Single shop offer presented after a roll.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShopOffer {
    /// Zero-based shop slot index.
    pub slot: usize,
    /// Unit template offered for recruitment.
    pub unit: UnitTemplate,
    /// Availability state.
    pub purchased: OfferState,
}

/// Activation tier reached by counting unique deployed units sharing a trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BondBreakpoint {
    /// Fewer than 2 unique deployed units.
    Inactive,
    /// 2-3 unique deployed units.
    Bronze,
    /// 4-5 unique deployed units.
    Silver,
    /// 6 or more unique deployed units.
    Gold,
}

impl BondBreakpoint {
    /// Maps a unique deployed unit count to its `2 / 4 / 6` bond breakpoint.
    #[must_use]
    pub const fn from_count(count: usize) -> Self {
        match count {
            0..=1 => Self::Inactive,
            2..=3 => Self::Bronze,
            4..=5 => Self::Silver,
            _ => Self::Gold,
        }
    }
}

/// Unique deployed count and resolved breakpoint for a single [`BondTrait`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BondStatus {
    /// Number of unique deployed `unit_id`s contributing to this trait.
    pub count: usize,
    /// Breakpoint tier unlocked by `count`.
    pub breakpoint: BondBreakpoint,
}

/// Outcome returned by [`CurrencyBoard::roll_shop`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RollOutcome {
    /// Shop refreshed by consuming one free roll.
    RefreshedFree,
    /// Shop refreshed by paying [`ROLL_COST_GOLD`].
    RefreshedPaid,
    /// Shop was locked; existing offers, gold, and free rolls were preserved.
    SkippedLocked,
}

/// Outcome summary returned by [`CurrencyBoard::purchase_and_auto_merge`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurchaseOutcome {
    /// Surviving unit instance ID after any triggered merges.
    pub unit_instance_id: u64,
    /// Final star rank of the surviving unit.
    pub final_star: StarRank,
    /// Number of 3-to-1 merge steps triggered by the purchase.
    pub merges_performed: u32,
    /// Overflowed equipment moved into the board stash during merging.
    pub overflowed_equipment: Vec<SynthesizedEquipment>,
}

/// Per-player shop, roster, equipment stash, and deterministic RNG state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrencyBoard {
    /// Pool of templates eligible to appear in shop rolls.
    pub unit_pool: Vec<UnitTemplate>,
    /// Current shop offers.
    pub shop: Vec<ShopOffer>,
    /// All units owned across `OnField`, `OffField`, and `Bench`.
    pub units: Vec<RosterUnit>,
    /// Unequipped synthesized gear, including overflow from star merges.
    pub equipment_stash: Vec<SynthesizedEquipment>,
    /// Deterministic RNG state driving shop rolls.
    pub rng: CurrencyRng,
    next_instance_id: u64,
}

impl CurrencyBoard {
    /// Creates an empty board seeded with [`default_unit_pool`].
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self::with_pool(seed, default_unit_pool())
    }

    /// Creates an empty board using a custom unit pool.
    #[must_use]
    pub fn with_pool(seed: u64, unit_pool: Vec<UnitTemplate>) -> Self {
        Self {
            unit_pool,
            shop: Vec::new(),
            units: Vec::new(),
            equipment_stash: Vec::new(),
            rng: CurrencyRng::new(seed),
            next_instance_id: 1,
        }
    }

    /// Number of units currently seated on the bench.
    #[must_use]
    pub fn bench_count(&self) -> usize {
        self.units
            .iter()
            .filter(|unit| unit.position == UnitPosition::Bench)
            .count()
    }

    /// Number of units currently deployed across `OnField` and `OffField`.
    #[must_use]
    pub fn deployed_count(&self) -> usize {
        self.units
            .iter()
            .filter(|unit| unit.position.is_deployed())
            .count()
    }

    /// Maximum bench capacity including any unlocked investment perks.
    #[must_use]
    pub fn bench_capacity(&self, wallet: &EconomyWallet) -> usize {
        BASE_BENCH_SLOTS.saturating_add(wallet.bench_extra_slots)
    }

    /// Directly places a unit instance on the board without interacting with the shop or wallet.
    pub fn add_unit_direct(
        &mut self,
        template: &UnitTemplate,
        star: StarRank,
        position: UnitPosition,
    ) -> u64 {
        let instance_id = self.allocate_instance_id();
        self.units.push(RosterUnit {
            instance_id,
            unit_id: template.unit_id.clone(),
            name: template.name.clone(),
            cost: template.cost,
            star,
            position,
            traits: template.traits.clone(),
            equipment: Vec::new(),
        });
        instance_id
    }

    /// Repositions an owned unit while enforcing bench and deployment caps.
    pub fn set_position(
        &mut self,
        instance_id: u64,
        target: UnitPosition,
        wallet: &EconomyWallet,
    ) -> Result<(), CurrencyError> {
        let Some(current_idx) = self.units.iter().position(|u| u.instance_id == instance_id) else {
            return Err(CurrencyError::UnitNotFound { instance_id });
        };
        let current_pos = self.units[current_idx].position;
        if current_pos == target {
            return Ok(());
        }
        if target.is_deployed() && !current_pos.is_deployed() {
            let capacity = wallet.max_deployed();
            if self.deployed_count() >= capacity {
                return Err(CurrencyError::DeploymentCapReached { capacity });
            }
        }
        if target == UnitPosition::Bench && current_pos != UnitPosition::Bench {
            let capacity = self.bench_capacity(wallet);
            if self.bench_count() >= capacity {
                return Err(CurrencyError::BenchFull { capacity });
            }
        }
        self.units[current_idx].position = target;
        Ok(())
    }

    /// Refreshes shop offers according to wallet level odds, honoring lock state and free rolls.
    pub fn roll_shop(&mut self, wallet: &mut EconomyWallet) -> Result<RollOutcome, CurrencyError> {
        if wallet.shop_locked == ShopLockState::Locked {
            return Ok(RollOutcome::SkippedLocked);
        }
        if self.unit_pool.is_empty() {
            return Err(CurrencyError::EmptyUnitPool);
        }

        let outcome = if wallet.free_rolls > 0 {
            wallet.free_rolls -= 1;
            RollOutcome::RefreshedFree
        } else if wallet.gold >= ROLL_COST_GOLD {
            wallet.gold -= ROLL_COST_GOLD;
            RollOutcome::RefreshedPaid
        } else {
            return Err(CurrencyError::InsufficientGold {
                required: ROLL_COST_GOLD,
                available: wallet.gold,
            });
        };

        let odds = level_odds(wallet.level);
        self.shop.clear();
        for slot in 0..SHOP_SLOTS {
            let roll = self.rng.gen_range(100) as u8;
            let cost_tier = pick_cost_tier(roll, odds);
            let candidates: Vec<&UnitTemplate> = self
                .unit_pool
                .iter()
                .filter(|unit| unit.cost == cost_tier)
                .collect();
            let chosen = if candidates.is_empty() {
                let idx = self.rng.gen_range(self.unit_pool.len());
                &self.unit_pool[idx]
            } else {
                let idx = self.rng.gen_range(candidates.len());
                candidates[idx]
            };
            self.shop.push(ShopOffer {
                slot,
                unit: chosen.clone(),
                purchased: OfferState::Available,
            });
        }

        Ok(outcome)
    }

    /// Purchases a shop offer and cascades automatic `1-star -> 2-star -> 3-star` merges.
    ///
    /// Preserves equipped items across merged copies up to [`MAX_EQUIPMENT_SLOTS`],
    /// moving any excess gear cleanly into [`Self::equipment_stash`].
    pub fn purchase_and_auto_merge(
        &mut self,
        wallet: &mut EconomyWallet,
        slot: usize,
    ) -> Result<PurchaseOutcome, CurrencyError> {
        let Some(offer_idx) = self.shop.iter().position(|offer| offer.slot == slot) else {
            return Err(CurrencyError::InvalidOfferSlot { slot });
        };
        if self.shop[offer_idx].purchased == OfferState::Sold {
            return Err(CurrencyError::OfferAlreadySold { slot });
        }

        let template = self.shop[offer_idx].unit.clone();
        let cost = u32::from(template.cost);
        if wallet.gold < cost {
            return Err(CurrencyError::InsufficientGold {
                required: cost,
                available: wallet.gold,
            });
        }

        let existing_one_stars = self
            .units
            .iter()
            .filter(|unit| unit.unit_id == template.unit_id && unit.star == StarRank::One)
            .count();
        let capacity = self.bench_capacity(wallet);
        if existing_one_stars < 2 && self.bench_count() >= capacity {
            return Err(CurrencyError::BenchFull { capacity });
        }

        wallet.gold -= cost;
        self.shop[offer_idx].purchased = OfferState::Sold;

        let new_id = self.allocate_instance_id();
        self.units.push(RosterUnit {
            instance_id: new_id,
            unit_id: template.unit_id.clone(),
            name: template.name,
            cost: template.cost,
            star: StarRank::One,
            position: UnitPosition::Bench,
            traits: template.traits,
            equipment: Vec::new(),
        });

        let (survivor_id, final_star, merges_performed, overflowed_equipment) =
            self.auto_merge_unit(&template.unit_id, new_id);

        Ok(PurchaseOutcome {
            unit_instance_id: survivor_id,
            final_star,
            merges_performed,
            overflowed_equipment,
        })
    }

    /// Equips synthesized gear onto a unit, rejecting additions past [`MAX_EQUIPMENT_SLOTS`].
    pub fn equip_item(
        &mut self,
        instance_id: u64,
        item: SynthesizedEquipment,
    ) -> Result<(), CurrencyError> {
        let Some(unit) = self
            .units
            .iter_mut()
            .find(|unit| unit.instance_id == instance_id)
        else {
            return Err(CurrencyError::UnitNotFound { instance_id });
        };
        if unit.equipment.len() >= MAX_EQUIPMENT_SLOTS {
            return Err(CurrencyError::EquipmentSlotsFull {
                instance_id,
                max_slots: MAX_EQUIPMENT_SLOTS,
            });
        }
        unit.equipment.push(item);
        Ok(())
    }

    fn allocate_instance_id(&mut self) -> u64 {
        let mut id = self.next_instance_id;
        if id == u64::MAX && self.units.iter().any(|u| u.instance_id == id) {
            let used: BTreeSet<u64> = self.units.iter().map(|u| u.instance_id).collect();
            id = (1..u64::MAX)
                .find(|candidate| !used.contains(candidate))
                .unwrap_or(0);
        }
        self.next_instance_id = id.saturating_add(1);
        id
    }

    fn auto_merge_unit(
        &mut self,
        unit_id: &str,
        fallback_id: u64,
    ) -> (u64, StarRank, u32, Vec<SynthesizedEquipment>) {
        let mut merges_performed = 0u32;
        let mut survivor_id = fallback_id;
        let mut final_star = StarRank::One;
        let mut overflowed_equipment = Vec::new();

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

                // Choose the most valuable position (`OnField > OffField > Bench`), then lowest ID.
                matching_indices.sort_by_key(|&idx| {
                    let u = &self.units[idx];
                    (u.position.merge_priority(), u.instance_id)
                });

                let keep_idx = matching_indices[0];
                let drop_indices = [matching_indices[1], matching_indices[2]];

                let mut combined_equipment = std::mem::take(&mut self.units[keep_idx].equipment);
                for &idx in &drop_indices {
                    combined_equipment.extend(std::mem::take(&mut self.units[idx].equipment));
                }

                if combined_equipment.len() > MAX_EQUIPMENT_SLOTS {
                    let overflow = combined_equipment.split_off(MAX_EQUIPMENT_SLOTS);
                    self.equipment_stash.extend(overflow.iter().cloned());
                    overflowed_equipment.extend(overflow);
                }

                self.units[keep_idx].equipment = combined_equipment;
                self.units[keep_idx].star = next_rank;
                survivor_id = self.units[keep_idx].instance_id;
                final_star = next_rank;
                merges_performed = merges_performed.saturating_add(1);

                // Remove the two consumed copies from highest index down to preserve positions.
                let (hi, lo) = if drop_indices[0] > drop_indices[1] {
                    (drop_indices[0], drop_indices[1])
                } else {
                    (drop_indices[1], drop_indices[0])
                };
                self.units.remove(hi);
                self.units.remove(lo);
                continue 'cascade;
            }
            break;
        }

        (
            survivor_id,
            final_star,
            merges_performed,
            overflowed_equipment,
        )
    }
}

/// Evaluates `2 / 4 / 6` bond breakpoints over unique deployed (`OnField` + `OffField`) units.
///
/// Units on [`UnitPosition::Bench`] are ignored, and duplicate copies sharing the same
/// `unit_id` contribute at most once per trait.
#[must_use]
pub fn evaluate_bonds(units: &[RosterUnit]) -> BTreeMap<BondTrait, BondStatus> {
    let mut unique_by_trait: BTreeMap<BondTrait, BTreeSet<&str>> = BTreeMap::new();
    for unit in units {
        if !unit.position.is_deployed() {
            continue;
        }
        for &trait_kind in &unit.traits {
            unique_by_trait
                .entry(trait_kind)
                .or_default()
                .insert(unit.unit_id.as_str());
        }
    }

    unique_by_trait
        .into_iter()
        .map(|(trait_kind, unit_ids)| {
            let count = unit_ids.len();
            (
                trait_kind,
                BondStatus {
                    count,
                    breakpoint: BondBreakpoint::from_count(count),
                },
            )
        })
        .collect()
}

fn pick_cost_tier(roll_0_to_99: u8, odds: [u8; 5]) -> u8 {
    let mut cumulative = 0u8;
    for (idx, weight) in odds.into_iter().enumerate() {
        cumulative = cumulative.saturating_add(weight);
        if roll_0_to_99 < cumulative {
            return (idx as u8) + 1;
        }
    }
    5
}

fn unit(unit_id: &str, name: &str, cost: u8, traits: [BondTrait; 2]) -> UnitTemplate {
    UnitTemplate {
        unit_id: unit_id.to_owned(),
        name: name.to_owned(),
        cost,
        traits: traits.to_vec(),
    }
}

/// Built-in balanced roster pool covering cost tiers `1..=5` and 6 unique units per bond trait.
#[must_use]
pub fn default_unit_pool() -> Vec<UnitTemplate> {
    use BondTrait::{
        AstralExpress, ChrysosHeirs, FamilyOfPenacony, GeniusSociety, Ipc, MaskedFools,
        StellaronHunters, XianzhouAlliance,
    };

    vec![
        // Tier 1
        unit(
            "march_7th",
            "March 7th",
            1,
            [AstralExpress, XianzhouAlliance],
        ),
        unit("dan_heng", "Dan Heng", 1, [AstralExpress, XianzhouAlliance]),
        unit("herta", "Herta", 1, [GeniusSociety, Ipc]),
        unit("asta", "Asta", 1, [GeniusSociety, AstralExpress]),
        unit("sampo", "Sampo", 1, [MaskedFools, StellaronHunters]),
        unit("misha", "Misha", 1, [FamilyOfPenacony, AstralExpress]),
        // Tier 2
        unit("qingque", "Qingque", 2, [XianzhouAlliance, MaskedFools]),
        unit(
            "gallagher",
            "Gallagher",
            2,
            [FamilyOfPenacony, StellaronHunters],
        ),
        unit("stelle", "Stelle", 2, [AstralExpress, ChrysosHeirs]),
        unit("topaz", "Topaz", 2, [Ipc, MaskedFools]),
        unit("firefly", "Firefly", 2, [StellaronHunters, ChrysosHeirs]),
        unit("screwllum", "Screwllum", 2, [GeniusSociety, Ipc]),
        // Tier 3
        unit("welt", "Welt", 3, [AstralExpress, GeniusSociety]),
        unit(
            "jing_yuan",
            "Jing Yuan",
            3,
            [XianzhouAlliance, GeniusSociety],
        ),
        unit("aventurine", "Aventurine", 3, [Ipc, FamilyOfPenacony]),
        unit(
            "silver_wolf",
            "Silver Wolf",
            3,
            [StellaronHunters, MaskedFools],
        ),
        unit("sunday", "Sunday", 3, [FamilyOfPenacony, ChrysosHeirs]),
        // Tier 4
        unit("sparkle", "Sparkle", 4, [MaskedFools, FamilyOfPenacony]),
        unit("kafka", "Kafka", 4, [StellaronHunters, Ipc]),
        unit("feixiao", "Feixiao", 4, [XianzhouAlliance, ChrysosHeirs]),
        unit("robin", "Robin", 4, [FamilyOfPenacony, MaskedFools]),
        unit("aglaea", "Aglaea", 4, [ChrysosHeirs, XianzhouAlliance]),
        // Tier 5
        unit("blade", "Blade", 5, [StellaronHunters, Ipc]),
        unit("ruan_mei", "Ruan Mei", 5, [GeniusSociety, ChrysosHeirs]),
    ]
}
