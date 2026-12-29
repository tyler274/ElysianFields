//! Special multiplayer emblems and sub-tracker strip:
//! Monarch, Initiative + Undercity dungeon progression, Day/Night, Ring-Tempts 0..=4,
//! Poison (lethal >= 10), Energy, Experience, per-slot Commander Tax, and Storm count.

use serde::{Deserialize, Serialize};

use crate::commander_damage::COMMANDER_SLOTS_PER_SEAT;
use crate::error::PoliticsHudError;

/// Lethal poison counter threshold (CR 704.5c).
pub const POISON_LETHAL_THRESHOLD: u16 = 10;
/// Maximum "The Ring tempts you" tier (CR 701.52).
pub const MAX_RING_TEMPTS_LEVEL: u8 = 4;

/// Rooms of the Undercity dungeon in exact branching order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UndercityRoom {
    SecretEntrance,
    Forge,
    LostWell,
    Trap,
    Arena,
    Stash,
    Archives,
    Catacombs,
    ThroneOfTheDeadThree,
}

impl UndercityRoom {
    /// Legal next rooms from this room (Throne wraps back to Secret Entrance on completion).
    #[must_use]
    pub fn next_rooms(self) -> &'static [Self] {
        match self {
            Self::SecretEntrance => &[Self::Forge, Self::LostWell],
            Self::Forge => &[Self::Trap, Self::Arena],
            Self::LostWell => &[Self::Arena, Self::Stash],
            Self::Trap => &[Self::Archives],
            Self::Arena => &[Self::Archives, Self::Catacombs],
            Self::Stash => &[Self::Catacombs],
            Self::Archives | Self::Catacombs => &[Self::ThroneOfTheDeadThree],
            Self::ThroneOfTheDeadThree => &[Self::SecretEntrance],
        }
    }

    /// Default deterministic next room when the player does not specify a branch.
    #[must_use]
    pub fn default_next(self) -> Self {
        self.next_rooms()[0]
    }

    /// Short room label for HUD badges and digests.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::SecretEntrance => "Secret Entrance",
            Self::Forge => "Forge",
            Self::LostWell => "Lost Well",
            Self::Trap => "Trap!",
            Self::Arena => "Arena",
            Self::Stash => "Stash",
            Self::Archives => "Archives",
            Self::Catacombs => "Catacombs",
            Self::ThroneOfTheDeadThree => "Throne of the Dead Three",
        }
    }

    /// Vertical tier inside the Undercity (0 = top entrance, 4 = bottom Throne).
    #[must_use]
    pub fn tier(self) -> u8 {
        match self {
            Self::SecretEntrance => 0,
            Self::Forge | Self::LostWell => 1,
            Self::Trap | Self::Arena | Self::Stash => 2,
            Self::Archives | Self::Catacombs => 3,
            Self::ThroneOfTheDeadThree => 4,
        }
    }
}

/// Per-seat Undercity dungeon progression state.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UndercityProgress {
    pub current_room: Option<UndercityRoom>,
    pub completions: u32,
    pub visited_history: Vec<UndercityRoom>,
}

/// Result returned after venturing into or advancing through the Undercity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndercityAdvanceResult {
    pub seat: u8,
    pub entered_room: UndercityRoom,
    pub completed_dungeon: bool,
    pub completions: u32,
}

/// Global Daybound / Nightbound table designation (CR 730).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DayNightState {
    #[default]
    Neither,
    Day,
    Night,
}

impl DayNightState {
    /// Transitions `Neither -> Day`, `Day -> Night`, and `Night -> Day`.
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Neither | Self::Night => Self::Day,
            Self::Day => Self::Night,
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Neither => "neither",
            Self::Day => "day",
            Self::Night => "night",
        }
    }
}

/// Alert emitted when a seat reaches lethal poison counters (`>= 10`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoisonAlert {
    pub seat: u8,
    pub poison_counters: u16,
}

/// Per-seat counters, Ring-Tempts level, partner commander tax, and dungeon state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatCounters {
    pub seat: u8,
    pub poison: u16,
    pub energy: u32,
    pub experience: u32,
    /// Additional generic mana tax for commander slot `0` and slot `1` (steps of 2 per CR 903.8).
    pub commander_tax: [u16; COMMANDER_SLOTS_PER_SEAT],
    pub ring_tempts_level: u8,
    pub undercity: UndercityProgress,
}

