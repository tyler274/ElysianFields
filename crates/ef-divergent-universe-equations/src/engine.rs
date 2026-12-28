//! Headless Divergent Universe run-deck state machine and deterministic replay engine.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ascension::{AscensionLevel, AscensionModifiers};
use crate::curios::{
    Curio, CurioAggregate, CurioBreakPenalty, CurioId, CurioUseOutcome, aggregate_curio_modifiers,
    starter_curio_catalog, trigger_curio_use,
};
use crate::equations::{
    Blessing, BlessingEnhancement, BlessingId, DivergentEquation, EquationId, EvaluatedEquation,
    compute_path_counts, evaluate_all_equations, evaluate_path_resonances,
    starter_blessing_catalog,
};
use crate::error::DivergentError;
use crate::occurrences::{
    ChoiceCost, OccurrenceEvent, OccurrenceId, OccurrenceOutcome, select_weighted_outcome,
};
use crate::paths::{PathId, PathResonanceStatus, SpoilerTier};
use crate::rng::SplitMixExt;
use crate::rng::{ReplayDigest, SplitMix64};

/// Default base squad max HP before curio adjustments.
pub const DEFAULT_BASE_MAX_HP: i32 = 100;
/// Default starting cosmic fragment reserve before Ascension adjustments.
pub const DEFAULT_STARTING_FRAGMENTS: u32 = 120;
const MAX_OUTCOME_DEPTH: usize = 32;

/// Lifecycle state of a Divergent Universe expedition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunStatus {
    /// Run is active and accepting commands.
    Active,
    /// Run concluded successfully.
    Victory,
    /// Run ended in defeat.
    Defeat,
}

/// Combined numerical modifier snapshot derived from Ascension, Curios,
/// Equations, and Path resonances.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectiveRunModifiers {
    /// Ascension modifiers for the run's difficulty tier.
    pub ascension: AscensionModifiers,
    /// Aggregated curio modifiers across intact relics.
    pub curios: CurioAggregate,
    /// Total damage bonus from active/expanded equations, in basis points.
    pub equation_bonus_bps: u32,
    /// Total damage bonus from awakened/formed/overdrive path resonances, in basis points.
    pub resonance_bonus_bps: u32,
    /// Net player damage modifier in basis points (`10_000` = `100%`).
    pub net_player_damage_bps: i32,
    /// Net enemy HP multiplier in basis points (`10_000` = `100%`).
    pub net_enemy_hp_bps: u32,
}

/// Ordered event recorded for auditability and deterministic replay verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunEvent {
    /// Run initialized with seed, Ascension level, and spoiler horizon.
    RunStarted {
        /// Seed initializing the SplitMix64 RNG and replay digest.
        seed: u64,
        /// Configured Ascension tier (`A0`-`A20`).
        ascension: u8,
        /// Configured spoiler tier.
        spoiler_tier: SpoilerTier,
    },
    /// Blessing added to the run deck.
    BlessingAcquired {
        /// Acquired blessing identifier.
        id: BlessingId,
        /// Path strengthened by the blessing.
        path: PathId,
    },
    /// Blessing upgraded from base (`1`) to enhanced (`2`).
    BlessingEnhanced {
        /// Enhanced blessing identifier.
        id: BlessingId,
    },
    /// Blessing removed from the run deck.
    BlessingRemoved {
        /// Removed blessing identifier.
        id: BlessingId,
    },
    /// Equation added to the run tracker.
    EquationAcquired {
        /// Equation identifier.
        id: EquationId,
    },
    /// Curio relic added to the run inventory.
    CurioAcquired {
        /// Curio identifier.
        id: CurioId,
        /// Whether this curio is negative.
        negative: bool,
    },
    /// Curio activated, possibly shattering if fragile.
    CurioTriggered {
        /// Curio identifier.
        id: CurioId,
        /// Outcome of the activation.
        outcome: CurioUseOutcome,
    },
    /// Branching occurrence choice resolved.
    OccurrenceResolved {
        /// Occurrence identifier.
        occurrence_id: OccurrenceId,
        /// Selected zero-based choice index.
        choice_index: usize,
        /// Selected weighted outcome table entry index.
        selected_outcome_index: Option<usize>,
    },
    /// Run advanced to the next floor.
    FloorAdvanced {
        /// New current floor number.
        floor: u32,
    },
    /// Run reached a terminal status.
    RunEnded {
        /// Final run outcome.
        status: RunStatus,
    },
}

