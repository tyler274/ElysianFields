//! MTG Arena phase-rail stop toggles across all 10 interactive steps, smart auto-pass
//! fast-forward timeline planning, and P5/Metaphor/ZZZ kinetic slash/wipe transition
//! parameters honoring `reduced_motion` and `0 ms` instant-skip accessibility toggles.
//!
//! Pure-integer, deterministic, `serde`-serializable, `#![forbid(unsafe_code)]`, and `wasm32`-clean.

use serde::{Deserialize, Serialize};

use crate::digest::json_digest;
use crate::phase_rail::PhaseRailStep;

/// The 10 interactive MTG Arena phase-rail stop steps (including `EndCombat`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArenaStopStep {
    Upkeep,
    Draw,
    Main1,
    BeginCombat,
    DeclareAttackers,
    DeclareBlockers,
    CombatDamage,
    EndCombat,
    Main2,
    EndStep,
}

impl ArenaStopStep {
    /// Ordered slice of all 10 interactive phase-rail steps.
    pub const ALL: [Self; 10] = [
        Self::Upkeep,
        Self::Draw,
        Self::Main1,
        Self::BeginCombat,
        Self::DeclareAttackers,
        Self::DeclareBlockers,
        Self::CombatDamage,
        Self::EndCombat,
        Self::Main2,
        Self::EndStep,
    ];

    /// Zero-based position (`0..=9`).
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Upkeep => 0,
            Self::Draw => 1,
            Self::Main1 => 2,
            Self::BeginCombat => 3,
            Self::DeclareAttackers => 4,
            Self::DeclareBlockers => 5,
            Self::CombatDamage => 6,
            Self::EndCombat => 7,
            Self::Main2 => 8,
            Self::EndStep => 9,
        }
    }

    /// Single-bit mask identifying this step inside a [`PhaseStopMask`].
    #[must_use]
    pub const fn bit(self) -> u16 {
        1u16 << self.index()
    }

    /// Pure-ASCII short HUD badge.
    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Upkeep => "UPK",
            Self::Draw => "DRW",
            Self::Main1 => "M1",
            Self::BeginCombat => "BC",
            Self::DeclareAttackers => "DA",
            Self::DeclareBlockers => "DB",
            Self::CombatDamage => "CD",
            Self::EndCombat => "EC",
            Self::Main2 => "M2",
            Self::EndStep => "END",
        }
    }

    /// Bridges this step to the existing 11-step [`PhaseRailStep`] (`EndCombat` maps to `None`).
    #[must_use]
    pub const fn to_phase_rail_step(self) -> Option<PhaseRailStep> {
        match self {
            Self::Upkeep => Some(PhaseRailStep::Upkeep),
            Self::Draw => Some(PhaseRailStep::Draw),
            Self::Main1 => Some(PhaseRailStep::Main1),
            Self::BeginCombat => Some(PhaseRailStep::BeginCombat),
            Self::DeclareAttackers => Some(PhaseRailStep::DeclareAttackers),
            Self::DeclareBlockers => Some(PhaseRailStep::DeclareBlockers),
            Self::CombatDamage => Some(PhaseRailStep::CombatDamage),
            Self::EndCombat => None,
            Self::Main2 => Some(PhaseRailStep::Main2),
            Self::EndStep => Some(PhaseRailStep::EndStep),
        }
    }
}

/// Compact 10-bit mask storing stop pins or per-step flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
pub struct PhaseStopMask(u16);

impl PhaseStopMask {
    /// Empty mask with zero pins enabled.
    pub const EMPTY: Self = Self(0);

    /// Bitmask covering all 10 interactive steps.
    pub const ALL_MASK: u16 = (1u16 << 10) - 1;

    /// Constructs a mask from raw bits, masking off unused upper bits.
    #[must_use]
    pub const fn from_bits(bits: u16) -> Self {
        Self(bits & Self::ALL_MASK)
    }

    /// Constructs a mask containing the specified steps.
    #[must_use]
    pub fn from_steps(steps: &[ArenaStopStep]) -> Self {
        let mut bits = 0u16;
        for &step in steps {
            bits |= step.bit();
        }
        Self(bits)
    }

    /// Returns the raw 10-bit representation.
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// Returns `true` when `step` is set inside this mask.
    #[must_use]
    pub const fn contains(self, step: ArenaStopStep) -> bool {
        (self.0 & step.bit()) != 0
    }