impl SeatCounters {
    #[must_use]
    pub fn new(seat: u8) -> Self {
        Self {
            seat,
            poison: 0,
            energy: 0,
            experience: 0,
            commander_tax: [0; COMMANDER_SLOTS_PER_SEAT],
            ring_tempts_level: 0,
            undercity: UndercityProgress::default(),
        }
    }

    /// Returns `true` if this seat has reached lethal poison (`>= 10`).
    #[must_use]
    pub fn is_poison_lethal(&self) -> bool {
        self.poison >= POISON_LETHAL_THRESHOLD
    }
}

/// Table-wide emblem designations, storm count, and per-seat multiplayer counters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecialTrackersState {
    seat_count: u8,
    pub monarch: Option<u8>,
    pub initiative: Option<u8>,
    pub day_night: DayNightState,
    pub storm_count: u32,
    seat_counters: Vec<SeatCounters>,
}

impl SpecialTrackersState {
    /// Creates an initialized special tracker strip for `seat_count` seats.
    #[must_use]
    pub fn new(seat_count: u8) -> Self {
        let seat_counters = (0..seat_count).map(SeatCounters::new).collect();
        Self {
            seat_count,
            monarch: None,
            initiative: None,
            day_night: DayNightState::Neither,
            storm_count: 0,
            seat_counters,
        }
    }

    fn validate_seat(&self, seat: u8) -> Result<(), PoliticsHudError> {
        if seat >= self.seat_count {
            return Err(PoliticsHudError::InvalidSeat {
                seat,
                seat_count: self.seat_count,
            });
        }
        Ok(())
    }

    fn validate_slot(slot: u8) -> Result<usize, PoliticsHudError> {
        let idx = usize::from(slot);
        if idx >= COMMANDER_SLOTS_PER_SEAT {
            return Err(PoliticsHudError::InvalidCommanderSlot { slot });
        }
        Ok(idx)
    }

    /// Assigns the Monarch crown directly to `seat`.
    pub fn set_monarch(&mut self, seat: u8) -> Result<(), PoliticsHudError> {
        self.validate_seat(seat)?;
        self.monarch = Some(seat);
        Ok(())
    }

    /// Transfers the Monarch crown on combat damage if `defender_seat` currently holds it.
    /// Returns `true` if the crown changed hands.
    pub fn transfer_monarch_on_combat_damage(
        &mut self,
        attacker_seat: u8,
        defender_seat: u8,
    ) -> Result<bool, PoliticsHudError> {
        self.validate_seat(attacker_seat)?;
        self.validate_seat(defender_seat)?;
        if self.monarch == Some(defender_seat) && attacker_seat != defender_seat {
            self.monarch = Some(attacker_seat);
            return Ok(true);
        }
        Ok(false)
    }

    /// Grants the Initiative to `seat` and ventures into the Undercity.
    pub fn take_initiative(
        &mut self,
        seat: u8,
    ) -> Result<UndercityAdvanceResult, PoliticsHudError> {
        self.validate_seat(seat)?;
        self.initiative = Some(seat);
        self.venture_undercity(seat, None)
    }

    /// Transfers the Initiative on combat damage if `defender_seat` currently holds it,
    /// venturing the new holder into the Undercity.
    pub fn transfer_initiative_on_combat_damage(
        &mut self,
        attacker_seat: u8,
        defender_seat: u8,
    ) -> Result<Option<UndercityAdvanceResult>, PoliticsHudError> {
        self.validate_seat(attacker_seat)?;
        self.validate_seat(defender_seat)?;
        if self.initiative == Some(defender_seat) && attacker_seat != defender_seat {
            let result = self.take_initiative(attacker_seat)?;
            return Ok(Some(result));
        }
        Ok(None)
    }

