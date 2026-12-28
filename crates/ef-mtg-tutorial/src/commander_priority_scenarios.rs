//! Interactive 4-player Commander tutorial scenario deck covering APNAP trigger
//! ordering, smart auto-pass & stack-interrupt hold priority, Commander tax &
//! Color Identity legality checks, and Rule-0 decklist privacy & Ante starter-deck safety.
//!
//! Pure integer math, deterministic step evaluator, local FNV-1a 64-bit digest,
//! zero rendering or network dependencies, `wasm32`-clean.

use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};
use serde::{Deserialize, Serialize};

/// Canonical seat count for a 4-player Commander pod.
pub const COMMANDER_TUTORIAL_SEAT_COUNT: usize = 4;

/// Maximum completion ratio in integer basis points (`100.00%`).
pub const MAX_COMPLETION_BPS: u16 = 10_000;

/// Additional generic mana owed per prior cast from the command zone.
pub const COMMANDER_TAX_PER_PRIOR_CAST: u32 = 2;

/// Number of canonical Commander tutorial scenarios.
pub const COMMANDER_SCENARIO_COUNT: usize = 4;

/// Number of steps per tutorial scenario.
pub const STEPS_PER_SCENARIO: usize = 3;

/// Total steps across the full 4-scenario Commander tutorial deck.
pub const TOTAL_SCENARIO_STEPS: usize = COMMANDER_SCENARIO_COUNT * STEPS_PER_SCENARIO;

/// 5-bit WUBRG color-identity bitmasks.
pub const COLOR_BIT_W: u8 = 0b00001;
pub const COLOR_BIT_U: u8 = 0b00010;
pub const COLOR_BIT_B: u8 = 0b00100;
pub const COLOR_BIT_R: u8 = 0b01000;
pub const COLOR_BIT_G: u8 = 0b10000;
pub const COLOR_MASK_ALL: u8 = 0b11111;

/// Computes the deterministic 4-seat APNAP ordering starting from `active_seat % 4`.
#[must_use]
pub const fn apnap_seating_order(active_seat: u8) -> [u8; COMMANDER_TUTORIAL_SEAT_COUNT] {
    let start = active_seat % (COMMANDER_TUTORIAL_SEAT_COUNT as u8);
    [start, (start + 1) % 4, (start + 2) % 4, (start + 3) % 4]
}

/// Returns `true` when `order` contains exactly the four distinct seats `0, 1, 2, 3`.
#[must_use]
pub const fn has_four_distinct_seats(order: [u8; COMMANDER_TUTORIAL_SEAT_COUNT]) -> bool {
    let mut i = 0;
    while i < COMMANDER_TUTORIAL_SEAT_COUNT {
        if order[i] >= (COMMANDER_TUTORIAL_SEAT_COUNT as u8) {
            return false;
        }
        let mut j = i + 1;
        while j < COMMANDER_TUTORIAL_SEAT_COUNT {
            if order[i] == order[j] {
                return false;
            }
            j += 1;
        }
        i += 1;
    }
    true
}

/// Validates a player-submitted APNAP trigger order for `active_seat`.
#[must_use]
pub const fn validate_apnap_trigger_order(
    active_seat: u8,
    submitted: [u8; COMMANDER_TUTORIAL_SEAT_COUNT],
) -> bool {
    let expected = apnap_seating_order(active_seat);
    submitted[0] == expected[0]
        && submitted[1] == expected[1]
        && submitted[2] == expected[2]
        && submitted[3] == expected[3]
}

/// Computes the cumulative generic Commander tax for `prior_casts_from_command_zone`.
#[must_use]
pub const fn commander_tax_mana(prior_casts_from_command_zone: u32) -> u32 {
    prior_casts_from_command_zone.saturating_mul(COMMANDER_TAX_PER_PRIOR_CAST)
}

/// Returns `true` when `card_mask` is a subset of `commander_mask` over WUBRG bits.
#[must_use]
pub const fn is_color_identity_legal(commander_mask: u8, card_mask: u8) -> bool {
    let cmd = commander_mask & COLOR_MASK_ALL;
    let card = card_mask & COLOR_MASK_ALL;
    (card & !cmd) == 0
}

