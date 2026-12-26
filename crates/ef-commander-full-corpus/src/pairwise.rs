//! Deterministic pairwise (`t=2`) covering-array permutation generator across
//! mechanic families, Commander archetype pairs, seat orders, and political modes.

use std::collections::BTreeSet;

use ef_mtg_corpus::fnv1a_64;
use serde::{Deserialize, Serialize};

use crate::ratchet::{BPS_SCALE, ratio_bps};
use crate::set_cover::{
    ALL_MECHANIC_FAMILIES, CommanderArchetypePair, MechanicFamily, PoliticalMode, SeatOrder,
};

/// Number of mechanic family factor levels (`12`).
pub const MECHANIC_FAMILY_COUNT: usize = ALL_MECHANIC_FAMILIES.len();

/// Number of Commander archetype pair factor levels (`10`).
pub const COMMANDER_ARCHETYPE_PAIR_COUNT: usize = CommanderArchetypePair::ALL.len();

/// Number of 4-player seat rotation factor levels (`4`).
pub const SEAT_ORDER_COUNT: usize = SeatOrder::ALL.len();

/// Number of multiplayer political interaction mode factor levels (`6`).
pub const POLITICAL_MODE_COUNT: usize = PoliticalMode::ALL.len();

/// Exact number of distinct cross-factor `t=2` interaction pairs:
/// `(12*10) + (12*4) + (12*6) + (10*4) + (10*6) + (4*6) = 364`.
pub const TOTAL_EXPECTED_PAIRS: usize = (MECHANIC_FAMILY_COUNT * COMMANDER_ARCHETYPE_PAIR_COUNT)
    + (MECHANIC_FAMILY_COUNT * SEAT_ORDER_COUNT)
    + (MECHANIC_FAMILY_COUNT * POLITICAL_MODE_COUNT)
    + (COMMANDER_ARCHETYPE_PAIR_COUNT * SEAT_ORDER_COUNT)
    + (COMMANDER_ARCHETYPE_PAIR_COUNT * POLITICAL_MODE_COUNT)
    + (SEAT_ORDER_COUNT * POLITICAL_MODE_COUNT);

const PAIR_OFFSET_FAM_ARCH: usize = 0;
const PAIR_OFFSET_FAM_SEAT: usize =
    PAIR_OFFSET_FAM_ARCH + MECHANIC_FAMILY_COUNT * COMMANDER_ARCHETYPE_PAIR_COUNT;
const PAIR_OFFSET_FAM_POL: usize = PAIR_OFFSET_FAM_SEAT + MECHANIC_FAMILY_COUNT * SEAT_ORDER_COUNT;
const PAIR_OFFSET_ARCH_SEAT: usize =
    PAIR_OFFSET_FAM_POL + MECHANIC_FAMILY_COUNT * POLITICAL_MODE_COUNT;
const PAIR_OFFSET_ARCH_POL: usize =
    PAIR_OFFSET_ARCH_SEAT + COMMANDER_ARCHETYPE_PAIR_COUNT * SEAT_ORDER_COUNT;
const PAIR_OFFSET_SEAT_POL: usize =
    PAIR_OFFSET_ARCH_POL + COMMANDER_ARCHETYPE_PAIR_COUNT * POLITICAL_MODE_COUNT;

/// One of the four orthogonal covering-array factors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairwiseFactor {
    /// Mechanic binding family (`12` levels).
    MechanicFamily,
    /// Commander archetype matchup pair (`10` levels).
    ArchetypePair,
    /// Four-player seat rotation order (`4` levels).
    SeatOrder,
    /// Multiplayer political interaction mode (`6` levels).
    PoliticalMode,
}

/// Canonical representation of one cross-factor `t=2` interaction pair.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PairwiseInteraction {
    /// First factor identifier.
    pub left_factor: PairwiseFactor,
    /// First factor canonical value slug.
    pub left_value: String,
    /// Second factor identifier.
    pub right_factor: PairwiseFactor,
    /// Second factor canonical value slug.
    pub right_value: String,
}