    /// Advances `seat` one room through the Undercity, wrapping from Throne back to Secret Entrance.
    pub fn venture_undercity(
        &mut self,
        seat: u8,
        next_choice: Option<UndercityRoom>,
    ) -> Result<UndercityAdvanceResult, PoliticsHudError> {
        self.validate_seat(seat)?;
        let progress = &mut self.seat_counters[usize::from(seat)].undercity;

        let (entered_room, completed_dungeon) = match progress.current_room {
            None => {
                if let Some(choice) = next_choice
                    && choice != UndercityRoom::SecretEntrance
                {
                    return Err(PoliticsHudError::InvalidDungeonChoice {
                        from: "outside",
                        next: choice.label(),
                    });
                }
                (UndercityRoom::SecretEntrance, false)
            }
            Some(current) => {
                let target = next_choice.unwrap_or_else(|| current.default_next());
                if !current.next_rooms().contains(&target) {
                    return Err(PoliticsHudError::InvalidDungeonChoice {
                        from: current.label(),
                        next: target.label(),
                    });
                }
                let completed = current == UndercityRoom::ThroneOfTheDeadThree;
                (target, completed)
            }
        };

        if completed_dungeon {
            progress.completions = progress.completions.saturating_add(1);
        }
        progress.current_room = Some(entered_room);
        progress.visited_history.push(entered_room);

        Ok(UndercityAdvanceResult {
            seat,
            entered_room,
            completed_dungeon,
            completions: progress.completions,
        })
    }

    /// Sets the global Day/Night designation.
    pub fn set_day_night(&mut self, state: DayNightState) {
        self.day_night = state;
    }

    /// Advances Day/Night (`Neither -> Day`, `Day -> Night`, `Night -> Day`).
    pub fn advance_day_night(&mut self) -> DayNightState {
        self.day_night = self.day_night.next();
        self.day_night
    }

    /// Increments `seat`'s Ring-Tempts level by 1, capped at 4.
    pub fn tempt_by_ring(&mut self, seat: u8) -> Result<u8, PoliticsHudError> {
        self.validate_seat(seat)?;
        let counters = &mut self.seat_counters[usize::from(seat)];
        counters.ring_tempts_level = counters
            .ring_tempts_level
            .saturating_add(1)
            .min(MAX_RING_TEMPTS_LEVEL);
        Ok(counters.ring_tempts_level)
    }

    /// Sets `seat`'s Ring-Tempts level explicitly (`0..=4`).
    pub fn set_ring_level(&mut self, seat: u8, level: u8) -> Result<(), PoliticsHudError> {
        self.validate_seat(seat)?;
        if level > MAX_RING_TEMPTS_LEVEL {
            return Err(PoliticsHudError::InvalidRingLevel { level });
        }
        self.seat_counters[usize::from(seat)].ring_tempts_level = level;
        Ok(())
    }

    /// Adds poison counters to `seat` and returns a [`PoisonAlert`] when lethal (`>= 10`).
    pub fn add_poison(
        &mut self,
        seat: u8,
        amount: u16,
    ) -> Result<Option<PoisonAlert>, PoliticsHudError> {
        self.validate_seat(seat)?;
        let counters = &mut self.seat_counters[usize::from(seat)];
        counters.poison = counters.poison.saturating_add(amount);
        if counters.is_poison_lethal() {
            Ok(Some(PoisonAlert {
                seat,
                poison_counters: counters.poison,
            }))
        } else {
            Ok(None)
        }
    }

    /// Adds energy counters to `seat`.
    pub fn add_energy(&mut self, seat: u8, amount: u32) -> Result<u32, PoliticsHudError> {
        self.validate_seat(seat)?;
        let counters = &mut self.seat_counters[usize::from(seat)];
        counters.energy = counters.energy.saturating_add(amount);
        Ok(counters.energy)
    }

    /// Spends up to `amount` energy counters from `seat`, returning `true` if sufficient.
    pub fn spend_energy(&mut self, seat: u8, amount: u32) -> Result<bool, PoliticsHudError> {
        self.validate_seat(seat)?;
        let counters = &mut self.seat_counters[usize::from(seat)];
        if counters.energy < amount {
            return Ok(false);
        }
        counters.energy -= amount;
        Ok(true)
    }

    /// Adds experience counters to `seat`.
    pub fn add_experience(&mut self, seat: u8, amount: u32) -> Result<u32, PoliticsHudError> {
        self.validate_seat(seat)?;
        let counters = &mut self.seat_counters[usize::from(seat)];
        counters.experience = counters.experience.saturating_add(amount);
        Ok(counters.experience)
    }

