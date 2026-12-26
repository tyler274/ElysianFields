//! Canonical wild-card interaction axes, multiplayer political submodes, seat rotations,
//! oracle engines, and deterministic integer hashing helpers (`wasm32`-clean).

use serde::{Deserialize, Serialize};

/// Basis-point scale (`10_000` bps = `100.00%`).
pub const BPS_SCALE: u32 = 10_000;

/// FNV-1a 64-bit offset basis.
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV-1a 64-bit prime.
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// Computes a deterministic 64-bit FNV-1a digest.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// Computes a lowercase 16-character hexadecimal FNV-1a digest.
#[must_use]
pub fn fnv1a_hex(bytes: &[u8]) -> String {
    format!("{:016x}", fnv1a_64(bytes))
}

/// Computes a conservative integer floor ratio in basis points (`0..=10_000`).
#[must_use]
pub fn ratio_bps(numerator: usize, denominator: usize) -> u32 {
    if denominator == 0 {
        return 0;
    }
    let scaled = (numerator as u128).saturating_mul(u128::from(BPS_SCALE));
    let value = scaled / (denominator as u128);
    if value > u128::from(BPS_SCALE) {
        BPS_SCALE
    } else {
        value as u32
    }
}

/// The twelve orthogonal wild-card rules axes covered by the Commander permutation matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MechanicAxis {
    /// Copy effects and copyable values (CR 707).
    Copy,
    /// Exile-and-return flicker / blink object identity resets (CR 400.7).
    Blink,
    /// Merged permanent mutate stacks (CR 702.140 / CR 729).
    Mutate,
    /// Double-faced meld pairs combining into one permanent (CR 712).
    Meld,
    /// Nested recursive subgames and return hooks (CR 727).
    Subgame,
    /// Replacement effects and self-replacement ordering (CR 614 / CR 616).
    Replacement,
    /// Continuous-effect layers and dependency cycle breaking (CR 613).
    LayerConflict,
    /// Four-player political systems: Goad, Monarch, Initiative, and Vote.
    #[serde(rename = "4p_politics")]
    Politics4p,
    /// Commander zone-return tax and commander damage ledgers (CR 903.8 / CR 903.10).
    CommanderTax,
    /// Alternative casting costs including Overload, Evoke, Flashback, and free spells (CR 118.9).
    AltCost,
    /// Face-down permanents including Morph, Disguise, and Manifest (CR 701.34 / CR 702.37 / CR 708).
    MorphManifest,
    /// Phasing in/out without changing zones (CR 702.26).
    Phasing,
}

impl MechanicAxis {
    /// Total number of canonical mechanics axes (`12`).
    pub const COUNT: usize = 12;

    /// Canonical ordered list of all twelve mechanics axes.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Copy,
        Self::Blink,
        Self::Mutate,
        Self::Meld,
        Self::Subgame,
        Self::Replacement,
        Self::LayerConflict,
        Self::Politics4p,
        Self::CommanderTax,
        Self::AltCost,
        Self::MorphManifest,
        Self::Phasing,
    ];

    /// Stable snake-case identifier slug.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::Blink => "blink",
            Self::Mutate => "mutate",
            Self::Meld => "meld",
            Self::Subgame => "subgame",
            Self::Replacement => "replacement",
            Self::LayerConflict => "layer_conflict",
            Self::Politics4p => "4p_politics",
            Self::CommanderTax => "commander_tax",
            Self::AltCost => "alt_cost",
            Self::MorphManifest => "morph_manifest",
            Self::Phasing => "phasing",
        }
    }

    /// Zero-based canonical index (`0..12`).
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Copy => 0,
            Self::Blink => 1,
            Self::Mutate => 2,
            Self::Meld => 3,
            Self::Subgame => 4,
            Self::Replacement => 5,
            Self::LayerConflict => 6,
            Self::Politics4p => 7,
            Self::CommanderTax => 8,
            Self::AltCost => 9,
            Self::MorphManifest => 10,
            Self::Phasing => 11,
        }
    }

    /// Primary Comprehensive Rules anchor for this axis.
    #[must_use]
    pub const fn primary_cr(self) -> &'static str {
        match self {
            Self::Copy => "CR 707",
            Self::Blink => "CR 400.7",
            Self::Mutate => "CR 702.140",
            Self::Meld => "CR 712",
            Self::Subgame => "CR 727",
            Self::Replacement => "CR 614",
            Self::LayerConflict => "CR 613",
            Self::Politics4p => "CR 701.15/724/725/701.39",
            Self::CommanderTax => "CR 903.8",
            Self::AltCost => "CR 118.9",
            Self::MorphManifest => "CR 708",
            Self::Phasing => "CR 702.26",
        }
    }
}