/// One row of the deterministic `t=2` covering array.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairwiseCase {
    /// Zero-based sequential test case index.
    pub case_index: usize,
    /// Selected mechanic binding family.
    pub mechanic_family: MechanicFamily,
    /// Selected Commander archetype matchup pair.
    pub archetype_pair: CommanderArchetypePair,
    /// Selected 4-player turn-order seat rotation.
    pub seat_order: SeatOrder,
    /// Selected multiplayer political interaction mode.
    pub political_mode: PoliticalMode,
    /// Concrete 4-player seat index permutation for this case.
    pub seat_permutation: [u8; 4],
    /// Deterministic pod assignment index (`case_index % pod_count` when non-zero).
    pub target_pod_index: usize,
    /// Deterministic 64-bit case seed derived via FNV-1a.
    pub case_seed_hex: String,
}

/// Independent verification output proving pairwise `t=2` coverage completeness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairwiseCoverageVerification {
    /// Number of distinct cross-factor pairs observed in the covering array.
    pub covered_pairs: usize,
    /// Total expected cross-factor pairs (`364`).
    pub total_pairs: usize,
    /// Coverage ratio in basis points (`10_000` = `100.00%`).
    pub coverage_bps: u32,
    /// `true` iff every single expected `t=2` pair appears at least once.
    pub complete: bool,
    /// Missing pairs (empty when `complete == true`).
    pub missing_pairs: Vec<PairwiseInteraction>,
}

/// Complete output emitted by the deterministic pairwise `t=2` generator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairwiseCoverageReport {
    /// Covering-array rows generated.
    pub cases: Vec<PairwiseCase>,
    /// Total rows generated.
    pub total_cases: usize,
    /// Verification summary proving pair coverage completeness.
    pub verification: PairwiseCoverageVerification,
    /// Deterministic FNV-1a 64-bit digest of all generated cases.
    pub pairwise_digest_hex: String,
}

/// Generates a deterministic greedy `t=2` covering array guaranteeing 100% pair coverage
/// across all 4 factors (`364` distinct pairs).
#[must_use]
pub fn generate_pairwise_t2_cases(pod_count: usize) -> Vec<PairwiseCase> {
    let mut covered = [false; TOTAL_EXPECTED_PAIRS];
    let mut uncovered_remaining = TOTAL_EXPECTED_PAIRS;
    let mut cases = Vec::with_capacity(140);
    let effective_pods = pod_count.max(1);

    while uncovered_remaining > 0 {
        let mut best_gain = 0_usize;
        let mut best_tuple = (0_usize, 0_usize, 0_usize, 0_usize);

        for f_idx in 0..MECHANIC_FAMILY_COUNT {
            for a_idx in 0..COMMANDER_ARCHETYPE_PAIR_COUNT {
                let p_fa = usize::from(!covered[idx_fam_arch(f_idx, a_idx)]);
                for s_idx in 0..SEAT_ORDER_COUNT {
                    let p_fs = usize::from(!covered[idx_fam_seat(f_idx, s_idx)]);
                    let p_as = usize::from(!covered[idx_arch_seat(a_idx, s_idx)]);
                    let partial = p_fa + p_fs + p_as;
                    for p_idx in 0..POLITICAL_MODE_COUNT {
                        let gain = partial
                            + usize::from(!covered[idx_fam_pol(f_idx, p_idx)])
                            + usize::from(!covered[idx_arch_pol(a_idx, p_idx)])
                            + usize::from(!covered[idx_seat_pol(s_idx, p_idx)]);
                        if gain > best_gain {
                            best_gain = gain;
                            best_tuple = (f_idx, a_idx, s_idx, p_idx);
                            if best_gain == 6 {
                                break;
                            }
                        }
                    }
                    if best_gain == 6 {
                        break;
                    }
                }
                if best_gain == 6 {
                    break;
                }
            }
            if best_gain == 6 {
                break;
            }
        }

        if best_gain == 0 {
            break;
        }

        let (f_idx, a_idx, s_idx, p_idx) = best_tuple;
        for pair_slot in [
            idx_fam_arch(f_idx, a_idx),
            idx_fam_seat(f_idx, s_idx),
            idx_fam_pol(f_idx, p_idx),
            idx_arch_seat(a_idx, s_idx),
            idx_arch_pol(a_idx, p_idx),
            idx_seat_pol(s_idx, p_idx),
        ] {
            if !covered[pair_slot] {
                covered[pair_slot] = true;
                uncovered_remaining -= 1;
            }
        }

        let case_index = cases.len();
        let mechanic_family = ALL_MECHANIC_FAMILIES[f_idx];
        let archetype_pair = CommanderArchetypePair::ALL[a_idx];
        let seat_order = SeatOrder::ALL[s_idx];
        let political_mode = PoliticalMode::ALL[p_idx];
        let seed_input = format!(
            "PAIR:{case_index}:{}:{}:{}:{}",
            mechanic_family.as_str(),
            archetype_pair.as_str(),
            seat_order.as_str(),
            political_mode.as_str()
        );
        cases.push(PairwiseCase {
            case_index,
            mechanic_family,
            archetype_pair,
            seat_order,
            political_mode,
            seat_permutation: seat_order.permutation(),
            target_pod_index: case_index % effective_pods,
            case_seed_hex: format!("{:016x}", fnv1a_64(seed_input.as_bytes())),
        });
    }

    cases
}

