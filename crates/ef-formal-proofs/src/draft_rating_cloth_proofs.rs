//! Bounded G40 Formal Proof Ratchet IV models and zero-assumption Kani harnesses for:
//! - 8-player booster draft card conservation and L-R-L pass bijection
//! - Integer Glicko-2 / Elo rating transfer conservation with floor/cap clamping
//! - XPBD cloth damping clamp and pinned-vertex immutability
//! - LSS hair segment length clamp and non-degeneracy

/// Total number of new `#[kani::proof]` harnesses introduced in this G40 module.
pub const KANI_FV4_HARNESS_COUNT: usize = 4;

/// Number of seats in a standard booster draft pod.
pub const DRAFT_POD_SEATS: usize = 8;

/// Number of packs per seat in a standard booster draft.
pub const DRAFT_PACKS_PER_SEAT: usize = 3;

/// Number of cards per booster pack.
pub const DRAFT_CARDS_PER_PACK: u16 = 15;

/// Total cards circulating in a standard 8-player draft pod (`360`).
pub const DRAFT_POD_TOTAL_CARDS: u16 =
    (DRAFT_POD_SEATS as u16) * (DRAFT_PACKS_PER_SEAT as u16) * DRAFT_CARDS_PER_PACK;

/// Lower floor for modeled integer ratings.
pub const RATING_FLOOR: u32 = 100;

/// Upper ceiling for modeled integer ratings.
pub const RATING_CAP: u32 = 3_500;

/// Maximum XPBD damping factor in basis points (`1.0000`).
pub const MAX_DAMPING_BPS: u16 = 10_000;

/// Minimum LSS hair segment length in micrometers (non-degenerate lower bound).
pub const HAIR_MIN_SEG_UM: u32 = 500;

/// Maximum LSS hair segment length in micrometers.
pub const HAIR_MAX_SEG_UM: u32 = 250_000;

/// Fixed-size 8-seat booster draft pod state tracking drafted pools and active packs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DraftPodModel {
    pools: [u16; DRAFT_POD_SEATS],
    packs: [u16; DRAFT_POD_SEATS],
}

impl Default for DraftPodModel {
    fn default() -> Self {
        Self::new_round(DRAFT_CARDS_PER_PACK)
    }
}

impl DraftPodModel {
    /// Creates an 8-seat pod starting a round with `cards_per_pack` cards in each seat's pack.
    #[must_use]
    pub const fn new_round(cards_per_pack: u16) -> Self {
        Self {
            pools: [0; DRAFT_POD_SEATS],
            packs: [cards_per_pack; DRAFT_POD_SEATS],
        }
    }

    /// Creates a pod with explicit pool and pack counts.
    #[must_use]
    pub const fn from_counts(pools: [u16; DRAFT_POD_SEATS], packs: [u16; DRAFT_POD_SEATS]) -> Self {
        Self { pools, packs }
    }

    /// Computes forward L-R-L pass destination seat for `pack_idx` (`0`/`2` left, `1` right).
    #[must_use]
    pub const fn pass_seat(pack_idx: u8, seat: usize) -> usize {
        let s = seat & (DRAFT_POD_SEATS - 1);
        if pack_idx & 1 == 0 {
            (s + 1) & (DRAFT_POD_SEATS - 1)
        } else {
            (s + (DRAFT_POD_SEATS - 1)) & (DRAFT_POD_SEATS - 1)
        }
    }

    /// Computes inverse L-R-L pass origin seat for `pack_idx`.
    #[must_use]
    pub const fn unpass_seat(pack_idx: u8, seat: usize) -> usize {
        let s = seat & (DRAFT_POD_SEATS - 1);
        if pack_idx & 1 == 0 {
            (s + (DRAFT_POD_SEATS - 1)) & (DRAFT_POD_SEATS - 1)
        } else {
            (s + 1) & (DRAFT_POD_SEATS - 1)
        }
    }

    /// Drafts one card at `seat`, returning `false` if seat is out of bounds or pack is empty.
    pub fn pick_card(&mut self, seat: usize) -> bool {
        if seat >= DRAFT_POD_SEATS || self.packs[seat] == 0 {
            return false;
        }
        let Some(next_pool) = self.pools[seat].checked_add(1) else {
            return false;
        };
        self.packs[seat] -= 1;
        self.pools[seat] = next_pool;
        true
    }

