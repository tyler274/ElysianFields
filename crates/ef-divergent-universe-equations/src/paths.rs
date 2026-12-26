//! Twelve Divergent Universe Path resonances with early-book spoiler gating.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Spoiler-safety horizon controlling which path names and occurrences may appear.
#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum SpoilerTier {
    /// Safe for early chapters and volumes; hides late-series resonant labels.
    #[default]
    EarlyBook,
    /// Safe for mid-series volumes once intermediate lore is established.
    MidBook,
    /// Full catalog unlocked with late-series resonance terminology enabled.
    Full,
}

/// The twelve Path resonances supported by the Divergent Universe Equation engine.
///
/// The first ten paths correspond directly to the core roguelike `HsrPath` set;
/// [`Self::Trailblaze`] and [`Self::Voracity`] extend the roster to twelve while
/// keeping early-book labels strictly spoiler-safe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PathId {
    /// Shields, damage mitigation, and counter-quake retaliation.
    Preservation,
    /// Freeze control, dissociation, and memory echo amplification.
    Remembrance,
    /// Damage over time, debuff stacking, and break vulnerability.
    Nihility,
    /// Healing, overflow conversion, and restorative sustain.
    Abundance,
    /// Single-target precision, critical surge, and action advance.
    Hunt,
    /// High-risk damage scaling and vitality-sacrifice synergies.
    Destruction,
    /// Follow-up attacks, dice variance, and chaotic combo triggers.
    Elation,
    /// Basic-attack economy, skill-point surge, and spore growth.
    Propagation,
    /// Ultimate cycling, energy refunds, and multi-target bursts.
    Erudition,
    /// Weakness break efficiency and squad rhythm coordination.
    Harmony,
    /// Expedition momentum, map flexibility, and cross-path bridging.
    Trailblaze,
    /// Consumption-driven escalation kept strictly spoiler-safe in early books.
    Voracity,
}

impl PathId {
    /// All twelve paths in canonical deterministic order.
    pub const ALL: [Self; 12] = [
        Self::Preservation,
        Self::Remembrance,
        Self::Nihility,
        Self::Abundance,
        Self::Hunt,
        Self::Destruction,
        Self::Elation,
        Self::Propagation,
        Self::Erudition,
        Self::Harmony,
        Self::Trailblaze,
        Self::Voracity,
    ];

    /// Total number of Path resonances modeled by this engine.
    pub const COUNT: usize = Self::ALL.len();

