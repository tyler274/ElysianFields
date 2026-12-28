//! Deterministic `t=2` complete interaction matrix (`66` unordered / `132` ordered pairs)
//! and curated targeted `t=3` wild-card triple generator with independent completeness proofs.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::axes::{BPS_SCALE, MechanicAxis, PoliticsSubmode, SeatRotation, fnv1a_hex, ratio_bps};
use crate::error::PermutationMatrixError;

/// Exact number of unordered distinct axis pairs: `C(12, 2) = 66`.
pub const UNORDERED_T2_PAIR_COUNT: usize = MechanicAxis::COUNT * (MechanicAxis::COUNT - 1) / 2;

/// Exact number of ordered distinct axis pairs (both stack/timestamp orders): `12 * 11 = 132`.
pub const ORDERED_T2_PAIR_COUNT: usize = MechanicAxis::COUNT * (MechanicAxis::COUNT - 1);

/// Number of curated high-risk targeted `t=3` wild-card triples.
pub const TARGETED_T3_TRIPLE_COUNT: usize = 24;

/// Deterministic expected state invariants for a permutation case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionStateExpectation {
    /// Expected 4-player life totals after resolution (starting from `40`).
    pub life_totals: [i32; 4],
    /// Expected per-seat Commander tax increments (`+2` per recast).
    pub command_zone_tax: [u8; 4],
    /// Expected battlefield permanent count after resolution.
    pub permanent_count: u16,
    /// Expected graveyard count across the pod.
    pub graveyard_count: u16,
    /// Expected exile count across the pod.
    pub exile_count: u16,
    /// Expected phased-out permanent count across the pod.
    pub phased_out_count: u16,
    /// Optional seat holding Monarch after resolution (CR 724).
    pub monarch_seat: Option<u8>,
    /// Optional seat holding Initiative after resolution (CR 725).
    pub initiative_seat: Option<u8>,
    /// Active CR 727 subgame depth (`0` = main game, `1..=4` = nested subgame).
    pub subgame_depth: u8,
    /// Whether CR 104.4b mandatory-loop guard was verified cleanly.
    pub loop_guarded: bool,
}

impl InteractionStateExpectation {
    /// Deterministic hex digest of this expected state snapshot.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        let encoded = format!(
            "L:{:?}|T:{:?}|P:{}|G:{}|E:{}|PH:{}|M:{:?}|I:{:?}|SD:{}|LG:{}",
            self.life_totals,
            self.command_zone_tax,
            self.permanent_count,
            self.graveyard_count,
            self.exile_count,
            self.phased_out_count,
            self.monarch_seat,
            self.initiative_seat,
            self.subgame_depth,
            u8::from(self.loop_guarded),
        );
        fnv1a_hex(encoded.as_bytes())
    }
}

/// One ordered `t=2` interaction cell `(primary_axis -> secondary_axis)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairPermutationCase {
    /// Stable identifier (e.g. `t2_000_copy__blink`).
    pub case_id: String,
    /// Zero-based sequential matrix index (`0..132`).
    pub case_index: usize,
    /// First axis applied (earlier timestamp or bottom-of-stack anchor).
    pub primary_axis: MechanicAxis,
    /// Second axis applied (later timestamp or top-of-stack responder).
    pub secondary_axis: MechanicAxis,
    /// Canonical sorted unordered key `[min, max]`.
    pub unordered_key: [MechanicAxis; 2],
    /// Assigned 4-player turn-order seat rotation.
    pub seat_rotation: SeatRotation,
    /// Concrete seat permutation matching `seat_rotation`.
    pub seat_permutation: [u8; 4],
    /// Specific political submode exercised when relevant.
    pub politics_submode: Option<PoliticsSubmode>,
    /// Comprehensive Rules references governing this interaction pair.
    pub cr_citations: Vec<String>,
    /// Deterministic expected outcome snapshot.
    pub expected_state: InteractionStateExpectation,
    /// Deterministic FNV-1a 64-bit case seed hex string.
    pub case_seed_hex: String,
}

