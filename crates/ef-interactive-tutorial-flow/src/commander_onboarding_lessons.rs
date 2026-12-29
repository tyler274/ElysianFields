//! 4-module interactive Commander onboarding track covering:
//! 1. Smart auto-pass & stack-interrupt hold priority
//! 2. Mana Font & nested keyword popover inspection
//! 3. Ante/extraction starter-deck protection & permanent learned gem-design retention
//! 4. Rule-0 decklist privacy toggle & custom banlist compatibility
//!
//! Pure-Rust, deterministic, `serde`-serializable, `#![forbid(unsafe_code)]`, and `wasm32`-clean.

use serde::{Deserialize, Serialize};

/// Number of modules in the Commander onboarding track.
pub const ONBOARDING_MODULE_COUNT: usize = 4;

/// Number of interactive steps per module.
pub const STEPS_PER_ONBOARDING_MODULE: usize = 3;

/// Total interactive steps across all 4 onboarding modules (`12`).
pub const TOTAL_ONBOARDING_STEPS: usize = ONBOARDING_MODULE_COUNT * STEPS_PER_ONBOARDING_MODULE;

const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Local pure-const FNV-1a 64-bit hash (keeps zero new crate dependencies).
#[must_use]
pub const fn onboarding_fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    let mut i = 0usize;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(FNV1A_PRIME);
        i += 1;
    }
    hash
}

/// The 4 Commander onboarding lesson modules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnboardingModuleId {
    /// Lesson 1: Smart auto-pass and stack-interrupt hold priority.
    AutoPassAndStackInterrupt,
    /// Lesson 2: Mana Font symbols and nested keyword popover inspection.
    ManaFontAndKeywordPopovers,
    /// Lesson 3: Ante/extraction starter-deck protection and learned gem-design retention.
    AnteStarterAndGemRetention,
    /// Lesson 4: Rule-0 decklist privacy toggle and custom banlist compatibility.
    Rule0PrivacyAndBanlist,
}

impl OnboardingModuleId {
    /// Ordered slice of all 4 onboarding modules.
    pub const ALL: [Self; ONBOARDING_MODULE_COUNT] = [
        Self::AutoPassAndStackInterrupt,
        Self::ManaFontAndKeywordPopovers,
        Self::AnteStarterAndGemRetention,
        Self::Rule0PrivacyAndBanlist,
    ];

    /// Zero-based module index (`0..4`).
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::AutoPassAndStackInterrupt => 0,
            Self::ManaFontAndKeywordPopovers => 1,
            Self::AnteStarterAndGemRetention => 2,
            Self::Rule0PrivacyAndBanlist => 3,
        }
    }

    /// Single-bit module mask for skip tracking.
    #[must_use]
    pub const fn bit(self) -> u8 {
        1u8 << self.index()
    }

    /// Pure-ASCII title for HUD headers.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::AutoPassAndStackInterrupt => "Auto-Pass and Stack Interrupts",
            Self::ManaFontAndKeywordPopovers => "Mana Symbols and Keyword Popovers",
            Self::AnteStarterAndGemRetention => "Starter Protection and Gem Designs",
            Self::Rule0PrivacyAndBanlist => "Rule-0 Privacy and Custom Banlists",
        }
    }
}

/// Single interactive step inside an onboarding module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardingStepSpec {
    /// Global zero-based step bit index (`0..12`).
    pub global_index: usize,
    /// Owning module.
    pub module: OnboardingModuleId,
    /// Local zero-based step index inside the module (`0..3`).
    pub local_index: u8,
    /// Short pure-ASCII step label.
    pub title: &'static str,
    /// Guided action prompt shown to the player.
    pub prompt: &'static str,
    /// Expected semantic action identifier completing this step.
    pub expected_action_id: &'static str,
    /// Mistake-forgiving hint displayed on retry.
    pub retry_hint: &'static str,
}

/// Complete specification of one onboarding module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnboardingModuleSpec {
    /// Module identifier.
    pub id: OnboardingModuleId,
    /// Ordered steps (`3` per module).
    pub steps: Vec<OnboardingStepSpec>,
}

