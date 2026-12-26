//! Bounded models and zero-assumption formal verification harnesses for:
//! - CR 616 replacement DAG ordering (*Doubling Season* + *Hardened Scales*)
//! - CR 614.5 at-most-once replacement rule ID exclusion
//! - `SaveProfileV1` primary/backup checksum recovery with fail-closed rejection
//! - 4-seat hidden-info redaction isolation and non-interference

use thiserror::Error;

/// Ordering strategy for CR 616 simultaneous replacement effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplacementDagChoice {
    /// Choose the order that maximizes resulting counters.
    MaximizeFirst,
    /// Choose the order that minimizes resulting counters.
    MinimizeFirst,
}

/// Evaluates *Doubling Season* (`* 2`) + *Hardened Scales* (`+ 1`) for `amount`
/// in widening `u32` arithmetic (overflow-free for all `u16`).
#[must_use]
pub const fn apply_ds_hs_order(amount: u16, choice: ReplacementDagChoice) -> u32 {
    let base = amount as u32;
    let ds_then_hs = (base * 2) + 1;
    let hs_then_ds = (base + 1) * 2;
    match choice {
        ReplacementDagChoice::MaximizeFirst => {
            if hs_then_ds >= ds_then_hs {
                hs_then_ds
            } else {
                ds_then_hs
            }
        }
        ReplacementDagChoice::MinimizeFirst => {
            if ds_then_hs <= hs_then_ds {
                ds_then_hs
            } else {
                hs_then_ds
            }
        }
    }
}

/// Fixed-capacity CR 614.5 rule-application tracker ensuring each rule ID runs at most once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cr614ChainState<const N: usize> {
    applied_ids: [u8; N],
    applied_len: usize,
}

impl<const N: usize> Default for Cr614ChainState<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Cr614ChainState<N> {
    /// Creates an empty tracker supporting up to `N` unique rule applications.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            applied_ids: [0; N],
            applied_len: 0,
        }
    }

    /// Returns `true` if `rule_id` has already been applied in this event chain.
    #[must_use]
    pub fn has_applied(&self, rule_id: u8) -> bool {
        let mut i = 0;
        while i < self.applied_len {
            if self.applied_ids[i] == rule_id {
                return true;
            }
            i += 1;
        }
        false
    }

    /// Records `rule_id` if not already applied and capacity permits.
    ///
    /// Returns `false` (no state mutation) for duplicate IDs or when full.
    pub fn try_apply(&mut self, rule_id: u8) -> bool {
        if self.has_applied(rule_id) || self.applied_len >= N {
            return false;
        }
        self.applied_ids[self.applied_len] = rule_id;
        self.applied_len += 1;
        true
    }

    /// Number of unique rule IDs applied so far (`<= N`).
    #[must_use]
    pub const fn applied_len(&self) -> usize {
        self.applied_len
    }

    /// Returns the applied rule ID slice.
    #[must_use]
    pub fn applied_slice(&self) -> &[u8] {
        &self.applied_ids[..self.applied_len]
    }
}

/// Division-free, multiplication-free integrity tag over `(payload_tag, revision)`.
#[must_use]
pub const fn model_save_checksum(payload_tag: u64, revision: u64) -> u64 {
    let mixed = payload_tag ^ revision.rotate_left(17) ^ 0x9e37_79b9_7f4a_7c15;
    mixed ^ mixed.rotate_right(29) ^ mixed.rotate_left(11)
}

/// Minimal modeled `SaveProfileV1` slot carrying payload tag, revision, and integrity tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveSlotModel {
    /// Abstract payload identity.
    pub payload_tag: u64,
    /// Monotonic revision number.
    pub revision: u64,
    /// Integrity checksum matching [`model_save_checksum`].
    pub checksum: u64,
}

impl SaveSlotModel {
    /// Builds a valid sealed slot for `(payload_tag, revision)`.
    #[must_use]
    pub const fn sealed(payload_tag: u64, revision: u64) -> Self {
        Self {
            payload_tag,
            revision,
            checksum: model_save_checksum(payload_tag, revision),
        }
    }

    /// Verifies that the slot checksum matches its payload and revision.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.checksum == model_save_checksum(self.payload_tag, self.revision)
    }
}

