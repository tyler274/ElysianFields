//! Typed interop conversions between this crate and `ef-roguelike-core`.

use ef_roguelike_core::{
    Curio as CoreCurio, CurioKind as CoreCurioKind, EquationStatus as CoreEquationStatus,
    HsrPath as CoreHsrPath, ThresholdProtocol,
};

use crate::ascension::AscensionLevel;
use crate::curios::{Curio, CurioPolarity};
use crate::equations::EquationActivation;
use crate::paths::PathId;

impl PathId {
    /// Converts this path into its matching `ef_roguelike_core::HsrPath`, or
    /// `None` for the two extended paths ([`Self::Trailblaze`], [`Self::Voracity`]).
    #[must_use]
    pub const fn to_core_hsr_path(self) -> Option<CoreHsrPath> {
        match self {
            Self::Preservation => Some(CoreHsrPath::Preservation),
            Self::Remembrance => Some(CoreHsrPath::Remembrance),
            Self::Nihility => Some(CoreHsrPath::Nihility),
            Self::Abundance => Some(CoreHsrPath::Abundance),
            Self::Hunt => Some(CoreHsrPath::Hunt),
            Self::Destruction => Some(CoreHsrPath::Destruction),
            Self::Elation => Some(CoreHsrPath::Elation),
            Self::Propagation => Some(CoreHsrPath::Propagation),
            Self::Erudition => Some(CoreHsrPath::Erudition),
            Self::Harmony => Some(CoreHsrPath::Harmony),
            Self::Trailblaze | Self::Voracity => None,
        }
    }

    /// Converts an `ef_roguelike_core::HsrPath` into the matching [`PathId`].
    #[must_use]
    pub const fn from_core_hsr_path(path: CoreHsrPath) -> Self {
        match path {
            CoreHsrPath::Destruction => Self::Destruction,
            CoreHsrPath::Preservation => Self::Preservation,
            CoreHsrPath::Hunt => Self::Hunt,
            CoreHsrPath::Abundance => Self::Abundance,
            CoreHsrPath::Nihility => Self::Nihility,
            CoreHsrPath::Elation => Self::Elation,
            CoreHsrPath::Harmony => Self::Harmony,
            CoreHsrPath::Erudition => Self::Erudition,
            CoreHsrPath::Remembrance => Self::Remembrance,
            CoreHsrPath::Propagation => Self::Propagation,
        }
    }
}

impl EquationActivation {
    /// Projects this activation state into `ef_roguelike_core::EquationStatus`.
    #[must_use]
    pub const fn to_core_status(self) -> CoreEquationStatus {
        match self {
            Self::Dormant { .. } => CoreEquationStatus::Dormant,
            Self::Active { .. } => CoreEquationStatus::Active,
            Self::Expanded { .. } => CoreEquationStatus::Expanded,
        }
    }
}

impl AscensionLevel {
    /// Maps this `A0`–`A20` Ascension tier to the equivalent `ef_roguelike_core::ThresholdProtocol` (`0..=8`).
    #[must_use]
    pub fn to_threshold_protocol(self) -> ThresholdProtocol {
        ThresholdProtocol::new(self.modifiers().threshold_protocol_equiv).unwrap_or_default()
    }
}

impl Curio {
    /// Projects this curio into the compact `ef_roguelike_core::Curio` representation.
    ///
    /// Weighted curios targeting an extended path without a core `HsrPath`
    /// equivalent degrade cleanly to `CurioKind::Standard`.
    #[must_use]
    pub fn to_core_curio(&self) -> CoreCurio {
        let kind = match self.polarity {
            CurioPolarity::Standard { .. } | CurioPolarity::Fragile { .. } => {
                CoreCurioKind::Standard
            }
            CurioPolarity::Weighted { target_path, .. } => match target_path.to_core_hsr_path() {
                Some(core_path) => CoreCurioKind::Weighted {
                    target_path: core_path,
                },
                None => CoreCurioKind::Standard,
            },
            CurioPolarity::Negative { .. } => CoreCurioKind::Negative,
        };

        CoreCurio {
            id: self.id.as_str().to_owned(),
            name: self.name.clone(),
            kind,
            summary: self.summary.clone(),
        }
    }
}