/// Returns the canonical 4-module, 12-step Commander onboarding curriculum.
#[must_use]
pub fn default_onboarding_modules() -> Vec<OnboardingModuleSpec> {
    vec![
        OnboardingModuleSpec {
            id: OnboardingModuleId::AutoPassAndStackInterrupt,
            steps: vec![
                OnboardingStepSpec {
                    global_index: 0,
                    module: OnboardingModuleId::AutoPassAndStackInterrupt,
                    local_index: 0,
                    title: "Enable Smart Auto-Pass",
                    prompt: "Switch priority policy to SmartAutoPassNoLegalMoves.",
                    expected_action_id: "select_smart_auto_pass",
                    retry_hint: "Pick the Smart Auto-Pass toggle beside the phase rail.",
                },
                OnboardingStepSpec {
                    global_index: 1,
                    module: OnboardingModuleId::AutoPassAndStackInterrupt,
                    local_index: 1,
                    title: "Hold on Stack Interrupt",
                    prompt: "Respond when an opponent pushes an instant onto the stack.",
                    expected_action_id: "hold_on_stack_interrupt",
                    retry_hint: "Watch for the gold interrupt banner and keep priority.",
                },
                OnboardingStepSpec {
                    global_index: 2,
                    module: OnboardingModuleId::AutoPassAndStackInterrupt,
                    local_index: 2,
                    title: "Toggle Full Control",
                    prompt: "Hold Full Control explicitly to retain priority after casting.",
                    expected_action_id: "toggle_full_control",
                    retry_hint: "Press and hold the ActionHub or select Full Control.",
                },
            ],
        },
        OnboardingModuleSpec {
            id: OnboardingModuleId::ManaFontAndKeywordPopovers,
            steps: vec![
                OnboardingStepSpec {
                    global_index: 3,
                    module: OnboardingModuleId::ManaFontAndKeywordPopovers,
                    local_index: 0,
                    title: "Inspect Mana Symbols",
                    prompt: "Hover a card mana cost to preview colorblind badges and pips.",
                    expected_action_id: "inspect_mana_cost",
                    retry_hint: "Hover or tap the top-right mana strip on the sample card.",
                },
                OnboardingStepSpec {
                    global_index: 4,
                    module: OnboardingModuleId::ManaFontAndKeywordPopovers,
                    local_index: 1,
                    title: "Open Keyword Popover",
                    prompt: "Tap a highlighted keyword chip to open its CR explainer card.",
                    expected_action_id: "open_keyword_popover",
                    retry_hint: "Tap the Ward or Trample keyword tag in the rules text box.",
                },
                OnboardingStepSpec {
                    global_index: 5,
                    module: OnboardingModuleId::ManaFontAndKeywordPopovers,
                    local_index: 2,
                    title: "Follow Nested Mechanic",
                    prompt: "Expand a linked nested keyword inside the explainer stack.",
                    expected_action_id: "open_nested_keyword",
                    retry_hint: "Select the linked mechanic chip inside the open popover.",
                },
            ],
        },
        OnboardingModuleSpec {
            id: OnboardingModuleId::AnteStarterAndGemRetention,
            steps: vec![
                OnboardingStepSpec {
                    global_index: 6,
                    module: OnboardingModuleId::AnteStarterAndGemRetention,
                    local_index: 0,
                    title: "Verify Starter Protection",
                    prompt: "Confirm starter decks remain unloseable during Ante setup.",
                    expected_action_id: "confirm_starter_lock",
                    retry_hint: "Check the Soulbound Starter Lock badge on your deck slot.",
                },
                OnboardingStepSpec {
                    global_index: 7,
                    module: OnboardingModuleId::AnteStarterAndGemRetention,
                    local_index: 1,
                    title: "Learn Permanent Design",
                    prompt: "Store a GemCAD or Intaglio blueprint into your permanent registry.",
                    expected_action_id: "save_gem_design",
                    retry_hint: "Click Save Design; blueprints are retained even on defeat.",
                },
                OnboardingStepSpec {
                    global_index: 8,
                    module: OnboardingModuleId::AnteStarterAndGemRetention,
                    local_index: 2,
                    title: "Check Raid Satchel",
                    prompt: "Review pending extraction materials vs safe banked stash.",
                    expected_action_id: "inspect_raid_satchel",
                    retry_hint: "Open the satchel preview to separate at-risk loot from bank.",
                },
            ],
        },
        OnboardingModuleSpec {
            id: OnboardingModuleId::Rule0PrivacyAndBanlist,
            steps: vec![
                OnboardingStepSpec {
                    global_index: 9,
                    module: OnboardingModuleId::Rule0PrivacyAndBanlist,
                    local_index: 0,
                    title: "Toggle Decklist Privacy",
                    prompt: "Preview HostValidationOnly vs RevealCommandersOnly lobby modes.",
                    expected_action_id: "toggle_decklist_privacy",
                    retry_hint: "Use the host privacy selector inside the Rule-0 lobby panel.",
                },
                OnboardingStepSpec {
                    global_index: 10,
                    module: OnboardingModuleId::Rule0PrivacyAndBanlist,
                    local_index: 1,
                    title: "Check Custom Banlist",
                    prompt: "Inspect a Rule-0 house ban and allowlist compatibility badge.",
                    expected_action_id: "inspect_banlist_badge",
                    retry_hint: "Click the legality badge to view active house bans.",
                },
                OnboardingStepSpec {
                    global_index: 11,
                    module: OnboardingModuleId::Rule0PrivacyAndBanlist,
                    local_index: 2,
                    title: "Confirm Ready Check",
                    prompt: "Confirm readiness once Rule-0 privacy and banlists are aligned.",
                    expected_action_id: "confirm_rule0_ready",
                    retry_hint: "Press Ready after reviewing the table agreement summary.",
                },
            ],
        },
    ]
}

