//! Hitstop & particle phase budgets plus Boss Phase 2 transformation contracts.

use serde::{Deserialize, Serialize};

use crate::error::{HoloSummonError, Result};
use crate::hash::{fnv_bool, fnv_f32, fnv_str, fnv_u8, fnv_u32};
use crate::types::{
    AnimClipHook, BOSS_PHASE_TWO_STINGER_ID, CueKeyframe, CueTrack, MusicStateHook, SummonPhase,
    SummonTier,
};

/// Maximum per-phase hitstop pulse and particle budget envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseBudget {
    /// Lifecycle phase governed by this budget.
    pub phase: SummonPhase,
    /// Maximum allowed freeze-frame hitstop duration in milliseconds.
    pub max_hitstop_ms: u32,
    /// Maximum allowed particles emitted during this phase.
    pub max_particles: u32,
    /// True if full-screen impact flash pulses are allowed in this phase.
    pub allow_screen_flash: bool,
}

/// Complete hitstop and particle budget specification for one [`SummonTier`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TierBudgetSpec {
    /// Governed summon tier.
    pub tier: SummonTier,
    /// Total hitstop duration ceiling across the entire sequence.
    pub total_hitstop_budget_ms: u32,
    /// Peak per-phase particle count ceiling across the sequence.
    pub peak_particle_budget: u32,
    /// Ordered per-phase caps covering all six [`SummonPhase`] variants.
    pub phases: Vec<PhaseBudget>,
}

impl TierBudgetSpec {
    /// Returns the deterministic canonical budget envelope for `tier`.
    #[must_use]
    pub fn for_tier(tier: SummonTier) -> Self {
        let total_hitstop = tier.total_hitstop_budget_ms();
        let peak_particles = tier.peak_particle_budget();

        let phases = vec![
            PhaseBudget {
                phase: SummonPhase::CardZoom,
                max_hitstop_ms: 0,
                max_particles: peak_particles / 8,
                allow_screen_flash: false,
            },
            PhaseBudget {
                phase: SummonPhase::CircleIgnite,
                max_hitstop_ms: total_hitstop / 4,
                max_particles: peak_particles / 2,
                allow_screen_flash: false,
            },
            PhaseBudget {
                phase: SummonPhase::HologramRise,
                max_hitstop_ms: total_hitstop / 3,
                max_particles: (peak_particles * 4) / 5,
                allow_screen_flash: matches!(
                    tier,
                    SummonTier::BossPhase2 | SummonTier::AeonEpiphany
                ),
            },
            PhaseBudget {
                phase: SummonPhase::BossRoar,
                max_hitstop_ms: total_hitstop,
                max_particles: peak_particles,
                allow_screen_flash: true,
            },
            PhaseBudget {
                phase: SummonPhase::TabletopReturn,
                max_hitstop_ms: 0,
                max_particles: peak_particles / 3,
                allow_screen_flash: false,
            },
            PhaseBudget {
                phase: SummonPhase::Completed,
                max_hitstop_ms: 0,
                max_particles: 0,
                allow_screen_flash: false,
            },
        ];

        Self {
            tier,
            total_hitstop_budget_ms: total_hitstop,
            peak_particle_budget: peak_particles,
            phases,
        }
    }

    /// Looks up the budget record for `phase`.
    #[must_use]
    pub fn phase_budget(&self, phase: SummonPhase) -> Option<&PhaseBudget> {
        self.phases.iter().find(|p| p.phase == phase)
    }
}

/// Verified audit ledger summarizing hitstop and particle usage across a compiled sequence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetAudit {
    /// Sum of hitstop pulse durations across the entire sequence in milliseconds.
    pub total_hitstop_ms: u32,
    /// Sequence hitstop ceiling in milliseconds.
    pub total_hitstop_budget_ms: u32,
    /// Peak particle count spawned within any single phase.
    pub peak_phase_particles: u32,
    /// Peak particle budget ceiling.
    pub peak_particle_budget: u32,
    /// Per-phase particle totals `[CardZoom, CircleIgnite, HologramRise, BossRoar, TabletopReturn, Completed]`.
    pub phase_particles: [u32; 6],
    /// Per-phase hitstop totals `[CardZoom, CircleIgnite, HologramRise, BossRoar, TabletopReturn, Completed]`.
    pub phase_hitstop_ms: [u32; 6],
    /// True iff every phase and total constraint passed.
    pub all_within_budget: bool,
}

