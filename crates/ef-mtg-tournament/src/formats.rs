//! 14-format multiplayer Commander and constructed tournament format specifications.
//!
//! Defines [`TournamentFormat`], [`FormatSpec`], and deterministic lookup helpers
//! anchored to Magic: The Gathering Comprehensive Rules citations.

use std::fmt;

use serde::{Deserialize, Serialize};

/// All 14 tournament and multiplayer formats covered by `ef-mtg-tournament`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TournamentFormat {
    /// Four-player free-for-all Commander (CR 903).
    Commander4p,
    /// Three-player free-for-all Commander (CR 903).
    Commander3p,
    /// Five-player Star / Pentagram Commander (CR 808.1, CR 903).
    Commander5pStar,
    /// Six-player Grand Melee Commander with range of influence 1 (CR 801.2, CR 807.1, CR 903).
    Commander6pGrandMelee,
    /// Four-player high-velocity competitive Commander (CR 903).
    CompetitiveEdh4p,
    /// Two-player 1v1 Duel Commander, Best-of-3 (CR 103.3, CR 903).
    DuelCommander1v1,
    /// Four-player Pauper Commander with 30 life and 16 commander damage threshold.
    PauperEdh4p,
    /// Four-player Brawl with 30 life and 60-card decks (no commander damage loss).
    Brawl4p,
    /// Two-team Two-Headed Giant (2v2) with shared 30 life and 15 poison threshold (CR 810).
    TwoHeadedGiant2v2,
    /// One-vs-three Archenemy with Scheme deck (CR 904).
    Archenemy1v3,
    /// Four-player Planechase Commander with shared Planar deck and die (CR 901, CR 903).
    PlanechaseEdh4p,
    /// Six-player Emperor teams (3v3) with limited range of influence (CR 801, CR 809).
    Emperor3v3,
    /// Four-player Oathbreaker with 20 life and 60-card decks (CR 903 variant).
    Oathbreaker4p,
    /// Two-player constructed Best-of-3 match (CR 100.2a, CR 103.3, CR 104.2a).
    ConstructedBo3,
}

impl TournamentFormat {
    /// Canonical snake_case identifier for reports and hashes.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Commander4p => "commander_4p",
            Self::Commander3p => "commander_3p",
            Self::Commander5pStar => "commander_5p_star",
            Self::Commander6pGrandMelee => "commander_6p_grand_melee",
            Self::CompetitiveEdh4p => "competitive_edh_4p",
            Self::DuelCommander1v1 => "duel_commander_1v1",
            Self::PauperEdh4p => "pauper_edh_4p",
            Self::Brawl4p => "brawl_4p",
            Self::TwoHeadedGiant2v2 => "two_headed_giant_2v2",
            Self::Archenemy1v3 => "archenemy_1v3",
            Self::PlanechaseEdh4p => "planechase_edh_4p",
            Self::Emperor3v3 => "emperor_3v3",
            Self::Oathbreaker4p => "oathbreaker_4p",
            Self::ConstructedBo3 => "constructed_bo3",
        }
    }
}