/// Independently verifies that every cross-factor `t=2` interaction pair appears at least
/// once in `cases`.
#[must_use]
pub fn verify_pairwise_t2_coverage(cases: &[PairwiseCase]) -> PairwiseCoverageVerification {
    let mut seen: BTreeSet<(u8, u8, u8, u8)> = BTreeSet::new();

    for case in cases {
        let f = case.mechanic_family.index() as u8;
        let a = case.archetype_pair.index() as u8;
        let s = case.seat_order.index() as u8;
        let p = case.political_mode.index() as u8;
        let _ = seen.insert((0, 1, f, a));
        let _ = seen.insert((0, 2, f, s));
        let _ = seen.insert((0, 3, f, p));
        let _ = seen.insert((1, 2, a, s));
        let _ = seen.insert((1, 3, a, p));
        let _ = seen.insert((2, 3, s, p));
    }

    let mut missing_pairs = Vec::new();
    for (f, fam) in ALL_MECHANIC_FAMILIES.iter().copied().enumerate() {
        for (a, arch) in CommanderArchetypePair::ALL.iter().copied().enumerate() {
            if !seen.contains(&(0, 1, f as u8, a as u8)) {
                missing_pairs.push(PairwiseInteraction {
                    left_factor: PairwiseFactor::MechanicFamily,
                    left_value: fam.as_str().to_owned(),
                    right_factor: PairwiseFactor::ArchetypePair,
                    right_value: arch.as_str().to_owned(),
                });
            }
        }
        for (s, seat) in SeatOrder::ALL.iter().copied().enumerate() {
            if !seen.contains(&(0, 2, f as u8, s as u8)) {
                missing_pairs.push(PairwiseInteraction {
                    left_factor: PairwiseFactor::MechanicFamily,
                    left_value: fam.as_str().to_owned(),
                    right_factor: PairwiseFactor::SeatOrder,
                    right_value: seat.as_str().to_owned(),
                });
            }
        }
        for (p, pol) in PoliticalMode::ALL.iter().copied().enumerate() {
            if !seen.contains(&(0, 3, f as u8, p as u8)) {
                missing_pairs.push(PairwiseInteraction {
                    left_factor: PairwiseFactor::MechanicFamily,
                    left_value: fam.as_str().to_owned(),
                    right_factor: PairwiseFactor::PoliticalMode,
                    right_value: pol.as_str().to_owned(),
                });
            }
        }
    }
    for (a, arch) in CommanderArchetypePair::ALL.iter().copied().enumerate() {
        for (s, seat) in SeatOrder::ALL.iter().copied().enumerate() {
            if !seen.contains(&(1, 2, a as u8, s as u8)) {
                missing_pairs.push(PairwiseInteraction {
                    left_factor: PairwiseFactor::ArchetypePair,
                    left_value: arch.as_str().to_owned(),
                    right_factor: PairwiseFactor::SeatOrder,
                    right_value: seat.as_str().to_owned(),
                });
            }
        }
        for (p, pol) in PoliticalMode::ALL.iter().copied().enumerate() {
            if !seen.contains(&(1, 3, a as u8, p as u8)) {
                missing_pairs.push(PairwiseInteraction {
                    left_factor: PairwiseFactor::ArchetypePair,
                    left_value: arch.as_str().to_owned(),
                    right_factor: PairwiseFactor::PoliticalMode,
                    right_value: pol.as_str().to_owned(),
                });
            }
        }
    }
    for (s, seat) in SeatOrder::ALL.iter().copied().enumerate() {
        for (p, pol) in PoliticalMode::ALL.iter().copied().enumerate() {
            if !seen.contains(&(2, 3, s as u8, p as u8)) {
                missing_pairs.push(PairwiseInteraction {
                    left_factor: PairwiseFactor::SeatOrder,
                    left_value: seat.as_str().to_owned(),
                    right_factor: PairwiseFactor::PoliticalMode,
                    right_value: pol.as_str().to_owned(),
                });
            }
        }
    }

    let covered_pairs = seen.len();
    let coverage_bps = ratio_bps(covered_pairs, TOTAL_EXPECTED_PAIRS);
    let complete = missing_pairs.is_empty()
        && covered_pairs == TOTAL_EXPECTED_PAIRS
        && coverage_bps == BPS_SCALE;

    PairwiseCoverageVerification {
        covered_pairs,
        total_pairs: TOTAL_EXPECTED_PAIRS,
        coverage_bps,
        complete,
        missing_pairs,
    }
}