/// The four multiplayer political submodes exercised under [`MechanicAxis::Politics4p`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PoliticsSubmode {
    /// Goad attack restriction (CR 701.15).
    Goad,
    /// Monarch designation and combat steal trigger (CR 724).
    Monarch,
    /// Initiative / Undercity venture progression (CR 725).
    Initiative,
    /// Voting / Council's Dilemma resolution (CR 701.39).
    Vote,
}

impl PoliticsSubmode {
    /// Total number of canonical 4-player political submodes (`4`).
    pub const COUNT: usize = 4;

    /// Canonical ordered list of all political submodes.
    pub const ALL: [Self; Self::COUNT] = [Self::Goad, Self::Monarch, Self::Initiative, Self::Vote];

    /// Stable identifier slug.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Goad => "goad",
            Self::Monarch => "monarch",
            Self::Initiative => "initiative",
            Self::Vote => "vote",
        }
    }

    /// Primary Comprehensive Rules reference.
    #[must_use]
    pub const fn primary_cr(self) -> &'static str {
        match self {
            Self::Goad => "CR 701.15",
            Self::Monarch => "CR 724",
            Self::Initiative => "CR 725",
            Self::Vote => "CR 701.39",
        }
    }
}

/// Four-player turn-order seat rotations aligned with `ef-commander-full-corpus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatRotation {
    /// Standard clockwise rotation `[0, 1, 2, 3]`.
    Clockwise0123,
    /// Reversed APNAP rotation `[0, 3, 2, 1]`.
    Reverse0321,
    /// Priority-shifted start `[1, 2, 3, 0]`.
    PriorityShift1230,
    /// Cross-table split rotation `[2, 0, 3, 1]`.
    SplitPod2031,
}

impl SeatRotation {
    /// Canonical ordered list of all four seat rotations.
    pub const ALL: [Self; 4] = [
        Self::Clockwise0123,
        Self::Reverse0321,
        Self::PriorityShift1230,
        Self::SplitPod2031,
    ];

    /// Stable identifier slug.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clockwise0123 => "clockwise_0123",
            Self::Reverse0321 => "reverse_0321",
            Self::PriorityShift1230 => "priority_shift_1230",
            Self::SplitPod2031 => "split_pod_2031",
        }
    }

    /// Concrete 4-seat permutation array.
    #[must_use]
    pub const fn permutation(self) -> [u8; 4] {
        match self {
            Self::Clockwise0123 => [0, 1, 2, 3],
            Self::Reverse0321 => [0, 3, 2, 1],
            Self::PriorityShift1230 => [1, 2, 3, 0],
            Self::SplitPod2031 => [2, 0, 3, 1],
        }
    }
}

/// External differential rules oracles aligned with `ef-xmage-log-oracle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OracleEngine {
    /// XMage Java `CardTestPlayerBase` / `CardTestMultiPlayerBase` test oracle.
    Xmage,
    /// Card-Forge headless simulation log oracle.
    Forge,
    /// MTGO / MORT transcript oracle.
    Mtgo,
    /// Cockatrice text replay cross-check oracle.
    Cockatrice,
}

impl OracleEngine {
    /// Primary three differential parity oracles required by the monotonic ratchet.
    pub const PRIMARY_PARITY: [Self; 3] = [Self::Xmage, Self::Forge, Self::Mtgo];

    /// All supported external oracle engines including Cockatrice cross-checks.
    pub const ALL: [Self; 4] = [Self::Xmage, Self::Forge, Self::Mtgo, Self::Cockatrice];

    /// Stable identifier slug.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Xmage => "xmage",
            Self::Forge => "forge",
            Self::Mtgo => "mtgo",
            Self::Cockatrice => "cockatrice",
        }
    }
}
