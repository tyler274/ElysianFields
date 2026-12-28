//! Multi-seat co-op raid ledger supporting bounded transfers, gifting, pooled bonds, and boss scaling.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::economy::{EconomyWallet, InvestmentStrategy};
use crate::equipment::EquipmentComponent;
use crate::error::CurrencyError;
use crate::roster::{BondStatus, BondTrait, CurrencyBoard, RosterUnit, evaluate_bonds};

/// Minimum players allowed in a co-op raid ledger.
pub const MIN_COOP_SEATS: usize = 1;

/// Maximum players allowed in a co-op raid ledger.
pub const MAX_COOP_SEATS: usize = 4;

/// Per-player economy, board, component stash, and transfer accounting inside a raid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoOpSeatState {
    /// Player occupying this seat.
    pub player: PlayerId,
    /// Player's personal wallet.
    pub wallet: EconomyWallet,
    /// Player's personal shop, roster, and equipment stash.
    pub board: CurrencyBoard,
    /// Uncombined base crafting components held by this seat.
    pub component_stash: Vec<EquipmentComponent>,
    /// Gold already transferred out by this seat on the current plane.
    pub gold_sent_this_plane: u32,
}

/// Scaled encounter blueprint for a raid Archenemy boss.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchenemyBossPlan {
    /// Display name of the boss encounter.
    pub boss_name: String,
    /// Number of active seats the boss was scaled for (`1..=4`).
    pub seat_count: usize,
    /// Scaled maximum hit points.
    pub max_hp: u32,
    /// Scaled break toughness bar.
    pub toughness: u32,
    /// HP threshold that transitions the boss into phase 2.
    pub phase_2_hp_threshold: u32,
    /// HP threshold that transitions the boss into phase 3.
    pub phase_3_hp_threshold: u32,
}

/// Receipt emitted by a completed co-op gold transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoldTransferSummary {
    /// Sending seat.
    pub from: PlayerId,
    /// Receiving seat.
    pub to: PlayerId,
    /// Gold deducted from sender and counted against the plane transfer cap.
    pub sent: u32,
    /// Extra gold minted by the sender's `CoOpSyndicate` perk, if active.
    pub syndicate_bonus: u32,
    /// Total gold credited to receiver (`sent + syndicate_bonus`).
    pub received: u32,
}

/// Shared raid ledger coordinating 1 to 4 Currency Wars seats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoOpRaidLedger {
    seats: Vec<CoOpSeatState>,
    syndicate_bonuses: BTreeMap<PlayerId, u32>,
}

