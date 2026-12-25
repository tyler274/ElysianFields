//! Core HSR extended MTG mechanics: set codes, Paths, Elements, Weakness Break,
//! Ultimate energy gauges, and multi-phase Boss Sagas.

use std::fmt;

use ef_mtg_rules::{Color, ColorIdentity};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default number of turn starts a target stays stunned after Weakness Break.
pub const DEFAULT_BREAK_STUN_TURNS: u8 = 1;

/// Planetary and expansion set codes for HSR card collections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HsrSetCode {
    /// Herta Space Station.
    Hss,
    /// Jarilo-VI.
    Jrl,
    /// The Xianzhou Luofu.
    Xlu,
    /// Penacony.
    Pnc,
    /// Amphoreus.
    Amp,
    /// Planarcadia.
    Pln,
}

impl HsrSetCode {
    /// Canonical uppercase 3-letter set code.
    #[must_use]
    pub const fn as_code(self) -> &'static str {
        match self {
            Self::Hss => "HSS",
            Self::Jrl => "JRL",
            Self::Xlu => "XLU",
            Self::Pnc => "PNC",
            Self::Amp => "AMP",
            Self::Pln => "PLN",
        }
    }
}

impl fmt::Display for HsrSetCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_code())
    }
}

/// Print rarity tier of an HSR card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardRarity {
    /// Common card.
    Common,
    /// Uncommon card.
    Uncommon,
    /// Rare card.
    Rare,
    /// Mythic rare card.
    Mythic,
}

/// Gameplay and narrative role classification of an HSR card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardRole {
    /// Playable Trailblazer avatar variant.
    Trailblazer,
    /// Named ally or rival character card.
    Companion,
    /// Multi-phase boss encounter card.
    Boss,
    /// Supporting creature, minion, or faction unit.
    Support,
    /// Planetary landmark or arena location.
    Location,
    /// Artifact, curio, vessel, or equipment relic.
    Relic,
    /// One-shot tactical or story event card.
    Event,
}

/// The ten canonical HSR Path identities mapped onto MTG color pairs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathIdentity {
    /// High-risk aggression and sacrifice (`BR`).
    Destruction,
    /// Shields, wards, and fortification (`WU`).
    Preservation,
    /// Swift single-target precision (`RW`).
    Hunt,
    /// Restoration, vitality, and overflow sustain (`BG`).
    Abundance,
    /// Debuffs, attrition, and entropy (`UB`).
    Nihility,
    /// Unpredictable follow-ups and momentum (`RG`).
    Elation,
    /// Coordination, unity, and team buffs (`GW`).
    Harmony,
    /// Calculation, ultimates, and arcane bursts (`UR`).
    Erudition,
    /// Freeze control and memory echoes (`WB`).
    Remembrance,
    /// Proliferation, swarms, and resource growth (`UG`).
    Propagation,
}

impl PathIdentity {
    /// All ten Paths in canonical order.
    pub const ALL: [Self; 10] = [
        Self::Destruction,
        Self::Preservation,
        Self::Hunt,
        Self::Abundance,
        Self::Nihility,
        Self::Elation,
        Self::Harmony,
        Self::Erudition,
        Self::Remembrance,
        Self::Propagation,
    ];

    /// Canonical MTG [`ColorIdentity`] associated with this Path.
    #[must_use]
    pub const fn canonical_color_identity(self) -> ColorIdentity {
        let (first, second) = match self {
            Self::Destruction => (Color::Black, Color::Red),
            Self::Preservation => (Color::White, Color::Blue),
            Self::Hunt => (Color::Red, Color::White),
            Self::Abundance => (Color::Black, Color::Green),
            Self::Nihility => (Color::Blue, Color::Black),
            Self::Elation => (Color::Red, Color::Green),
            Self::Harmony => (Color::Green, Color::White),
            Self::Erudition => (Color::Blue, Color::Red),
            Self::Remembrance => (Color::White, Color::Black),
            Self::Propagation => (Color::Blue, Color::Green),
        };
        ColorIdentity::from_color(first).union(ColorIdentity::from_color(second))
    }

    /// Display label for this Path.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Destruction => "Destruction",
            Self::Preservation => "Preservation",
            Self::Hunt => "Hunt",
            Self::Abundance => "Abundance",
            Self::Nihility => "Nihility",
            Self::Elation => "Elation",
            Self::Harmony => "Harmony",
            Self::Erudition => "Erudition",
            Self::Remembrance => "Remembrance",
            Self::Propagation => "Propagation",
        }
    }
}