/// Outcome of evaluating Commander tax and Color Identity cast legality.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderCastCheck {
    pub color_identity_legal: bool,
    pub commander_tax: u32,
    pub total_mana_cost: u32,
    pub can_afford: bool,
    pub legal_to_cast: bool,
}

/// Evaluates Commander Color Identity legality, tax, and total mana affordability.
#[must_use]
pub const fn evaluate_commander_cast_legality(
    commander_mask: u8,
    card_mask: u8,
    prior_casts: u32,
    base_mana_value: u32,
    available_mana: u32,
) -> CommanderCastCheck {
    let color_identity_legal = is_color_identity_legal(commander_mask, card_mask);
    let tax = commander_tax_mana(prior_casts);
    let total_mana_cost = base_mana_value.saturating_add(tax);
    let can_afford = available_mana >= total_mana_cost;
    CommanderCastCheck {
        color_identity_legal,
        commander_tax: tax,
        total_mana_cost,
        can_afford,
        legal_to_cast: color_identity_legal && can_afford,
    }
}

/// Computes scenario completion ratio clamped strictly to `0..=10_000` basis points.
#[must_use]
pub const fn compute_completion_ratio_bps(completed_steps: u32, total_steps: u32) -> u16 {
    if total_steps == 0 {
        return 0;
    }
    let clamped = if completed_steps > total_steps {
        total_steps
    } else {
        completed_steps
    };
    ((clamped as u64) * (MAX_COMPLETION_BPS as u64) / (total_steps as u64)) as u16
}

/// Canonical identifiers for the four 4-player Commander tutorial scenarios.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderScenarioId {
    ApnapFourSeatOrdering,
    SmartAutoPassAndInterruptHold,
    CommanderTaxAndColorIdentity,
    Rule0PrivacyAndAnteSafety,
}

impl CommanderScenarioId {
    /// All four tutorial scenarios in canonical order.
    pub const ALL: [Self; COMMANDER_SCENARIO_COUNT] = [
        Self::ApnapFourSeatOrdering,
        Self::SmartAutoPassAndInterruptHold,
        Self::CommanderTaxAndColorIdentity,
        Self::Rule0PrivacyAndAnteSafety,
    ];

    /// Zero-based scenario index in `0..4`.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::ApnapFourSeatOrdering => 0,
            Self::SmartAutoPassAndInterruptHold => 1,
            Self::CommanderTaxAndColorIdentity => 2,
            Self::Rule0PrivacyAndAnteSafety => 3,
        }
    }

    /// Human-readable scenario title.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::ApnapFourSeatOrdering => "APNAP Trigger Order (4-Player Pod)",
            Self::SmartAutoPassAndInterruptHold => "Smart Auto-Pass & Hold Priority",
            Self::CommanderTaxAndColorIdentity => "Commander Tax & Color Identity",
            Self::Rule0PrivacyAndAnteSafety => "Rule-0 Privacy & Ante Starter Safety",
        }
    }

    /// Bit index in the 12-bit deck completion mask (`None` when `step_index >= 3`).
    #[must_use]
    pub const fn step_bit(self, step_index: u8) -> Option<u16> {
        if (step_index as usize) >= STEPS_PER_SCENARIO {
            return None;
        }
        Some(1u16 << (self.index() * STEPS_PER_SCENARIO + step_index as usize))
    }

    /// Bitmask covering all 3 steps of this scenario.
    #[must_use]
    pub const fn scenario_mask(self) -> u16 {
        0b111u16 << (self.index() * STEPS_PER_SCENARIO)
    }
}

/// Deterministic action submitted to complete a tutorial scenario step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScenarioAction {
    OrderApnapSeats {
        order: [u8; COMMANDER_TUTORIAL_SEAT_COUNT],
    },
    EnableHoldPriority,
    ResolveInterruptOnStack,
    AutoPassEmptyStack,
    VerifyCommanderTax {
        prior_casts: u32,
        submitted_tax: u32,
    },
    CheckColorIdentity {
        commander_mask: u8,
        card_mask: u8,
        submitted_legal: bool,
    },
    ToggleDecklistClosed,
    BlockStarterDeckFromAnte,
    ConfirmLearnedDesignsPermanent,
}