/// One curated targeted `t=3` wild-card interaction triple.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriplePermutationCase {
    /// Stable identifier (e.g. `t3_01_copy_mutate_blink`).
    pub triple_id: String,
    /// Canonical sorted triple of distinct mechanics axes.
    pub axes: [MechanicAxis; 3],
    /// Explicit timestamp / stack resolution order.
    pub execution_order: [MechanicAxis; 3],
    /// Concise judge-call scenario summary.
    pub title: String,
    /// Comprehensive Rules citations for this 3-way interaction.
    pub cr_citations: Vec<String>,
    /// Political submode when `Politics4p` is involved.
    pub politics_submode: Option<PoliticsSubmode>,
    /// Assigned 4-player seat rotation.
    pub seat_rotation: SeatRotation,
    /// Deterministic expected outcome snapshot.
    pub expected_state: InteractionStateExpectation,
    /// Deterministic FNV-1a 64-bit seed hex string.
    pub case_seed_hex: String,
}

/// Verification report proving completeness of a `t=2` interaction matrix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct T2CoverageVerification {
    /// Distinct unordered pairs covered (`66` expected).
    pub unordered_pairs_covered: usize,
    /// Total expected unordered pairs (`66`).
    pub unordered_pairs_total: usize,
    /// Unordered coverage ratio in basis points (`10_000` = `100.00%`).
    pub unordered_coverage_bps: u32,
    /// Distinct ordered pairs covered (`132` expected).
    pub ordered_pairs_covered: usize,
    /// Total expected ordered pairs (`132`).
    pub ordered_pairs_total: usize,
    /// Ordered coverage ratio in basis points (`10_000` = `100.00%`).
    pub ordered_coverage_bps: u32,
    /// Number of political submodes exercised (`4` expected).
    pub politics_submodes_covered: usize,
    /// Number of seat rotations exercised (`4` expected).
    pub seat_rotations_covered: usize,
    /// Missing ordered pairs (empty when complete).
    pub missing_ordered_pairs: Vec<[MechanicAxis; 2]>,
    /// `true` iff every unordered pair, ordered pair, political submode, and seat rotation is covered.
    pub complete: bool,
}

/// Verification report proving validity and axis spread of targeted `t=3` triples.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct T3CoverageVerification {
    /// Total valid distinct triples observed.
    pub triples_covered: usize,
    /// Expected curated triple count (`24`).
    pub triples_expected: usize,
    /// Coverage ratio in basis points (`10_000` = `100.00%`).
    pub coverage_bps: u32,
    /// Distinct mechanics axes touched across the targeted `t=3` suite (`12` expected).
    pub axes_covered: usize,
    /// Per-axis triple participation counts.
    pub per_axis_counts: BTreeMap<String, usize>,
    /// Per-political-submode triple counts.
    pub per_politics_submode_counts: BTreeMap<String, usize>,
    /// `true` iff all expected distinct triples are valid and touch all 12 axes and 4 politics submodes.
    pub complete: bool,
}

/// Spec definition for one curated targeted `t=3` wild-card judge-call interaction.
struct TripleSpec {
    slug: &'static str,
    execution_order: [MechanicAxis; 3],
    title: &'static str,
    politics_submode: Option<PoliticsSubmode>,
    seat_rotation: SeatRotation,
    extra_cr: &'static str,
}