    /// Records a commander cast from the command zone, adding `+2` tax to that partner slot.
    pub fn record_commander_cast(
        &mut self,
        seat: u8,
        commander_slot: u8,
    ) -> Result<u16, PoliticsHudError> {
        self.validate_seat(seat)?;
        let slot_idx = Self::validate_slot(commander_slot)?;
        let tax = &mut self.seat_counters[usize::from(seat)].commander_tax[slot_idx];
        *tax = tax.saturating_add(2);
        Ok(*tax)
    }

    /// Increments the global spell storm count by 1.
    pub fn increment_storm(&mut self) -> u32 {
        self.storm_count = self.storm_count.saturating_add(1);
        self.storm_count
    }

    /// Resets storm count to 0 at turn rollover.
    pub fn reset_storm(&mut self) {
        self.storm_count = 0;
    }

    /// Returns all per-seat counters.
    #[must_use]
    pub fn seat_counters(&self) -> &[SeatCounters] {
        &self.seat_counters
    }

    /// Returns counters for a single seat.
    #[must_use]
    pub fn counters_for(&self, seat: u8) -> Option<&SeatCounters> {
        self.seat_counters.get(usize::from(seat))
    }

    /// Returns lethal poison alerts across all seats.
    #[must_use]
    pub fn poison_alerts(&self) -> Vec<PoisonAlert> {
        self.seat_counters
            .iter()
            .filter(|c| c.is_poison_lethal())
            .map(|c| PoisonAlert {
                seat: c.seat,
                poison_counters: c.poison,
            })
            .collect()
    }

    /// Validates internal tracker invariants after deserialization.
    pub(crate) fn validate_layout(&self, expected_seat_count: u8) -> Result<(), PoliticsHudError> {
        if self.seat_count != expected_seat_count {
            return Err(PoliticsHudError::Serialization(format!(
                "trackers seat_count {} does not match pod seat_count {expected_seat_count}",
                self.seat_count
            )));
        }
        if self.seat_counters.len() != usize::from(expected_seat_count) {
            return Err(PoliticsHudError::Serialization(format!(
                "seat_counters length {} does not match seat_count {expected_seat_count}",
                self.seat_counters.len()
            )));
        }
        if let Some(m) = self.monarch
            && m >= expected_seat_count
        {
            return Err(PoliticsHudError::Serialization(format!(
                "monarch seat {m} out of range for {expected_seat_count}-seat pod"
            )));
        }
        if let Some(i) = self.initiative
            && i >= expected_seat_count
        {
            return Err(PoliticsHudError::Serialization(format!(
                "initiative seat {i} out of range for {expected_seat_count}-seat pod"
            )));
        }
        for (idx, c) in self.seat_counters.iter().enumerate() {
            if usize::from(c.seat) != idx {
                return Err(PoliticsHudError::Serialization(format!(
                    "seat_counters entry at index {idx} has mismatched seat {}",
                    c.seat
                )));
            }
            if c.ring_tempts_level > MAX_RING_TEMPTS_LEVEL {
                return Err(PoliticsHudError::Serialization(format!(
                    "seat {} ring_tempts_level {} exceeds max {MAX_RING_TEMPTS_LEVEL}",
                    c.seat, c.ring_tempts_level
                )));
            }
        }
        Ok(())
    }

    /// Appends canonical string segments for FNV-1a state digesting.
    pub fn append_digest_parts(&self, parts: &mut Vec<String>) {
        parts.push(format!(
            "trackers:m={:?}:i={:?}:dn={}:storm={}",
            self.monarch,
            self.initiative,
            self.day_night.label(),
            self.storm_count,
        ));
        for c in &self.seat_counters {
            let room = c
                .undercity
                .current_room
                .map_or("none", UndercityRoom::label);
            parts.push(format!(
                "sc:{}:p={}:e={}:xp={}:tax={}/{}:ring={}:uc={}/{}",
                c.seat,
                c.poison,
                c.energy,
                c.experience,
                c.commander_tax[0],
                c.commander_tax[1],
                c.ring_tempts_level,
                room,
                c.undercity.completions,
            ));
        }
    }
}