/// Serializable snapshot of a run's complete state and derived evaluations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunSnapshot {
    /// Original run seed.
    pub seed: u64,
    /// Ascension tier (`A0`-`A20`).
    pub ascension: AscensionLevel,
    /// Spoiler horizon governing displayed path names and occurrences.
    pub spoiler_tier: SpoilerTier,
    /// Current floor number.
    pub floor: u32,
    /// Current squad HP.
    pub hp: i32,
    /// Effective squad max HP after intact curio deltas.
    pub max_hp: i32,
    /// Current cosmic fragments balance.
    pub fragments: u32,
    /// Current run lifecycle status.
    pub status: RunStatus,
    /// Active chained occurrence awaiting a choice, if any.
    pub pending_occurrence: Option<OccurrenceId>,
    /// Weighted path counts across all held blessings and intact weighted curios.
    pub path_counts: BTreeMap<PathId, u32>,
    /// Resonance status for all twelve paths.
    pub resonances: Vec<PathResonanceStatus>,
    /// Evaluation result for every tracked equation.
    pub equations: Vec<EvaluatedEquation>,
    /// Combined numerical modifiers.
    pub modifiers: EffectiveRunModifiers,
    /// Number of events emitted into the replay log.
    pub event_count: usize,
    /// Deterministic replay digest folding the full run history.
    pub replay_digest: ReplayDigest,
}

/// Complete deterministic command for replaying a run from scratch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplayCommand {
    /// Acquire a blessing into the run deck.
    AcquireBlessing(Blessing),
    /// Enhance an existing blessing.
    EnhanceBlessing(BlessingId),
    /// Remove an existing blessing.
    RemoveBlessing(BlessingId),
    /// Acquire a curio relic into the inventory.
    AcquireCurio(Curio),
    /// Trigger an existing curio activation (checking fragile breakage).
    TriggerCurio(CurioId),
    /// Resolve a choice on an occurrence from the supplied catalog.
    ResolveOccurrence {
        /// Occurrence identifier.
        occurrence_id: OccurrenceId,
        /// Zero-based branch choice index.
        choice_index: usize,
    },
    /// Advance to the next floor.
    AdvanceFloor,
    /// End the run with a terminal status.
    CompleteRun(RunStatus),
}

/// Headless, deterministic Divergent Universe run state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DivergentRunState {
    /// Original run seed.
    pub seed: u64,
    /// Embedded SplitMix64 RNG advanced only by deterministic run actions.
    pub rng: SplitMix64,
    /// Validated Ascension level (`A0`-`A20`).
    pub ascension: AscensionLevel,
    /// Spoiler horizon controlling displayed labels and allowed occurrences.
    pub spoiler_tier: SpoilerTier,
    /// Current floor index starting at `1`.
    pub floor: u32,
    /// Current squad HP.
    pub hp: i32,
    /// Base squad max HP prior to curio modifiers.
    pub base_max_hp: i32,
    /// Current cosmic fragment balance.
    pub fragments: u32,
    /// Run lifecycle state.
    pub status: RunStatus,
    /// Acquired blessings in acquisition order.
    pub blessings: Vec<Blessing>,
    /// Tracked expandable equations.
    pub equations: Vec<DivergentEquation>,
    /// Carried curios (intact and broken).
    pub curios: Vec<Curio>,
    /// Occurrence chained directly after a prior choice, if any.
    pub pending_occurrence: Option<OccurrenceId>,
    /// Chronological event log.
    pub event_log: Vec<RunEvent>,
    /// Running SplitMix64 replay digest.
    digest: ReplayDigest,
}