const TARGETED_TRIPLE_SPECS: [TripleSpec; TARGETED_T3_TRIPLE_COUNT] = [
    TripleSpec {
        slug: "copy_mutate_blink",
        execution_order: [
            MechanicAxis::Copy,
            MechanicAxis::Mutate,
            MechanicAxis::Blink,
        ],
        title: "Clone of a mutated creature blinks and separates only underlying card objects",
        politics_submode: None,
        seat_rotation: SeatRotation::Clockwise0123,
        extra_cr: "CR 729.3",
    },
    TripleSpec {
        slug: "copy_meld_blink",
        execution_order: [MechanicAxis::Copy, MechanicAxis::Meld, MechanicAxis::Blink],
        title: "Cloned meld pair exiled by blink cannot re-meld as non-card token/copy halves",
        politics_submode: None,
        seat_rotation: SeatRotation::Reverse0321,
        extra_cr: "CR 712.4",
    },
    TripleSpec {
        slug: "mutate_layer_replacement",
        execution_order: [
            MechanicAxis::Mutate,
            MechanicAxis::LayerConflict,
            MechanicAxis::Replacement,
        ],
        title: "Mutate stack under Humility faces exile-on-death replacement across components",
        politics_submode: None,
        seat_rotation: SeatRotation::PriorityShift1230,
        extra_cr: "CR 613.7",
    },
    TripleSpec {
        slug: "subgame_tax_politics_goad",
        execution_order: [
            MechanicAxis::Subgame,
            MechanicAxis::CommanderTax,
            MechanicAxis::Politics4p,
        ],
        title: "Commander cast inside CR 727 subgame isolates tax while preserving goad rules",
        politics_submode: Some(PoliticsSubmode::Goad),
        seat_rotation: SeatRotation::SplitPod2031,
        extra_cr: "CR 727.4",
    },
    TripleSpec {
        slug: "subgame_copy_phasing",
        execution_order: [
            MechanicAxis::Subgame,
            MechanicAxis::Copy,
            MechanicAxis::Phasing,
        ],
        title: "Phased-out clone in suspended main game restores intact on subgame unwind",
        politics_submode: None,
        seat_rotation: SeatRotation::Clockwise0123,
        extra_cr: "CR 702.26b",
    },
    TripleSpec {
        slug: "subgame_replacement_altcost",
        execution_order: [
            MechanicAxis::Subgame,
            MechanicAxis::Replacement,
            MechanicAxis::AltCost,
        ],
        title: "Alternative-cost spell with graveyard replacement resolved inside nested subgame",
        politics_submode: None,
        seat_rotation: SeatRotation::Reverse0321,
        extra_cr: "CR 616.1",
    },
    TripleSpec {
        slug: "layer_morph_phasing",
        execution_order: [
            MechanicAxis::LayerConflict,
            MechanicAxis::MorphManifest,
            MechanicAxis::Phasing,
        ],
        title: "Face-down manifested creature under continuous P/T layers phases out and back",
        politics_submode: None,
        seat_rotation: SeatRotation::PriorityShift1230,
        extra_cr: "CR 708.2",
    },
    TripleSpec {
        slug: "layer_copy_blink",
        execution_order: [
            MechanicAxis::LayerConflict,
            MechanicAxis::Copy,
            MechanicAxis::Blink,
        ],
        title: "Copyable values in Layer 1 reset cleanly after continuous-effect blink",
        politics_submode: None,
        seat_rotation: SeatRotation::SplitPod2031,
        extra_cr: "CR 707.2",
    },
    TripleSpec {
        slug: "layer_replacement_tax",
        execution_order: [
            MechanicAxis::LayerConflict,
            MechanicAxis::Replacement,
            MechanicAxis::CommanderTax,
        ],
        title: "Ability-removing Layer 6 interacts with commander death replacement and tax",
        politics_submode: None,
        seat_rotation: SeatRotation::Clockwise0123,
        extra_cr: "CR 903.9",
    },
    TripleSpec {
        slug: "politics_goad_blink_copy",
        execution_order: [
            MechanicAxis::Politics4p,
            MechanicAxis::Blink,
            MechanicAxis::Copy,
        ],
        title: "Flickering a goaded clone clears prior goad designation as a new object",
        politics_submode: Some(PoliticsSubmode::Goad),
        seat_rotation: SeatRotation::Reverse0321,
        extra_cr: "CR 400.7",
    },
    TripleSpec {
        slug: "politics_monarch_subgame_replacement",
        execution_order: [
            MechanicAxis::Politics4p,
            MechanicAxis::Subgame,
            MechanicAxis::Replacement,
        ],
        title: "Monarch combat-damage replacement inside CR 727 subgame never leaks to main game",
        politics_submode: Some(PoliticsSubmode::Monarch),
        seat_rotation: SeatRotation::PriorityShift1230,
        extra_cr: "CR 724.2",
    },
    TripleSpec {
        slug: "politics_initiative_phasing_altcost",
        execution_order: [
            MechanicAxis::Politics4p,
            MechanicAxis::Phasing,
            MechanicAxis::AltCost,
        ],
        title: "Initiative combat steal enabled by phasing blocker after free alternative cast",
        politics_submode: Some(PoliticsSubmode::Initiative),
        seat_rotation: SeatRotation::SplitPod2031,
        extra_cr: "CR 725.2",
    },
    TripleSpec {
        slug: "politics_vote_copy_replacement",
        execution_order: [
            MechanicAxis::Politics4p,
            MechanicAxis::Copy,
            MechanicAxis::Replacement,
        ],
        title: "Copied voting spell with extra-vote replacement resolves APNAP across 4 seats",
        politics_submode: Some(PoliticsSubmode::Vote),
        seat_rotation: SeatRotation::Clockwise0123,
        extra_cr: "CR 701.39",
    },
    TripleSpec {
        slug: "meld_replacement_phasing",
        execution_order: [
            MechanicAxis::Meld,
            MechanicAxis::Replacement,
            MechanicAxis::Phasing,
        ],
        title: "Melded permanent phases as one object while exile replacement splits both halves",
        politics_submode: None,
        seat_rotation: SeatRotation::Reverse0321,
        extra_cr: "CR 712.21",
    },
    TripleSpec {
        slug: "meld_layer_tax",
        execution_order: [
            MechanicAxis::Meld,
            MechanicAxis::LayerConflict,
            MechanicAxis::CommanderTax,
        ],
        title: "Melded commander retains commander property across Layer 4/7 edits and tax",
        politics_submode: None,
        seat_rotation: SeatRotation::PriorityShift1230,
        extra_cr: "CR 903.3",
    },
    TripleSpec {
        slug: "mutate_morph_copy",
        execution_order: [
            MechanicAxis::Mutate,
            MechanicAxis::MorphManifest,
            MechanicAxis::Copy,
        ],
        title: "Mutating onto a manifested creature preserves face-down status when copied",
        politics_submode: None,
        seat_rotation: SeatRotation::SplitPod2031,
        extra_cr: "CR 729.2",
    },
    TripleSpec {
        slug: "mutate_phasing_blink",
        execution_order: [
            MechanicAxis::Mutate,
            MechanicAxis::Phasing,
            MechanicAxis::Blink,
        ],
        title: "Phased-out mutate stack stays intact until phased in, then splits on blink",
        politics_submode: None,
        seat_rotation: SeatRotation::Clockwise0123,
        extra_cr: "CR 702.26f",
    },
    TripleSpec {
        slug: "altcost_tax_copy",
        execution_order: [
            MechanicAxis::AltCost,
            MechanicAxis::CommanderTax,
            MechanicAxis::Copy,
        ],
        title: "Alternative commander cast still incurs tax; spell copy pays zero additional tax",
        politics_submode: None,
        seat_rotation: SeatRotation::Reverse0321,
        extra_cr: "CR 118.9d",
    },
    TripleSpec {
        slug: "altcost_morph_replacement",
        execution_order: [
            MechanicAxis::AltCost,
            MechanicAxis::MorphManifest,
            MechanicAxis::Replacement,
        ],
        title: "Turning a manifested card face up interacts with alt-cost and exile replacement",
        politics_submode: None,
        seat_rotation: SeatRotation::PriorityShift1230,
        extra_cr: "CR 701.34b",
    },
    TripleSpec {
        slug: "altcost_politics_layer",
        execution_order: [
            MechanicAxis::AltCost,
            MechanicAxis::Politics4p,
            MechanicAxis::LayerConflict,
        ],
        title: "Free-cast sweeper under Dress Down and Goad resolves Layer 6 before combat",
        politics_submode: Some(PoliticsSubmode::Goad),
        seat_rotation: SeatRotation::SplitPod2031,
        extra_cr: "CR 613.8",
    },
    TripleSpec {
        slug: "blink_morph_replacement",
        execution_order: [
            MechanicAxis::Blink,
            MechanicAxis::MorphManifest,
            MechanicAxis::Replacement,
        ],
        title: "Manifested non-permanent blinked leaves the battlefield and remains exiled",
        politics_submode: None,
        seat_rotation: SeatRotation::Clockwise0123,
        extra_cr: "CR 304.4",
    },
    TripleSpec {
        slug: "phasing_politics_replacement",
        execution_order: [
            MechanicAxis::Phasing,
            MechanicAxis::Politics4p,
            MechanicAxis::Replacement,
        ],
        title: "Phased-out blocker leaves combat unblocked, flipping Monarch via replacement",
        politics_submode: Some(PoliticsSubmode::Monarch),
        seat_rotation: SeatRotation::Reverse0321,
        extra_cr: "CR 724.2",
    },
    TripleSpec {
        slug: "meld_altcost_subgame",
        execution_order: [
            MechanicAxis::Meld,
            MechanicAxis::AltCost,
            MechanicAxis::Subgame,
        ],
        title: "Alternative-cost meld card cast inside CR 727 subgame never merges with parent half",
        politics_submode: None,
        seat_rotation: SeatRotation::PriorityShift1230,
        extra_cr: "CR 727.3",
    },
    TripleSpec {
        slug: "morph_subgame_tax",
        execution_order: [
            MechanicAxis::MorphManifest,
            MechanicAxis::Subgame,
            MechanicAxis::CommanderTax,
        ],
        title: "Face-down manifested commander inside subgame tracks independent subgame tax",
        politics_submode: None,
        seat_rotation: SeatRotation::SplitPod2031,
        extra_cr: "CR 903.8",
    },
];

