//! Twelve built-in procedural `.asc` reference gemstone cuts.

use serde::{Deserialize, Serialize};

use crate::format::{GemDesign, GemFormatError, parse_asc};

/// Twelve canonical procedural reference cuts bundled with `bevy-gemcut-core`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PresetCut {
    RoundBrilliant,
    Emerald,
    Asscher,
    Cushion,
    Marquise,
    Trillion,
    Radiant,
    Princess,
    HexStar,
    EightPointStar,
    Octagon,
    Briolette,
}

impl PresetCut {
    /// Complete ordered list of all twelve built-in reference cuts.
    pub const ALL: [Self; 12] = [
        Self::RoundBrilliant,
        Self::Emerald,
        Self::Asscher,
        Self::Cushion,
        Self::Marquise,
        Self::Trillion,
        Self::Radiant,
        Self::Princess,
        Self::HexStar,
        Self::EightPointStar,
        Self::Octagon,
        Self::Briolette,
    ];

    /// Stable snake-case identifier.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::RoundBrilliant => "round_brilliant",
            Self::Emerald => "emerald",
            Self::Asscher => "asscher",
            Self::Cushion => "cushion",
            Self::Marquise => "marquise",
            Self::Trillion => "trillion",
            Self::Radiant => "radiant",
            Self::Princess => "princess",
            Self::HexStar => "hex_star",
            Self::EightPointStar => "eight_point_star",
            Self::Octagon => "octagon",
            Self::Briolette => "briolette",
        }
    }

    /// Human-readable display name.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::RoundBrilliant => "Round Brilliant",
            Self::Emerald => "Emerald",
            Self::Asscher => "Asscher",
            Self::Cushion => "Cushion",
            Self::Marquise => "Marquise",
            Self::Trillion => "Trillion",
            Self::Radiant => "Radiant",
            Self::Princess => "Princess",
            Self::HexStar => "Hex Star",
            Self::EightPointStar => "8-Point Star",
            Self::Octagon => "Octagon",
            Self::Briolette => "Briolette",
        }
    }

    /// Returns the procedural GemCAD `.asc` source text for this preset.
    #[must_use]
    pub fn to_asc(self) -> &'static str {
        match self {
            Self::RoundBrilliant => ROUND_BRILLIANT_ASC,
            Self::Emerald => EMERALD_ASC,
            Self::Asscher => ASSCHER_ASC,
            Self::Cushion => CUSHION_ASC,
            Self::Marquise => MARQUISE_ASC,
            Self::Trillion => TRILLION_ASC,
            Self::Radiant => RADIANT_ASC,
            Self::Princess => PRINCESS_ASC,
            Self::HexStar => HEX_STAR_ASC,
            Self::EightPointStar => EIGHT_POINT_STAR_ASC,
            Self::Octagon => OCTAGON_ASC,
            Self::Briolette => BRIOLETTE_ASC,
        }
    }

    /// Parses this preset's `.asc` diagram into a [`GemDesign`].
    pub fn to_design(self) -> Result<GemDesign, GemFormatError> {
        parse_asc(self.to_asc())
    }
}

const ROUND_BRILLIANT_ASC: &str = "\
GemCad 5.1
g 96 0
y 8 y
I 2.417
H Standard Round Brilliant (57 facets)
a 90 1 3
n Girdle
a -41 0.67115 0
n Pavilion Main
a -43 0.6966 3
n Lower Girdle
a 34.5 0.5829 0
n Crown Main
a 41 0.67115 3
n Upper Girdle
a 22 0.5084 6
n Star
a 0 0.322 0
n Table
G Ideal Tolkowsky-inspired proportions for high-RI isotropic stones.
";

const EMERALD_ASC: &str = "\
GemCad 5.1
g 96 0
y 2 y
I 1.577
H Classic Rectangular Emerald Step Cut
a 90 0.85 0
n Girdle Sides
a 90 1.25 24
n Girdle Ends
a 90 1.30 12
n Corner Bevels
a -43 0.595 0
n Pavilion Tier 1
a -43 0.868 24
n Pavilion End Tier 1
a -39 0.562 0
n Pavilion Tier 2
a -39 0.822 24
n Pavilion End Tier 2
a 38 0.542 0
n Crown Tier 1
a 38 0.788 24
n Crown End Tier 1
a 28 0.495 0
n Crown Tier 2
a 28 0.710 24
n Crown End Tier 2
a 0 0.340 0
n Table
G Step cut with truncated corners calibrated for emerald.
";

const ASSCHER_ASC: &str = "\
GemCad 5.1
g 96 0
y 4 y
I 2.417
H Square Asscher Step Cut
a 90 1.0 0
n Girdle
a 90 1.22 12
n Corner Girdle
a -44 0.709 0
n Pavilion Step 1
a -40 0.663 0
n Pavilion Step 2
a -44 0.862 12
n Pavilion Corner
a 38 0.632 0
n Crown Step 1
a 29 0.558 0
n Crown Step 2
a 36 0.768 12
n Crown Corner
a 0 0.380 0
n Table
G Deep square step cut with prominent corner facets.
";