    /// Stable lowercase ASCII slug suitable for digests and serialization keys.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Preservation => "preservation",
            Self::Remembrance => "remembrance",
            Self::Nihility => "nihility",
            Self::Abundance => "abundance",
            Self::Hunt => "hunt",
            Self::Destruction => "destruction",
            Self::Elation => "elation",
            Self::Propagation => "propagation",
            Self::Erudition => "erudition",
            Self::Harmony => "harmony",
            Self::Trailblaze => "trailblaze",
            Self::Voracity => "voracity",
        }
    }

    /// Canonical display label filtered to respect `tier`.
    ///
    /// In [`SpoilerTier::EarlyBook`] and [`SpoilerTier::MidBook`], [`Self::Voracity`]
    /// renders only its early-book-safe name without late-series resonance terms.
    #[must_use]
    pub const fn display_name(self, tier: SpoilerTier) -> &'static str {
        match self {
            Self::Preservation => "Preservation",
            Self::Remembrance => "Remembrance",
            Self::Nihility => "Nihility",
            Self::Abundance => "Abundance",
            Self::Hunt => "Hunt",
            Self::Destruction => "Destruction",
            Self::Elation => "Elation",
            Self::Propagation => "Propagation",
            Self::Erudition => "Erudition",
            Self::Harmony => "Harmony",
            Self::Trailblaze => "Trailblaze",
            Self::Voracity => match tier {
                SpoilerTier::EarlyBook | SpoilerTier::MidBook => "Voracity",
                SpoilerTier::Full => "Voracity / Finality",
            },
        }
    }

    /// Minimum spoiler tier required to unlock this path's full resonance lore.
    #[must_use]
    pub const fn min_spoiler_tier(self) -> SpoilerTier {
        match self {
            Self::Preservation
            | Self::Remembrance
            | Self::Nihility
            | Self::Abundance
            | Self::Hunt
            | Self::Destruction
            | Self::Elation
            | Self::Propagation
            | Self::Erudition
            | Self::Harmony
            | Self::Trailblaze
            | Self::Voracity => SpoilerTier::EarlyBook,
        }
    }

    /// Returns whether this path is safe to display under `max_tier`.
    #[must_use]
    pub const fn is_safe_for(self, max_tier: SpoilerTier) -> bool {
        (self.min_spoiler_tier() as u8) <= (max_tier as u8)
    }

    /// Short mechanical signature summarizing this path's resonance role.
    #[must_use]
    pub const fn resonance_signature(self) -> &'static str {
        match self {
            Self::Preservation => "Fortify shields and discharge quake retaliation.",
            Self::Remembrance => "Apply frost lock and trigger memory echo bursts.",
            Self::Nihility => "Stack attrition debuffs and amplify break damage.",
            Self::Abundance => "Restore vitality and convert overflow into shields.",
            Self::Hunt => "Advance turn priority and chain decisive strikes.",
            Self::Destruction => "Trade safety margins for escalating burst output.",
            Self::Elation => "Trigger bonus follow-up chains after key actions.",
            Self::Propagation => "Multiply basic strikes and seed spore charges.",
            Self::Erudition => "Refund charge energy to cycle ultimates rapidly.",
            Self::Harmony => "Synchronize squad tempo and shatter defenses.",
            Self::Trailblaze => "Bridge neighboring paths and sustain route momentum.",
            Self::Voracity => "Devour spare resources to fuel steep risk-reward scaling.",
        }
    }

    /// Returns the matching canonical name for the ten-path core roguelike engine,
    /// or `None` for the two extended paths ([`Self::Trailblaze`], [`Self::Voracity`]).
    #[must_use]
    pub const fn core_roguelike_path_name(self) -> Option<&'static str> {
        match self {
            Self::Preservation => Some("Preservation"),
            Self::Remembrance => Some("Remembrance"),
            Self::Nihility => Some("Nihility"),
            Self::Abundance => Some("Abundance"),
            Self::Hunt => Some("Hunt"),
            Self::Destruction => Some("Destruction"),
            Self::Elation => Some("Elation"),
            Self::Propagation => Some("Propagation"),
            Self::Erudition => Some("Erudition"),
            Self::Harmony => Some("Harmony"),
            Self::Trailblaze | Self::Voracity => None,
        }
    }
}

impl fmt::Display for PathId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name(SpoilerTier::EarlyBook))
    }
}

/// Resonance formation milestones unlocked by accumulating weighted blessings on a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ResonanceStage {
    /// Below the first threshold (`0..=2` weighted blessings).
    Unawakened,
    /// Primary Path Resonance unlocked (`3..=5` weighted blessings).
    Awakened,
    /// Enhanced Resonance Formation unlocked (`6..=8` weighted blessings).
    Formed,
    /// Peak Resonance Overdrive unlocked (`9+` weighted blessings).
    Overdrive,
}

impl ResonanceStage {
    /// Threshold for [`Self::Awakened`].
    pub const AWAKENED_WEIGHT: u32 = 3;
    /// Threshold for [`Self::Formed`].
    pub const FORMED_WEIGHT: u32 = 6;
    /// Threshold for [`Self::Overdrive`].
    pub const OVERDRIVE_WEIGHT: u32 = 9;

    /// Computes the resonance stage for a path's accumulated blessing weight.
    #[must_use]
    pub const fn from_weight(weight: u32) -> Self {
        if weight >= Self::OVERDRIVE_WEIGHT {
            Self::Overdrive
        } else if weight >= Self::FORMED_WEIGHT {
            Self::Formed
        } else if weight >= Self::AWAKENED_WEIGHT {
            Self::Awakened
        } else {
            Self::Unawakened
        }
    }

    /// Damage or synergy bonus in basis points granted by this resonance stage.
    #[must_use]
    pub const fn bonus_bps(self) -> u32 {
        match self {
            Self::Unawakened => 0,
            Self::Awakened => 500,
            Self::Formed => 1_200,
            Self::Overdrive => 2_200,
        }
    }
}

/// Computed resonance status for one of the twelve paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathResonanceStatus {
    /// Path evaluated.
    pub path: PathId,
    /// Spoiler-safe label for the active run tier.
    pub label: String,
    /// Accumulated weighted blessing count on this path.
    pub weight: u32,
    /// Unlocked resonance stage derived from `weight`.
    pub stage: ResonanceStage,
    /// Basis-point bonus conferred by `stage`.
    pub bonus_bps: u32,
}