/// Audits `keyframes` against `spec`, failing fast on any hitstop or particle budget overrun.
pub fn audit_budgets(keyframes: &[CueKeyframe], spec: &TierBudgetSpec) -> Result<BudgetAudit> {
    let mut phase_particles = [0_u32; 6];
    let mut phase_hitstop_ms = [0_u32; 6];
    let mut total_hitstop_ms = 0_u32;

    for kf in keyframes {
        match &kf.track {
            CueTrack::HitstopPulse {
                phase, duration_ms, ..
            } => {
                let idx = phase.discriminant() as usize;
                phase_hitstop_ms[idx] = phase_hitstop_ms[idx].saturating_add(*duration_ms);
                total_hitstop_ms = total_hitstop_ms.saturating_add(*duration_ms);
            }
            CueTrack::ParticleBurst { phase, count, .. } => {
                let idx = phase.discriminant() as usize;
                phase_particles[idx] = phase_particles[idx].saturating_add(*count);
            }
            _ => {}
        }
    }

    for &phase in &SummonPhase::ALL {
        let idx = phase.discriminant() as usize;
        if let Some(cap) = spec.phase_budget(phase) {
            if phase_hitstop_ms[idx] > cap.max_hitstop_ms {
                return Err(HoloSummonError::HitstopBudgetExceeded {
                    scope: phase.label().to_owned(),
                    actual_ms: phase_hitstop_ms[idx],
                    budget_ms: cap.max_hitstop_ms,
                });
            }
            if phase_particles[idx] > cap.max_particles {
                return Err(HoloSummonError::ParticleBudgetExceeded {
                    phase: phase.label().to_owned(),
                    actual: phase_particles[idx],
                    budget: cap.max_particles,
                });
            }
        }
    }

    if total_hitstop_ms > spec.total_hitstop_budget_ms {
        return Err(HoloSummonError::HitstopBudgetExceeded {
            scope: "total".to_owned(),
            actual_ms: total_hitstop_ms,
            budget_ms: spec.total_hitstop_budget_ms,
        });
    }

    let peak_phase_particles = phase_particles.into_iter().max().unwrap_or(0);
    if peak_phase_particles > spec.peak_particle_budget {
        return Err(HoloSummonError::ParticleBudgetExceeded {
            phase: "peak".to_owned(),
            actual: peak_phase_particles,
            budget: spec.peak_particle_budget,
        });
    }

    Ok(BudgetAudit {
        total_hitstop_ms,
        total_hitstop_budget_ms: spec.total_hitstop_budget_ms,
        peak_phase_particles,
        peak_particle_budget: spec.peak_particle_budget,
        phase_particles,
        phase_hitstop_ms,
        all_within_budget: true,
    })
}

/// Multi-form Boss Phase 2 transformation contract driving shatter flash, stinger,
/// music escalation, and deterministic form mutation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossPhase2Transition {
    /// Source form identifier prior to transformation.
    pub from_form_id: String,
    /// Target transformed form identifier persisted into the final board state.
    pub to_form_id: String,
    /// HP threshold percentage (`1..=99`) triggering the transition.
    pub trigger_hp_pct: u8,
    /// Shatter impact hitstop freeze duration in milliseconds.
    pub shatter_hitstop_ms: u32,
    /// Mandatory adaptive music target state (`BossPhaseTwoTransition`).
    pub target_music_state: MusicStateHook,
    /// Mandatory one-shot transition stinger ID.
    pub stinger_id: String,
    /// Avatar scale multiplier applied after rematerialization (`0.5..=2.5`).
    pub rematerialize_scale: f32,
    /// Emit weakness-break armor shatter flash.
    pub armor_break_flash: bool,
    /// Resting rig animation clip applied after transformation.
    pub final_rig_clip: AnimClipHook,
}

impl BossPhase2Transition {
    /// Canonical Boss Phase 2 transformation preset compatible with `ef-vfx-timeline`
    /// and `ef-audio-director`.
    #[must_use]
    pub fn canonical(from_form_id: impl Into<String>, to_form_id: impl Into<String>) -> Self {
        Self {
            from_form_id: from_form_id.into(),
            to_form_id: to_form_id.into(),
            trigger_hp_pct: 50,
            shatter_hitstop_ms: 90,
            target_music_state: MusicStateHook::BossPhaseTwoTransition,
            stinger_id: BOSS_PHASE_TWO_STINGER_ID.to_owned(),
            rematerialize_scale: 1.35,
            armor_break_flash: true,
            final_rig_clip: AnimClipHook::CastChannel,
        }
    }

    /// Validates transformation invariants against the owning tier's hitstop budget.
    pub fn validate(&self, tier: SummonTier) -> Result<()> {
        if crate::director::is_blank_or_invisible(&self.from_form_id)
            || crate::director::is_blank_or_invisible(&self.to_form_id)
        {
            return Err(HoloSummonError::InvalidBossPhase2(
                "form IDs must not be empty".to_owned(),
            ));
        }
        if self.from_form_id.trim() == self.to_form_id.trim() {
            return Err(HoloSummonError::InvalidBossPhase2(
                "from_form_id and to_form_id must differ".to_owned(),
            ));
        }
        if self.trigger_hp_pct == 0 || self.trigger_hp_pct >= 100 {
            return Err(HoloSummonError::InvalidBossPhase2(format!(
                "trigger_hp_pct {} outside 1..=99",
                self.trigger_hp_pct
            )));
        }
        if crate::director::is_blank_or_invisible(&self.stinger_id) {
            return Err(HoloSummonError::InvalidBossPhase2(
                "stinger_id must not be empty".to_owned(),
            ));
        }
        if !self.rematerialize_scale.is_finite()
            || self.rematerialize_scale < 0.5
            || self.rematerialize_scale > 2.5
        {
            return Err(HoloSummonError::InvalidBossPhase2(format!(
                "rematerialize_scale {} outside 0.5..=2.5",
                self.rematerialize_scale
            )));
        }
        if self.shatter_hitstop_ms > tier.total_hitstop_budget_ms() {
            return Err(HoloSummonError::HitstopBudgetExceeded {
                scope: "boss_phase2_shatter".to_owned(),
                actual_ms: self.shatter_hitstop_ms,
                budget_ms: tier.total_hitstop_budget_ms(),
            });
        }
        Ok(())
    }

    pub(crate) fn hash_into(&self, state: &mut u64) {
        fnv_str(state, &self.from_form_id);
        fnv_str(state, &self.to_form_id);
        fnv_u8(state, self.trigger_hp_pct);
        fnv_u32(state, self.shatter_hitstop_ms);
        fnv_u8(state, self.target_music_state.discriminant());
        fnv_str(state, &self.stinger_id);
        fnv_f32(state, self.rematerialize_scale);
        fnv_bool(state, self.armor_break_flash);
        fnv_str(state, self.final_rig_clip.clip_name());
    }
}