impl fmt::Display for PathIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// The seven canonical combat element types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElementalType {
    /// Physical kinetic damage.
    Physical,
    /// Fire thermal damage.
    Fire,
    /// Ice cryo damage.
    Ice,
    /// Lightning electro damage.
    Lightning,
    /// Wind aero damage.
    Wind,
    /// Quantum entanglement damage.
    Quantum,
    /// Imaginary imprisonment damage.
    Imaginary,
}

impl ElementalType {
    /// All seven elemental types in canonical order.
    pub const ALL: [Self; 7] = [
        Self::Physical,
        Self::Fire,
        Self::Ice,
        Self::Lightning,
        Self::Wind,
        Self::Quantum,
        Self::Imaginary,
    ];

    /// Display label for this element.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Physical => "Physical",
            Self::Fire => "Fire",
            Self::Ice => "Ice",
            Self::Lightning => "Lightning",
            Self::Wind => "Wind",
            Self::Quantum => "Quantum",
            Self::Imaginary => "Imaginary",
        }
    }
}

impl fmt::Display for ElementalType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Current Weakness Break state of a [`ToughnessBar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BreakState {
    /// Toughness bar is intact and guarding the permanent.
    #[default]
    Intact,
    /// Toughness bar hit zero and the permanent is stunned.
    Broken {
        /// Remaining turn starts before the bar recovers.
        stun_turns: u8,
    },
}

/// Outcome returned when applying an elemental hit to a [`ToughnessBar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BreakOutcome {
    /// Hit element did not match any weakness; toughness was unchanged.
    Resisted,
    /// Weakness matched and reduced toughness without breaking the bar.
    Damaged {
        /// Toughness remaining after the hit.
        remaining: u32,
    },
    /// Weakness matched and depleted toughness to zero, triggering Weakness Break.
    TriggeredBreak {
        /// Stun duration applied to the target.
        stun_turns: u8,
    },
    /// Target was already Weakness Broken when hit.
    AlreadyBroken {
        /// Remaining stun duration.
        stun_turns: u8,
    },
}

/// Weakness Break toughness gauge attached to creatures and bosses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToughnessBar {
    /// Current toughness points remaining.
    pub current: u32,
    /// Maximum toughness points restored upon recovery.
    pub max: u32,
    /// Elemental weaknesses able to reduce this toughness bar.
    pub weaknesses: Vec<ElementalType>,
    /// Current intact or broken stun state.
    pub break_state: BreakState,
}

impl ToughnessBar {
    /// Creates a fresh intact toughness bar with the specified maximum and weaknesses.
    #[must_use]
    pub const fn new(max: u32, weaknesses: Vec<ElementalType>) -> Self {
        Self {
            current: max,
            max,
            weaknesses,
            break_state: BreakState::Intact,
        }
    }

    /// Returns `true` when the toughness bar is currently in the [`BreakState::Broken`] state.
    #[must_use]
    pub const fn is_broken(&self) -> bool {
        matches!(self.break_state, BreakState::Broken { .. })
    }

    /// Applies an elemental hit, reducing toughness only when `element` matches a weakness.
    pub fn apply_elemental_hit(&mut self, element: ElementalType, amount: u32) -> BreakOutcome {
        if let BreakState::Broken { stun_turns } = self.break_state {
            return BreakOutcome::AlreadyBroken { stun_turns };
        }

        if !self.weaknesses.contains(&element) {
            return BreakOutcome::Resisted;
        }

        self.current = self.current.saturating_sub(amount);
        if self.current == 0 {
            self.break_state = BreakState::Broken {
                stun_turns: DEFAULT_BREAK_STUN_TURNS,
            };
            BreakOutcome::TriggeredBreak {
                stun_turns: DEFAULT_BREAK_STUN_TURNS,
            }
        } else {
            BreakOutcome::Damaged {
                remaining: self.current,
            }
        }
    }

