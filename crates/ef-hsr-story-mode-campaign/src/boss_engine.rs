//! Deterministic multi-phase boss encounter state machine.
//!
//! Tracks boss HP in basis points (`0..=10_000`), automatically fires phase
//! transitions when HP crosses `hp_threshold_bps`, swaps active emblems and
//! modifiers, injects phase signature spell/summon cues, switches the active
//! HOYO-MiX OST stem ID, and emits dramatic mid-fight stage-dialogue beats.

use serde::{Deserialize, Serialize};

use crate::catalog::{
    BossPhaseScript, ChapterDefinition, PlanetaryChapterId, StageBeat, WILDFIRE_PHASE2_STEM_CUE,
};

/// Event emitted whenever a boss crosses a phase HP threshold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BossPhaseTransitionEvent {
    /// Owning planetary chapter.
    pub chapter_id: PlanetaryChapterId,
    /// Encounter identifier.
    pub encounter_id: String,
    /// Previous active phase number.
    pub from_phase: u8,
    /// Newly activated phase number.
    pub to_phase: u8,
    /// Display title of the new phase.
    pub phase_title: String,
    /// Boss HP in basis points (`0..=10_000`) when the threshold was crossed.
    pub hp_bps_at_trigger: u32,
    /// Newly active boss emblem.
    pub new_emblem: String,
    /// Newly active mechanical modifier summary.
    pub new_modifier: String,
    /// Signature spell cue injected on transition.
    pub signature_spell_cue: String,
    /// 3D stage summon VFX cue triggered on transition.
    pub summon_vfx_cue: String,
    /// New HOYO-MiX OST stem cue ID.
    pub new_music_stem_cue: String,
    /// Mid-fight dramatic dialogue beat emitted on transition.
    pub dialogue_beat: StageBeat,
}

/// Live deterministic state for one active multi-phase boss encounter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BossEncounterState {
    /// Owning planetary chapter.
    pub chapter_id: PlanetaryChapterId,
    /// Encounter blueprint ID.
    pub encounter_id: String,
    /// Boss display name.
    pub boss_name: String,
    /// Maximum HP (strictly positive).
    pub max_hp: u32,
    /// Current HP (`0..=max_hp`).
    pub current_hp: u32,
    /// Active 1-based phase number.
    pub active_phase_number: u8,
    /// Active phase emblem label.
    pub active_emblem: String,
    /// Active mechanical modifier summary.
    pub active_modifier: String,
    /// Currently playing HOYO-MiX OST stem cue ID.
    pub active_music_stem_cue: String,
    /// 3D stage arena cue ID.
    pub arena_cue_id: String,
    /// Starting encounter emblems.
    pub starting_emblems: Vec<String>,
    /// Ordered boss phase scripts.
    pub phases: Vec<BossPhaseScript>,
    /// Phase numbers already triggered (never re-fired on heal).
    pub triggered_phases: Vec<u8>,
    /// Pending signature spell cues queued by recent phase transitions.
    pub pending_spell_cues: Vec<String>,
    /// Full chronological log of phase transitions emitted during this fight.
    pub transition_log: Vec<BossPhaseTransitionEvent>,
    /// Turn counter elapsed inside this boss encounter.
    pub turn_count: u32,
    /// `true` once `current_hp` reaches `0`.
    pub defeated: bool,
}

