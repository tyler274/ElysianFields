//! Hidden defection contracts privately assigned to the covert Trashy Raccoon seat.

use serde::{Deserialize, Serialize};

/// SplitMix64 golden-gamma increment for deterministic contract selection.
const SPLITMIX_GAMMA: u64 = 0x9e37_79b9_7f4a_7c15;

/// Objective variants powering hidden mid-raid defection contracts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefectionContractKind {
    /// Quietly siphon at least `required_gold` from the shared vault before Heel-Turn.
    VaultSkimTarget {
        /// Minimum cumulative gold siphoned from the shared team vault.
        required_gold: u32,
    },
    /// Stall the raid by keeping personal boss damage at or below `max_boss_damage_ceiling`
    /// through at least `min_turns_elapsed` turns.
    BossSabotage {
        /// Maximum damage the traitor may contribute to the boss while covert.
        max_boss_damage_ceiling: u32,
        /// Minimum turns elapsed before sabotage resolves.
        min_turns_elapsed: u32,
    },
    /// Trigger the mid-boss Heel-Turn while suspicion stays at or below `max_suspicion`.
    SuspicionShadow {
        /// Strict suspicion ceiling permitted at Heel-Turn reveal.
        max_suspicion: u8,
    },
    /// Accumulate at least `target_stash` personal gold + skimmed loot during the raid.
    ExtractionStash {
        /// Minimum personal gold target to trigger the extraction contract.
        target_stash: u32,
    },
}

impl DefectionContractKind {
    /// Returns a compact, stable label suitable for telemetry and soak reports.
    #[must_use]
    pub const fn label(&self) -> &'static str {
        match self {
            Self::VaultSkimTarget { .. } => "vault_skim_target",
            Self::BossSabotage { .. } => "boss_sabotage",
            Self::SuspicionShadow { .. } => "suspicion_shadow",
            Self::ExtractionStash { .. } => "extraction_stash",
        }
    }
}

/// Private hidden contract issued to the designated Trashy Raccoon before combat starts.
///
/// Zero fields of this struct may ever appear in a non-traitor [`crate::DirectorRedactedView`]
/// prior to betrayal reveal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefectionContract {
    /// Opaque deterministic identifier (checked by the zero-leak redaction auditor).
    pub contract_id: String,
    /// Objective rule governing when this hidden contract triggers.
    pub kind: DefectionContractKind,
    /// Bonus heist share weight in basis points (`0..=2_500`) recorded on completion.
    pub bonus_heist_pct_points: u8,
    /// Whether the contract objective has been triggered and fulfilled.
    pub completed: bool,
    /// Raid turn on which the contract triggered, if completed.
    pub triggered_turn: Option<u32>,
}

/// Snapshot of traitor metrics evaluated against a [`DefectionContract`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContractProgress {
    /// Current raid turn number.
    pub turn: u32,
    /// Total gold covertly skimmed from the team vault.
    pub skimmed_gold: u32,
    /// Total boss damage dealt by the traitor while covert.
    pub boss_damage_dealt: u32,
    /// Current covert suspicion score (`0..=100`).
    pub suspicion: u8,
    /// Current personal gold held by the traitor.
    pub personal_gold: u32,
    /// Whether the mid-boss Heel-Turn has just fired on this check.
    pub heel_turn_firing: bool,
}

/// Event emitted when a hidden defection contract completes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractTriggerEvent {
    /// Identifier of the fulfilled contract.
    pub contract_id: String,
    /// Objective variant label.
    pub kind_label: String,
    /// Turn when the contract triggered.
    pub turn: u32,
    /// Extra heist percentage points unlocked (clamped to `MAX_LOOT_HEIST_PCT` when executed).
    pub bonus_heist_pct_points: u8,
}

impl DefectionContract {
    /// Deterministically assigns a hidden defection contract from `session_id` and `seed`.
    #[must_use]
    pub fn assign_for_seed(session_id: &str, seed: u64) -> Self {
        let mut h = seed.wrapping_add(SPLITMIX_GAMMA);
        h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        h ^= h >> 31;

        let (kind, bonus_heist_pct_points) = match h % 4 {
            0 => (
                DefectionContractKind::VaultSkimTarget {
                    required_gold: 20 + u32::try_from((h >> 8) % 16).unwrap_or(0),
                },
                5,
            ),
            1 => (
                DefectionContractKind::BossSabotage {
                    max_boss_damage_ceiling: 30,
                    min_turns_elapsed: 2,
                },
                6,
            ),
            2 => (
                DefectionContractKind::SuspicionShadow { max_suspicion: 65 },
                8,
            ),
            _ => (
                DefectionContractKind::ExtractionStash {
                    target_stash: 75 + u32::try_from((h >> 12) % 21).unwrap_or(0),
                },
                7,
            ),
        };

        let short_tag = h & 0xffff_ffff;
        let contract_id = format!("secret-contract-{session_id}-{short_tag:08x}");

        Self {
            contract_id,
            kind,
            bonus_heist_pct_points,
            completed: false,
            triggered_turn: None,
        }
    }

    /// Evaluates whether the contract triggers under `progress`.
    ///
    /// Transitions `completed` from `false` to `true` at most once and returns the event.
    pub fn evaluate_trigger(&mut self, progress: ContractProgress) -> Option<ContractTriggerEvent> {
        if self.completed {
            return None;
        }
        let satisfied = match self.kind {
            DefectionContractKind::VaultSkimTarget { required_gold } => {
                progress.skimmed_gold >= required_gold
            }
            DefectionContractKind::BossSabotage {
                max_boss_damage_ceiling,
                min_turns_elapsed,
            } => {
                progress.turn >= min_turns_elapsed
                    && progress.boss_damage_dealt <= max_boss_damage_ceiling
            }
            DefectionContractKind::SuspicionShadow { max_suspicion } => {
                progress.heel_turn_firing && progress.suspicion <= max_suspicion
            }
            DefectionContractKind::ExtractionStash { target_stash } => {
                progress.personal_gold >= target_stash
            }
        };

        if satisfied {
            self.completed = true;
            self.triggered_turn = Some(progress.turn);
            Some(ContractTriggerEvent {
                contract_id: self.contract_id.clone(),
                kind_label: self.kind.label().to_owned(),
                turn: progress.turn,
                bonus_heist_pct_points: self.bonus_heist_pct_points,
            })
        } else {
            None
        }
    }
}