    /// Rotates every active pack simultaneously according to `pack_idx` (L-R-L).
    pub fn pass_packs(&mut self, pack_idx: u8) {
        let mut next = [0u16; DRAFT_POD_SEATS];
        let mut i = 0;
        while i < DRAFT_POD_SEATS {
            let dst = Self::pass_seat(pack_idx, i);
            next[dst] = self.packs[i];
            i += 1;
        }
        self.packs = next;
    }

    /// Returns total drafted cards across all 8 seats.
    #[must_use]
    pub fn total_pools(&self) -> u32 {
        let mut sum = 0u32;
        let mut i = 0;
        while i < DRAFT_POD_SEATS {
            sum += u32::from(self.pools[i]);
            i += 1;
        }
        sum
    }

    /// Returns total remaining pack cards across all 8 seats.
    #[must_use]
    pub fn total_packs(&self) -> u32 {
        let mut sum = 0u32;
        let mut i = 0;
        while i < DRAFT_POD_SEATS {
            sum += u32::from(self.packs[i]);
            i += 1;
        }
        sum
    }

    /// Returns total cards in the pod (`pools + packs`).
    #[must_use]
    pub fn total_cards(&self) -> u32 {
        self.total_pools() + self.total_packs()
    }

    /// Returns the drafted pool count for `seat`, if in bounds.
    #[must_use]
    pub const fn pool_of(&self, seat: usize) -> Option<u16> {
        if seat >= DRAFT_POD_SEATS {
            None
        } else {
            Some(self.pools[seat])
        }
    }

    /// Returns the current pack size for `seat`, if in bounds.
    #[must_use]
    pub const fn pack_of(&self, seat: usize) -> Option<u16> {
        if seat >= DRAFT_POD_SEATS {
            None
        } else {
            Some(self.packs[seat])
        }
    }
}

/// Clamps an integer rating into `[RATING_FLOOR, RATING_CAP]`.
#[must_use]
pub const fn clamp_rating(rating: u32) -> u32 {
    if rating < RATING_FLOOR {
        RATING_FLOOR
    } else if rating > RATING_CAP {
        RATING_CAP
    } else {
        rating
    }
}

/// Transfers rating points from loser to winner while clamping both players to
/// `[RATING_FLOOR, RATING_CAP]`.
///
/// Returns `(next_winner, next_loser, exact_zero_sum_applied)` where
/// `exact_zero_sum_applied` is `true` iff neither player hit floor or cap.
#[must_use]
pub const fn apply_clamped_rating_transfer(
    winner: u32,
    loser: u32,
    delta: u32,
) -> (u32, u32, bool) {
    let w = clamp_rating(winner);
    let l = clamp_rating(loser);
    let w_room = RATING_CAP - w;
    let l_room = l - RATING_FLOOR;
    let exact = delta <= w_room && delta <= l_room;
    let bounded = if delta <= w_room {
        if delta <= l_room { delta } else { l_room }
    } else if w_room <= l_room {
        w_room
    } else {
        l_room
    };
    (w + bounded, l - bounded, exact)
}

/// Clamps an XPBD damping ratio (basis points) into `[0, MAX_DAMPING_BPS]`.
#[must_use]
pub const fn clamp_damping_bps(raw_bps: u16) -> u16 {
    if raw_bps > MAX_DAMPING_BPS {
        MAX_DAMPING_BPS
    } else {
        raw_bps
    }
}

/// Computes an integer XPBD vertex position step in millimeters.
///
/// When `inv_mass == 0`, the vertex is pinned and remains strictly immutable.
/// Otherwise displacement is scaled down by `(MAX_DAMPING_BPS - clamped_damping)`.
#[must_use]
pub const fn xpbd_step_vertex_mm(
    pos_mm: i32,
    disp_mm: i16,
    inv_mass: u16,
    raw_damping_bps: u16,
) -> i32 {
    if inv_mass == 0 {
        return pos_mm;
    }
    let damping = clamp_damping_bps(raw_damping_bps);
    let keep_bps = (MAX_DAMPING_BPS - damping) as i32;
    let scaled_disp = (disp_mm as i32) * keep_bps / (MAX_DAMPING_BPS as i32);
    pos_mm.saturating_add(scaled_disp)
}