const CUSHION_ASC: &str = "\
GemCad 5.1
g 96 0
y 4 y
I 2.150
H Antique Cushion Brilliant
a 90 1.0 0
n Girdle Flats
a 90 1.06 6
n Girdle Shoulders
a 90 1.14 12
n Girdle Corners
a -42 0.684 0
n Pavilion Main
a -44 0.755 6
n Pavilion Break
a -41 0.775 12
n Pavilion Corner
a 35 0.590 0
n Crown Main
a 38 0.672 6
n Crown Break
a 24 0.530 12
n Crown Star
a 0 0.350 0
n Table
G Soft rounded-square outline combining brilliant sparkle and pillow symmetry.
";

const MARQUISE_ASC: &str = "\
GemCad 5.1
g 96 0
y 2 y
I 2.417
H Elongated Marquise Brilliant
a 90 0.68 0
n Waist Girdle
a 90 0.82 8
n Belly Girdle
a 90 1.08 16
n Shoulder Girdle
a 90 1.38 22
n Point Girdle
a -41 0.461 0
n Pavilion Waist
a -42 0.570 8
n Pavilion Belly
a -44 0.775 16
n Pavilion Shoulder
a 34 0.397 0
n Crown Waist
a 35 0.490 8
n Crown Belly
a 37 0.675 16
n Table
a 0 0.250 0
G Boat-shaped marquise profile with 2:1 length-to-width ratio.
";

const TRILLION_ASC: &str = "\
GemCad 5.1
g 96 0
y 3 y
I 1.925
H Triangular Trillion Brilliant
a 90 0.72 0
n Side Girdle
a 90 0.86 6
n Shoulder Girdle
a 90 1.05 12
n Corner Girdle
a -42 0.497 0
n Pavilion Main
a -43 0.606 6
n Pavilion Break
a -44 0.745 12
n Pavilion Corner
a 36 0.440 0
n Crown Main
a 37 0.534 6
n Crown Break
a 23 0.415 12
n Crown Star
a 0 0.285 0
n Table
G Three-fold triangular brilliant cut.
";

const RADIANT_ASC: &str = "\
GemCad 5.1
g 96 0
y 2 y
I 1.830
H Rectangular Radiant Mixed Cut
a 90 0.85 0
n Side Girdle
a 90 1.18 24
n End Girdle
a 90 1.24 12
n Corner Girdle
a -42 0.584 0
n Pavilion Side Main
a -42 0.806 24
n Pavilion End Main
a -43 0.860 12
n Pavilion Corner
a 35 0.504 0
n Crown Side
a 35 0.692 24
n Crown End
a 38 0.780 12
n Crown Corner
a 0 0.310 0
n Table
G Cropped rectangular outline with brilliant-inspired facet placement.
";

const PRINCESS_ASC: &str = "\
GemCad 5.1
g 96 0
y 4 y
I 2.417
H Square Princess Cut
a 90 1.0 0
n Side Girdle
a -43 0.697 0
n Pavilion Main
a -41 0.678 6
n Pavilion Chevron
a 36 0.604 0
n Crown Main
a 39 0.654 6
n Crown Break
a 0 0.335 0
n Table
G Sharp-cornered square modified brilliant.
";

const HEX_STAR_ASC: &str = "\
GemCad 5.1
g 96 0
y 6 y
I 1.762
H Six-Fold Hex Star Cut
a 90 1.0 0
n Hex Girdle
a -42 0.684 0
n Pavilion Main
a -44 0.710 4
n Pavilion Star
a 36 0.604 0
n Crown Main
a 24 0.520 4
n Crown Star
a 0 0.320 0
n Table
G Hexagonal six-fold star symmetry.
";

const EIGHT_POINT_STAR_ASC: &str = "\
GemCad 5.1
g 96 0
y 8 y
I 2.417
H Eight-Point Star Cut
a 90 1.0 0
n Star Girdle A
a 90 1.02 6
n Star Girdle B
a -41 0.671 0
n Pavilion Primary
a -43 0.699 6
n Pavilion Secondary
a 34 0.576 0
n Crown Primary
a 38 0.638 6
n Crown Secondary
a 21 0.496 3
n Crown Star
a 0 0.318 0
n Table
G Alternating sixteen-point star geometry with eight-fold mirror symmetry.
";

const OCTAGON_ASC: &str = "\
GemCad 5.1
g 96 0
y 8 y
I 1.770
H Classic Octagonal Cut
a 90 1.0 0
n Octagon Girdle
a -42 0.684 0
n Pavilion Step 1
a -38 0.640 0
n Pavilion Step 2
a 37 0.618 0
n Crown Step 1
a 27 0.530 0
n Crown Step 2
a 0 0.345 0
n Table
G Balanced eight-sided step-brilliant octagon.
";

const BRIOLETTE_ASC: &str = "\
GemCad 5.1
g 96 0
y 8 y
I 1.925
H Double-Ended Briolette Drop
a 90 0.72 0
n Waist Band
a -62 0.660 0
n Lower Body
a -38 0.630 0
n Lower Tip
a 62 0.660 0
n Upper Body
a 38 0.630 0
n Upper Shoulder
a 0 0.560 0
n Apex Cap
G Elongated faceted drop with full-round symmetry.
";
