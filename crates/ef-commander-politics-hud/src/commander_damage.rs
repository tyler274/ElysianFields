//! Partner-aware 4x4 (or NxN) commander damage matrix enforcing CR 903.10a.
//!
//! Partner commanders occupy separate slots (`0` and `1`) and NEVER pool combat damage.

use serde::{Deserialize, Serialize};

use crate::error::PoliticsHudError;

/// Maximum commander slots tracked per seat (supports solo or Partner/Background pairs).
pub const COMMANDER_SLOTS_PER_SEAT: usize = 2;
/// HUD warning threshold for commander combat damage from a single commander.
pub const COMMANDER_DANGER_THRESHOLD: u16 = 15;
/// CR 903.10a lethal commander combat damage threshold from a single commander.
pub const COMMANDER_LETHAL_THRESHOLD: u16 = 21;

/// Severity level for a commander damage alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CommanderDamageAlertKind {
    DangerAlert,
    LethalCommanderDamage,
}

impl CommanderDamageAlertKind {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::DangerAlert => "danger_alert",
            Self::LethalCommanderDamage => "lethal_commander_damage",
        }
    }
}

/// Alert emitted when a single `(attacker_seat, commander_slot)` hits 15+ or 21+ damage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDamageAlert {
    pub attacker_seat: u8,
    pub commander_slot: u8,
    pub defender_seat: u8,
    pub total_damage: u16,
    pub kind: CommanderDamageAlertKind,
}

/// Separate-slot commander damage matrix supporting 2-8 seats (4x4 matrix for standard pods).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDamageBoard {
    seat_count: u8,
    /// Flat row-major buffer indexed by `(attacker_seat * 2 + commander_slot) * seat_count + defender_seat`.
    entries: Vec<u16>,
}

impl CommanderDamageBoard {
    /// Creates a zeroed commander damage board for `seat_count` seats.
    #[must_use]
    pub fn new(seat_count: u8) -> Self {
        let len = usize::from(seat_count) * COMMANDER_SLOTS_PER_SEAT * usize::from(seat_count);
        Self {
            seat_count,
            entries: vec![0; len],
        }
    }

    fn validate(
        &self,
        attacker_seat: u8,
        commander_slot: u8,
        defender_seat: u8,
    ) -> Result<usize, PoliticsHudError> {
        if attacker_seat >= self.seat_count {
            return Err(PoliticsHudError::InvalidSeat {
                seat: attacker_seat,
                seat_count: self.seat_count,
            });
        }
        if defender_seat >= self.seat_count {
            return Err(PoliticsHudError::InvalidSeat {
                seat: defender_seat,
                seat_count: self.seat_count,
            });
        }
        if usize::from(commander_slot) >= COMMANDER_SLOTS_PER_SEAT {
            return Err(PoliticsHudError::InvalidCommanderSlot {
                slot: commander_slot,
            });
        }
        let sc = usize::from(self.seat_count);
        Ok(
            (usize::from(attacker_seat) * COMMANDER_SLOTS_PER_SEAT + usize::from(commander_slot))
                * sc
                + usize::from(defender_seat),
        )
    }

    /// Records combat damage dealt by a specific commander slot without pooling Partner damage.
    /// Returns any newly crossed danger (`>= 15`) or lethal (`>= 21`) alerts.
    pub fn record_damage(
        &mut self,
        attacker_seat: u8,
        commander_slot: u8,
        defender_seat: u8,
        amount: u16,
    ) -> Result<Vec<CommanderDamageAlert>, PoliticsHudError> {
        let idx = self.validate(attacker_seat, commander_slot, defender_seat)?;
        let prev = self.entries[idx];
        let next = prev.saturating_add(amount);
        self.entries[idx] = next;

        let mut alerts = Vec::new();
        if prev < COMMANDER_LETHAL_THRESHOLD && next >= COMMANDER_LETHAL_THRESHOLD {
            alerts.push(CommanderDamageAlert {
                attacker_seat,
                commander_slot,
                defender_seat,
                total_damage: next,
                kind: CommanderDamageAlertKind::LethalCommanderDamage,
            });
        } else if prev < COMMANDER_DANGER_THRESHOLD && next >= COMMANDER_DANGER_THRESHOLD {
            alerts.push(CommanderDamageAlert {
                attacker_seat,
                commander_slot,
                defender_seat,
                total_damage: next,
                kind: CommanderDamageAlertKind::DangerAlert,
            });
        }
        Ok(alerts)
    }

    /// Returns cumulative combat damage from `(attacker_seat, commander_slot)` to `defender_seat`.
    pub fn damage_dealt(
        &self,
        attacker_seat: u8,
        commander_slot: u8,
        defender_seat: u8,
    ) -> Result<u16, PoliticsHudError> {
        let idx = self.validate(attacker_seat, commander_slot, defender_seat)?;
        Ok(self.entries[idx])
    }

