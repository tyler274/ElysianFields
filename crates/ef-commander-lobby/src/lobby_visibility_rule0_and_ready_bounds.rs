//! Host authority checks, `Open`/`Closed` decklist visibility enforcement
//! (host validates legality while hiding closed lists from opponents/spectators),
//! pod seat capacity (`2..=4`), and ready-check lock launch guards.
//!
//! Zero-Bevy, `#![forbid(unsafe_code)]`, pure integer, zero floats, zero
//! `HashMap`/`HashSet`/`std::time`/`rand`, `wasm32`-clean, and pure ASCII.
//! Reuses `ef_mtg_deckbuilder::DecklistVisibility` (zero duplicate enum) and
//! `ef_match_controller::fnv1a_64` (zero new local hash helper).

use ef_match_controller::fnv1a_64;
use ef_mtg_deckbuilder::DecklistVisibility;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Minimum players required to form a valid Commander pod.
pub const MIN_POD_SEATS: u8 = 2;

/// Maximum players permitted in a standard Commander pod.
pub const MAX_POD_SEATS: u8 = 4;

/// Host-only lobby administrative operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostActionKind {
    SetVisibility,
    SetBanlistOverride,
    LockReadyCheck,
    LaunchPod,
}

/// Fail-closed validation errors emitted by lobby authority, visibility, and ready guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum LobbyBoundsError {
    #[error("seat count {seat_count} outside [{MIN_POD_SEATS}, {MAX_POD_SEATS}]")]
    InvalidSeatCount { seat_count: u8 },
    #[error("seat {seat} out of bounds for {seat_count}-seat pod")]
    SeatOutOfBounds { seat: u8, seat_count: u8 },
    #[error("seat {actor_seat} lacks host authority (host is seat {host_seat})")]
    NotHost { actor_seat: u8, host_seat: u8 },
    #[error("ready check is locked; seat readiness cannot be modified")]
    ReadyCheckLocked,
    #[error("ready check must be locked before launching")]
    ReadyCheckNotLocked,
    #[error("Rule 0 consensus is required before launching")]
    MissingRule0Consensus,
    #[error("not all seated players are ready (ready_mask={ready_mask:#x}, need={need_mask:#x})")]
    NotAllSeatsReady { ready_mask: u8, need_mask: u8 },
    #[error("not all decklists passed host legality validation")]
    UnvalidatedDecklists { validated_mask: u8, need_mask: u8 },
}

/// Validates pod seat count strictly within `2..=4`.
///
/// # Errors
///
/// Returns [`LobbyBoundsError::InvalidSeatCount`] when outside `2..=4`.
pub const fn validate_pod_seat_count_pure(seat_count: u8) -> Result<u8, LobbyBoundsError> {
    if seat_count < MIN_POD_SEATS || seat_count > MAX_POD_SEATS {
        return Err(LobbyBoundsError::InvalidSeatCount { seat_count });
    }
    Ok(seat_count)
}

/// Verifies `actor_seat` holds host authority inside a valid `2..=4` seat pod.
///
/// # Errors
///
/// Fails closed if `seat_count`, `host_seat`, or `actor_seat` is invalid, or if `actor_seat != host_seat`.
pub const fn authorize_host_action_pure(
    actor_seat: u8,
    host_seat: u8,
    seat_count: u8,
) -> Result<(), LobbyBoundsError> {
    if let Err(err) = validate_pod_seat_count_pure(seat_count) {
        return Err(err);
    }
    if host_seat >= seat_count {
        return Err(LobbyBoundsError::SeatOutOfBounds {
            seat: host_seat,
            seat_count,
        });
    }
    if actor_seat >= seat_count {
        return Err(LobbyBoundsError::SeatOutOfBounds {
            seat: actor_seat,
            seat_count,
        });
    }
    if actor_seat != host_seat {
        return Err(LobbyBoundsError::NotHost {
            actor_seat,
            host_seat,
        });
    }
    Ok(())
}

/// Pure decklist visibility inspection policy reusing `ef_mtg_deckbuilder::DecklistVisibility`:
/// - Owning seat always sees its own decklist.
/// - Host validator (`is_host_validator == true`) may validate legality even when `Closed`.
/// - Opponents and spectators (`None`) see decklists strictly when `Open`.
#[must_use]
pub const fn can_viewer_inspect_decklist_pure(
    visibility: DecklistVisibility,
    viewer_seat: Option<u8>,
    owner_seat: u8,
    is_host_validator: bool,
) -> bool {
    if is_host_validator {
        return true;
    }
    if let Some(viewer) = viewer_seat
        && viewer == owner_seat
    {
        return true;
    }
    matches!(visibility, DecklistVisibility::Open)
}