impl DivergentRunState {
    /// Starts a new Divergent Universe run with Ascension scaling applied.
    ///
    /// At `A10`, `A15`, and `A20`, negative starter curios are automatically
    /// attached according to [`AscensionModifiers::forced_negative_curios`].
    #[must_use]
    pub fn new(
        seed: u64,
        ascension: AscensionLevel,
        spoiler_tier: SpoilerTier,
        equations: Vec<DivergentEquation>,
    ) -> Self {
        let mods = ascension.modifiers();
        let start_fragments_i32 = i32::try_from(DEFAULT_STARTING_FRAGMENTS)
            .unwrap_or(i32::MAX)
            .saturating_add(mods.starting_fragments_delta);
        let fragments = u32::try_from(start_fragments_i32.max(0)).unwrap_or(0);

        let mut state = Self {
            seed,
            rng: SplitMix64::new(seed),
            ascension,
            spoiler_tier,
            floor: 1,
            hp: DEFAULT_BASE_MAX_HP,
            base_max_hp: DEFAULT_BASE_MAX_HP,
            fragments,
            status: RunStatus::Active,
            blessings: Vec::new(),
            equations,
            curios: Vec::new(),
            pending_occurrence: None,
            event_log: Vec::new(),
            digest: ReplayDigest::new(seed),
        };

        state.digest.feed_u32(u32::from(ascension.level()));
        state.digest.feed_u32(spoiler_tier as u32);
        state.digest.feed_u32(state.fragments);
        state.record_event(RunEvent::RunStarted {
            seed,
            ascension: ascension.level(),
            spoiler_tier,
        });

        let forced_count = usize::try_from(mods.forced_negative_curios).unwrap_or(0);
        if forced_count > 0 {
            let negatives: Vec<Curio> = starter_curio_catalog()
                .into_iter()
                .filter(Curio::is_negative)
                .take(forced_count)
                .collect();
            for neg in negatives {
                let id = neg.id.clone();
                state.curios.push(neg);
                state.record_event(RunEvent::CurioAcquired { id, negative: true });
            }
        }

        state.clamp_hp_to_max();
        state
    }

    /// Computes effective squad max HP after applying intact curio deltas (floored at `1`).
    #[must_use]
    pub fn effective_max_hp(&self) -> i32 {
        let agg = aggregate_curio_modifiers(&self.curios);
        self.base_max_hp.saturating_add(agg.max_hp_delta).max(1)
    }

    /// Computes weighted path counts across held blessings and intact weighted curios.
    #[must_use]
    pub fn path_counts(&self) -> BTreeMap<PathId, u32> {
        let agg = aggregate_curio_modifiers(&self.curios);
        compute_path_counts(&self.blessings, &agg.path_count_bonuses)
    }

    /// Evaluates every tracked equation against live weighted path counts.
    #[must_use]
    pub fn equation_evaluations(&self) -> Vec<EvaluatedEquation> {
        let counts = self.path_counts();
        evaluate_all_equations(&self.equations, &counts)
    }

    /// Evaluates all twelve Path resonance stages under the run's spoiler tier.
    #[must_use]
    pub fn path_resonances(&self) -> Vec<PathResonanceStatus> {
        let counts = self.path_counts();
        evaluate_path_resonances(&counts, self.spoiler_tier)
    }

    /// Computes combined numerical modifiers from Ascension, Curios, Equations, and Resonances.
    #[must_use]
    pub fn effective_modifiers(&self) -> EffectiveRunModifiers {
        let ascension = self.ascension.modifiers();
        let curios = aggregate_curio_modifiers(&self.curios);
        let counts = compute_path_counts(&self.blessings, &curios.path_count_bonuses);
        let equations = evaluate_all_equations(&self.equations, &counts);
        let resonances = evaluate_path_resonances(&counts, self.spoiler_tier);

        let equation_bonus_bps: u32 = equations
            .iter()
            .map(|eq| eq.activation.bonus_bps())
            .fold(0u32, u32::saturating_add);
        let resonance_bonus_bps: u32 = resonances
            .iter()
            .map(|res| res.bonus_bps)
            .fold(0u32, u32::saturating_add);

        let net_player_damage_bps = 10_000i32
            .saturating_add(curios.damage_bonus_bps)
            .saturating_add(i32::try_from(equation_bonus_bps).unwrap_or(i32::MAX / 4))
            .saturating_add(i32::try_from(resonance_bonus_bps).unwrap_or(i32::MAX / 4))
            .max(1_000);

        let net_enemy_hp_bps = ascension
            .enemy_hp_bps
            .saturating_add(curios.enemy_hp_bonus_bps);

        EffectiveRunModifiers {
            ascension,
            curios,
            equation_bonus_bps,
            resonance_bonus_bps,
            net_player_damage_bps,
            net_enemy_hp_bps,
        }
    }

