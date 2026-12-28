//! Branching Occurrence events with deterministic seeded weighted outcomes.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::curios::CurioId;
use crate::equations::BlessingId;
use crate::paths::SpoilerTier;
use crate::rng::SplitMix64;

/// Strongly typed identifier for an Occurrence event.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct OccurrenceId(pub String);

impl OccurrenceId {
    /// Creates a new [`OccurrenceId`].
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Returns the underlying string identifier.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for OccurrenceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Upfront cost required to pick an occurrence branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChoiceCost {
    /// No resource cost required.
    Free,
    /// Requires spending cosmic fragments.
    Fragments(u32),
    /// Requires paying non-lethal HP (player must remain at `>= 1` HP).
    Hp(u32),
}

/// Deterministic effect produced when an occurrence outcome resolves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OccurrenceOutcome {
    /// Grants cosmic fragments.
    GrantFragments(u32),
    /// Removes cosmic fragments (clamped at zero).
    LoseFragments(u32),
    /// Adjusts current HP (positive heals up to max HP; negative clamps at 1).
    AdjustHp(i32),
    /// Grants a specific blessing from the starter catalog if not already held.
    GrantBlessing(BlessingId),
    /// Enhances a deterministically chosen unenhanced blessing.
    EnhanceRandomBlessing,
    /// Removes a deterministically chosen blessing (testing deactivation paths).
    RemoveRandomBlessing,
    /// Grants a specific curio from the starter catalog if not already held.
    GrantCurio(CurioId),
    /// Immediately triggers a fragile curio check on an intact fragile relic.
    TriggerFragileCurio,
    /// Chains directly into another occurrence awaiting player decision.
    ChainOccurrence(OccurrenceId),
    /// Applies multiple nested outcomes in deterministic sequence.
    Composite(Vec<OccurrenceOutcome>),
    /// No mechanical effect.
    Nothing,
}

/// One weighted entry inside a branching occurrence choice outcome table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutcomeTableEntry {
    /// Relative positive selection weight.
    pub weight: u32,
    /// Outcome applied when this entry is selected.
    pub outcome: OccurrenceOutcome,
}

/// A selectable branch inside an [`OccurrenceEvent`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OccurrenceChoice {
    /// Short player-facing choice label.
    pub label: String,
    /// Upfront cost paid before rolling the outcome table.
    pub cost: ChoiceCost,
    /// Weighted outcomes sampled deterministically from the run RNG.
    pub outcomes: Vec<OutcomeTableEntry>,
}

/// A branching narrative/mechanical encounter node inside a Divergent Universe run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OccurrenceEvent {
    /// Stable occurrence identifier.
    pub id: OccurrenceId,
    /// Short encounter title.
    pub title: String,
    /// Minimum spoiler tier required before this occurrence may trigger.
    pub spoiler_tier: SpoilerTier,
    /// Concise prompt describing the choice.
    pub prompt: String,
    /// Ordered selectable branches.
    pub choices: Vec<OccurrenceChoice>,
}

/// Selects one entry from `entries` using deterministic weighted sampling.
///
/// Entries with zero weight are skipped. Returns `None` when `entries` is empty
/// or all weights sum to zero.
pub fn select_weighted_outcome<'a>(
    entries: &'a [OutcomeTableEntry],
    rng: &mut SplitMix64,
) -> Option<(usize, &'a OccurrenceOutcome)> {
    let total_weight: u64 = entries.iter().fold(0u64, |acc, entry| {
        acc.saturating_add(u64::from(entry.weight))
    });
    if total_weight == 0 {
        return None;
    }

    let threshold = total_weight.wrapping_neg() % total_weight;
    let roll = loop {
        let value = rng.next_u64();
        if value >= threshold {
            break value % total_weight;
        }
    };
    let mut cursor = 0u64;
    for (idx, entry) in entries.iter().enumerate() {
        if entry.weight == 0 {
            continue;
        }
        cursor = cursor.saturating_add(u64::from(entry.weight));
        if roll < cursor {
            return Some((idx, &entry.outcome));
        }
    }

    None
}