/// Single step prompt and coaching hint in a Commander tutorial scenario.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScenarioStepSpec {
    pub step_index: u8,
    pub slug: &'static str,
    pub prompt: &'static str,
    pub hint: &'static str,
}

/// Full immutable specification of a Commander tutorial scenario.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommanderScenarioSpec {
    pub id: CommanderScenarioId,
    pub title: &'static str,
    pub steps: [ScenarioStepSpec; STEPS_PER_SCENARIO],
}

/// Returns the canonical 4-scenario Commander priority tutorial deck.
#[must_use]
pub const fn default_commander_scenario_deck() -> [CommanderScenarioSpec; COMMANDER_SCENARIO_COUNT]
{
    [
        CommanderScenarioSpec {
            id: CommanderScenarioId::ApnapFourSeatOrdering,
            title: CommanderScenarioId::ApnapFourSeatOrdering.title(),
            steps: [
                ScenarioStepSpec {
                    step_index: 0,
                    slug: "apnap.submit_order",
                    prompt: "Order simultaneous triggers starting with the active seat clockwise.",
                    hint: "Active player places triggers first; next players follow in turn order.",
                },
                ScenarioStepSpec {
                    step_index: 1,
                    slug: "apnap.next_turn_rotation",
                    prompt: "Re-order triggers after the turn passes to the next seat.",
                    hint: "Shift the starting seat by +1 modulo 4 while keeping clockwise order.",
                },
                ScenarioStepSpec {
                    step_index: 2,
                    slug: "apnap.hold_before_lifo",
                    prompt: "Hold priority before the last non-active trigger resolves first.",
                    hint: "APNAP stacks in turn order, so LIFO resolves the last-added trigger first.",
                },
            ],
        },
        CommanderScenarioSpec {
            id: CommanderScenarioId::SmartAutoPassAndInterruptHold,
            title: CommanderScenarioId::SmartAutoPassAndInterruptHold.title(),
            steps: [
                ScenarioStepSpec {
                    step_index: 0,
                    slug: "autopass.empty_stack",
                    prompt: "Smart auto-pass through an empty stack when no actions are planned.",
                    hint: "Auto-pass preserves clock speed when you hold no desired responses.",
                },
                ScenarioStepSpec {
                    step_index: 1,
                    slug: "autopass.hold_priority",
                    prompt: "Enable hold-priority before a rival game-winning spell resolves.",
                    hint: "Hold-priority pauses smart auto-pass at the exact interrupt window.",
                },
                ScenarioStepSpec {
                    step_index: 2,
                    slug: "autopass.interrupt_stack",
                    prompt: "Cast your instant response while holding priority on the stack.",
                    hint: "Respond on top of the opponent spell so your interrupt resolves first.",
                },
            ],
        },
        CommanderScenarioSpec {
            id: CommanderScenarioId::CommanderTaxAndColorIdentity,
            title: CommanderScenarioId::CommanderTaxAndColorIdentity.title(),
            steps: [
                ScenarioStepSpec {
                    step_index: 0,
                    slug: "commander.tax_after_two_casts",
                    prompt: "Calculate the extra generic mana owed after 2 prior command-zone casts.",
                    hint: "Each prior cast from the command zone adds +2 generic mana tax.",
                },
                ScenarioStepSpec {
                    step_index: 1,
                    slug: "commander.legal_subset_color",
                    prompt: "Confirm whether a Blue card is legal inside a Blue/Green Commander deck.",
                    hint: "Every card color identity must be a subset of the Commander identity.",
                },
                ScenarioStepSpec {
                    step_index: 2,
                    slug: "commander.illegal_off_color",
                    prompt: "Reject a Red card inside a Blue/Green Commander deck.",
                    hint: "Off-color pips outside the Commander identity are illegal in deckbuilding.",
                },
            ],
        },
        CommanderScenarioSpec {
            id: CommanderScenarioId::Rule0PrivacyAndAnteSafety,
            title: CommanderScenarioId::Rule0PrivacyAndAnteSafety.title(),
            steps: [
                ScenarioStepSpec {
                    step_index: 0,
                    slug: "rule0.close_decklist_visibility",
                    prompt: "Toggle lobby decklist visibility to Closed for surprise Commander pods.",
                    hint: "Closed lists hide non-commander cards from rivals during play.",
                },
                ScenarioStepSpec {
                    step_index: 1,
                    slug: "ante.protect_starter_deck",
                    prompt: "Block a starter-protected deck from entering an Ante escrow wager.",
                    hint: "Starter decks are permanently unloseable and cannot be staked.",
                },
                ScenarioStepSpec {
                    step_index: 2,
                    slug: "ante.confirm_permanent_designs",
                    prompt: "Confirm learned gem/intaglio designs stay permanent on defeat.",
                    hint: "Only unextracted raw materials and opted-in non-starter cards are riskable.",
                },
            ],
        },
    ]
}