/// Computes the bitmask covering all valid seats `0..seat_count` for `seat_count` in `2..=4`.
#[must_use]
pub const fn full_seat_mask_pure(seat_count: u8) -> u8 {
    if seat_count == 0 || seat_count > 8 {
        0
    } else {
        (1_u8 << seat_count) - 1
    }
}

/// Strict pod launch precondition check shared with Kani proofs.
///
/// # Errors
///
/// Fails closed unless seat count is in `2..=4`, ready check is locked, Rule 0
/// consensus is reached, and every seated player is both ready and deck-validated.
pub const fn can_launch_pod_pure(
    seat_count: u8,
    ready_mask: u8,
    validated_mask: u8,
    rule0_consensus: bool,
    ready_locked: bool,
) -> Result<(), LobbyBoundsError> {
    if let Err(err) = validate_pod_seat_count_pure(seat_count) {
        return Err(err);
    }
    if !rule0_consensus {
        return Err(LobbyBoundsError::MissingRule0Consensus);
    }
    if !ready_locked {
        return Err(LobbyBoundsError::ReadyCheckNotLocked);
    }
    let need_mask = full_seat_mask_pure(seat_count);
    if (ready_mask & need_mask) != need_mask {
        return Err(LobbyBoundsError::NotAllSeatsReady {
            ready_mask,
            need_mask,
        });
    }
    if (validated_mask & need_mask) != need_mask {
        return Err(LobbyBoundsError::UnvalidatedDecklists {
            validated_mask,
            need_mask,
        });
    }
    Ok(())
}

/// Compact deterministic Commander lobby launch guard state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyLaunchGuardState {
    pub seat_count: u8,
    pub host_seat: u8,
    pub visibility: DecklistVisibility,
    pub ready_mask: u8,
    pub validated_mask: u8,
    pub rule0_consensus: bool,
    pub ready_locked: bool,
}

impl LobbyLaunchGuardState {
    /// Creates a new unlocked lobby guard defaulting to `DecklistVisibility::Closed`.
    ///
    /// # Errors
    ///
    /// Rejects invalid pod seat counts (`< 2` or `> 4`) or out-of-bounds `host_seat`.
    pub const fn new(seat_count: u8, host_seat: u8) -> Result<Self, LobbyBoundsError> {
        if let Err(err) = validate_pod_seat_count_pure(seat_count) {
            return Err(err);
        }
        if host_seat >= seat_count {
            return Err(LobbyBoundsError::SeatOutOfBounds {
                seat: host_seat,
                seat_count,
            });
        }
        Ok(Self {
            seat_count,
            host_seat,
            visibility: DecklistVisibility::Closed,
            ready_mask: 0,
            validated_mask: 0,
            rule0_consensus: false,
            ready_locked: false,
        })
    }

    /// Host-only visibility toggle (`Open` / `Closed`).
    ///
    /// # Errors
    ///
    /// Fails closed if `actor_seat != host_seat` or `ready_locked == true`.
    pub fn set_visibility(
        &mut self,
        actor_seat: u8,
        visibility: DecklistVisibility,
    ) -> Result<(), LobbyBoundsError> {
        authorize_host_action_pure(actor_seat, self.host_seat, self.seat_count)?;
        if self.ready_locked {
            return Err(LobbyBoundsError::ReadyCheckLocked);
        }
        self.visibility = visibility;
        Ok(())
    }

    /// Updates a seat's ready bit while unlocked.
    ///
    /// # Errors
    ///
    /// Fails closed when `seat >= seat_count` or `ready_locked == true`.
    pub fn set_seat_ready(&mut self, seat: u8, ready: bool) -> Result<(), LobbyBoundsError> {
        if seat >= self.seat_count {
            return Err(LobbyBoundsError::SeatOutOfBounds {
                seat,
                seat_count: self.seat_count,
            });
        }
        if self.ready_locked {
            return Err(LobbyBoundsError::ReadyCheckLocked);
        }
        let bit = 1_u8 << seat;
        if ready {
            self.ready_mask |= bit;
        } else {
            self.ready_mask &= !bit;
        }
        Ok(())
    }