impl CoOpRaidLedger {
    /// Creates a new raid ledger for `1..=4` unique player seats.
    pub fn new(
        players: Vec<PlayerId>,
        initial_gold: u32,
        seed: u64,
    ) -> Result<Self, CurrencyError> {
        let count = players.len();
        if !(MIN_COOP_SEATS..=MAX_COOP_SEATS).contains(&count) {
            return Err(CurrencyError::InvalidSeatCount { count });
        }

        let mut seen = BTreeSet::new();
        let mut seats = Vec::with_capacity(count);
        for (idx, player) in players.into_iter().enumerate() {
            if !seen.insert(player) {
                return Err(CurrencyError::DuplicateSeat { player });
            }
            let seat_seed = seed.wrapping_add((idx as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
            seats.push(CoOpSeatState {
                player,
                wallet: EconomyWallet::new(initial_gold),
                board: CurrencyBoard::new(seat_seed),
                component_stash: Vec::new(),
                gold_sent_this_plane: 0,
            });
        }

        Ok(Self {
            seats,
            syndicate_bonuses: BTreeMap::new(),
        })
    }

    /// Number of active seats in this raid ledger.
    #[must_use]
    pub fn seat_count(&self) -> usize {
        self.seats.len()
    }

    /// Immutable slice over all seated player states.
    #[must_use]
    pub fn seats(&self) -> &[CoOpSeatState] {
        &self.seats
    }

    /// Looks up an immutable seat state by player identifier.
    pub fn seat(&self, player: PlayerId) -> Result<&CoOpSeatState, CurrencyError> {
        self.seats
            .iter()
            .find(|seat| seat.player == player)
            .ok_or(CurrencyError::PlayerNotFound { player })
    }

    /// Looks up a mutable seat state by player identifier.
    pub fn seat_mut(&mut self, player: PlayerId) -> Result<&mut CoOpSeatState, CurrencyError> {
        self.seats
            .iter_mut()
            .find(|seat| seat.player == player)
            .ok_or(CurrencyError::PlayerNotFound { player })
    }

    /// Applies an investment strategy to a seat, including `CoOpSyndicate` transfer bonuses.
    pub fn apply_investment_strategy(
        &mut self,
        player: PlayerId,
        strategy: InvestmentStrategy,
    ) -> Result<(), CurrencyError> {
        let seat = self.seat_mut(player)?;
        seat.wallet.apply_investment_strategy(strategy);
        if let InvestmentStrategy::CoOpSyndicate {
            transfer_bonus_gold,
        } = strategy
        {
            let bonus = self.syndicate_bonuses.entry(player).or_insert(0);
            *bonus = bonus.saturating_add(transfer_bonus_gold);
        }
        Ok(())
    }

    /// Resets per-plane outgoing gold transfer counters for every seat.
    pub fn reset_plane_transfers(&mut self) {
        for seat in &mut self.seats {
            seat.gold_sent_this_plane = 0;
        }
    }

    /// Transfers gold between two distinct seats within `plane_cap`, adding any syndicate bonus.
    pub fn transfer_gold(
        &mut self,
        from: PlayerId,
        to: PlayerId,
        amount: u32,
        plane_cap: u32,
    ) -> Result<GoldTransferSummary, CurrencyError> {
        if from == to {
            return Err(CurrencyError::SelfTransfer { player: from });
        }
        if amount == 0 {
            return Err(CurrencyError::TransferAmountZero);
        }

        let from_idx = self.seat_index(from)?;
        let to_idx = self.seat_index(to)?;

        let sent_so_far = self.seats[from_idx].gold_sent_this_plane;
        let remaining = plane_cap.saturating_sub(sent_so_far);
        if amount > remaining {
            return Err(CurrencyError::TransferCapExceeded {
                player: from,
                attempted: amount,
                remaining,
                cap: plane_cap,
            });
        }

        let available = self.seats[from_idx].wallet.gold;
        if available < amount {
            return Err(CurrencyError::InsufficientGold {
                required: amount,
                available,
            });
        }

        let syndicate_bonus = self.syndicate_bonuses.get(&from).copied().unwrap_or(0);
        let received = amount.saturating_add(syndicate_bonus);

        self.seats[from_idx].wallet.gold -= amount;
        self.seats[from_idx].gold_sent_this_plane = sent_so_far.saturating_add(amount);
        self.seats[to_idx].wallet.gold = self.seats[to_idx].wallet.gold.saturating_add(received);

        Ok(GoldTransferSummary {
            from,
            to,
            sent: amount,
            syndicate_bonus,
            received,
        })
    }

    /// Transfers a single uncombined crafting component from one seat's stash to another.
    pub fn gift_component(
        &mut self,
        from: PlayerId,
        to: PlayerId,
        component: EquipmentComponent,
    ) -> Result<(), CurrencyError> {
        if from == to {
            return Err(CurrencyError::SelfTransfer { player: from });
        }
        let from_idx = self.seat_index(from)?;
        let to_idx = self.seat_index(to)?;

        let Some(comp_idx) = self.seats[from_idx]
            .component_stash
            .iter()
            .position(|&c| c == component)
        else {
            return Err(CurrencyError::ComponentNotInStash {
                player: from,
                component,
            });
        };

        let gifted = self.seats[from_idx].component_stash.remove(comp_idx);
        self.seats[to_idx].component_stash.push(gifted);
        Ok(())
    }

    /// Pools deployed units across all seats and evaluates `2 / 4 / 6` bond breakpoints.
    #[must_use]
    pub fn evaluate_coop_bonds(&self) -> BTreeMap<BondTrait, BondStatus> {
        let pooled: Vec<RosterUnit> = self
            .seats
            .iter()
            .flat_map(|seat| seat.board.units.iter().cloned())
            .collect();
        evaluate_bonds(&pooled)
    }

    /// Scales an Archenemy boss's HP, toughness, and phase gates for `1..=4` seats.
    #[must_use]
    pub fn scale_archenemy_boss(
        &self,
        boss_name: impl Into<String>,
        base_hp: u32,
        base_toughness: u32,
    ) -> ArchenemyBossPlan {
        let seat_count = self.seats.len();
        let extra = (seat_count.saturating_sub(1)) as u64;

        // HP scales +75% per extra seat; toughness scales +50% per extra seat.
        let hp_pct = 100u64.saturating_add(75u64.saturating_mul(extra));
        let toughness_pct = 100u64.saturating_add(50u64.saturating_mul(extra));

        let max_hp =
            (u64::from(base_hp).saturating_mul(hp_pct) / 100).min(u64::from(u32::MAX)) as u32;
        let toughness = (u64::from(base_toughness).saturating_mul(toughness_pct) / 100)
            .min(u64::from(u32::MAX)) as u32;

        let phase_2_hp_threshold = ((u64::from(max_hp) * 2) / 3) as u32;
        let phase_3_hp_threshold = max_hp / 3;

        ArchenemyBossPlan {
            boss_name: boss_name.into(),
            seat_count,
            max_hp,
            toughness,
            phase_2_hp_threshold,
            phase_3_hp_threshold,
        }
    }

    /// Calculates shared squad HP lost when a round ends in defeat.
    #[must_use]
    pub fn squad_hp_penalty_on_defeat(surviving_enemies: u32, plane: u8) -> u32 {
        if surviving_enemies == 0 {
            return 0;
        }
        let plane_base = u32::from(plane.max(1)).saturating_mul(2);
        let enemy_damage = surviving_enemies.saturating_mul(3);
        plane_base.saturating_add(enemy_damage)
    }

    fn seat_index(&self, player: PlayerId) -> Result<usize, CurrencyError> {
        self.seats
            .iter()
            .position(|seat| seat.player == player)
            .ok_or(CurrencyError::PlayerNotFound { player })
    }
}
