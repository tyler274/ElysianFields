//! CR 104.4b mandatory-loop detection and single-zone `ObjectId` conservation verifier.

use std::collections::{BTreeMap, VecDeque};

use ef_mtg_rules::{GameEngine, ObjectId, PlayerId, ZoneId, ZoneKind};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::dsl::{FNV1A_OFFSET_BASIS, fnv1a_update};

/// Canonical rule reference emitted when a mandatory infinite loop forces a draw.
pub const MANDATORY_LOOP_RULE_REF: &str = "CR 104.4b";

/// Default bounded history size for [`LoopDetector`].
pub const DEFAULT_LOOP_WINDOW: usize = 64;

/// Hard upper bound on [`LoopDetector`] history window capacity.
pub const MAX_LOOP_WINDOW: usize = 4_096;

/// Compact deterministic fingerprint of game state for loop cycle detection.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LoopStateFingerprint {
    /// Human-readable phase/step tag.
    pub phase_tag: String,
    /// FNV-1a 64-bit hash of the current LIFO stack items.
    pub stack_hash: u64,
    /// FNV-1a 64-bit hash of zone membership across all zones.
    pub zone_hash: u64,
    /// Caller-supplied signature capturing pending triggers or loop stage.
    pub trigger_signature: u64,
}

impl LoopStateFingerprint {
    /// Computes a deterministic fingerprint directly from a live [`GameEngine`].
    #[must_use]
    pub fn from_engine(engine: &GameEngine, trigger_signature: u64) -> Self {
        let phase_tag = format!("{:?}", engine.state.game.phase);

        let mut stack_hash = FNV1A_OFFSET_BASIS;
        for item in engine.state.game.stack.iter_top_down() {
            stack_hash = fnv1a_update(stack_hash, &item.id.0.to_le_bytes());
            stack_hash = fnv1a_update(stack_hash, &item.controller().0.to_le_bytes());
        }

        let mut zone_hash = FNV1A_OFFSET_BASIS;
        for (&zone_id, zone) in &engine.state.game.zones {
            zone_hash = fnv1a_update(zone_hash, &zone_id.0.to_le_bytes());
            let objects = zone.objects();
            zone_hash = fnv1a_update(zone_hash, &(objects.len() as u64).to_le_bytes());
            for &obj_id in objects {
                zone_hash = fnv1a_update(zone_hash, &obj_id.0.to_le_bytes());
            }
        }

        Self {
            phase_tag,
            stack_hash,
            zone_hash,
            trigger_signature,
        }
    }
}

/// Classification returned by [`LoopDetector::observe`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopDetectionOutcome {
    /// No repeated state cycle observed within the current history window.
    NoLoop,
    /// A cycle of mandatory actions repeated, forcing a draw under CR 104.4b.
    MandatoryInfiniteDraw {
        /// Number of observed steps separating the repeated state fingerprints.
        cycle_len: usize,
        /// Exact Comprehensive Rules citation (`"CR 104.4b"`).
        rule_ref: &'static str,
    },
    /// A cycle repeated, but a player may choose to interrupt or stop it.
    InterruptibleLoopAlert {
        /// Active player who holds the decision window to break the loop.
        active_player: PlayerId,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum LoopOutcomeWire {
    NoLoop,
    MandatoryInfiniteDraw { cycle_len: usize, rule_ref: String },
    InterruptibleLoopAlert { active_player: PlayerId },
}

impl Serialize for LoopDetectionOutcome {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let wire = match *self {
            Self::NoLoop => LoopOutcomeWire::NoLoop,
            Self::MandatoryInfiniteDraw {
                cycle_len,
                rule_ref,
            } => LoopOutcomeWire::MandatoryInfiniteDraw {
                cycle_len,
                rule_ref: rule_ref.to_owned(),
            },
            Self::InterruptibleLoopAlert { active_player } => {
                LoopOutcomeWire::InterruptibleLoopAlert { active_player }
            }
        };
        wire.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for LoopDetectionOutcome {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        match LoopOutcomeWire::deserialize(deserializer)? {
            LoopOutcomeWire::NoLoop => Ok(Self::NoLoop),
            LoopOutcomeWire::MandatoryInfiniteDraw {
                cycle_len,
                rule_ref,
            } => {
                let static_ref = if rule_ref == MANDATORY_LOOP_RULE_REF {
                    MANDATORY_LOOP_RULE_REF
                } else {
                    return Err(de::Error::invalid_value(
                        de::Unexpected::Str(&rule_ref),
                        &MANDATORY_LOOP_RULE_REF,
                    ));
                };
                Ok(Self::MandatoryInfiniteDraw {
                    cycle_len,
                    rule_ref: static_ref,
                })
            }
            LoopOutcomeWire::InterruptibleLoopAlert { active_player } => {
                Ok(Self::InterruptibleLoopAlert { active_player })
            }
        }
    }
}

/// Bounded sliding-window detector distinguishing mandatory CR 104.4b loops from interruptible ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopDetector {
    max_window: usize,
    history: VecDeque<LoopStateFingerprint>,
}