/// Result returned when evaluating a player action against a scenario step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum StepEvalOutcome {
    Passed {
        scenario: CommanderScenarioId,
        step_index: u8,
        completion_bps: u16,
    },
    ScenarioCompleted {
        scenario: CommanderScenarioId,
        completion_bps: u16,
    },
    AlreadyCompleted {
        scenario: CommanderScenarioId,
        step_index: u8,
    },
    Incorrect {
        scenario: CommanderScenarioId,
        step_index: u8,
        hint: String,
    },
    InvalidStepIndex,
}

/// Stateful deterministic evaluator for the 4-scenario Commander priority tutorial deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderScenarioDeckState {
    pub active_seat: u8,
    pub completed_steps_mask: u16,
    pub mistake_count: u32,
}

impl CommanderScenarioDeckState {
    /// Creates a new scenario deck state anchored at `active_seat % 4`.
    #[must_use]
    pub const fn new(active_seat: u8) -> Self {
        Self {
            active_seat: active_seat % (COMMANDER_TUTORIAL_SEAT_COUNT as u8),
            completed_steps_mask: 0,
            mistake_count: 0,
        }
    }

    /// Number of completed steps (`0..=12`).
    #[must_use]
    pub const fn completed_step_count(&self) -> u32 {
        self.completed_steps_mask.count_ones()
    }

    /// Completion ratio in basis points (`0..=10_000`).
    #[must_use]
    pub const fn completion_ratio_bps(&self) -> u16 {
        compute_completion_ratio_bps(self.completed_step_count(), TOTAL_SCENARIO_STEPS as u32)
    }

    /// Returns `true` when all 3 steps of `scenario` are complete.
    #[must_use]
    pub const fn is_scenario_complete(&self, scenario: CommanderScenarioId) -> bool {
        let mask = scenario.scenario_mask();
        (self.completed_steps_mask & mask) == mask
    }