impl BossEncounterState {
    /// Initializes a new multi-phase boss encounter from a [`ChapterDefinition`].
    #[must_use]
    pub fn new(chapter: &ChapterDefinition) -> Self {
        let max_hp = chapter.boss_max_hp.max(1);
        let first = chapter.boss_phases.first();
        let (phase_num, emblem, modifier, stem) = match first {
            Some(p) => (
                p.phase_number,
                p.active_emblem.clone(),
                p.modifier_summary.clone(),
                p.music_stem_cue.clone(),
            ),
            None => (
                1,
                format!("Emblem — {}", chapter.boss_name),
                String::new(),
                format!("ost.{}.phase1", chapter.chapter_id.slug()),
            ),
        };
        let triggered_phases = first.map(|p| vec![p.phase_number]).unwrap_or_default();

        Self {
            chapter_id: chapter.chapter_id,
            encounter_id: chapter.encounter_id.clone(),
            boss_name: chapter.boss_name.clone(),
            max_hp,
            current_hp: max_hp,
            active_phase_number: phase_num,
            active_emblem: emblem,
            active_modifier: modifier,
            active_music_stem_cue: stem,
            arena_cue_id: chapter.arena_cue_id.clone(),
            starting_emblems: chapter.starting_emblems.clone(),
            phases: chapter.boss_phases.clone(),
            triggered_phases,
            pending_spell_cues: Vec::new(),
            transition_log: Vec::new(),
            turn_count: 1,
            defeated: false,
        }
    }

    /// Computes remaining boss HP in deterministic integer basis points (`0..=10_000`).
    #[must_use]
    pub fn hp_bps(&self) -> u32 {
        let scaled = u64::from(self.current_hp) * 10_000;
        let denom = u64::from(self.max_hp.max(1));
        (scaled / denom) as u32
    }

    /// Applies `amount` damage to the boss and fires every newly crossed phase transition
    /// in strict ascending phase order.
    pub fn apply_damage(&mut self, amount: u32) -> Vec<BossPhaseTransitionEvent> {
        if self.defeated || amount == 0 {
            return Vec::new();
        }
        self.current_hp = self.current_hp.saturating_sub(amount);
        let hp_bps = self.hp_bps();
        let mut emitted = Vec::new();

        for phase in &self.phases {
            if self.triggered_phases.contains(&phase.phase_number) {
                continue;
            }
            if hp_bps <= phase.hp_threshold_bps {
                let event = BossPhaseTransitionEvent {
                    chapter_id: self.chapter_id,
                    encounter_id: self.encounter_id.clone(),
                    from_phase: self.active_phase_number,
                    to_phase: phase.phase_number,
                    phase_title: phase.title.clone(),
                    hp_bps_at_trigger: hp_bps,
                    new_emblem: phase.active_emblem.clone(),
                    new_modifier: phase.modifier_summary.clone(),
                    signature_spell_cue: phase.signature_spell_cue.clone(),
                    summon_vfx_cue: phase.summon_vfx_cue.clone(),
                    new_music_stem_cue: phase.music_stem_cue.clone(),
                    dialogue_beat: phase.dialogue_beat.clone(),
                };
                self.active_phase_number = phase.phase_number;
                self.active_emblem = phase.active_emblem.clone();
                self.active_modifier = phase.modifier_summary.clone();
                self.active_music_stem_cue = phase.music_stem_cue.clone();
                self.triggered_phases.push(phase.phase_number);
                self.pending_spell_cues
                    .push(phase.signature_spell_cue.clone());
                self.transition_log.push(event.clone());
                emitted.push(event);
            }
        }

        if self.current_hp == 0 {
            self.defeated = true;
        }
        emitted
    }

    /// Heals the boss up to `max_hp` without un-triggering already crossed phases.
    pub fn heal(&mut self, amount: u32) {
        if self.defeated || amount == 0 {
            return;
        }
        self.current_hp = self.current_hp.saturating_add(amount).min(self.max_hp);
    }

    /// Advances the turn counter inside this encounter.
    pub fn advance_turn(&mut self) {
        if !self.defeated {
            self.turn_count = self.turn_count.saturating_add(1);
        }
    }

    /// Consumes queued signature spell cues injected by phase transitions.
    pub fn drain_pending_spell_cues(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pending_spell_cues)
    }

    /// Returns `true` when Belobog's Wildfire phase-2 stem cue is currently active.
    #[must_use]
    pub fn is_wildfire_cue_active(&self) -> bool {
        self.active_music_stem_cue == WILDFIRE_PHASE2_STEM_CUE
    }
}