    /// Returns the highest single-commander combat damage `attacker_seat` has dealt to any seat.
    #[must_use]
    pub fn max_damage_dealt_by(&self, attacker_seat: u8) -> u16 {
        if attacker_seat >= self.seat_count {
            return 0;
        }
        let mut best = 0u16;
        for slot in 0..COMMANDER_SLOTS_PER_SEAT {
            for defender in 0..usize::from(self.seat_count) {
                let idx = (usize::from(attacker_seat) * COMMANDER_SLOTS_PER_SEAT + slot)
                    * usize::from(self.seat_count)
                    + defender;
                best = best.max(self.entries[idx]);
            }
        }
        best
    }

    /// Returns `true` if any single commander slot has dealt `>= 21` damage to `defender_seat`.
    #[must_use]
    pub fn is_lethal_to(&self, defender_seat: u8) -> bool {
        if defender_seat >= self.seat_count {
            return false;
        }
        let sc = usize::from(self.seat_count);
        for attacker in 0..sc {
            for slot in 0..COMMANDER_SLOTS_PER_SEAT {
                let idx =
                    (attacker * COMMANDER_SLOTS_PER_SEAT + slot) * sc + usize::from(defender_seat);
                if self.entries[idx] >= COMMANDER_LETHAL_THRESHOLD {
                    return true;
                }
            }
        }
        false
    }

    /// Returns the NxN damage matrix for a single commander slot (`0` or `1`).
    pub fn matrix_for_slot(&self, commander_slot: u8) -> Result<Vec<Vec<u16>>, PoliticsHudError> {
        if usize::from(commander_slot) >= COMMANDER_SLOTS_PER_SEAT {
            return Err(PoliticsHudError::InvalidCommanderSlot {
                slot: commander_slot,
            });
        }
        let sc = usize::from(self.seat_count);
        let mut matrix = Vec::with_capacity(sc);
        for attacker in 0..sc {
            let mut row = Vec::with_capacity(sc);
            for defender in 0..sc {
                let idx = (attacker * COMMANDER_SLOTS_PER_SEAT + usize::from(commander_slot)) * sc
                    + defender;
                row.push(self.entries[idx]);
            }
            matrix.push(row);
        }
        Ok(matrix)
    }

    /// Returns all currently active danger and lethal commander damage alerts on the board.
    #[must_use]
    pub fn active_alerts(&self) -> Vec<CommanderDamageAlert> {
        let sc = usize::from(self.seat_count);
        let mut alerts = Vec::new();
        for attacker in 0..sc {
            for slot in 0..COMMANDER_SLOTS_PER_SEAT {
                for defender in 0..sc {
                    let dmg =
                        self.entries[(attacker * COMMANDER_SLOTS_PER_SEAT + slot) * sc + defender];
                    let kind = if dmg >= COMMANDER_LETHAL_THRESHOLD {
                        Some(CommanderDamageAlertKind::LethalCommanderDamage)
                    } else if dmg >= COMMANDER_DANGER_THRESHOLD {
                        Some(CommanderDamageAlertKind::DangerAlert)
                    } else {
                        None
                    };
                    if let Some(kind) = kind {
                        alerts.push(CommanderDamageAlert {
                            attacker_seat: attacker as u8,
                            commander_slot: slot as u8,
                            defender_seat: defender as u8,
                            total_damage: dmg,
                            kind,
                        });
                    }
                }
            }
        }
        alerts
    }

    /// Validates internal buffer invariants after deserialization.
    pub(crate) fn validate_layout(&self, expected_seat_count: u8) -> Result<(), PoliticsHudError> {
        if self.seat_count != expected_seat_count {
            return Err(PoliticsHudError::Serialization(format!(
                "commander damage seat_count {} does not match pod seat_count {expected_seat_count}",
                self.seat_count
            )));
        }
        let expected_len = usize::from(expected_seat_count)
            * COMMANDER_SLOTS_PER_SEAT
            * usize::from(expected_seat_count);
        if self.entries.len() != expected_len {
            return Err(PoliticsHudError::Serialization(format!(
                "commander damage entries length {} does not match expected {expected_len}",
                self.entries.len()
            )));
        }
        Ok(())
    }

    /// Appends canonical string segments for FNV-1a state digesting.
    pub fn append_digest_parts(&self, parts: &mut Vec<String>) {
        parts.push(format!("cmdr_seats:{}", self.seat_count));
        let sc = usize::from(self.seat_count);
        for attacker in 0..sc {
            for slot in 0..COMMANDER_SLOTS_PER_SEAT {
                for defender in 0..sc {
                    let dmg =
                        self.entries[(attacker * COMMANDER_SLOTS_PER_SEAT + slot) * sc + defender];
                    if dmg > 0 {
                        parts.push(format!("cdmg:{attacker}:{slot}:{defender}:{dmg}"));
                    }
                }
            }
        }
    }
}
