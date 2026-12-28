#![forbid(unsafe_code)]
//! Monotonic floor progression bounds, player HP conservation clamping with fail-closed
//! zero-max-HP guard, and bounded curio inventory cap enforcement.
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::session::DEFAULT_STARTING_HP;
use crate::star_map::{ACT_COUNT, DEFAULT_REGULAR_FLOORS, MAX_REGULAR_FLOORS, MIN_REGULAR_FLOORS};

/// Minimum legal floor index in a run.
pub const MIN_RUN_FLOOR: u16 = 1;

/// Minimum total floors across all acts (regular + Start + Boss per act).
pub const MIN_TOTAL_RUN_FLOORS: u16 = (ACT_COUNT * (MIN_REGULAR_FLOORS + 2)) as u16;

/// Default total floors across all acts (regular + Start + Boss per act).
pub const DEFAULT_MAX_RUN_FLOOR: u16 = (ACT_COUNT * (DEFAULT_REGULAR_FLOORS + 2)) as u16;

/// Hard ceiling for total floors across all acts.
pub const HARD_MAX_RUN_FLOOR: u16 = (ACT_COUNT * (MAX_REGULAR_FLOORS + 2)) as u16;

/// Minimum allowed curio inventory capacity.
pub const MIN_CURIO_INVENTORY_CAP: u16 = 1;

/// Default curio inventory capacity.
pub const DEFAULT_CURIO_INVENTORY_CAP: u16 = 16;

/// Hard ceiling for curio inventory capacity.
pub const MAX_CURIO_INVENTORY_CAP: u16 = 64;

/// Maximum permitted `max_hp` bound for a player seat.
pub const MAX_ALLOWED_PLAYER_HP: i32 = 10_000;

/// Deterministic error returned when floor, HP, or curio bounds are violated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoguelikeBoundError {
    /// Player `max_hp` was non-positive (`<= 0`) or exceeded [`MAX_ALLOWED_PLAYER_HP`].
    InvalidMaxHp { max_hp: i32 },
    /// Attempted floor transition skipped ahead, moved backward, or exceeded `max_floor`.
    InvalidFloorTransition {
        from_floor: u16,
        to_floor: u16,
        max_floor: u16,
    },
    /// Curio identifier was empty or whitespace-only.
    EmptyCurioId,
    /// Curio identifier contained control or invisible/bidi characters.
    InvalidCurioId,
    /// Curio identifier already exists in the bounded inventory.
    DuplicateCurioId { curio_id: String },
    /// Inventory already reached its clamped curio cap.
    CurioInventoryFull { count: usize, cap: u16 },
}

/// Conserved player HP snapshot satisfying `0 <= hp <= max_hp` and `max_hp > 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerHpBounds {
    pub hp: i32,
    pub max_hp: i32,
}

impl PlayerHpBounds {
    /// Default starting HP state reusing [`DEFAULT_STARTING_HP`].
    #[must_use]
    pub const fn default_starting() -> Self {
        Self {
            hp: DEFAULT_STARTING_HP,
            max_hp: DEFAULT_STARTING_HP,
        }
    }

    /// Returns `true` when the player seat has reached `0` HP.
    #[must_use]
    pub const fn is_defeated(self) -> bool {
        self.hp <= 0
    }
}

/// Conservation outcome for bounded curio grants (`granted + rejected == requested`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurioCapGrantOutcome {
    pub count_after: u16,
    pub cap: u16,
    pub granted: u16,
    pub rejected: u16,
}

/// Clamps `requested_max` into `[MIN_RUN_FLOOR, HARD_MAX_RUN_FLOOR]`.
#[must_use]
pub const fn clamp_max_run_floor_pure(requested_max: u16) -> u16 {
    if requested_max < MIN_RUN_FLOOR {
        MIN_RUN_FLOOR
    } else if requested_max > HARD_MAX_RUN_FLOOR {
        HARD_MAX_RUN_FLOOR
    } else {
        requested_max
    }
}