/// Error returned when neither primary nor backup save slot passes integrity verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SaveRecoveryError {
    /// Both slots are missing or failed checksum verification.
    #[error("unrecoverable save state: both primary and backup slots failed verification")]
    Unrecoverable,
}

/// Outcome returned by [`SaveStoreModel::load_with_recovery`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveRecoveryModelOutcome {
    /// Verified save slot returned to the caller.
    pub slot: SaveSlotModel,
    /// `true` iff the slot was recovered from backup after primary failed verification.
    pub repaired_from_backup: bool,
}

/// Two-slot (`primary` + `backup`) modeled save store with fail-closed recovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveStoreModel {
    /// Primary save slot.
    pub primary: Option<SaveSlotModel>,
    /// Last-known-good backup save slot.
    pub backup: Option<SaveSlotModel>,
}

impl SaveStoreModel {
    /// Loads primary when valid; otherwise recovers from valid backup; otherwise fails closed.
    pub const fn load_with_recovery(&self) -> Result<SaveRecoveryModelOutcome, SaveRecoveryError> {
        if let Some(p) = self.primary
            && p.is_valid()
        {
            return Ok(SaveRecoveryModelOutcome {
                slot: p,
                repaired_from_backup: false,
            });
        }
        if let Some(b) = self.backup
            && b.is_valid()
        {
            return Ok(SaveRecoveryModelOutcome {
                slot: b,
                repaired_from_backup: true,
            });
        }
        Err(SaveRecoveryError::Unrecoverable)
    }
}

/// Authoritative 4-seat table state containing private hand and library tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FourSeatHiddenState {
    /// Private hand token per seat (`0..4`).
    pub hidden_hand_tokens: [u32; 4],
    /// Secret library token per seat (`0..4`), never visible to any viewer.
    pub library_tokens: [u32; 4],
    /// Public life totals per seat (`0..4`).
    pub public_life: [i16; 4],
}

/// Redacted view emitted for a single viewer seat (or spectator when `viewer_seat >= 4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FourSeatRedactedView {
    /// Viewer seat (`0..4`), or `None` for spectators.
    pub viewer_seat: Option<usize>,
    /// Public life totals per seat.
    pub public_life: [i16; 4],
    /// Visible hand token per seat (`Some` strictly for `viewer_seat`).
    pub visible_hand_tokens: [Option<u32>; 4],
}

