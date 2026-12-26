//! Shared data types, Rule-0 tag helpers, error enum, and FNV-1a digest utilities.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use thiserror::Error;

/// Minimum supported Commander power bracket.
pub const MIN_BRACKET: u8 = 1;
/// Maximum supported Commander power bracket.
pub const MAX_BRACKET: u8 = 5;

/// Basis-point scale representing 100.00%.
pub const BPS_SCALE: u32 = 10_000;

/// Supported competitive and casual game formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MatchFormat {
    /// Four-player singleton Commander / EDH.
    Commander,
    /// Two-player Standard constructed.
    Standard,
    /// Two-player Pioneer constructed.
    Pioneer,
    /// Two-player Modern constructed.
    Modern,
    /// Limited booster draft.
    Draft,
    /// Limited sealed deck.
    Sealed,
    /// Four-player Two-Headed Giant (two teams of two).
    TwoHeadedGiant,
}

impl MatchFormat {
    /// Nominal players per match/pod for this format.
    #[must_use]
    pub const fn pod_size(self) -> usize {
        match self {
            Self::Commander | Self::TwoHeadedGiant => 4,
            Self::Standard | Self::Pioneer | Self::Modern | Self::Draft | Self::Sealed => 2,
        }
    }

    /// Whether this format is a multiplayer 4-seat pod format.
    #[must_use]
    pub const fn is_multiplayer_pod(self) -> bool {
        matches!(self, Self::Commander | Self::TwoHeadedGiant)
    }

    /// Stable machine label for display and JSON diagnostics.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Commander => "Commander",
            Self::Standard => "Standard",
            Self::Pioneer => "Pioneer",
            Self::Modern => "Modern",
            Self::Draft => "Draft",
            Self::Sealed => "Sealed",
            Self::TwoHeadedGiant => "Two-Headed Giant",
        }
    }
}

/// Errors returned by matchmaking, tournament, and leaderboard operations.
#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum MatchmakerError {
    /// Player identifier was empty or whitespace-only.
    #[error("player_id must not be empty")]
    EmptyPlayerId,
    /// Bracket fell outside `1..=5`.
    #[error("invalid bracket {0}: expected 1..=5")]
    InvalidBracket(u8),
    /// Player is already queued or registered.
    #[error("duplicate player_id '{0}'")]
    DuplicatePlayer(String),
    /// Requested player was not found.
    #[error("unknown player_id '{0}'")]
    UnknownPlayer(String),
    /// Invalid configuration parameter.
    #[error("invalid configuration: {0}")]
    InvalidConfig(String),
    /// Not enough players to perform the requested operation.
    #[error("insufficient players: need at least {required}, found {actual}")]
    InsufficientPlayers { required: usize, actual: usize },
    /// Tournament round operation attempted out of sequence.
    #[error("invalid round state: {0}")]
    InvalidRoundState(String),
    /// Referenced pairing/pod/match identifier was not found.
    #[error("unknown match id '{0}'")]
    UnknownMatch(String),
    /// Match result was already recorded or structurally invalid.
    #[error("invalid match result: {0}")]
    InvalidMatchResult(String),
    /// JSON serialization or deserialization failed.
    #[error("json codec error: {0}")]
    JsonError(String),
}

/// A player entry waiting in the matchmaking queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueEntry {
    /// Unique player identifier.
    pub player_id: String,
    /// Commander power bracket in `1..=5`.
    pub bracket: u8,
    /// Current Elo rating.
    pub elo: i32,
    /// Format queued for.
    pub format: MatchFormat,
    /// Canonical Rule-0 social-contract tags (e.g., `no-mass-ld`, `proxies-ok`).
    pub rule0_tags: BTreeSet<String>,
    /// Number of discrete matchmaking ticks waited.
    pub wait_ticks: u32,
    /// Whether the player opts in to adjacent-bracket pods (`+/- 1`) after expansion.
    pub allow_adjacent_bracket: bool,
}

impl QueueEntry {
    /// Constructs a validated queue entry with canonicalized Rule-0 tags.
    pub fn new(
        player_id: impl Into<String>,
        bracket: u8,
        elo: i32,
        format: MatchFormat,
        rule0_tags: impl IntoIterator<Item = impl AsRef<str>>,
        allow_adjacent_bracket: bool,
    ) -> Result<Self, MatchmakerError> {
        let player_id = player_id.into().trim().to_string();
        if player_id.is_empty() {
            return Err(MatchmakerError::EmptyPlayerId);
        }
        if !(MIN_BRACKET..=MAX_BRACKET).contains(&bracket) {
            return Err(MatchmakerError::InvalidBracket(bracket));
        }
        Ok(Self {
            player_id,
            bracket,
            elo,
            format,
            rule0_tags: canonicalize_rule0_tags(rule0_tags),
            wait_ticks: 0,
            allow_adjacent_bracket,
        })
    }

    /// Builder-style helper to set initial `wait_ticks`.
    #[must_use]
    pub const fn with_wait_ticks(mut self, wait_ticks: u32) -> Self {
        self.wait_ticks = wait_ticks;
        self
    }
}

/// Breakdown of pod fairness and matching quality in integer basis points (`0..=10_000`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodBalanceScore {
    /// Composite balance score (`0..=10_000`, higher is fairer/closer).
    pub overall_bps: u32,
    /// Bracket homogeneity score (`10_000` when all players share one bracket).
    pub bracket_match_bps: u32,
    /// Elo spread balance score (`10_000` for zero spread).
    pub elo_balance_bps: u32,
    /// Rule-0 tag Jaccard overlap score across the pod (`10_000` for identical tag sets).
    pub rule0_overlap_bps: u32,
    /// Queue wait fairness score (`10_000` when waiting longest entries are prioritized).
    pub wait_fairness_bps: u32,
    /// Maximum minus minimum bracket inside the pod.
    pub bracket_spread: u8,
    /// Maximum minus minimum Elo inside the pod.
    pub elo_spread: i32,
    /// Whether this pod relaxed exact bracket equality to adjacent brackets.
    pub expanded_bracket: bool,
    /// Whether this pod relaxed exact Rule-0 tag equality while staying conflict-free.
    pub relaxed_rule0: bool,
}