    /// Returns the deterministic SplitMix64 replay digest over the run so far.
    #[must_use]
    pub fn replay_digest(&self) -> ReplayDigest {
        let mut final_digest = self.digest;
        final_digest.feed_u64(self.rng.state());
        final_digest.feed_u32(self.floor);
        final_digest.feed_i32(self.hp);
        final_digest.feed_u32(self.fragments);
        final_digest.feed_u32(self.blessings.len() as u32);
        final_digest.feed_u32(self.curios.len() as u32);
        final_digest.feed_u32(self.status_code());
        final_digest
    }

    /// Adds a blessing to the run deck after checking active state, spoiler guard, and uniqueness.
    pub fn acquire_blessing(&mut self, blessing: Blessing) -> Result<(), DivergentError> {
        self.ensure_active()?;
        if !blessing.path.is_safe_for(self.spoiler_tier) {
            return Err(DivergentError::PathSpoilerBlocked {
                path: blessing.path,
                max_tier: self.spoiler_tier,
            });
        }
        if self
            .blessings
            .iter()
            .any(|existing| existing.id == blessing.id)
        {
            return Err(DivergentError::DuplicateBlessing(blessing.id));
        }

        let id = blessing.id.clone();
        let path = blessing.path;
        self.blessings.push(blessing);
        self.record_event(RunEvent::BlessingAcquired { id, path });
        Ok(())
    }

    /// Upgrades a held blessing from [`BlessingEnhancement::Base`] to [`BlessingEnhancement::Enhanced`].
    pub fn enhance_blessing(&mut self, id: &BlessingId) -> Result<(), DivergentError> {
        self.ensure_active()?;
        let blessing = self
            .blessings
            .iter_mut()
            .find(|existing| &existing.id == id)
            .ok_or_else(|| DivergentError::UnknownBlessing(id.clone()))?;
        blessing.enhancement = BlessingEnhancement::Enhanced;
        self.record_event(RunEvent::BlessingEnhanced { id: id.clone() });
        Ok(())
    }

    /// Removes a held blessing, which may downgrade or deactivate dependent equations.
    pub fn remove_blessing(&mut self, id: &BlessingId) -> Result<Blessing, DivergentError> {
        self.ensure_active()?;
        let index = self
            .blessings
            .iter()
            .position(|existing| &existing.id == id)
            .ok_or_else(|| DivergentError::UnknownBlessing(id.clone()))?;
        let removed = self.blessings.remove(index);
        self.record_event(RunEvent::BlessingRemoved {
            id: removed.id.clone(),
        });
        Ok(removed)
    }

    /// Tracks an additional equation in the run after verifying uniqueness and spoiler safety.
    pub fn acquire_equation(&mut self, equation: DivergentEquation) -> Result<(), DivergentError> {
        self.ensure_active()?;
        if !equation.primary_path.is_safe_for(self.spoiler_tier) {
            return Err(DivergentError::PathSpoilerBlocked {
                path: equation.primary_path,
                max_tier: self.spoiler_tier,
            });
        }
        if !equation.secondary_path.is_safe_for(self.spoiler_tier) {
            return Err(DivergentError::PathSpoilerBlocked {
                path: equation.secondary_path,
                max_tier: self.spoiler_tier,
            });
        }
        if self
            .equations
            .iter()
            .any(|existing| existing.id == equation.id)
        {
            return Err(DivergentError::DuplicateEquation(equation.id));
        }
        let id = equation.id.clone();
        self.equations.push(equation);
        self.record_event(RunEvent::EquationAcquired { id });
        Ok(())
    }