/// Clamps an LSS hair segment length (micrometers) into `[HAIR_MIN_SEG_UM, HAIR_MAX_SEG_UM]`.
#[must_use]
pub const fn clamp_hair_segment_um(raw_um: u32) -> u32 {
    if raw_um < HAIR_MIN_SEG_UM {
        HAIR_MIN_SEG_UM
    } else if raw_um > HAIR_MAX_SEG_UM {
        HAIR_MAX_SEG_UM
    } else {
        raw_um
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_pod_pick_and_lrl_pass_conserve_cards() {
        let mut pod = DraftPodModel::new_round(DRAFT_CARDS_PER_PACK);
        assert_eq!(pod.total_cards(), 120);
        for seat in 0..DRAFT_POD_SEATS {
            assert!(pod.pick_card(seat));
        }
        assert_eq!(pod.total_pools(), 8);
        assert_eq!(pod.total_packs(), 112);
        assert_eq!(pod.total_cards(), 120);

        assert_eq!(DraftPodModel::pass_seat(0, 0), 1);
        assert_eq!(DraftPodModel::pass_seat(1, 0), 7);
        assert_eq!(DraftPodModel::pass_seat(2, 0), 1);
        for pack_idx in 0..3u8 {
            for seat in 0..DRAFT_POD_SEATS {
                let dst = DraftPodModel::pass_seat(pack_idx, seat);
                assert_eq!(DraftPodModel::unpass_seat(pack_idx, dst), seat);
            }
        }
        pod.pass_packs(1);
        assert_eq!(pod.total_cards(), 120);
    }

    #[test]
    fn rating_transfer_clamps_bounds_and_conserves_total() {
        let (w, l, exact) = apply_clamped_rating_transfer(1500, 1500, 32);
        assert_eq!((w, l, exact), (1532, 1468, true));
        assert_eq!(w + l, 3000);

        let (wc, lc, exact_c) = apply_clamped_rating_transfer(3490, 105, 50);
        assert!(!exact_c);
        assert_eq!(wc, 3495);
        assert_eq!(lc, 100);
        assert_eq!(wc + lc, 3490 + 105);
    }

    #[test]
    fn xpbd_damping_and_pin_immutability_hold() {
        assert_eq!(xpbd_step_vertex_mm(420, -100, 0, 5000), 420);
        assert_eq!(clamp_damping_bps(15_000), MAX_DAMPING_BPS);
        assert_eq!(xpbd_step_vertex_mm(420, 100, 1, 15_000), 420);
        assert_eq!(xpbd_step_vertex_mm(420, 100, 1, 0), 520);
        assert_eq!(xpbd_step_vertex_mm(420, 100, 1, 5000), 470);
    }

    #[test]
    fn hair_segment_clamp_prevents_degeneracy() {
        assert_eq!(clamp_hair_segment_um(0), HAIR_MIN_SEG_UM);
        assert_eq!(clamp_hair_segment_um(10_000), 10_000);
        assert_eq!(clamp_hair_segment_um(u32::MAX), HAIR_MAX_SEG_UM);
        assert_eq!(
            clamp_hair_segment_um(clamp_hair_segment_um(1)),
            HAIR_MIN_SEG_UM
        );
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(10)]
    fn verify_draft_pod_conservation_and_lrl_pass() {
        let pack_idx: u8 = kani::any();
        let seat = (kani::any::<u8>() as usize) & (DRAFT_POD_SEATS - 1);
        let init_cards = u16::from(kani::any::<u8>() & 0x0f);

        // L-R-L pass bijection on all 8 seats.
        let dst = DraftPodModel::pass_seat(pack_idx, seat);
        assert!(dst < DRAFT_POD_SEATS);
        assert_eq!(DraftPodModel::unpass_seat(pack_idx, dst), seat);
        assert_eq!(
            DraftPodModel::pass_seat(pack_idx, DraftPodModel::unpass_seat(pack_idx, seat)),
            seat
        );

        let mut pod = DraftPodModel::new_round(init_cards);
        let initial_total = pod.total_cards();
        assert_eq!(
            initial_total,
            u32::from(init_cards) * (DRAFT_POD_SEATS as u32)
        );

        let picked = pod.pick_card(seat);
        assert_eq!(picked, init_cards > 0);
        assert_eq!(pod.total_cards(), initial_total);

        let snap_pools = pod.pools;
        let snap_packs = pod.packs;
        pod.pass_packs(pack_idx);
        assert_eq!(pod.total_cards(), initial_total);

        // Elementwise conservation check (no memcmp blowup).
        let mut i = 0;
        while i < DRAFT_POD_SEATS {
            assert_eq!(pod.pools[i], snap_pools[i]);
            let moved_to = DraftPodModel::pass_seat(pack_idx, i);
            assert_eq!(pod.packs[moved_to], snap_packs[i]);
            i += 1;
        }
    }

    #[kani::proof]
    fn verify_rating_floor_cap_conservation() {
        let winner: u32 = kani::any();
        let loser: u32 = kani::any();
        let delta: u32 = kani::any();

        let w0 = clamp_rating(winner);
        let l0 = clamp_rating(loser);
        assert!(w0 >= RATING_FLOOR && w0 <= RATING_CAP);
        assert!(l0 >= RATING_FLOOR && l0 <= RATING_CAP);
        assert_eq!(clamp_rating(w0), w0);
        assert_eq!(clamp_rating(l0), l0);

        let (w1, l1, exact) = apply_clamped_rating_transfer(winner, loser, delta);
        assert!(w1 >= RATING_FLOOR && w1 <= RATING_CAP);
        assert!(l1 >= RATING_FLOOR && l1 <= RATING_CAP);
        assert!(w1 >= w0);
        assert!(l1 <= l0);
        // Zero-sum rating conservation holds across the entire u32 input space.
        assert_eq!(u64::from(w1) + u64::from(l1), u64::from(w0) + u64::from(l0));
        if exact {
            assert_eq!(w1 - w0, delta);
            assert_eq!(l0 - l1, delta);
        }
    }

    #[kani::proof]
    fn verify_xpbd_damping_clamp_and_pin_immutability() {
        let pos_mm: i32 = kani::any();
        let disp_mm: i16 = kani::any();
        let inv_mass: u16 = kani::any();
        let raw_damping_bps: u16 = kani::any();

        let clamped = clamp_damping_bps(raw_damping_bps);
        assert!(clamped <= MAX_DAMPING_BPS);
        assert_eq!(clamp_damping_bps(clamped), clamped);

        // Pinned vertex immutability for every position, displacement, and damping.
        assert_eq!(
            xpbd_step_vertex_mm(pos_mm, disp_mm, 0, raw_damping_bps),
            pos_mm
        );

        // Full damping (raw >= 10_000) yields zero displacement.
        if raw_damping_bps >= MAX_DAMPING_BPS {
            assert_eq!(
                xpbd_step_vertex_mm(pos_mm, disp_mm, inv_mass, raw_damping_bps),
                pos_mm
            );
        }

        // Unpinned damped step never exceeds raw displacement magnitude and never overflows.
        let next = xpbd_step_vertex_mm(pos_mm, disp_mm, inv_mass, raw_damping_bps);
        let moved = i64::from(next) - i64::from(pos_mm);
        let disp_abs = i64::from(disp_mm).abs();
        assert!(moved.abs() <= disp_abs);
    }

    #[kani::proof]
    fn verify_lss_hair_segment_length_clamp() {
        let raw_um: u32 = kani::any();
        let other_um: u32 = kani::any();

        let clamped = clamp_hair_segment_um(raw_um);
        // Non-degeneracy and closed-interval bounds across all u32.
        assert!(clamped > 0);
        assert!(clamped >= HAIR_MIN_SEG_UM);
        assert!(clamped <= HAIR_MAX_SEG_UM);
        // Idempotency.
        assert_eq!(clamp_hair_segment_um(clamped), clamped);
        // Monotonicity.
        let clamped_other = clamp_hair_segment_um(other_um);
        if raw_um <= other_um {
            assert!(clamped <= clamped_other);
        } else {
            assert!(clamped >= clamped_other);
        }
    }
}