    /// Sets or clears `step` in place.
    pub const fn set(&mut self, step: ArenaStopStep, enabled: bool) {
        if enabled {
            self.0 |= step.bit();
        } else {
            self.0 &= !step.bit();
        }
    }

    /// Toggles `step` and returns the new enabled value.
    pub const fn toggle(&mut self, step: ArenaStopStep) -> bool {
        self.0 ^= step.bit();
        self.contains(step)
    }

    /// Returns the union of two stop masks.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self((self.0 | other.0) & Self::ALL_MASK)
    }

    /// Number of enabled step pins.
    #[must_use]
    pub const fn count(self) -> usize {
        self.0.count_ones() as usize
    }
}

/// Separate own-turn and opponent-turn stop-pin sets (matching MTG Arena phase-rail semantics).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ArenaPhaseStopSet {
    /// Manual stops active during the player's own turn.
    pub own_turn: PhaseStopMask,
    /// Manual stops active during opponents' turns.
    pub opponent_turn: PhaseStopMask,
}

impl ArenaPhaseStopSet {
    /// Arena-style default stops: own main phases and combat steps, opponent end step.
    #[must_use]
    pub fn arena_default() -> Self {
        Self {
            own_turn: PhaseStopMask::from_steps(&[
                ArenaStopStep::Main1,
                ArenaStopStep::DeclareAttackers,
                ArenaStopStep::DeclareBlockers,
                ArenaStopStep::Main2,
            ]),
            opponent_turn: PhaseStopMask::from_steps(&[ArenaStopStep::EndStep]),
        }
    }

    /// Returns the stop mask active for `is_own_turn`.
    #[must_use]
    pub const fn active_mask(self, is_own_turn: bool) -> PhaseStopMask {
        if is_own_turn {
            self.own_turn
        } else {
            self.opponent_turn
        }
    }
}

/// Reason why smart auto-pass fast-forward halted on a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepStopCause {
    /// Player explicitly pinned a manual stop on this step.
    ManualStopPin,
    /// Seat has at least one legal play during this step.
    HasLegalActions,
    /// A new stack item interrupted fast-forward on this step.
    StackInterrupt,
    /// Hold Full Control forced an explicit pause on every step.
    HoldFullControl,
}

/// Per-step smart auto-pass fast-forward evaluation outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepResolution {
    /// Step has zero legal plays, zero stops, zero interrupts, and no full control: skip rapidly.
    FastForwardSkip,
    /// Fast-forward halts on this step and grants interactive priority.
    HaltForPriority { cause: StepStopCause },
}

/// Per-step bitmask context consumed by [`evaluate_step_stop`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StepEvaluationContext {
    /// Manual phase-rail stop mask for the active turn side.
    pub stop_mask: PhaseStopMask,
    /// Bitmask of steps where the seat has at least one legal non-pass action.
    pub legal_action_mask: PhaseStopMask,
    /// Bitmask of steps where a stack interrupt occurred.
    pub stack_interrupt_mask: PhaseStopMask,
    /// When `true`, pauses on every step regardless of stop pins or legal actions.
    pub hold_full_control: bool,
}

/// Evaluates whether smart auto-pass fast-forwards past `step` or halts for priority.
///
/// Single source of truth shared between [`plan_fast_forward_timeline`] and Kani harnesses.
#[must_use]
pub const fn evaluate_step_stop(step: ArenaStopStep, ctx: StepEvaluationContext) -> StepResolution {
    if ctx.hold_full_control {
        return StepResolution::HaltForPriority {
            cause: StepStopCause::HoldFullControl,
        };
    }
    if ctx.stack_interrupt_mask.contains(step) {
        return StepResolution::HaltForPriority {
            cause: StepStopCause::StackInterrupt,
        };
    }
    if ctx.stop_mask.contains(step) {
        return StepResolution::HaltForPriority {
            cause: StepStopCause::ManualStopPin,
        };
    }
    if ctx.legal_action_mask.contains(step) {
        return StepResolution::HaltForPriority {
            cause: StepStopCause::HasLegalActions,
        };
    }
    StepResolution::FastForwardSkip
}