/// Generates the complete deterministic `t=2` ordered permutation matrix (`132` rows covering
/// all `66` unordered pairs in both stack/timestamp orders).
#[must_use]
pub fn generate_t2_matrix() -> Vec<PairPermutationCase> {
    let mut cases = Vec::with_capacity(ORDERED_T2_PAIR_COUNT);
    let mut case_index = 0usize;

    for primary in MechanicAxis::ALL {
        for secondary in MechanicAxis::ALL {
            if primary == secondary {
                continue;
            }
            let unordered_key = sort_pair(primary, secondary);
            let seat_rotation = SeatRotation::ALL[case_index % SeatRotation::ALL.len()];
            let politics_submode =
                if primary == MechanicAxis::Politics4p || secondary == MechanicAxis::Politics4p {
                    Some(PoliticsSubmode::ALL[case_index % PoliticsSubmode::ALL.len()])
                } else {
                    None
                };

            let mut cr_citations = vec![
                primary.primary_cr().to_owned(),
                secondary.primary_cr().to_owned(),
            ];
            if let Some(sub) = politics_submode {
                cr_citations.push(sub.primary_cr().to_owned());
            }

            let expected_state =
                compute_expected_state(&[primary, secondary], politics_submode, seat_rotation);
            let case_id = format!(
                "t2_{case_index:03}_{}__{}",
                primary.as_str(),
                secondary.as_str()
            );
            let seed_payload = format!(
                "T2|{case_id}|{}|{}|{}",
                seat_rotation.as_str(),
                politics_submode.map_or("none", PoliticsSubmode::as_str),
                expected_state.digest_hex()
            );
            let case_seed_hex = fnv1a_hex(seed_payload.as_bytes());

            cases.push(PairPermutationCase {
                case_id,
                case_index,
                primary_axis: primary,
                secondary_axis: secondary,
                unordered_key,
                seat_rotation,
                seat_permutation: seat_rotation.permutation(),
                politics_submode,
                cr_citations,
                expected_state,
                case_seed_hex,
            });
            case_index += 1;
        }
    }

    cases
}