    /// Adds a curio relic to the inventory after verifying uniqueness.
    pub fn acquire_curio(&mut self, curio: Curio) -> Result<(), DivergentError> {
        self.ensure_active()?;
        if self.curios.iter().any(|existing| existing.id == curio.id) {
            return Err(DivergentError::DuplicateCurio(curio.id));
        }
        let id = curio.id.clone();
        let negative = curio.is_negative();
        self.curios.push(curio);
        self.clamp_hp_to_max();
        self.record_event(RunEvent::CurioAcquired { id, negative });
        Ok(())
    }

    /// Activates a carried curio, applying deterministic breakage checks and penalties for fragile relics.
    pub fn trigger_curio(&mut self, id: &CurioId) -> Result<CurioUseOutcome, DivergentError> {
        self.ensure_active()?;
        let floor = self.floor;
        let asc_break_bonus = self.ascension.modifiers().curio_break_chance_bonus_bps;

        let index = self
            .curios
            .iter()
            .position(|existing| &existing.id == id)
            .ok_or_else(|| DivergentError::UnknownCurio(id.clone()))?;

        let outcome = trigger_curio_use(
            &mut self.curios[index],
            floor,
            asc_break_bonus,
            &mut self.rng,
        );
        self.record_event(RunEvent::CurioTriggered {
            id: id.clone(),
            outcome: outcome.clone(),
        });

        if let CurioUseOutcome::Broken { penalty, .. } = &outcome {
            self.apply_curio_break_penalty(penalty);
        }

        self.clamp_hp_to_max();
        Ok(outcome)
    }

    /// Resolves a player choice on a branching Occurrence event from `catalog`.
    pub fn resolve_occurrence_choice(
        &mut self,
        catalog: &[OccurrenceEvent],
        occurrence_id: &OccurrenceId,
        choice_index: usize,
    ) -> Result<Option<OccurrenceOutcome>, DivergentError> {
        self.ensure_active()?;
        let event = catalog
            .iter()
            .find(|entry| &entry.id == occurrence_id)
            .ok_or_else(|| DivergentError::UnknownOccurrence(occurrence_id.clone()))?;

        if (event.spoiler_tier as u8) > (self.spoiler_tier as u8) {
            return Err(DivergentError::OccurrenceSpoilerBlocked {
                occurrence_id: occurrence_id.clone(),
                max_tier: self.spoiler_tier,
            });
        }

        let choice =
            event
                .choices
                .get(choice_index)
                .ok_or_else(|| DivergentError::InvalidChoiceIndex {
                    occurrence_id: occurrence_id.clone(),
                    index: choice_index,
                    choice_count: event.choices.len(),
                })?;

        self.pay_choice_cost(choice.cost)?;

        if self.pending_occurrence.as_ref() == Some(occurrence_id) {
            self.pending_occurrence = None;
        }

        let picked = select_weighted_outcome(&choice.outcomes, &mut self.rng)
            .map(|(idx, out)| (idx, out.clone()));

        let (selected_idx, applied_outcome) = match picked {
            Some((idx, out)) => (Some(idx), Some(out)),
            None => (None, None),
        };

        self.record_event(RunEvent::OccurrenceResolved {
            occurrence_id: occurrence_id.clone(),
            choice_index,
            selected_outcome_index: selected_idx,
        });

        if let Some(outcome) = &applied_outcome {
            self.apply_occurrence_outcome(outcome);
        }

        self.clamp_hp_to_max();
        Ok(applied_outcome)
    }

    /// Advances the run to the next floor.
    pub fn advance_floor(&mut self) -> Result<u32, DivergentError> {
        self.ensure_active()?;
        self.floor = self.floor.saturating_add(1);
        self.record_event(RunEvent::FloorAdvanced { floor: self.floor });
        Ok(self.floor)
    }