impl fmt::Display for TournamentFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Complete rule specification for a single [`TournamentFormat`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatSpec {
    /// Target format variant.
    pub format: TournamentFormat,
    /// Total seated players at one table.
    pub seat_count: usize,
    /// Default starting life total (Archenemy's solo seat starts at 40).
    pub starting_life: i32,
    /// Single-commander lethal combat damage threshold, if active.
    pub commander_damage_threshold: Option<u32>,
    /// Required total deck size including any command-zone cards.
    pub deck_size: usize,
    /// Optional CR 801 range of influence limit (`None` means unlimited).
    pub range_of_influence: Option<usize>,
    /// Number of games in a match (`1` for single-game pods, `3` for Best-of-3).
    pub best_of: u8,
    /// Primary Comprehensive Rules references governing this format.
    pub cr_refs: Vec<String>,
}

/// Returns all 14 tournament formats in deterministic canonical order.
#[must_use]
pub const fn all_tournament_formats() -> [TournamentFormat; 14] {
    [
        TournamentFormat::Commander4p,
        TournamentFormat::Commander3p,
        TournamentFormat::Commander5pStar,
        TournamentFormat::Commander6pGrandMelee,
        TournamentFormat::CompetitiveEdh4p,
        TournamentFormat::DuelCommander1v1,
        TournamentFormat::PauperEdh4p,
        TournamentFormat::Brawl4p,
        TournamentFormat::TwoHeadedGiant2v2,
        TournamentFormat::Archenemy1v3,
        TournamentFormat::PlanechaseEdh4p,
        TournamentFormat::Emperor3v3,
        TournamentFormat::Oathbreaker4p,
        TournamentFormat::ConstructedBo3,
    ]
}

/// Builds the canonical [`FormatSpec`] for `format`.
#[must_use]
pub fn format_spec(format: TournamentFormat) -> FormatSpec {
    match format {
        TournamentFormat::Commander4p => FormatSpec {
            format,
            seat_count: 4,
            starting_life: 40,
            commander_damage_threshold: Some(21),
            deck_size: 100,
            range_of_influence: None,
            best_of: 1,
            cr_refs: refs(&["CR 800.4a", "CR 903.5a", "CR 903.7", "CR 903.10a"]),
        },
        TournamentFormat::Commander3p => FormatSpec {
            format,
            seat_count: 3,
            starting_life: 40,
            commander_damage_threshold: Some(21),
            deck_size: 100,
            range_of_influence: None,
            best_of: 1,
            cr_refs: refs(&["CR 800.4a", "CR 903.5a", "CR 903.7", "CR 903.10a"]),
        },
        TournamentFormat::Commander5pStar => FormatSpec {
            format,
            seat_count: 5,
            starting_life: 40,
            commander_damage_threshold: Some(21),
            deck_size: 100,
            range_of_influence: None,
            best_of: 1,
            cr_refs: refs(&["CR 800.4a", "CR 808.1", "CR 903.7", "CR 903.10a"]),
        },
        TournamentFormat::Commander6pGrandMelee => FormatSpec {
            format,
            seat_count: 6,
            starting_life: 40,
            commander_damage_threshold: Some(21),
            deck_size: 100,
            range_of_influence: Some(1),
            best_of: 1,
            cr_refs: refs(&["CR 800.4a", "CR 801.2", "CR 807.1", "CR 903.10a"]),
        },
        TournamentFormat::CompetitiveEdh4p => FormatSpec {
            format,
            seat_count: 4,
            starting_life: 40,
            commander_damage_threshold: Some(21),
            deck_size: 100,
            range_of_influence: None,
            best_of: 1,
            cr_refs: refs(&["CR 104.4b", "CR 800.4a", "CR 903.7", "CR 903.10a"]),
        },
        TournamentFormat::DuelCommander1v1 => FormatSpec {
            format,
            seat_count: 2,
            starting_life: 20,
            commander_damage_threshold: Some(21),
            deck_size: 100,
            range_of_influence: None,
            best_of: 3,
            cr_refs: refs(&["CR 103.3", "CR 104.2a", "CR 903.5a", "CR 903.10a"]),
        },
        TournamentFormat::PauperEdh4p => FormatSpec {
            format,
            seat_count: 4,
            starting_life: 30,
            commander_damage_threshold: Some(16),
            deck_size: 100,
            range_of_influence: None,
            best_of: 1,
            cr_refs: refs(&["CR 800.4a", "CR 903.5a", "CR 903.10a"]),
        },
        TournamentFormat::Brawl4p => FormatSpec {
            format,
            seat_count: 4,
            starting_life: 30,
            commander_damage_threshold: None,
            deck_size: 60,
            range_of_influence: None,
            best_of: 1,
            cr_refs: refs(&["CR 800.4a", "CR 903.1", "CR 903.12"]),
        },
        TournamentFormat::TwoHeadedGiant2v2 => FormatSpec {
            format,
            seat_count: 4,
            starting_life: 30,
            commander_damage_threshold: None,
            deck_size: 60,
            range_of_influence: None,
            best_of: 1,
            cr_refs: refs(&["CR 800.4a", "CR 810.4", "CR 810.9", "CR 810.9g"]),
        },
        TournamentFormat::Archenemy1v3 => FormatSpec {
            format,
            seat_count: 4,
            starting_life: 20,
            commander_damage_threshold: None,
            deck_size: 60,
            range_of_influence: None,
            best_of: 1,
            cr_refs: refs(&["CR 800.4a", "CR 904.2", "CR 904.4", "CR 904.9"]),
        },
        TournamentFormat::PlanechaseEdh4p => FormatSpec {
            format,
            seat_count: 4,
            starting_life: 40,
            commander_damage_threshold: Some(21),
            deck_size: 100,
            range_of_influence: None,
            best_of: 1,
            cr_refs: refs(&["CR 800.4a", "CR 901.3", "CR 901.8", "CR 901.9", "CR 903.7"]),
        },
        TournamentFormat::Emperor3v3 => FormatSpec {
            format,
            seat_count: 6,
            starting_life: 20,
            commander_damage_threshold: None,
            deck_size: 60,
            range_of_influence: Some(1),
            best_of: 1,
            cr_refs: refs(&["CR 800.4a", "CR 801.2", "CR 809.4", "CR 809.5"]),
        },
        TournamentFormat::Oathbreaker4p => FormatSpec {
            format,
            seat_count: 4,
            starting_life: 20,
            commander_damage_threshold: None,
            deck_size: 60,
            range_of_influence: None,
            best_of: 1,
            cr_refs: refs(&["CR 800.4a", "CR 903.1", "CR 903.3"]),
        },
        TournamentFormat::ConstructedBo3 => FormatSpec {
            format,
            seat_count: 2,
            starting_life: 20,
            commander_damage_threshold: None,
            deck_size: 60,
            range_of_influence: None,
            best_of: 3,
            cr_refs: refs(&["CR 100.2a", "CR 103.3", "CR 104.2a"]),
        },
    }
}

fn refs(items: &[&str]) -> Vec<String> {
    items.iter().map(|&s| s.to_owned()).collect()
}