/// Outcome returned when submitting an action to [`OnboardingTrackState::submit_action`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnboardingStepOutcome {
    /// Step completed cleanly and progress bit latched permanently.
    StepCompleted {
        /// Global completed step index.
        global_index: usize,
        /// Updated overall completion percentage in basis points (`0..=10_000`).
        progress_bps: u16,
    },
    /// Step had already been completed previously (idempotent).
    AlreadyCompleted {
        /// Global step index.
        global_index: usize,
    },
    /// Action did not match the step expectation; zero penalty, retry hint provided.
    RetryHint {
        /// Pure-ASCII coaching hint.
        hint: String,
    },
    /// Step index was outside `0..12`.
    InvalidStepIndex {
        /// Rejected step index.
        global_index: usize,
    },
}

/// Pure bitmask progress transition helper (shared with Kani harnesses).
#[must_use]
pub const fn latch_completed_step(completed_mask: u16, step_index: usize) -> u16 {
    if step_index < TOTAL_ONBOARDING_STEPS {
        completed_mask | (1u16 << step_index)
    } else {
        completed_mask
    }
}

/// Pure vault-safety transition verifying skipping tutorial never modifies starters or designs.
#[must_use]
pub const fn model_skip_tutorial_transition(
    starter_decks_intact: u32,
    learned_designs_retained: u32,
    skipped_modules_mask: u8,
    skip_module_bits: u8,
) -> (u32, u32, u8) {
    (
        starter_decks_intact,
        learned_designs_retained,
        (skipped_modules_mask | skip_module_bits) & 0x0F,
    )
}

/// Serializable state machine tracking Commander onboarding lesson completion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingTrackState {
    /// Monotonic 12-bit mask of completed steps (bits are never cleared).
    pub completed_step_mask: u16,
    /// 4-bit mask of modules explicitly skipped by the player.
    pub skipped_modules_mask: u8,
    /// Intact unloseable starter deck count (NEVER reduced by tutorial skips).
    pub starter_decks_intact: u32,
    /// Retained permanent gem design count (NEVER reduced by tutorial skips).
    pub learned_designs_retained: u32,
}

impl OnboardingTrackState {
    /// Creates a fresh onboarding tracker for a player holding `starter_decks_intact`
    /// starter decks and `learned_designs_retained` permanent gem designs.
    #[must_use]
    pub const fn new(starter_decks_intact: u32, learned_designs_retained: u32) -> Self {
        Self {
            completed_step_mask: 0,
            skipped_modules_mask: 0,
            starter_decks_intact,
            learned_designs_retained,
        }
    }