/// A finalized pod formed by [`crate::MatchmakerQueue`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchedPod {
    /// Deterministic sequential pod identifier.
    pub pod_id: String,
    /// Format of the formed pod/match.
    pub format: MatchFormat,
    /// Target bracket (minimum bracket in pod if adjacent expansion occurred).
    pub anchor_bracket: u8,
    /// Players assigned to this pod, ordered by `player_id`.
    pub players: Vec<QueueEntry>,
    /// Shared Rule-0 tags endorsed by every member of the pod.
    pub shared_rule0_tags: BTreeSet<String>,
    /// Integer-math fairness assessment.
    pub balance: PodBalanceScore,
}

/// Summary of Rule-0 compatibility across two or more tag sets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0Assessment {
    /// True when no mutually exclusive policy tags exist.
    pub compatible: bool,
    /// True when every tag set is identical.
    pub exact_match: bool,
    /// Pairs of conflicting tags detected (canonicalized and sorted).
    pub conflicts: Vec<(String, String)>,
    /// Tags shared by every player in the group.
    pub shared_tags: BTreeSet<String>,
    /// Union of all tags present across the group.
    pub union_tags: BTreeSet<String>,
    /// `|intersection| / |union|` scaled to basis points (`10_000` if both empty).
    pub overlap_bps: u32,
}

/// Mutually exclusive Rule-0 policy tag pairs.
const RULE0_CONFLICT_PAIRS: &[(&str, &str)] = &[
    ("no-mass-ld", "mass-ld-ok"),
    ("proxies-ok", "no-proxies"),
    ("precon-only", "cedh-ok"),
    ("precon-only", "high-power"),
    ("fast-games", "slow-grindy"),
    ("casual-politics", "no-politics"),
    ("no-infinites", "infinites-ok"),
    ("no-tutors", "tutors-ok"),
];

/// Normalizes a single Rule-0 tag to trimmed lowercase kebab-case.
#[must_use]
pub fn canonicalize_rule0_tag(tag: &str) -> String {
    tag.trim().to_ascii_lowercase().replace([' ', '_'], "-")
}

/// Normalizes a collection of Rule-0 tags into a sorted set, dropping empties.
#[must_use]
pub fn canonicalize_rule0_tags(
    tags: impl IntoIterator<Item = impl AsRef<str>>,
) -> BTreeSet<String> {
    tags.into_iter()
        .map(|t| canonicalize_rule0_tag(t.as_ref()))
        .filter(|t| !t.is_empty())
        .collect()
}

/// Returns true when two canonical Rule-0 tags are mutually exclusive.
#[must_use]
pub fn rule0_pair_conflicts(a: &str, b: &str) -> bool {
    let ca = canonicalize_rule0_tag(a);
    let cb = canonicalize_rule0_tag(b);
    RULE0_CONFLICT_PAIRS
        .iter()
        .any(|(left, right)| (ca == *left && cb == *right) || (ca == *right && cb == *left))
}

/// Evaluates Rule-0 tag compatibility, conflicts, shared tags, and overlap bps across a group.
#[must_use]
pub fn assess_rule0_compatibility(tag_sets: &[&BTreeSet<String>]) -> Rule0Assessment {
    if tag_sets.is_empty() {
        return Rule0Assessment {
            compatible: true,
            exact_match: true,
            conflicts: Vec::new(),
            shared_tags: BTreeSet::new(),
            union_tags: BTreeSet::new(),
            overlap_bps: BPS_SCALE,
        };
    }

    let mut union_tags = BTreeSet::new();
    let mut shared_tags = tag_sets[0].clone();
    let mut exact_match = true;
    for set in tag_sets {
        for tag in *set {
            union_tags.insert(tag.clone());
        }
        shared_tags.retain(|t| set.contains(t));
        if *set != tag_sets[0] {
            exact_match = false;
        }
    }

    let mut conflict_set = BTreeSet::new();
    let union_vec: Vec<&String> = union_tags.iter().collect();
    for i in 0..union_vec.len() {
        for j in (i + 1)..union_vec.len() {
            let a = union_vec[i];
            let b = union_vec[j];
            if rule0_pair_conflicts(a, b) {
                conflict_set.insert((a.clone(), b.clone()));
            }
        }
    }

    let overlap_bps = if union_tags.is_empty() {
        BPS_SCALE
    } else {
        let num = (shared_tags.len() as u64) * u64::from(BPS_SCALE);
        let den = union_tags.len() as u64;
        ((num + den / 2) / den) as u32
    };

    let conflicts: Vec<(String, String)> = conflict_set.into_iter().collect();
    Rule0Assessment {
        compatible: conflicts.is_empty(),
        exact_match,
        conflicts,
        shared_tags,
        union_tags,
        overlap_bps,
    }
}

/// Deterministic 64-bit FNV-1a hash.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = OFFSET_BASIS;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

/// Formats a 64-bit FNV-1a digest as 16 lowercase hexadecimal characters.
#[must_use]
pub fn fnv1a_64_hex(bytes: &[u8]) -> String {
    format!("{:016x}", fnv1a_64(bytes))
}