/// Stylized kinetic UI transition motif inspired by P5, Metaphor, and ZZZ turn wipes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KineticTransitionStyle {
    /// Sharp diagonal crimson/cobalt blade slash sweep.
    #[default]
    PersonaSlashDiagonal,
    /// Bold geometric parchment wipe with crisp ink border.
    MetaphorParchmentWipe,
    /// Snappy high-contrast comic panel slam.
    ZzzComicSnap,
}

/// Accessibility preferences gating kinetic transition motion and duration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TransitionMotionPrefs {
    /// Accessibility flag eliminating camera/banner displacement and flash peaks.
    pub reduced_motion: bool,
    /// Explicit instant-skip flag forcing `0 ms` transitions.
    pub skip_transitions_0ms: bool,
}

impl TransitionMotionPrefs {
    /// Returns `true` when transitions must collapse instantaneously to zero motion.
    #[must_use]
    pub const fn is_instant(self) -> bool {
        self.reduced_motion || self.skip_transitions_0ms
    }
}

/// Pure-integer kinetic slash/wipe animation descriptor for one phase transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KineticTransitionSpec {
    /// Selected visual transition style.
    pub style: KineticTransitionStyle,
    /// Target step receiving focus.
    pub target_step: ArenaStopStep,
    /// Duration in milliseconds (`0` under `reduced_motion` or `0 ms` skip).
    pub duration_ms: u32,
    /// Diagonal slash angle in centidegrees (`0` under `reduced_motion` or `0 ms` skip).
    pub slash_angle_cdeg: i32,
    /// Horizontal/diagonal panel displacement in basis points (`0` when instant).
    pub displacement_bps: i32,
    /// Wipe overlay peak opacity in basis points (`0` when instant).
    pub wipe_opacity_bps: u16,
    /// Flash peak intensity in basis points (`0` when instant).
    pub flash_peak_bps: u16,
    /// `true` when transition collapses to zero duration and zero motion.
    pub instant_skip: bool,
}

/// Computes pure-integer kinetic slash/wipe parameters honoring accessibility overrides.
#[must_use]
pub const fn compute_kinetic_transition(
    style: KineticTransitionStyle,
    target_step: ArenaStopStep,
    prefs: TransitionMotionPrefs,
) -> KineticTransitionSpec {
    if prefs.is_instant() {
        return KineticTransitionSpec {
            style,
            target_step,
            duration_ms: 0,
            slash_angle_cdeg: 0,
            displacement_bps: 0,
            wipe_opacity_bps: 0,
            flash_peak_bps: 0,
            instant_skip: true,
        };
    }

    let is_combat = matches!(
        target_step,
        ArenaStopStep::BeginCombat
            | ArenaStopStep::DeclareAttackers
            | ArenaStopStep::DeclareBlockers
            | ArenaStopStep::CombatDamage
            | ArenaStopStep::EndCombat
    );

    let (base_ms, angle_cdeg, disp_bps, wipe_bps, flash_bps) = match style {
        KineticTransitionStyle::PersonaSlashDiagonal => (180, 2_800, 2_400, 7_500, 3_000),
        KineticTransitionStyle::MetaphorParchmentWipe => (260, 1_500, 1_600, 8_200, 1_800),
        KineticTransitionStyle::ZzzComicSnap => (140, 3_200, 2_800, 7_000, 3_200),
    };

    let duration_ms = if is_combat { base_ms + 30 } else { base_ms };
    KineticTransitionSpec {
        style,
        target_step,
        duration_ms,
        slash_angle_cdeg: angle_cdeg,
        displacement_bps: disp_bps,
        wipe_opacity_bps: wipe_bps,
        flash_peak_bps: flash_bps,
        instant_skip: false,
    }
}

/// Deterministic auto-pass fast-forward timeline produced by [`plan_fast_forward_timeline`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FastForwardTimeline {
    /// Step where timeline scanning began.
    pub start_step: ArenaStopStep,
    /// Steps skipped rapidly by smart auto-pass.
    pub skipped_steps: Vec<ArenaStopStep>,
    /// Step where fast-forward halted for interactive priority, if any.
    pub halted_at: Option<ArenaStopStep>,
    /// Cause of the halt, if `halted_at` is `Some`.
    pub halt_cause: Option<StepStopCause>,
    /// Kinetic transition specs generated for the halted step (or turn completion).
    pub transitions: Vec<KineticTransitionSpec>,
    /// Total animation time (ms) across all emitted transitions.
    pub total_transition_ms: u32,
    /// Deterministic lowercase 16-hex-char FNV-1a 64-bit digest.
    pub digest_hex: String,
}