/// Advances `current_floor` monotonically within `[MIN_RUN_FLOOR, clamped_max_floor]`.
#[must_use]
pub const fn advance_run_floor_pure(current_floor: u16, max_floor: u16, steps: u16) -> u16 {
    let eff_max = clamp_max_run_floor_pure(max_floor);
    let clamped_current = if current_floor < MIN_RUN_FLOOR {
        MIN_RUN_FLOOR
    } else if current_floor > eff_max {
        eff_max
    } else {
        current_floor
    };
    let advanced = clamped_current.saturating_add(steps);
    if advanced > eff_max {
        eff_max
    } else {
        advanced
    }
}

/// Validates a single monotonic floor transition (`1 <= from <= to <= max_floor` and `to - from <= 1`).
pub const fn validate_floor_step_pure(
    from_floor: u16,
    to_floor: u16,
    max_floor: u16,
) -> Result<u16, RoguelikeBoundError> {
    let eff_max = clamp_max_run_floor_pure(max_floor);
    if from_floor < MIN_RUN_FLOOR
        || from_floor > eff_max
        || to_floor < from_floor
        || to_floor > eff_max
        || to_floor - from_floor > 1
    {
        return Err(RoguelikeBoundError::InvalidFloorTransition {
            from_floor,
            to_floor,
            max_floor: eff_max,
        });
    }
    Ok(to_floor)
}

/// Validates `max_hp` (failing closed on `max_hp <= 0` or `> MAX_ALLOWED_PLAYER_HP`)
/// and clamps `hp` strictly into `[0, max_hp]`.
pub const fn validate_player_hp_state_pure(
    hp: i32,
    max_hp: i32,
) -> Result<PlayerHpBounds, RoguelikeBoundError> {
    if max_hp <= 0 || max_hp > MAX_ALLOWED_PLAYER_HP {
        return Err(RoguelikeBoundError::InvalidMaxHp { max_hp });
    }
    let clamped_hp = if hp < 0 {
        0
    } else if hp > max_hp {
        max_hp
    } else {
        hp
    };
    Ok(PlayerHpBounds {
        hp: clamped_hp,
        max_hp,
    })
}

/// Applies a signed HP delta (damage if negative, heal if positive) with fail-closed
/// `max_hp` validation and strict `[0, max_hp]` clamping.
pub fn apply_hp_delta_pure(
    hp: i32,
    max_hp: i32,
    delta: i32,
) -> Result<PlayerHpBounds, RoguelikeBoundError> {
    let state = validate_player_hp_state_pure(hp, max_hp)?;
    let next_raw = state.hp.saturating_add(delta);
    validate_player_hp_state_pure(next_raw, state.max_hp)
}

/// Clamps a curio inventory capacity into `[MIN_CURIO_INVENTORY_CAP, MAX_CURIO_INVENTORY_CAP]`.
#[must_use]
pub const fn clamp_curio_cap_pure(requested_cap: u16) -> u16 {
    if requested_cap < MIN_CURIO_INVENTORY_CAP {
        MIN_CURIO_INVENTORY_CAP
    } else if requested_cap > MAX_CURIO_INVENTORY_CAP {
        MAX_CURIO_INVENTORY_CAP
    } else {
        requested_cap
    }
}

/// Grants up to `add_count` curios against a clamped cap, guaranteeing
/// `count_after <= cap` and `granted + rejected == add_count`.
#[must_use]
pub const fn grant_curios_bounded_pure(
    current_count: u16,
    requested_cap: u16,
    add_count: u16,
) -> CurioCapGrantOutcome {
    let eff_cap = clamp_curio_cap_pure(requested_cap);
    let eff_current = if current_count > eff_cap {
        eff_cap
    } else {
        current_count
    };
    let headroom = eff_cap - eff_current;
    let granted = if add_count <= headroom {
        add_count
    } else {
        headroom
    };
    let rejected = add_count - granted;
    CurioCapGrantOutcome {
        count_after: eff_current + granted,
        cap: eff_cap,
        granted,
        rejected,
    }
}