/// Returns a deterministic baseline catalog of branching Occurrence events.
#[must_use]
pub fn starter_occurrence_catalog() -> Vec<OccurrenceEvent> {
    vec![
        OccurrenceEvent {
            id: OccurrenceId::new("occ-mirror-bazaar"),
            title: "Mirror Bazaar".to_owned(),
            spoiler_tier: SpoilerTier::EarlyBook,
            prompt: "A veiled peddler lays out two trays of borrowed time.".to_owned(),
            choices: vec![
                OccurrenceChoice {
                    label: "Pay 30 fragments to polish a blessing and open the back room."
                        .to_owned(),
                    cost: ChoiceCost::Fragments(30),
                    outcomes: vec![
                        OutcomeTableEntry {
                            weight: 60,
                            outcome: OccurrenceOutcome::Composite(vec![
                                OccurrenceOutcome::EnhanceRandomBlessing,
                                OccurrenceOutcome::ChainOccurrence(OccurrenceId::new(
                                    "occ-backroom-ledger",
                                )),
                            ]),
                        },
                        OutcomeTableEntry {
                            weight: 40,
                            outcome: OccurrenceOutcome::Composite(vec![
                                OccurrenceOutcome::GrantFragments(55),
                                OccurrenceOutcome::ChainOccurrence(OccurrenceId::new(
                                    "occ-backroom-ledger",
                                )),
                            ]),
                        },
                    ],
                },
                OccurrenceChoice {
                    label: "Bet an intact relic on a quick draw.".to_owned(),
                    cost: ChoiceCost::Free,
                    outcomes: vec![
                        OutcomeTableEntry {
                            weight: 50,
                            outcome: OccurrenceOutcome::GrantCurio(CurioId::new(
                                "curio-laurel-die",
                            )),
                        },
                        OutcomeTableEntry {
                            weight: 30,
                            outcome: OccurrenceOutcome::TriggerFragileCurio,
                        },
                        OutcomeTableEntry {
                            weight: 20,
                            outcome: OccurrenceOutcome::GrantCurio(CurioId::new(
                                "curio-cuckoo-clock",
                            )),
                        },
                    ],
                },
                OccurrenceChoice {
                    label: "Leave untouched with a small salvage.".to_owned(),
                    cost: ChoiceCost::Free,
                    outcomes: vec![OutcomeTableEntry {
                        weight: 100,
                        outcome: OccurrenceOutcome::GrantFragments(15),
                    }],
                },
            ],
        },
        OccurrenceEvent {
            id: OccurrenceId::new("occ-backroom-ledger"),
            title: "Backroom Ledger".to_owned(),
            spoiler_tier: SpoilerTier::EarlyBook,
            prompt: "Behind the curtain waits a quiet clerk balancing old debts.".to_owned(),
            choices: vec![
                OccurrenceChoice {
                    label: "Trade 10 HP for a rare memory blessing.".to_owned(),
                    cost: ChoiceCost::Hp(10),
                    outcomes: vec![
                        OutcomeTableEntry {
                            weight: 70,
                            outcome: OccurrenceOutcome::GrantBlessing(BlessingId::new(
                                "bl-eru-cognition",
                            )),
                        },
                        OutcomeTableEntry {
                            weight: 30,
                            outcome: OccurrenceOutcome::EnhanceRandomBlessing,
                        },
                    ],
                },
                OccurrenceChoice {
                    label: "Collect the dividend and depart.".to_owned(),
                    cost: ChoiceCost::Free,
                    outcomes: vec![OutcomeTableEntry {
                        weight: 100,
                        outcome: OccurrenceOutcome::GrantFragments(40),
                    }],
                },
            ],
        },
        OccurrenceEvent {
            id: OccurrenceId::new("occ-quiet-altar"),
            title: "Altar of Shed Weights".to_owned(),
            spoiler_tier: SpoilerTier::EarlyBook,
            prompt: "A stone scale offers to trade burden for restoration.".to_owned(),
            choices: vec![
                OccurrenceChoice {
                    label: "Sacrifice one blessing to recover vitality and fragments.".to_owned(),
                    cost: ChoiceCost::Free,
                    outcomes: vec![OutcomeTableEntry {
                        weight: 100,
                        outcome: OccurrenceOutcome::Composite(vec![
                            OccurrenceOutcome::RemoveRandomBlessing,
                            OccurrenceOutcome::AdjustHp(20),
                            OccurrenceOutcome::GrantFragments(45),
                        ]),
                    }],
                },
                OccurrenceChoice {
                    label: "Offer nothing and walk on.".to_owned(),
                    cost: ChoiceCost::Free,
                    outcomes: vec![OutcomeTableEntry {
                        weight: 100,
                        outcome: OccurrenceOutcome::Nothing,
                    }],
                },
            ],
        },
    ]
}
