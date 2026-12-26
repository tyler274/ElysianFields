//! Audio and music state-machine cues for the Co-Op to Heel-Turn to Final Heist arc.

use serde::{Deserialize, Serialize};

/// Stable music stem cue played during the cooperative boss opening phase.
pub const CUE_COOP_RAID_STEM: &str = "bgm-coop-raid-base";

/// Stable audio shift cue emitted when the Trashy Raccoon executes the mid-boss Heel-Turn.
pub const CUE_HEEL_TURN_SHIFT: &str = "aha-heel-turn-betrayal-shift";

/// Stable high-intensity music stem cue played during the climactic 1v3 Final Heist showdown.
pub const CUE_FINAL_HEIST_SHIFT: &str = "bgm-final-heist-climax";

/// Ordered music phase driving real-time stem crossfades during a betrayal raid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicPhase {
    /// Opening cooperative boss raid bed (`bgm-coop-raid-base`).
    CoOpRaid,
    /// Dramatic mid-boss betrayal flip (`aha-heel-turn-betrayal-shift`).
    HeelTurnBetrayal,
    /// High-stakes 1v3 extraction and boss climax (`bgm-final-heist-climax`).
    FinalHeist,
}

impl MusicPhase {
    /// Returns the canonical stem cue identifier associated with this phase.
    #[must_use]
    pub const fn stem_cue_id(self) -> &'static str {
        match self {
            Self::CoOpRaid => CUE_COOP_RAID_STEM,
            Self::HeelTurnBetrayal => CUE_HEEL_TURN_SHIFT,
            Self::FinalHeist => CUE_FINAL_HEIST_SHIFT,
        }
    }

    /// Returns the target audio intensity in basis points (`0..=10_000`).
    #[must_use]
    pub const fn intensity_bps(self) -> u32 {
        match self {
            Self::CoOpRaid => 4_500,
            Self::HeelTurnBetrayal => 8_200,
            Self::FinalHeist => 10_000,
        }
    }

    /// Returns `true` when transitioning `self -> next` obeys the strict monotonic arc.
    #[must_use]
    pub const fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::CoOpRaid, Self::HeelTurnBetrayal) | (Self::HeelTurnBetrayal, Self::FinalHeist)
        )
    }
}

/// Immutable cue record emitted to audio/Stage3D consumers whenever music shifts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioShiftCue {
    /// Primary cue identifier (e.g. `"aha-heel-turn-betrayal-shift"`).
    pub cue_id: String,
    /// Secondary stinger identifier paired with this shift (e.g. `"aha-trashcan-betrayal-stinger"`).
    pub stinger_cue_id: Option<String>,
    /// Prior music phase before the shift (equal to `to` for the initial opening bed).
    pub from: MusicPhase,
    /// Active music phase after the shift.
    pub to: MusicPhase,
    /// Raid turn number when the cue fired.
    pub turn: u32,
    /// Crossfade intensity in basis points (`0..=10_000`).
    pub intensity_bps: u32,
    /// Target dynamic stem layer label.
    pub stem_layer: String,
}

impl AudioShiftCue {
    /// Builds the opening cooperative raid stem cue.
    #[must_use]
    pub fn opening_coop(turn: u32) -> Self {
        Self {
            cue_id: CUE_COOP_RAID_STEM.to_owned(),
            stinger_cue_id: None,
            from: MusicPhase::CoOpRaid,
            to: MusicPhase::CoOpRaid,
            turn,
            intensity_bps: MusicPhase::CoOpRaid.intensity_bps(),
            stem_layer: "coop_base".to_owned(),
        }
    }

    /// Builds the mid-boss Heel-Turn betrayal shift cue pairing a stinger cue.
    #[must_use]
    pub fn heel_turn(turn: u32, stinger_cue_id: impl Into<String>) -> Self {
        Self {
            cue_id: CUE_HEEL_TURN_SHIFT.to_owned(),
            stinger_cue_id: Some(stinger_cue_id.into()),
            from: MusicPhase::CoOpRaid,
            to: MusicPhase::HeelTurnBetrayal,
            turn,
            intensity_bps: MusicPhase::HeelTurnBetrayal.intensity_bps(),
            stem_layer: "betrayal_twist".to_owned(),
        }
    }

    /// Builds the final 1v3 heist climax stem cue.
    #[must_use]
    pub fn final_heist(turn: u32) -> Self {
        Self {
            cue_id: CUE_FINAL_HEIST_SHIFT.to_owned(),
            stinger_cue_id: None,
            from: MusicPhase::HeelTurnBetrayal,
            to: MusicPhase::FinalHeist,
            turn,
            intensity_bps: MusicPhase::FinalHeist.intensity_bps(),
            stem_layer: "final_heist_climax".to_owned(),
        }
    }
}