    /// Concludes the run with `Victory` or `Defeat`.
    pub fn complete_run(&mut self, status: RunStatus) -> Result<(), DivergentError> {
        self.ensure_active()?;
        self.status = status;
        self.record_event(RunEvent::RunEnded { status });
        Ok(())
    }

    /// Produces a deterministic snapshot capturing current state and derived evaluations.
    #[must_use]
    pub fn snapshot(&self) -> RunSnapshot {
        let path_counts = self.path_counts();
        let resonances = evaluate_path_resonances(&path_counts, self.spoiler_tier);
        let equations = evaluate_all_equations(&self.equations, &path_counts);
        let modifiers = self.effective_modifiers();

        RunSnapshot {
            seed: self.seed,
            ascension: self.ascension,
            spoiler_tier: self.spoiler_tier,
            floor: self.floor,
            hp: self.hp,
            max_hp: self.effective_max_hp(),
            fragments: self.fragments,
            status: self.status,
            pending_occurrence: self.pending_occurrence.clone(),
            path_counts,
            resonances,
            equations,
            modifiers,
            event_count: self.event_log.len(),
            replay_digest: self.replay_digest(),
        }
    }

    /// Replays a sequence of commands from a fresh state and returns the resulting state.
    pub fn replay_commands(
        seed: u64,
        ascension: AscensionLevel,
        spoiler_tier: SpoilerTier,
        equations: Vec<DivergentEquation>,
        occurrence_catalog: &[OccurrenceEvent],
        commands: &[ReplayCommand],
    ) -> Result<Self, DivergentError> {
        let mut state = Self::new(seed, ascension, spoiler_tier, equations);
        for cmd in commands {
            match cmd {
                ReplayCommand::AcquireBlessing(blessing) => {
                    state.acquire_blessing(blessing.clone())?;
                }
                ReplayCommand::EnhanceBlessing(id) => {
                    state.enhance_blessing(id)?;
                }
                ReplayCommand::RemoveBlessing(id) => {
                    let _ = state.remove_blessing(id)?;
                }
                ReplayCommand::AcquireCurio(curio) => {
                    state.acquire_curio(curio.clone())?;
                }
                ReplayCommand::TriggerCurio(id) => {
                    let _ = state.trigger_curio(id)?;
                }
                ReplayCommand::ResolveOccurrence {
                    occurrence_id,
                    choice_index,
                } => {
                    let _ = state.resolve_occurrence_choice(
                        occurrence_catalog,
                        occurrence_id,
                        *choice_index,
                    )?;
                }
                ReplayCommand::AdvanceFloor => {
                    let _ = state.advance_floor()?;
                }
                ReplayCommand::CompleteRun(status) => {
                    state.complete_run(*status)?;
                }
            }
        }
        Ok(state)
    }

    fn ensure_active(&self) -> Result<(), DivergentError> {
        match self.status {
            RunStatus::Active => Ok(()),
            RunStatus::Victory | RunStatus::Defeat => Err(DivergentError::RunAlreadyEnded),
        }
    }

    fn clamp_hp_to_max(&mut self) {
        let max_hp = self.effective_max_hp();
        if self.hp > max_hp {
            self.hp = max_hp;
        }
        if self.hp < 1 {
            self.hp = 1;
        }
    }

    fn pay_choice_cost(&mut self, cost: ChoiceCost) -> Result<(), DivergentError> {
        match cost {
            ChoiceCost::Free => Ok(()),
            ChoiceCost::Fragments(required) => {
                if self.fragments < required {
                    return Err(DivergentError::InsufficientFragments {
                        required,
                        available: self.fragments,
                    });
                }
                self.fragments = self.fragments.saturating_sub(required);
                Ok(())
            }
            ChoiceCost::Hp(required) => {
                let req_i32 = i32::try_from(required).unwrap_or(i32::MAX);
                if self.hp.saturating_sub(req_i32) < 1 {
                    return Err(DivergentError::InsufficientHp {
                        required,
                        available: self.hp,
                    });
                }
                self.hp = self.hp.saturating_sub(req_i32);
                Ok(())
            }
        }
    }