/// Generates the curated targeted `t=3` wild-card interaction triple suite (`24` triples).
#[must_use]
pub fn generate_targeted_t3_triples() -> Vec<TriplePermutationCase> {
    TARGETED_TRIPLE_SPECS
        .iter()
        .enumerate()
        .map(|(idx, spec)| {
            let mut axes = spec.execution_order;
            axes.sort();
            let mut cr_citations = vec![
                spec.execution_order[0].primary_cr().to_owned(),
                spec.execution_order[1].primary_cr().to_owned(),
                spec.execution_order[2].primary_cr().to_owned(),
                spec.extra_cr.to_owned(),
            ];
            cr_citations.sort();
            cr_citations.dedup();

            let expected_state = compute_expected_state(
                &spec.execution_order,
                spec.politics_submode,
                spec.seat_rotation,
            );
            let triple_id = format!("t3_{:02}_{}", idx + 1, spec.slug);
            let seed_payload = format!(
                "T3|{triple_id}|{}|{}|{}",
                spec.seat_rotation.as_str(),
                spec.politics_submode
                    .map_or("none", PoliticsSubmode::as_str),
                expected_state.digest_hex()
            );
            let case_seed_hex = fnv1a_hex(seed_payload.as_bytes());

            TriplePermutationCase {
                triple_id,
                axes,
                execution_order: spec.execution_order,
                title: spec.title.to_owned(),
                cr_citations,
                politics_submode: spec.politics_submode,
                seat_rotation: spec.seat_rotation,
                expected_state,
                case_seed_hex,
            }
        })
        .collect()
}