/// Plans a deterministic fast-forward timeline from `start_step` through `EndStep`.
#[must_use]
pub fn plan_fast_forward_timeline(
    start_step: ArenaStopStep,
    ctx: StepEvaluationContext,
    style: KineticTransitionStyle,
    prefs: TransitionMotionPrefs,
) -> FastForwardTimeline {
    let mut skipped_steps = Vec::new();
    let mut halted_at = None;
    let mut halt_cause = None;
    let mut transitions = Vec::new();
    let mut total_transition_ms = 0u32;

    for &step in &ArenaStopStep::ALL[start_step.index()..] {
        match evaluate_step_stop(step, ctx) {
            StepResolution::FastForwardSkip => {
                skipped_steps.push(step);
            }
            StepResolution::HaltForPriority { cause } => {
                let spec = compute_kinetic_transition(style, step, prefs);
                total_transition_ms = total_transition_ms.saturating_add(spec.duration_ms);
                transitions.push(spec);
                halted_at = Some(step);
                halt_cause = Some(cause);
                break;
            }
        }
    }

    let mut timeline = FastForwardTimeline {
        start_step,
        skipped_steps,
        halted_at,
        halt_cause,
        transitions,
        total_transition_ms,
        digest_hex: String::new(),
    };
    timeline.digest_hex = json_digest(&timeline);
    timeline
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    fn decode_step(tag: u8) -> ArenaStopStep {
        ArenaStopStep::ALL[usize::from(tag % 10)]
    }

    fn decode_style(tag: u8) -> KineticTransitionStyle {
        match tag % 3 {
            0 => KineticTransitionStyle::PersonaSlashDiagonal,
            1 => KineticTransitionStyle::MetaphorParchmentWipe,
            _ => KineticTransitionStyle::ZzzComicSnap,
        }
    }

    /// Proves that any enabled manual stop pin ALWAYS halts auto-pass fast-forward
    /// (never emits `FastForwardSkip`).
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_stop_mask_always_halts_auto_pass() {
        let step_tag: u8 = kani::any();
        let stop_bits: u16 = kani::any();
        let legal_bits: u16 = kani::any();
        let interrupt_bits: u16 = kani::any();
        let hold_full_control: bool = kani::any();

        let step = decode_step(step_tag);
        let ctx = StepEvaluationContext {
            stop_mask: PhaseStopMask::from_bits(stop_bits),
            legal_action_mask: PhaseStopMask::from_bits(legal_bits),
            stack_interrupt_mask: PhaseStopMask::from_bits(interrupt_bits),
            hold_full_control,
        };

        let resolution = evaluate_step_stop(step, ctx);
        if ctx.stop_mask.contains(step)
            || ctx.legal_action_mask.contains(step)
            || ctx.stack_interrupt_mask.contains(step)
            || hold_full_control
        {
            assert!(matches!(resolution, StepResolution::HaltForPriority { .. }));
        } else {
            assert!(matches!(resolution, StepResolution::FastForwardSkip));
        }
    }

    /// Proves that `reduced_motion` or `skip_transitions_0ms` ALWAYS yields zero displacement,
    /// zero duration, zero slash angle, zero flash peak, and `instant_skip == true`.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_reduced_motion_always_zero_displacement_and_0ms() {
        let style_tag: u8 = kani::any();
        let step_tag: u8 = kani::any();
        let reduced_motion: bool = kani::any();
        let skip_transitions_0ms: bool = kani::any();

        let spec = compute_kinetic_transition(
            decode_style(style_tag),
            decode_step(step_tag),
            TransitionMotionPrefs {
                reduced_motion,
                skip_transitions_0ms,
            },
        );

        if reduced_motion || skip_transitions_0ms {
            assert!(spec.duration_ms == 0);
            assert!(spec.displacement_bps == 0);
            assert!(spec.slash_angle_cdeg == 0);
            assert!(spec.wipe_opacity_bps == 0);
            assert!(spec.flash_peak_bps == 0);
            assert!(spec.instant_skip);
        } else {
            assert!(!spec.instant_skip);
            assert!(spec.duration_ms > 0);
        }
    }
}
