//! Deterministic seeded Daily/Weekly challenge runs and FNV-1a replay verification.

use std::collections::BTreeSet;
use std::fmt;

use ef_match_controller::fnv1a_64;
use ef_roguelike_core::RunRng;
use serde::{Deserialize, Serialize};

/// Canonical pool of challenge mutators rotated deterministically by date key.
const CHALLENGE_MUTATORS: [&str; 8] = [
    "volatile_shards",
    "double_elite_bounty",
    "iron_ascetic",
    "swift_opening_mana",
    "fractured_altar",
    "mirror_curio_pool",
    "apex_boss_enrage",
    "tight_forge_quota",
];

/// Cadence of a seeded challenge run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChallengeKind {
    /// Rotates once per ISO calendar day (e.g. `2026-12-25`).
    Daily,
    /// Rotates once per ISO calendar week (e.g. `2026-W52`).
    Weekly,
}

impl fmt::Display for ChallengeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Daily => f.write_str("daily"),
            Self::Weekly => f.write_str("weekly"),
        }
    }
}

/// Deterministic specification for a Daily or Weekly challenge run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChallengeSeed {
    /// Daily or weekly cadence.
    pub kind: ChallengeKind,
    /// Canonical ISO date or week key (e.g. `2026-12-25` or `2026-W52`).
    pub iso_date_key: String,
    /// Deterministically derived 64-bit seed.
    pub seed: u64,
    /// Challenge ascension tier (`0..=8`).
    pub ascension: u8,
    /// Deterministically selected gameplay mutator identifiers.
    pub mutators: Vec<String>,
}

/// Ordered action entry captured inside a Daily/Weekly challenge replay log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ChallengeAction {
    /// Entered a node on the run map.
    EnterNode {
        /// Identifier of the entered node.
        node_id: u32,
    },
    /// Cleared the currently entered node.
    ClearNode {
        /// Identifier of the cleared node.
        node_id: u32,
        /// Number of turns required to resolve the encounter.
        turns_taken: u16,
        /// Remaining player life after clearing the node.
        life_remaining: i32,
    },
    /// Selected a card from a 1-of-3 draft offer (or skipped when `None`).
    PickDraft {
        /// Offer identifier.
        offer_id: u64,
        /// Selected choice index (`0..3`), or `None` when skipped.
        choice_index: Option<usize>,
    },
    /// Upgraded a card at a forge or event.
    UpgradeCard {
        /// Catalog card identifier upgraded.
        card_def_id: String,
    },
    /// Removed a card from the deck.
    RemoveCard {
        /// Catalog card identifier removed.
        card_def_id: String,
    },
    /// Acquired a curio relic.
    AcquireCurio {
        /// Curio identifier acquired.
        curio_id: String,
    },
    /// Voluntarily ended the challenge run early.
    AbandonRun,
}

/// Result of verifying a seeded challenge replay log using deterministic FNV-1a hashing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyChallengeVerification {
    /// Normalized seed key evaluated.
    pub seed_key: String,
    /// 64-bit deterministic seed derived from `seed_key`.
    pub derived_seed: u64,
    /// Parsed challenge cadence.
    pub kind: ChallengeKind,
    /// Ascension tier derived for the challenge.
    pub ascension: u8,
    /// Active mutators derived for the challenge.
    pub mutators: Vec<String>,
    /// Total actions inspected in `action_log`.
    pub actions_replayed: usize,
    /// Deterministic 64-bit FNV-1a digest over seed parameters and canonicalized actions.
    pub replay_digest: u64,
    /// Deterministic score computed from the verified action log.
    pub score: u64,
    /// `true` when `seed_key` is valid and all causal action invariants hold.
    pub verified: bool,
    /// Diagnostic explanation when `verified` is `false`.
    pub failure_reason: Option<String>,
}

/// Derives a deterministic [`ChallengeSeed`] from a cadence and ISO date/week key.
#[must_use]
pub fn derive_challenge_seed(kind: ChallengeKind, iso_date_key: &str) -> ChallengeSeed {
    let trimmed = iso_date_key.trim();
    let canonical = format!("{kind}:{trimmed}");
    let seed = fnv1a_64(canonical.as_bytes());
    let mut rng = RunRng::new(seed);

    let ascension = match kind {
        ChallengeKind::Daily => u8::try_from(rng.gen_range(9)).unwrap_or(0),
        ChallengeKind::Weekly => 3 + u8::try_from(rng.gen_range(6)).unwrap_or(0),
    };
    let mutator_count = match kind {
        ChallengeKind::Daily => 2,
        ChallengeKind::Weekly => 3,
    };

    let mut indices: Vec<usize> = (0..CHALLENGE_MUTATORS.len()).collect();
    rng.shuffle(&mut indices);
    let mutators = indices
        .into_iter()
        .take(mutator_count)
        .map(|i| CHALLENGE_MUTATORS[i].to_owned())
        .collect();

    ChallengeSeed {
        kind,
        iso_date_key: trimmed.to_owned(),
        seed,
        ascension,
        mutators,
    }
}