/// Independently verifies that a `t=2` matrix covers every unordered pair (`66`), ordered pair
/// (`132`), political submode (`4`), and seat rotation (`4`).
#[must_use]
pub fn verify_t2_coverage(cases: &[PairPermutationCase]) -> T2CoverageVerification {
    let mut unordered_seen = BTreeSet::new();
    let mut ordered_seen = BTreeSet::new();
    let mut submodes_seen = BTreeSet::new();
    let mut rotations_seen = BTreeSet::new();

    for case in cases {
        if case.primary_axis == case.secondary_axis {
            continue;
        }
        unordered_seen.insert(sort_pair(case.primary_axis, case.secondary_axis));
        ordered_seen.insert([case.primary_axis, case.secondary_axis]);
        rotations_seen.insert(case.seat_rotation);
        if let Some(sub) = case.politics_submode {
            submodes_seen.insert(sub);
        }
    }

    let mut missing_ordered_pairs = Vec::new();
    for primary in MechanicAxis::ALL {
        for secondary in MechanicAxis::ALL {
            if primary != secondary && !ordered_seen.contains(&[primary, secondary]) {
                missing_ordered_pairs.push([primary, secondary]);
            }
        }
    }

    let unordered_pairs_covered = unordered_seen.len();
    let ordered_pairs_covered = ordered_seen.len();
    let unordered_coverage_bps = ratio_bps(unordered_pairs_covered, UNORDERED_T2_PAIR_COUNT);
    let ordered_coverage_bps = ratio_bps(ordered_pairs_covered, ORDERED_T2_PAIR_COUNT);
    let politics_submodes_covered = submodes_seen.len();
    let seat_rotations_covered = rotations_seen.len();
    let complete = missing_ordered_pairs.is_empty()
        && unordered_pairs_covered == UNORDERED_T2_PAIR_COUNT
        && ordered_pairs_covered == ORDERED_T2_PAIR_COUNT
        && unordered_coverage_bps == BPS_SCALE
        && ordered_coverage_bps == BPS_SCALE
        && politics_submodes_covered == PoliticsSubmode::COUNT
        && seat_rotations_covered == SeatRotation::ALL.len();

    T2CoverageVerification {
        unordered_pairs_covered,
        unordered_pairs_total: UNORDERED_T2_PAIR_COUNT,
        unordered_coverage_bps,
        ordered_pairs_covered,
        ordered_pairs_total: ORDERED_T2_PAIR_COUNT,
        ordered_coverage_bps,
        politics_submodes_covered,
        seat_rotations_covered,
        missing_ordered_pairs,
        complete,
    }
}