    /// Evaluates `action` against `(scenario, step_index)` deterministically.
    pub fn evaluate_step(
        &mut self,
        scenario: CommanderScenarioId,
        step_index: u8,
        action: ScenarioAction,
    ) -> StepEvalOutcome {
        let Some(bit) = scenario.step_bit(step_index) else {
            return StepEvalOutcome::InvalidStepIndex;
        };
        if (self.completed_steps_mask & bit) != 0 {
            return StepEvalOutcome::AlreadyCompleted {
                scenario,
                step_index,
            };
        }

        let correct = match (scenario, step_index, action) {
            (
                CommanderScenarioId::ApnapFourSeatOrdering,
                0,
                ScenarioAction::OrderApnapSeats { order },
            ) => validate_apnap_trigger_order(self.active_seat, order),
            (
                CommanderScenarioId::ApnapFourSeatOrdering,
                1,
                ScenarioAction::OrderApnapSeats { order },
            ) => validate_apnap_trigger_order(self.active_seat.wrapping_add(1), order),
            (CommanderScenarioId::ApnapFourSeatOrdering, 2, ScenarioAction::EnableHoldPriority) => {
                true
            }
            (
                CommanderScenarioId::SmartAutoPassAndInterruptHold,
                0,
                ScenarioAction::AutoPassEmptyStack,
            ) => true,
            (
                CommanderScenarioId::SmartAutoPassAndInterruptHold,
                1,
                ScenarioAction::EnableHoldPriority,
            ) => true,
            (
                CommanderScenarioId::SmartAutoPassAndInterruptHold,
                2,
                ScenarioAction::ResolveInterruptOnStack,
            ) => true,
            (
                CommanderScenarioId::CommanderTaxAndColorIdentity,
                0,
                ScenarioAction::VerifyCommanderTax {
                    prior_casts,
                    submitted_tax,
                },
            ) => submitted_tax == commander_tax_mana(prior_casts),
            (
                CommanderScenarioId::CommanderTaxAndColorIdentity,
                1,
                ScenarioAction::CheckColorIdentity {
                    commander_mask,
                    card_mask,
                    submitted_legal,
                },
            ) => {
                submitted_legal
                    && is_color_identity_legal(commander_mask, card_mask)
                    && (card_mask & COLOR_MASK_ALL) != 0
            }
            (
                CommanderScenarioId::CommanderTaxAndColorIdentity,
                2,
                ScenarioAction::CheckColorIdentity {
                    commander_mask,
                    card_mask,
                    submitted_legal,
                },
            ) => !submitted_legal && !is_color_identity_legal(commander_mask, card_mask),
            (
                CommanderScenarioId::Rule0PrivacyAndAnteSafety,
                0,
                ScenarioAction::ToggleDecklistClosed,
            ) => true,
            (
                CommanderScenarioId::Rule0PrivacyAndAnteSafety,
                1,
                ScenarioAction::BlockStarterDeckFromAnte,
            ) => true,
            (
                CommanderScenarioId::Rule0PrivacyAndAnteSafety,
                2,
                ScenarioAction::ConfirmLearnedDesignsPermanent,
            ) => true,
            _ => false,
        };

        if !correct {
            self.mistake_count = self.mistake_count.saturating_add(1);
            let hint =
                default_commander_scenario_deck()[scenario.index()].steps[step_index as usize].hint;
            return StepEvalOutcome::Incorrect {
                scenario,
                step_index,
                hint: hint.to_owned(),
            };
        }

        self.completed_steps_mask |= bit;
        let completion_bps = self.completion_ratio_bps();
        if self.is_scenario_complete(scenario) {
            StepEvalOutcome::ScenarioCompleted {
                scenario,
                completion_bps,
            }
        } else {
            StepEvalOutcome::Passed {
                scenario,
                step_index,
                completion_bps,
            }
        }
    }

    /// Computes a deterministic 64-bit FNV-1a digest of this deck state.
    #[must_use]
    pub fn digest_fnv1a(&self) -> u64 {
        let mut h = FNV1A_OFFSET_BASIS_64;
        h = fnv1a_64_update(h, &[self.active_seat]);
        h = fnv1a_64_update(h, &self.completed_steps_mask.to_le_bytes());
        h = fnv1a_64_update(h, &self.mistake_count.to_le_bytes());
        h
    }

    /// Lowercase 16-hex-character FNV-1a digest string.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        format!("{:016x}", self.digest_fnv1a())
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that APNAP seating order starts at `active_seat % 4`
    /// and strictly cycles through all four distinct seats `0..4`.
    #[kani::proof]
    fn verify_apnap_order_cycles_four_distinct_seats() {
        let active_seat: u8 = kani::any();
        let order = apnap_seating_order(active_seat);
        assert!(order[0] == active_seat % (COMMANDER_TUTORIAL_SEAT_COUNT as u8));
        assert!(has_four_distinct_seats(order));
    }

    /// Proves unconditionally that scenario completion ratio in basis points is
    /// strictly clamped to `0..=10_000` with exact zero/full boundary behavior.
    #[kani::proof]
    fn verify_completion_ratio_bps_clamped() {
        let completed_steps: u32 = kani::any();
        let total_steps: u32 = kani::any();
        let bps = compute_completion_ratio_bps(completed_steps, total_steps);
        assert!(bps <= MAX_COMPLETION_BPS);
        if total_steps == 0 {
            assert!(bps == 0);
        } else if completed_steps >= total_steps {
            assert!(bps == MAX_COMPLETION_BPS);
        }
    }
}