/// Verifies a Daily or Weekly challenge replay log against `seed_key`, returning
/// a deterministic FNV-1a replay digest and score.
///
/// Accepted `seed_key` formats:
/// - `"daily:<iso-date>"` (explicit daily cadence)
/// - `"weekly:<iso-week>"` (explicit weekly cadence)
/// - `"<iso-week>"` containing `"-W"` or `"-w"` (inferred weekly)
/// - any other non-empty string (inferred daily)
#[must_use]
pub fn verify_daily_challenge_seed(
    seed_key: &str,
    action_log: &[ChallengeAction],
) -> DailyChallengeVerification {
    let trimmed = seed_key.trim();
    if trimmed.is_empty() {
        return DailyChallengeVerification {
            seed_key: String::new(),
            derived_seed: 0,
            kind: ChallengeKind::Daily,
            ascension: 0,
            mutators: Vec::new(),
            actions_replayed: 0,
            replay_digest: fnv1a_64(b"empty-seed-key"),
            score: 0,
            verified: false,
            failure_reason: Some("seed_key must not be empty".to_owned()),
        };
    }

    let (kind, iso_key) = parse_seed_key(trimmed);
    if iso_key.trim().is_empty() {
        return DailyChallengeVerification {
            seed_key: String::new(),
            derived_seed: 0,
            kind,
            ascension: 0,
            mutators: Vec::new(),
            actions_replayed: 0,
            replay_digest: fnv1a_64(b"empty-seed-key"),
            score: 0,
            verified: false,
            failure_reason: Some("seed_key must not be empty".to_owned()),
        };
    }
    let challenge = derive_challenge_seed(kind, iso_key);
    let canonical_seed_key = format!("{}:{}", challenge.kind, challenge.iso_date_key);

    let mut digest_bytes = Vec::new();
    push_prefixed(&mut digest_bytes, canonical_seed_key.as_bytes());
    digest_bytes.extend_from_slice(&challenge.seed.to_le_bytes());
    digest_bytes.push(challenge.ascension);
    for mutator in &challenge.mutators {
        push_prefixed(&mut digest_bytes, mutator.as_bytes());
    }

    let mut entered_nodes = BTreeSet::new();
    let mut cleared_nodes = BTreeSet::new();
    let mut abandoned = false;
    let mut failure_reason: Option<String> = None;
    let mut base_score: u64 = 0;

    for (idx, action) in action_log.iter().enumerate() {
        if let Ok(encoded) = serde_json::to_vec(action) {
            push_prefixed(&mut digest_bytes, &encoded);
        }

        if abandoned && failure_reason.is_none() {
            failure_reason = Some(format!("action at index {idx} occurred after AbandonRun"));
        }

        match action {
            ChallengeAction::EnterNode { node_id } => {
                entered_nodes.insert(*node_id);
                base_score = base_score.saturating_add(15);
            }
            ChallengeAction::ClearNode {
                node_id,
                turns_taken,
                life_remaining,
            } => {
                if !entered_nodes.contains(node_id) && failure_reason.is_none() {
                    failure_reason = Some(format!(
                        "action at index {idx} cleared node {node_id} before entering it"
                    ));
                }
                if !cleared_nodes.insert(*node_id) && failure_reason.is_none() {
                    failure_reason = Some(format!(
                        "action at index {idx} cleared node {node_id} more than once"
                    ));
                }
                let speed_bonus = u64::from(20_u16.saturating_sub(*turns_taken)).saturating_mul(5);
                let life_bonus = u64::try_from((*life_remaining).clamp(0, 200)).unwrap_or(0);
                base_score = base_score
                    .saturating_add(120)
                    .saturating_add(speed_bonus)
                    .saturating_add(life_bonus);
            }
            ChallengeAction::PickDraft { choice_index, .. } => {
                if let Some(choice) = choice_index {
                    if *choice >= 3 && failure_reason.is_none() {
                        failure_reason = Some(format!(
                            "action at index {idx} has invalid draft choice index {choice}"
                        ));
                    }
                    base_score = base_score.saturating_add(30);
                } else {
                    base_score = base_score.saturating_add(20);
                }
            }
            ChallengeAction::UpgradeCard { .. } => {
                base_score = base_score.saturating_add(45);
            }
            ChallengeAction::RemoveCard { .. } => {
                base_score = base_score.saturating_add(35);
            }
            ChallengeAction::AcquireCurio { .. } => {
                base_score = base_score.saturating_add(60);
            }
            ChallengeAction::AbandonRun => {
                abandoned = true;
            }
        }
    }

    let ascension_pct = 100_u64.saturating_add(u64::from(challenge.ascension).saturating_mul(10));
    let score = if failure_reason.is_some() {
        0
    } else {
        base_score.saturating_mul(ascension_pct) / 100
    };

    DailyChallengeVerification {
        seed_key: canonical_seed_key,
        derived_seed: challenge.seed,
        kind: challenge.kind,
        ascension: challenge.ascension,
        mutators: challenge.mutators,
        actions_replayed: action_log.len(),
        replay_digest: fnv1a_64(&digest_bytes),
        score,
        verified: failure_reason.is_none(),
        failure_reason,
    }
}

fn parse_seed_key(raw: &str) -> (ChallengeKind, &str) {
    if let Some(rest) = raw.strip_prefix("daily:") {
        (ChallengeKind::Daily, rest)
    } else if let Some(rest) = raw.strip_prefix("weekly:") {
        (ChallengeKind::Weekly, rest)
    } else if raw.contains("-W") || raw.contains("-w") {
        (ChallengeKind::Weekly, raw)
    } else {
        (ChallengeKind::Daily, raw)
    }
}

fn push_prefixed(buf: &mut Vec<u8>, slice: &[u8]) {
    let len = u64::try_from(slice.len()).unwrap_or(u64::MAX);
    buf.extend_from_slice(&len.to_le_bytes());
    buf.extend_from_slice(slice);
}