/// Independently verifies targeted `t=3` triple uniqueness, axis coverage, and political submodes.
#[must_use]
pub fn verify_t3_coverage(triples: &[TriplePermutationCase]) -> T3CoverageVerification {
    let mut unique_triples = BTreeSet::new();
    let mut axes_seen = BTreeSet::new();
    let mut per_axis_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut per_politics_submode_counts: BTreeMap<String, usize> = BTreeMap::new();

    for triple in triples {
        let mut sorted = triple.execution_order;
        sorted.sort();
        if sorted[0] == sorted[1] || sorted[1] == sorted[2] || sorted != triple.axes {
            continue;
        }
        if unique_triples.insert(sorted) {
            for axis in sorted {
                axes_seen.insert(axis);
                *per_axis_counts.entry(axis.as_str().to_owned()).or_insert(0) += 1;
            }
            if let Some(sub) = triple.politics_submode {
                *per_politics_submode_counts
                    .entry(sub.as_str().to_owned())
                    .or_insert(0) += 1;
            }
        }
    }

    let triples_covered = unique_triples.len();
    let coverage_bps = ratio_bps(triples_covered, TARGETED_T3_TRIPLE_COUNT);
    let axes_covered = axes_seen.len();
    let complete = triples_covered == TARGETED_T3_TRIPLE_COUNT
        && coverage_bps == BPS_SCALE
        && axes_covered == MechanicAxis::COUNT
        && per_politics_submode_counts.len() == PoliticsSubmode::COUNT;

    T3CoverageVerification {
        triples_covered,
        triples_expected: TARGETED_T3_TRIPLE_COUNT,
        coverage_bps,
        axes_covered,
        per_axis_counts,
        per_politics_submode_counts,
        complete,
    }
}

/// Validates structural invariants of a single `t=2` case.
pub fn validate_pair_case(case: &PairPermutationCase) -> Result<(), PermutationMatrixError> {
    if case.primary_axis == case.secondary_axis {
        return Err(PermutationMatrixError::InvalidCase {
            case_id: case.case_id.clone(),
            reason: "primary_axis and secondary_axis must be distinct".to_owned(),
        });
    }
    if case.unordered_key != sort_pair(case.primary_axis, case.secondary_axis) {
        return Err(PermutationMatrixError::InvalidCase {
            case_id: case.case_id.clone(),
            reason: "unordered_key does not match sorted axes".to_owned(),
        });
    }
    if case.seat_permutation != case.seat_rotation.permutation() {
        return Err(PermutationMatrixError::InvalidCase {
            case_id: case.case_id.clone(),
            reason: "seat_permutation does not match seat_rotation".to_owned(),
        });
    }
    if case.cr_citations.is_empty() {
        return Err(PermutationMatrixError::InvalidCase {
            case_id: case.case_id.clone(),
            reason: "cr_citations must not be empty".to_owned(),
        });
    }
    Ok(())
}

/// Computes a deterministic FNV-1a digest over a `t=2` matrix.
#[must_use]
pub fn digest_t2_matrix(cases: &[PairPermutationCase]) -> String {
    let mut buf = format!("T2_COUNT:{}|", cases.len());
    for case in cases {
        buf.push_str(&case.case_id);
        buf.push(':');
        buf.push_str(&case.case_seed_hex);
        buf.push('|');
    }
    fnv1a_hex(buf.as_bytes())
}