impl FourSeatHiddenState {
    /// Projects a fog-of-war view exposing only `viewer_seat`'s own hand token.
    #[must_use]
    pub const fn redact_for_viewer(&self, viewer_seat: Option<usize>) -> FourSeatRedactedView {
        let mut visible = [None; 4];
        if let Some(seat) = viewer_seat
            && seat < 4
        {
            visible[seat] = Some(self.hidden_hand_tokens[seat]);
        }
        FourSeatRedactedView {
            viewer_seat: match viewer_seat {
                Some(seat) if seat < 4 => Some(seat),
                _ => None,
            },
            public_life: self.public_life,
            visible_hand_tokens: visible,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ds_hs_ordering_matches_cr616_witnesses() {
        assert_eq!(apply_ds_hs_order(3, ReplacementDagChoice::MaximizeFirst), 8);
        assert_eq!(apply_ds_hs_order(3, ReplacementDagChoice::MinimizeFirst), 7);
        assert_eq!(apply_ds_hs_order(1, ReplacementDagChoice::MaximizeFirst), 4);
        assert_eq!(apply_ds_hs_order(1, ReplacementDagChoice::MinimizeFirst), 3);
    }

    #[test]
    fn cr614_5_rejects_duplicate_rule_ids() {
        let mut state: Cr614ChainState<4> = Cr614ChainState::new();
        assert!(state.try_apply(7));
        assert!(!state.try_apply(7));
        assert!(state.try_apply(9));
        assert_eq!(state.applied_slice(), &[7, 9]);
    }

    #[test]
    fn save_store_recovers_backup_or_fails_closed() {
        let good_primary = SaveSlotModel::sealed(11, 2);
        let good_backup = SaveSlotModel::sealed(10, 1);
        let mut bad_primary = good_primary;
        bad_primary.checksum ^= 1;
        let mut bad_backup = good_backup;
        bad_backup.checksum ^= 2;

        let ok_p = SaveStoreModel {
            primary: Some(good_primary),
            backup: Some(good_backup),
        };
        assert_eq!(
            ok_p.load_with_recovery(),
            Ok(SaveRecoveryModelOutcome {
                slot: good_primary,
                repaired_from_backup: false,
            })
        );

        let fallback = SaveStoreModel {
            primary: Some(bad_primary),
            backup: Some(good_backup),
        };
        assert_eq!(
            fallback.load_with_recovery(),
            Ok(SaveRecoveryModelOutcome {
                slot: good_backup,
                repaired_from_backup: true,
            })
        );

        let unrecoverable = SaveStoreModel {
            primary: Some(bad_primary),
            backup: Some(bad_backup),
        };
        assert_eq!(
            unrecoverable.load_with_recovery(),
            Err(SaveRecoveryError::Unrecoverable)
        );
    }

    #[test]
    fn four_seat_redaction_isolates_hidden_tokens() {
        let state = FourSeatHiddenState {
            hidden_hand_tokens: [101, 202, 303, 404],
            library_tokens: [901, 902, 903, 904],
            public_life: [40, 38, 36, 34],
        };
        let v1 = state.redact_for_viewer(Some(1));
        assert_eq!(v1.visible_hand_tokens, [None, Some(202), None, None]);
        let spec = state.redact_for_viewer(None);
        assert_eq!(spec.visible_hand_tokens, [None; 4]);
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(2)]
    fn verify_cr616_ds_hs_exact_optimal_order() {
        assert_eq!(apply_ds_hs_order(3, ReplacementDagChoice::MaximizeFirst), 8);
        assert_eq!(apply_ds_hs_order(3, ReplacementDagChoice::MinimizeFirst), 7);
        assert_eq!(apply_ds_hs_order(1, ReplacementDagChoice::MaximizeFirst), 4);
        assert_eq!(apply_ds_hs_order(1, ReplacementDagChoice::MinimizeFirst), 3);

        let amount: u16 = kani::any();
        let max_val = apply_ds_hs_order(amount, ReplacementDagChoice::MaximizeFirst);
        let min_val = apply_ds_hs_order(amount, ReplacementDagChoice::MinimizeFirst);
        assert_eq!(max_val, (u32::from(amount) + 1) * 2);
        assert_eq!(min_val, (u32::from(amount) * 2) + 1);
        assert_eq!(max_val, min_val + 1);
        assert!(max_val >= min_val);

        let other: u16 = kani::any();
        let (lo, hi) = if amount <= other {
            (amount, other)
        } else {
            (other, amount)
        };
        assert!(
            apply_ds_hs_order(lo, ReplacementDagChoice::MaximizeFirst)
                <= apply_ds_hs_order(hi, ReplacementDagChoice::MaximizeFirst)
        );
        assert!(
            apply_ds_hs_order(lo, ReplacementDagChoice::MinimizeFirst)
                <= apply_ds_hs_order(hi, ReplacementDagChoice::MinimizeFirst)
        );
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn verify_cr614_5_replacement_id_at_most_once() {
        let rules: [u8; 4] = [kani::any(), kani::any(), kani::any(), kani::any()];
        let mut state: Cr614ChainState<4> = Cr614ChainState::new();

        let mut i = 0;
        while i < 4 {
            let id = rules[i];
            let already = state.has_applied(id);
            let prev_len = state.applied_len();
            let applied = state.try_apply(id);
            assert_eq!(applied, !already);
            if applied {
                assert_eq!(state.applied_len(), prev_len + 1);
                assert!(state.has_applied(id));
                // Immediate re-application of the same rule ID must always be rejected.
                assert!(!state.try_apply(id));
                assert_eq!(state.applied_len(), prev_len + 1);
            } else {
                assert_eq!(state.applied_len(), prev_len);
            }
            i += 1;
        }

        // Verify strict uniqueness across every pair of recorded applied IDs.
        let slice = state.applied_slice();
        let mut a = 0;
        while a < slice.len() {
            let mut b = a + 1;
            while b < slice.len() {
                assert_ne!(slice[a], slice[b]);
                b += 1;
            }
            a += 1;
        }
    }

    #[kani::proof]
    #[kani::unwind(2)]
    fn verify_save_profile_backup_recovery_fail_closed() {
        let primary_present: bool = kani::any();
        let primary_payload: u64 = kani::any();
        let primary_rev: u64 = kani::any();
        let primary_corrupt: u64 = kani::any();
        let primary_slot = if primary_present {
            Some(SaveSlotModel {
                payload_tag: primary_payload,
                revision: primary_rev,
                checksum: model_save_checksum(primary_payload, primary_rev) ^ primary_corrupt,
            })
        } else {
            None
        };

        let backup_present: bool = kani::any();
        let backup_payload: u64 = kani::any();
        let backup_rev: u64 = kani::any();
        let backup_corrupt: u64 = kani::any();
        let backup_slot = if backup_present {
            Some(SaveSlotModel {
                payload_tag: backup_payload,
                revision: backup_rev,
                checksum: model_save_checksum(backup_payload, backup_rev) ^ backup_corrupt,
            })
        } else {
            None
        };

        let primary_ok = primary_present && primary_corrupt == 0;
        let backup_ok = backup_present && backup_corrupt == 0;

        let store = SaveStoreModel {
            primary: primary_slot,
            backup: backup_slot,
        };
        let outcome = store.load_with_recovery();

        if primary_ok {
            assert_eq!(
                outcome,
                Ok(SaveRecoveryModelOutcome {
                    slot: SaveSlotModel::sealed(primary_payload, primary_rev),
                    repaired_from_backup: false,
                })
            );
        } else if backup_ok {
            assert_eq!(
                outcome,
                Ok(SaveRecoveryModelOutcome {
                    slot: SaveSlotModel::sealed(backup_payload, backup_rev),
                    repaired_from_backup: true,
                })
            );
        } else {
            assert_eq!(outcome, Err(SaveRecoveryError::Unrecoverable));
        }

        // Never returns an unverified/corrupted slot.
        if let Ok(loaded) = outcome {
            assert!(loaded.slot.is_valid());
        }
    }

    #[kani::proof]
    #[kani::unwind(5)]
    fn verify_four_seat_redaction_no_cross_seat_leak() {
        let viewer_raw: u8 = kani::any();
        let target_raw: u8 = kani::any();
        let viewer_seat = usize::from(viewer_raw & 3);
        let target_seat = usize::from(target_raw & 3);

        let base = FourSeatHiddenState {
            hidden_hand_tokens: [kani::any(), kani::any(), kani::any(), kani::any()],
            library_tokens: [kani::any(), kani::any(), kani::any(), kani::any()],
            public_life: [kani::any(), kani::any(), kani::any(), kani::any()],
        };
        let mut altered = base;
        altered.library_tokens = [kani::any(), kani::any(), kani::any(), kani::any()];
        if target_seat != viewer_seat {
            altered.hidden_hand_tokens[target_seat] = kani::any();
        }

        let base_view = base.redact_for_viewer(Some(viewer_seat));
        let altered_view = altered.redact_for_viewer(Some(viewer_seat));

        // Viewer sees strictly their own hidden hand token and never another seat's.
        assert_eq!(
            base_view.visible_hand_tokens[viewer_seat],
            Some(base.hidden_hand_tokens[viewer_seat])
        );
        if target_seat != viewer_seat {
            assert_eq!(base_view.visible_hand_tokens[target_seat], None);
        }
        // Full non-interference over opponent hand and all library tokens (element-wise to avoid memcmp unwinding).
        assert_eq!(base_view.viewer_seat, altered_view.viewer_seat);
        let mut s = 0;
        while s < 4 {
            assert_eq!(base_view.public_life[s], altered_view.public_life[s]);
            assert_eq!(
                base_view.visible_hand_tokens[s],
                altered_view.visible_hand_tokens[s]
            );
            s += 1;
        }

        // Spectator / out-of-range viewer sees zero hidden hand tokens.
        let spec_view = base.redact_for_viewer(None);
        assert_eq!(spec_view.viewer_seat, None);
        let mut k = 0;
        while k < 4 {
            assert_eq!(spec_view.visible_hand_tokens[k], None);
            k += 1;
        }
    }
}