    /// Advances Weakness Break recovery at the start of the owner's turn.
    ///
    /// Returns `true` when the bar transitions from [`BreakState::Broken`] back to
    /// [`BreakState::Intact`] and refills to `max`.
    pub fn recover_on_turn_start(&mut self) -> bool {
        match self.break_state {
            BreakState::Intact => false,
            BreakState::Broken { stun_turns } if stun_turns > 1 => {
                self.break_state = BreakState::Broken {
                    stun_turns: stun_turns - 1,
                };
                false
            }
            BreakState::Broken { .. } => {
                self.break_state = BreakState::Intact;
                self.current = self.max;
                true
            }
        }
    }
}

/// Typed errors emitted by HSR extended mechanics.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum HsrMechanicError {
    /// Attempted to activate an Ultimate before its energy gauge was full.
    #[error("ultimate `{signature_name}` requires {required} energy, only {current} charged")]
    NotEnoughEnergy {
        /// Current stored energy.
        current: u32,
        /// Required energy cost.
        required: u32,
        /// Name of the signature Ultimate ability.
        signature_name: String,
    },
}

/// Signature Ultimate energy gauge for Trailblazers, Companions, and Bosses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UltimateGauge {
    /// Current stored energy.
    pub current: u32,
    /// Energy required to activate the signature Ultimate.
    pub cost: u32,
    /// Display name of the signature Ultimate.
    pub signature_name: String,
}

impl UltimateGauge {
    /// Creates an empty Ultimate gauge with the given energy cost and signature name.
    #[must_use]
    pub fn new(cost: u32, signature_name: impl Into<String>) -> Self {
        Self {
            current: 0,
            cost,
            signature_name: signature_name.into(),
        }
    }

    /// Adds energy to the gauge, saturating at `cost`.
    pub fn add_energy(&mut self, amount: u32) {
        self.current = self.current.saturating_add(amount).min(self.cost);
    }

    /// Returns `true` when the gauge has reached or exceeded its activation cost.
    #[must_use]
    pub const fn is_ready(&self) -> bool {
        self.current >= self.cost
    }

    /// Spends the full energy gauge to fire the Ultimate, or returns [`HsrMechanicError::NotEnoughEnergy`].
    pub fn spend_ultimate(&mut self) -> Result<(), HsrMechanicError> {
        if !self.is_ready() {
            return Err(HsrMechanicError::NotEnoughEnergy {
                current: self.current,
                required: self.cost,
                signature_name: self.signature_name.clone(),
            });
        }
        self.current = 0;
        Ok(())
    }
}

/// Metadata and audiovisual cues for a single phase of a boss Saga.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BossPhaseSpec {
    /// 1-indexed phase number.
    pub phase_number: u8,
    /// Title of this encounter phase.
    pub title: String,
    /// Boss life/HP threshold at or below which this phase activates.
    pub hp_threshold: i32,
    /// Music track identifier to transition into when this phase begins.
    pub music_track_id: String,
    /// Stage3D cue identifier triggered upon entering this phase.
    pub stage3d_cue_id: String,
}

/// Multi-phase boss encounter Saga tracker with deterministic forward transitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BossPhaseSaga {
    /// Active phase number.
    pub current_phase: u8,
    /// Ordered list of boss phase definitions.
    pub phases: Vec<BossPhaseSpec>,
}

impl BossPhaseSaga {
    /// Creates a boss Saga initialized at its first phase (defaulting to phase `1`).
    #[must_use]
    pub fn new(phases: Vec<BossPhaseSpec>) -> Self {
        let current_phase = phases.iter().map(|p| p.phase_number).min().unwrap_or(1);
        Self {
            current_phase,
            phases,
        }
    }

    /// Returns the currently active [`BossPhaseSpec`], if present.
    #[must_use]
    pub fn current_phase_spec(&self) -> Option<&BossPhaseSpec> {
        self.phases
            .iter()
            .find(|p| p.phase_number == self.current_phase)
    }

    /// Evaluates whether `current_hp` crosses into a later boss phase.
    ///
    /// Advances `current_phase` strictly forward to the highest eligible phase whose
    /// `hp_threshold >= current_hp` and returns that phase specification.
    pub fn evaluate_phase_transition(&mut self, current_hp: i32) -> Option<BossPhaseSpec> {
        let next = self
            .phases
            .iter()
            .filter(|phase| {
                phase.phase_number > self.current_phase && current_hp <= phase.hp_threshold
            })
            .max_by_key(|phase| phase.phase_number)
            .cloned()?;

        self.current_phase = next.phase_number;
        Some(next)
    }
}