    /// Submits a player action for `global_index` with mistake-forgiving retry hints.
    pub fn submit_action(&mut self, global_index: usize, action_id: &str) -> OnboardingStepOutcome {
        let modules = default_onboarding_modules();
        let spec = modules
            .iter()
            .flat_map(|m| m.steps.iter())
            .find(|s| s.global_index == global_index);

        let Some(step) = spec else {
            return OnboardingStepOutcome::InvalidStepIndex { global_index };
        };

        let bit = 1u16 << global_index;
        if (self.completed_step_mask & bit) != 0 {
            return OnboardingStepOutcome::AlreadyCompleted { global_index };
        }

        if action_id.trim() == step.expected_action_id {
            self.completed_step_mask = latch_completed_step(self.completed_step_mask, global_index);
            OnboardingStepOutcome::StepCompleted {
                global_index,
                progress_bps: self.progress_bps(),
            }
        } else {
            OnboardingStepOutcome::RetryHint {
                hint: step.retry_hint.to_owned(),
            }
        }
    }

    /// Skips one module safely without stripping starter decks, designs, or earned progress.
    pub fn skip_module(&mut self, module: OnboardingModuleId) {
        let (starters, designs, mask) = model_skip_tutorial_transition(
            self.starter_decks_intact,
            self.learned_designs_retained,
            self.skipped_modules_mask,
            module.bit(),
        );
        self.starter_decks_intact = starters;
        self.learned_designs_retained = designs;
        self.skipped_modules_mask = mask;
    }

    /// Skips the entire onboarding track safely while leaving starters and designs intact.
    pub fn skip_entire_tutorial(&mut self) {
        let (starters, designs, mask) = model_skip_tutorial_transition(
            self.starter_decks_intact,
            self.learned_designs_retained,
            self.skipped_modules_mask,
            0x0F,
        );
        self.starter_decks_intact = starters;
        self.learned_designs_retained = designs;
        self.skipped_modules_mask = mask;
    }

    /// Number of completed steps (`0..=12`).
    #[must_use]
    pub const fn completed_count(&self) -> usize {
        self.completed_step_mask.count_ones() as usize
    }

    /// Overall step completion ratio in basis points (`0..=10_000`).
    #[must_use]
    pub const fn progress_bps(&self) -> u16 {
        let done = self.completed_count() as u32;
        ((done * 10_000) / (TOTAL_ONBOARDING_STEPS as u32)) as u16
    }

    /// Returns `true` when every module is either fully completed or explicitly skipped.
    #[must_use]
    pub fn is_track_finished(&self) -> bool {
        OnboardingModuleId::ALL.iter().all(|&module| {
            let skipped = (self.skipped_modules_mask & module.bit()) != 0;
            let start = module.index() * STEPS_PER_ONBOARDING_MODULE;
            let mod_mask = 0b111u16 << start;
            let completed = (self.completed_step_mask & mod_mask) == mod_mask;
            skipped || completed
        })
    }

    /// Computes a deterministic 16-hex-char FNV-1a 64-bit digest of this onboarding state.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        let encoded = serde_json::to_vec(self).unwrap_or_default();
        format!("{:016x}", onboarding_fnv1a_64(&encoded))
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves that onboarding step progress bitmask and count are strictly monotonically
    /// non-decreasing across arbitrary step submissions.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_lesson_progress_monotonic() {
        let completed_mask: u16 = kani::any();
        let step_index_raw: u8 = kani::any();

        let next = latch_completed_step(completed_mask, usize::from(step_index_raw));
        assert!((next & completed_mask) == completed_mask);
        assert!(next.count_ones() >= completed_mask.count_ones());
    }

    /// Proves that skipping any subset of modules (or the entire tutorial) NEVER strips
    /// starter decks or permanently learned gem designs.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_skipping_tutorial_never_strips_starters() {
        let starters: u32 = kani::any();
        let designs: u32 = kani::any();
        let skipped_mask: u8 = kani::any();
        let skip_bits: u8 = kani::any();

        let (starters_after, designs_after, next_mask) =
            model_skip_tutorial_transition(starters, designs, skipped_mask, skip_bits);

        assert!(starters_after == starters);
        assert!(designs_after == designs);
        assert!(next_mask <= 0x0F);
    }
}