/// Computes a deterministic FNV-1a digest over a `t=3` triple suite.
#[must_use]
pub fn digest_t3_triples(triples: &[TriplePermutationCase]) -> String {
    let mut buf = format!("T3_COUNT:{}|", triples.len());
    for triple in triples {
        buf.push_str(&triple.triple_id);
        buf.push(':');
        buf.push_str(&triple.case_seed_hex);
        buf.push('|');
    }
    fnv1a_hex(buf.as_bytes())
}

fn sort_pair(a: MechanicAxis, b: MechanicAxis) -> [MechanicAxis; 2] {
    if a <= b { [a, b] } else { [b, a] }
}

/// Derives a pure, deterministic post-resolution state snapshot reflecting the active rules axes.
fn compute_expected_state(
    axes: &[MechanicAxis],
    politics_submode: Option<PoliticsSubmode>,
    seat_rotation: SeatRotation,
) -> InteractionStateExpectation {
    let perm = seat_rotation.permutation();
    let mut life_totals = [40_i32; 4];
    let mut command_zone_tax = [0_u8; 4];
    let mut permanent_count = 6_u16;
    let mut graveyard_count = 1_u16;
    let mut exile_count = 0_u16;
    let mut phased_out_count = 0_u16;
    let mut monarch_seat = None;
    let mut initiative_seat = None;
    let mut subgame_depth = 0_u8;

    let lead = usize::from(perm[0]);
    let rival = usize::from(perm[1]);

    for &axis in axes {
        match axis {
            MechanicAxis::Copy => {
                permanent_count = permanent_count.saturating_add(1);
            }
            MechanicAxis::Blink => {
                exile_count = exile_count.saturating_add(1);
            }
            MechanicAxis::Mutate => {
                permanent_count = permanent_count.saturating_add(1);
            }
            MechanicAxis::Meld => {
                permanent_count = permanent_count.saturating_add(1);
                exile_count = exile_count.saturating_add(1);
            }
            MechanicAxis::Subgame => {
                subgame_depth = 1;
                // CR 727.4 rounded-up half life loss on return preview for rival seat.
                let loss = life_totals[rival].saturating_add(1) / 2;
                life_totals[rival] = life_totals[rival].saturating_sub(loss);
            }
            MechanicAxis::Replacement => {
                exile_count = exile_count.saturating_add(1);
                graveyard_count = graveyard_count.saturating_sub(1);
            }
            MechanicAxis::LayerConflict => {
                life_totals[rival] = life_totals[rival].saturating_sub(2);
            }
            MechanicAxis::Politics4p => {
                if let Some(sub) = politics_submode {
                    match sub {
                        PoliticsSubmode::Goad => {
                            life_totals[rival] = life_totals[rival].saturating_sub(3);
                        }
                        PoliticsSubmode::Monarch => {
                            monarch_seat = Some(perm[0]);
                        }
                        PoliticsSubmode::Initiative => {
                            initiative_seat = Some(perm[0]);
                        }
                        PoliticsSubmode::Vote => {
                            life_totals[lead] = life_totals[lead].saturating_add(2);
                        }
                    }
                }
            }
            MechanicAxis::CommanderTax => {
                command_zone_tax[lead] = command_zone_tax[lead].saturating_add(2);
            }
            MechanicAxis::AltCost => {
                life_totals[rival] = life_totals[rival].saturating_sub(1);
            }
            MechanicAxis::MorphManifest => {
                permanent_count = permanent_count.saturating_add(1);
            }
            MechanicAxis::Phasing => {
                phased_out_count = phased_out_count.saturating_add(1);
            }
        }
    }

    InteractionStateExpectation {
        life_totals,
        command_zone_tax,
        permanent_count,
        graveyard_count,
        exile_count,
        phased_out_count,
        monarch_seat,
        initiative_seat,
        subgame_depth,
        loop_guarded: true,
    }
}