    fn apply_curio_break_penalty(&mut self, penalty: &CurioBreakPenalty) {
        match penalty {
            CurioBreakPenalty::None => {}
            CurioBreakPenalty::LoseFragments(amount) => {
                self.fragments = self.fragments.saturating_sub(*amount);
            }
            CurioBreakPenalty::LoseHp(amount) => {
                let dmg = i32::try_from(*amount).unwrap_or(i32::MAX);
                self.hp = self.hp.saturating_sub(dmg).max(1);
            }
            CurioBreakPenalty::ApplyNegativeCurio(curio_id) => {
                if self.curios.iter().any(|existing| &existing.id == curio_id) {
                    return;
                }
                if let Some(curio) = starter_curio_catalog()
                    .into_iter()
                    .find(|candidate| &candidate.id == curio_id)
                {
                    let id = curio.id.clone();
                    let negative = curio.is_negative();
                    self.curios.push(curio);
                    self.record_event(RunEvent::CurioAcquired { id, negative });
                }
            }
        }
    }

    fn apply_occurrence_outcome(&mut self, outcome: &OccurrenceOutcome) {
        self.apply_occurrence_outcome_inner(outcome, 0);
    }

    fn apply_occurrence_outcome_inner(&mut self, outcome: &OccurrenceOutcome, depth: usize) {
        if depth > MAX_OUTCOME_DEPTH {
            return;
        }
        match outcome {
            OccurrenceOutcome::GrantFragments(amount) => {
                self.fragments = self.fragments.saturating_add(*amount);
            }
            OccurrenceOutcome::LoseFragments(amount) => {
                self.fragments = self.fragments.saturating_sub(*amount);
            }
            OccurrenceOutcome::AdjustHp(delta) => {
                self.hp = self.hp.saturating_add(*delta);
                self.clamp_hp_to_max();
            }
            OccurrenceOutcome::GrantBlessing(id) => {
                if self.blessings.iter().any(|existing| &existing.id == id) {
                    return;
                }
                if let Some(blessing) = starter_blessing_catalog()
                    .into_iter()
                    .find(|candidate| &candidate.id == id)
                    && blessing.path.is_safe_for(self.spoiler_tier)
                {
                    let acquired_id = blessing.id.clone();
                    let path = blessing.path;
                    self.blessings.push(blessing);
                    self.record_event(RunEvent::BlessingAcquired {
                        id: acquired_id,
                        path,
                    });
                }
            }
            OccurrenceOutcome::EnhanceRandomBlessing => {
                let candidates: Vec<usize> = self
                    .blessings
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| b.enhancement == BlessingEnhancement::Base)
                    .map(|(idx, _)| idx)
                    .collect();
                if candidates.is_empty() {
                    return;
                }
                let picked = candidates[self.rng.gen_range(candidates.len())];
                let id = self.blessings[picked].id.clone();
                self.blessings[picked].enhancement = BlessingEnhancement::Enhanced;
                self.record_event(RunEvent::BlessingEnhanced { id });
            }
            OccurrenceOutcome::RemoveRandomBlessing => {
                if self.blessings.is_empty() {
                    return;
                }
                let picked = self.rng.gen_range(self.blessings.len());
                let removed = self.blessings.remove(picked);
                self.record_event(RunEvent::BlessingRemoved { id: removed.id });
            }
            OccurrenceOutcome::GrantCurio(id) => {
                if self.curios.iter().any(|existing| &existing.id == id) {
                    return;
                }
                if let Some(curio) = starter_curio_catalog()
                    .into_iter()
                    .find(|candidate| &candidate.id == id)
                {
                    let acquired_id = curio.id.clone();
                    let negative = curio.is_negative();
                    self.curios.push(curio);
                    self.clamp_hp_to_max();
                    self.record_event(RunEvent::CurioAcquired {
                        id: acquired_id,
                        negative,
                    });
                }
            }
            OccurrenceOutcome::TriggerFragileCurio => {
                let candidates: Vec<usize> = self
                    .curios
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.is_intact_fragile())
                    .map(|(idx, _)| idx)
                    .collect();
                if candidates.is_empty() {
                    return;
                }
                let picked = candidates[self.rng.gen_range(candidates.len())];
                let id = self.curios[picked].id.clone();
                let asc_bonus = self.ascension.modifiers().curio_break_chance_bonus_bps;
                let outcome = trigger_curio_use(
                    &mut self.curios[picked],
                    self.floor,
                    asc_bonus,
                    &mut self.rng,
                );
                self.record_event(RunEvent::CurioTriggered {
                    id,
                    outcome: outcome.clone(),
                });
                if let CurioUseOutcome::Broken { penalty, .. } = &outcome {
                    self.apply_curio_break_penalty(penalty);
                }
            }
            OccurrenceOutcome::ChainOccurrence(next_id) => {
                self.pending_occurrence = Some(next_id.clone());
            }
            OccurrenceOutcome::Composite(items) => {
                for item in items {
                    self.apply_occurrence_outcome_inner(item, depth.saturating_add(1));
                }
            }
            OccurrenceOutcome::Nothing => {}
        }
    }

    fn status_code(&self) -> u32 {
        match self.status {
            RunStatus::Active => 0,
            RunStatus::Victory => 1,
            RunStatus::Defeat => 2,
        }
    }

    fn record_event(&mut self, event: RunEvent) {
        self.fold_event(&event);
        self.event_log.push(event);
    }

    fn fold_event(&mut self, event: &RunEvent) {
        match event {
            RunEvent::RunStarted {
                seed,
                ascension,
                spoiler_tier,
            } => {
                self.digest.feed_u32(1);
                self.digest.feed_u64(*seed);
                self.digest.feed_u32(u32::from(*ascension));
                self.digest.feed_u32(*spoiler_tier as u32);
            }
            RunEvent::BlessingAcquired { id, path } => {
                self.digest.feed_u32(2);
                self.digest.feed_str(id.as_str());
                self.digest.feed_str(path.slug());
            }
            RunEvent::BlessingEnhanced { id } => {
                self.digest.feed_u32(3);
                self.digest.feed_str(id.as_str());
            }
            RunEvent::BlessingRemoved { id } => {
                self.digest.feed_u32(4);
                self.digest.feed_str(id.as_str());
            }
            RunEvent::EquationAcquired { id } => {
                self.digest.feed_u32(5);
                self.digest.feed_str(id.as_str());
            }
            RunEvent::CurioAcquired { id, negative } => {
                self.digest.feed_u32(6);
                self.digest.feed_str(id.as_str());
                self.digest.feed_u32(u32::from(*negative));
            }
            RunEvent::CurioTriggered { id, outcome } => {
                self.digest.feed_u32(7);
                self.digest.feed_str(id.as_str());
                match outcome {
                    CurioUseOutcome::Survived { remaining_uses } => {
                        self.digest.feed_u32(1);
                        self.digest.feed_u32(remaining_uses.unwrap_or(u32::MAX));
                    }
                    CurioUseOutcome::Broken { floor, .. } => {
                        self.digest.feed_u32(2);
                        self.digest.feed_u32(*floor);
                    }
                    CurioUseOutcome::AlreadyBroken => {
                        self.digest.feed_u32(3);
                    }
                }
            }
            RunEvent::OccurrenceResolved {
                occurrence_id,
                choice_index,
                selected_outcome_index,
            } => {
                self.digest.feed_u32(8);
                self.digest.feed_str(occurrence_id.as_str());
                self.digest.feed_u64(*choice_index as u64);
                self.digest
                    .feed_u64(selected_outcome_index.map_or(u64::MAX, |idx| idx as u64));
            }
            RunEvent::FloorAdvanced { floor } => {
                self.digest.feed_u32(9);
                self.digest.feed_u32(*floor);
            }
            RunEvent::RunEnded { status } => {
                self.digest.feed_u32(10);
                let code = match status {
                    RunStatus::Active => 0,
                    RunStatus::Victory => 1,
                    RunStatus::Defeat => 2,
                };
                self.digest.feed_u32(code);
            }
        }
    }
}