impl Default for LoopDetector {
    fn default() -> Self {
        Self::new(DEFAULT_LOOP_WINDOW)
    }
}

impl LoopDetector {
    /// Creates a new detector retaining at most `max_window` recent fingerprints,
    /// clamped to `2..=MAX_LOOP_WINDOW`.
    #[must_use]
    pub fn new(max_window: usize) -> Self {
        Self {
            max_window: max_window.clamp(2, MAX_LOOP_WINDOW),
            history: VecDeque::new(),
        }
    }

    /// Returns the configured maximum history window capacity.
    #[must_use]
    pub const fn max_window(&self) -> usize {
        self.max_window
    }

    /// Returns the number of fingerprints currently retained in the window.
    #[must_use]
    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    /// Clears all retained state fingerprints (for example after a player breaks a loop).
    pub fn reset(&mut self) {
        self.history.clear();
    }

    /// Observes a new state fingerprint and classifies any detected cycle.
    pub fn observe(
        &mut self,
        fingerprint: LoopStateFingerprint,
        is_mandatory: bool,
        active_player: PlayerId,
    ) -> LoopDetectionOutcome {
        let cycle_len = self
            .history
            .iter()
            .rev()
            .position(|prev| prev == &fingerprint)
            .map(|rev_idx| rev_idx + 1);

        let effective_cap = self.max_window.clamp(2, MAX_LOOP_WINDOW);
        while self.history.len() >= effective_cap {
            let _ = self.history.pop_front();
        }
        self.history.push_back(fingerprint);

        match cycle_len {
            Some(len) if is_mandatory => LoopDetectionOutcome::MandatoryInfiniteDraw {
                cycle_len: len,
                rule_ref: MANDATORY_LOOP_RULE_REF,
            },
            Some(_) => LoopDetectionOutcome::InterruptibleLoopAlert { active_player },
            None => LoopDetectionOutcome::NoLoop,
        }
    }
}

/// Verifies single-zone `ObjectId` conservation across all zones in `engine`.
///
/// Returns an empty vector when every `ObjectId` appears in at most one zone exactly once.
/// Reports one diagnostic message per duplicated `ObjectId` (both intra-zone and cross-zone).
#[must_use]
pub fn verify_zone_conservation(engine: &GameEngine) -> Vec<String> {
    let mut locations: BTreeMap<ObjectId, Vec<(ZoneId, ZoneKind, Option<PlayerId>)>> =
        BTreeMap::new();

    for (&zone_id, zone) in &engine.state.game.zones {
        for &obj_id in zone.objects() {
            locations
                .entry(obj_id)
                .or_default()
                .push((zone_id, zone.kind(), zone.owner()));
        }
    }

    let mut violations = Vec::new();
    for (obj_id, locs) in locations {
        if locs.len() > 1 {
            let rendered: Vec<String> = locs
                .iter()
                .map(|(zid, kind, owner)| match owner {
                    Some(pid) => format!("{zid}:{kind:?}({pid})"),
                    None => format!("{zid}:{kind:?}"),
                })
                .collect();
            violations.push(format!(
                "{obj_id} appears {} times across zones [{}]",
                locs.len(),
                rendered.join(", ")
            ));
        }
    }

    violations
}