/// Removes curios safely without underflow.
#[must_use]
pub const fn remove_curios_bounded_pure(current_count: u16, remove_count: u16) -> u16 {
    current_count.saturating_sub(remove_count)
}

/// Inserts a unique non-empty curio ID into a bounded `BTreeSet` inventory.
pub fn try_insert_unique_curio(
    inventory: &mut BTreeSet<String>,
    requested_cap: u16,
    curio_id: &str,
) -> Result<u16, RoguelikeBoundError> {
    let trimmed = curio_id.trim();
    if trimmed.is_empty() {
        return Err(RoguelikeBoundError::EmptyCurioId);
    }
    if curio_id.chars().any(|c| {
        c.is_control()
            || matches!(
                c,
                '\u{00AD}'
                    | '\u{061C}'
                    | '\u{180E}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2060}'..='\u{2069}'
                    | '\u{FEFF}'
            )
    }) {
        return Err(RoguelikeBoundError::InvalidCurioId);
    }
    let eff_cap = clamp_curio_cap_pure(requested_cap);
    if inventory.contains(trimmed) {
        return Err(RoguelikeBoundError::DuplicateCurioId {
            curio_id: trimmed.to_owned(),
        });
    }
    if inventory.len() >= eff_cap as usize {
        return Err(RoguelikeBoundError::CurioInventoryFull {
            count: inventory.len(),
            cap: eff_cap,
        });
    }
    let _ = inventory.insert(trimmed.to_owned());
    Ok(u16::try_from(inventory.len()).unwrap_or(eff_cap))
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_floor_progression_and_curio_cap_bounded() {
        let current_floor: u16 = kani::any();
        let max_floor: u16 = kani::any();
        let steps: u16 = kani::any();

        let eff_max = clamp_max_run_floor_pure(max_floor);
        assert!(eff_max >= MIN_RUN_FLOOR);
        assert!(eff_max <= HARD_MAX_RUN_FLOOR);

        let clamped_cur = if current_floor < MIN_RUN_FLOOR {
            MIN_RUN_FLOOR
        } else if current_floor > eff_max {
            eff_max
        } else {
            current_floor
        };
        let next_floor = advance_run_floor_pure(current_floor, max_floor, steps);
        assert!(next_floor >= clamped_cur);
        assert!(next_floor >= MIN_RUN_FLOOR);
        assert!(next_floor <= eff_max);

        let curio_count: u16 = kani::any();
        let curio_cap: u16 = kani::any();
        let add_count: u16 = kani::any();
        let out = grant_curios_bounded_pure(curio_count, curio_cap, add_count);
        assert!(out.cap >= MIN_CURIO_INVENTORY_CAP);
        assert!(out.cap <= MAX_CURIO_INVENTORY_CAP);
        assert!(out.count_after <= out.cap);
        assert!(out.granted + out.rejected == add_count);
    }

    #[kani::proof]
    fn kani_player_hp_conservation_and_zero_max_guard() {
        let hp: i32 = kani::any();
        let max_hp: i32 = kani::any();
        let delta: i32 = kani::any();

        match apply_hp_delta_pure(hp, max_hp, delta) {
            Ok(next) => {
                assert!(max_hp > 0);
                assert!(max_hp <= MAX_ALLOWED_PLAYER_HP);
                assert!(next.max_hp == max_hp);
                assert!(next.hp >= 0);
                assert!(next.hp <= next.max_hp);
            }
            Err(RoguelikeBoundError::InvalidMaxHp { max_hp: bad }) => {
                assert!(bad == max_hp);
                assert!(max_hp <= 0 || max_hp > MAX_ALLOWED_PLAYER_HP);
            }
            Err(_) => {
                assert!(false);
            }
        }
    }
}