    /// Host records that `owner_seat`'s decklist passed server legality validation
    /// (works even under `DecklistVisibility::Closed`).
    ///
    /// # Errors
    ///
    /// Fails closed if `actor_seat != host_seat` or `owner_seat >= seat_count`.
    pub fn mark_deck_validated(
        &mut self,
        actor_seat: u8,
        owner_seat: u8,
    ) -> Result<(), LobbyBoundsError> {
        authorize_host_action_pure(actor_seat, self.host_seat, self.seat_count)?;
        if owner_seat >= self.seat_count {
            return Err(LobbyBoundsError::SeatOutOfBounds {
                seat: owner_seat,
                seat_count: self.seat_count,
            });
        }
        self.validated_mask |= 1_u8 << owner_seat;
        Ok(())
    }

    /// Host locks the ready check once all players are ready.
    ///
    /// # Errors
    ///
    /// Fails closed if non-host or if any seated player is unready.
    pub fn lock_ready_check(&mut self, actor_seat: u8) -> Result<(), LobbyBoundsError> {
        authorize_host_action_pure(actor_seat, self.host_seat, self.seat_count)?;
        let need_mask = full_seat_mask_pure(self.seat_count);
        if (self.ready_mask & need_mask) != need_mask {
            return Err(LobbyBoundsError::NotAllSeatsReady {
                ready_mask: self.ready_mask,
                need_mask,
            });
        }
        self.ready_locked = true;
        Ok(())
    }

    /// Verifies host authority and all launch preconditions before starting the match.
    ///
    /// # Errors
    ///
    /// Returns [`LobbyBoundsError`] if any launch gate fails.
    pub const fn verify_launch_ready(&self, actor_seat: u8) -> Result<(), LobbyBoundsError> {
        if let Err(err) = authorize_host_action_pure(actor_seat, self.host_seat, self.seat_count) {
            return Err(err);
        }
        can_launch_pod_pure(
            self.seat_count,
            self.ready_mask,
            self.validated_mask,
            self.rule0_consensus,
            self.ready_locked,
        )
    }

    /// Computes a deterministic digest reusing `ef_match_controller::fnv1a_64`.
    #[must_use]
    pub fn state_digest(&self) -> u64 {
        let vis_byte = u8::from(matches!(self.visibility, DecklistVisibility::Open));
        let bytes = [
            self.seat_count,
            self.host_seat,
            vis_byte,
            self.ready_mask,
            self.validated_mask,
            u8::from(self.rule0_consensus),
            u8::from(self.ready_locked),
        ];
        fnv1a_64(&bytes)
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_closed_visibility_blocks_opponents_and_host_only_auth() {
        let owner: u8 = kani::any::<u8>() % 4;
        let viewer: u8 = kani::any::<u8>() % 4;
        if viewer != owner {
            assert!(!can_viewer_inspect_decklist_pure(
                DecklistVisibility::Closed,
                Some(viewer),
                owner,
                false,
            ));
            assert!(can_viewer_inspect_decklist_pure(
                DecklistVisibility::Closed,
                Some(viewer),
                owner,
                true,
            ));
            assert!(can_viewer_inspect_decklist_pure(
                DecklistVisibility::Open,
                Some(viewer),
                owner,
                false,
            ));
        }
        assert!(!can_viewer_inspect_decklist_pure(
            DecklistVisibility::Closed,
            None,
            owner,
            false,
        ));

        let actor: u8 = kani::any();
        let host: u8 = kani::any();
        let seat_count: u8 = kani::any();
        if authorize_host_action_pure(actor, host, seat_count).is_ok() {
            assert!(seat_count >= MIN_POD_SEATS && seat_count <= MAX_POD_SEATS);
            assert!(actor == host && actor < seat_count);
        }
    }

    #[kani::proof]
    fn kani_pod_launch_requires_bounds_ready_validated_and_lock() {
        let seat_count: u8 = kani::any();
        let ready_mask: u8 = kani::any();
        let validated_mask: u8 = kani::any();
        let rule0_consensus: bool = kani::any();
        let ready_locked: bool = kani::any();

        let res = can_launch_pod_pure(
            seat_count,
            ready_mask,
            validated_mask,
            rule0_consensus,
            ready_locked,
        );
        if res.is_ok() {
            assert!(seat_count >= MIN_POD_SEATS && seat_count <= MAX_POD_SEATS);
            assert!(rule0_consensus);
            assert!(ready_locked);
            let need = full_seat_mask_pure(seat_count);
            assert_eq!(ready_mask & need, need);
            assert_eq!(validated_mask & need, need);
        }
    }
}