/// Generates the full pairwise `t=2` covering array, verifies completeness, and computes
/// a deterministic FNV-1a digest.
#[must_use]
pub fn generate_pairwise_t2_report(pod_count: usize) -> PairwiseCoverageReport {
    let cases = generate_pairwise_t2_cases(pod_count);
    let verification = verify_pairwise_t2_coverage(&cases);
    let mut digest_buf = format!(
        "CASES:{}|COV:{}/{}|",
        cases.len(),
        verification.covered_pairs,
        verification.total_pairs
    );
    for case in &cases {
        digest_buf.push_str(&case.case_seed_hex);
        digest_buf.push('|');
    }
    let pairwise_digest_hex = format!("{:016x}", fnv1a_64(digest_buf.as_bytes()));

    PairwiseCoverageReport {
        total_cases: cases.len(),
        cases,
        verification,
        pairwise_digest_hex,
    }
}

const fn idx_fam_arch(f: usize, a: usize) -> usize {
    PAIR_OFFSET_FAM_ARCH + f * COMMANDER_ARCHETYPE_PAIR_COUNT + a
}

const fn idx_fam_seat(f: usize, s: usize) -> usize {
    PAIR_OFFSET_FAM_SEAT + f * SEAT_ORDER_COUNT + s
}

const fn idx_fam_pol(f: usize, p: usize) -> usize {
    PAIR_OFFSET_FAM_POL + f * POLITICAL_MODE_COUNT + p
}

const fn idx_arch_seat(a: usize, s: usize) -> usize {
    PAIR_OFFSET_ARCH_SEAT + a * SEAT_ORDER_COUNT + s
}

const fn idx_arch_pol(a: usize, p: usize) -> usize {
    PAIR_OFFSET_ARCH_POL + a * POLITICAL_MODE_COUNT + p
}

const fn idx_seat_pol(s: usize, p: usize) -> usize {
    PAIR_OFFSET_SEAT_POL + s * POLITICAL_MODE_COUNT + p
}
