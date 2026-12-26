use serde::{Deserialize, Serialize};
use std::fmt;

use crate::types::{CardRole, DeckCard, VaultDeck, normalize_card_name};

/// Commander Power-Level Bracket (1 = Exhibition, 5 = cEDH).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Bracket {
    Exhibition1,
    Core2,
    Upgraded3,
    Optimized4,
    Cedh5,
}

impl Bracket {
    /// Numeric bracket tier in `1..=5`.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Exhibition1 => 1,
            Self::Core2 => 2,
            Self::Upgraded3 => 3,
            Self::Optimized4 => 4,
            Self::Cedh5 => 5,
        }
    }

    /// Short canonical label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Exhibition1 => "Exhibition (Bracket 1)",
            Self::Core2 => "Core (Bracket 2)",
            Self::Upgraded3 => "Upgraded (Bracket 3)",
            Self::Optimized4 => "Optimized (Bracket 4)",
            Self::Cedh5 => "cEDH (Bracket 5)",
        }
    }

    /// Short table-talk summary description.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::Exhibition1 => "Theme-first casual build with minimal acceleration or tutors.",
            Self::Core2 => "Preconstructed-strength baseline with balanced synergy and pacing.",
            Self::Upgraded3 => "Focused upgrades, light tutors, or isolated Game Changers.",
            Self::Optimized4 => {
                "High-power engine with dense fast mana, tutors, or free interaction."
            }
            Self::Cedh5 => {
                "Competitive meta build tuned for speed, compact combos, and stack wars."
            }
        }
    }
}

impl fmt::Display for Bracket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Quantitative counts backing a [`BracketEstimate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BracketFactors {
    pub fast_mana: u32,
    pub tutors: u32,
    pub free_interaction: u32,
    pub extra_turns: u32,
    pub mass_land_denial: u32,
    pub game_changers: u32,
    pub combo_pieces: u32,
    /// Mean mana value of non-land cards scaled by 100 (e.g. 245 = 2.45).
    pub avg_nonland_mv_x100: u32,
    pub deck_size: u32,
    pub land_count: u32,
}

/// Human-readable explanation line for one factor contributing to a bracket tier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BracketReason {
    pub factor: String,
    pub count: u32,
    pub impact: String,
}

/// Full Commander Power-Level Bracket estimate with factor breakdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BracketEstimate {
    pub bracket: Bracket,
    pub score: u32,
    pub factors: BracketFactors,
    pub reasons: Vec<BracketReason>,
}

const FAST_MANA_NAMES: &[&str] = &[
    "sol ring",
    "mana crypt",
    "mana vault",
    "chrome mox",
    "mox diamond",
    "mox opal",
    "mox amber",
    "lotus petal",
    "jeweled lotus",
    "ancient tomb",
    "dark ritual",
    "cabal ritual",
    "rite of flame",
    "simian spirit guide",
    "elvish spirit guide",
    "grim monolith",
    "lion's eye diamond",
    "mana drain",
    "carpet of flowers",
    "gaea's cradle",
    "serra's sanctum",
];

const TUTOR_NAMES: &[&str] = &[
    "demonic tutor",
    "vampiric tutor",
    "imperial seal",
    "mystical tutor",
    "enlightened tutor",
    "worldly tutor",
    "gamble",
    "survival of the fittest",
    "chord of calling",
    "finale of devastation",
    "diabolic intent",
    "eldritch evolution",
    "neoform",
    "green sun's zenith",
    "natural order",
    "tainted pact",
    "demonic consultation",
    "spellseeker",
    "ranger-captain of eos",
    "merchant scroll",
    "wishclaw talisman",
    "grim tutor",
];

const FREE_INTERACTION_NAMES: &[&str] = &[
    "force of will",
    "force of negation",
    "fierce guardianship",
    "deflecting swat",
    "deadly rollick",
    "flawless maneuver",
    "obscuring haze",
    "pact of negation",
    "flusterstorm",
    "mental misstep",
    "mindbreak trap",
    "snuff out",
    "submerge",
    "misdirection",
    "commune with force",
];

const EXTRA_TURN_NAMES: &[&str] = &[
    "time warp",
    "temporal manipulation",
    "capture of jingzhou",
    "expropriate",
    "time stretch",
    "nexus of fate",
    "temporal trespass",
    "walk the aeons",
    "beacon of tomorrows",
    "alrund's epiphany",
    "karn's temporal sundering",
    "time sieve",
];

const MLD_NAMES: &[&str] = &[
    "armageddon",
    "ravages of war",
    "winter orb",
    "static orb",
    "blood moon",
    "magus of the moon",
    "back to basics",
    "jokulhaups",
    "ruination",
    "sunder",
    "stasis",
    "catastrophe",
    "obliterate",
    "decree of annihilation",
    "contamination",
];

const GAME_CHANGER_NAMES: &[&str] = &[
    "rhystic study",
    "smothering tithe",
    "cyclonic rift",
    "the one ring",
    "dockside extortionist",
    "thassa's oracle",
    "underworld breach",
    "bolas's citadel",
    "ad nauseam",
    "demonic consultation",
    "tainted pact",
    "fierce guardianship",
    "force of will",
    "demonic tutor",
    "vampiric tutor",
    "imperial seal",
    "mana crypt",
    "chrome mox",
    "mox diamond",
    "ancient tomb",
    "gaea's cradle",
    "serra's sanctum",
    "trouble in pairs",
    "teferi's protection",
    "drannith magistrate",
    "opposition agent",
    "notion thief",
    "grand abolisher",
    "mystic remora",
    "jeska's will",
    "tergrid, god of fright",
    "urza, lord high artificer",
    "kinnan, bonder prodigy",
    "yuriko, the tiger's shadow",
];

fn has_role_or_name(card: &DeckCard, norm: &str, role: CardRole, names: &[&str]) -> bool {
    card.roles.contains(&role) || names.contains(&norm)
}

/// Estimates a deck's Commander Power-Level Bracket (1-5) deterministically
/// with factor counts and human-readable reasoning.
#[must_use]
pub fn estimate_bracket(deck: &VaultDeck) -> BracketEstimate {
    let mut fast_mana = 0u32;
    let mut tutors = 0u32;
    let mut free_interaction = 0u32;
    let mut extra_turns = 0u32;
    let mut mass_land_denial = 0u32;
    let mut game_changers = 0u32;
    let mut combo_pieces = 0u32;
    let mut nonland_mv_sum = 0u32;
    let mut nonland_count = 0u32;
    let mut land_count = 0u32;

    for card in deck.commanders.iter().chain(deck.mainboard.iter()) {
        let norm = normalize_card_name(&card.name);
        let qty = card.quantity;

        if card.is_land() {
            land_count = land_count.saturating_add(qty);
        } else {
            nonland_count = nonland_count.saturating_add(qty);
            nonland_mv_sum =
                nonland_mv_sum.saturating_add(u32::from(card.mana_value).saturating_mul(qty));
        }

        if has_role_or_name(card, &norm, CardRole::FastMana, FAST_MANA_NAMES) {
            fast_mana = fast_mana.saturating_add(qty);
        }
        if has_role_or_name(card, &norm, CardRole::Tutor, TUTOR_NAMES) {
            tutors = tutors.saturating_add(qty);
        }
        if has_role_or_name(
            card,
            &norm,
            CardRole::FreeInteraction,
            FREE_INTERACTION_NAMES,
        ) {
            free_interaction = free_interaction.saturating_add(qty);
        }
        if has_role_or_name(card, &norm, CardRole::ExtraTurn, EXTRA_TURN_NAMES) {
            extra_turns = extra_turns.saturating_add(qty);
        }
        if has_role_or_name(card, &norm, CardRole::MassLandDenial, MLD_NAMES) {
            mass_land_denial = mass_land_denial.saturating_add(qty);
        }
        if has_role_or_name(card, &norm, CardRole::GameChanger, GAME_CHANGER_NAMES) {
            game_changers = game_changers.saturating_add(qty);
        }
        if card.roles.contains(&CardRole::ComboPiece) {
            combo_pieces = combo_pieces.saturating_add(qty);
        }
    }

    let avg_nonland_mv_x100 = nonland_mv_sum
        .saturating_mul(100)
        .checked_div(nonland_count)
        .unwrap_or(0);

    let mut score = 0u32;
    let mut reasons = Vec::new();

    if fast_mana > 0 {
        let pts = fast_mana.saturating_mul(5);
        score = score.saturating_add(pts);
        reasons.push(BracketReason {
            factor: "fast_mana".to_string(),
            count: fast_mana,
            impact: format!("+{pts} acceleration score"),
        });
    }
    if tutors > 0 {
        let pts = tutors.saturating_mul(6);
        score = score.saturating_add(pts);
        reasons.push(BracketReason {
            factor: "tutors".to_string(),
            count: tutors,
            impact: format!("+{pts} consistency score"),
        });
    }
    if free_interaction > 0 {
        let pts = free_interaction.saturating_mul(7);
        score = score.saturating_add(pts);
        reasons.push(BracketReason {
            factor: "free_interaction".to_string(),
            count: free_interaction,
            impact: format!("+{pts} stack-war score"),
        });
    }
    if extra_turns > 0 {
        let pts = extra_turns.saturating_mul(6);
        score = score.saturating_add(pts);
        reasons.push(BracketReason {
            factor: "extra_turns".to_string(),
            count: extra_turns,
            impact: format!("+{pts} turn-chaining score"),
        });
    }
    if mass_land_denial > 0 {
        let pts = mass_land_denial.saturating_mul(12);
        score = score.saturating_add(pts);
        reasons.push(BracketReason {
            factor: "mass_land_denial".to_string(),
            count: mass_land_denial,
            impact: format!("+{pts} resource-denial score (floor Bracket 3+)"),
        });
    }
    if game_changers > 0 {
        let pts = game_changers.saturating_mul(8);
        score = score.saturating_add(pts);
        reasons.push(BracketReason {
            factor: "game_changers".to_string(),
            count: game_changers,
            impact: format!("+{pts} high-impact staple score"),
        });
    }
    if combo_pieces > 0 {
        let pts = combo_pieces.saturating_mul(5);
        score = score.saturating_add(pts);
        reasons.push(BracketReason {
            factor: "combo_pieces".to_string(),
            count: combo_pieces,
            impact: format!("+{pts} compact win-line score"),
        });
    }

    if nonland_count > 0 {
        if avg_nonland_mv_x100 <= 225 {
            score = score.saturating_add(16);
            reasons.push(BracketReason {
                factor: "avg_nonland_mv".to_string(),
                count: avg_nonland_mv_x100,
                impact: format!(
                    "low curve ({:.2}) adds +16 speed score",
                    f64::from(avg_nonland_mv_x100) / 100.0
                ),
            });
        } else if avg_nonland_mv_x100 <= 275 {
            score = score.saturating_add(8);
            reasons.push(BracketReason {
                factor: "avg_nonland_mv".to_string(),
                count: avg_nonland_mv_x100,
                impact: format!(
                    "lean curve ({:.2}) adds +8 tempo score",
                    f64::from(avg_nonland_mv_x100) / 100.0
                ),
            });
        } else if avg_nonland_mv_x100 >= 340 {
            reasons.push(BracketReason {
                factor: "avg_nonland_mv".to_string(),
                count: avg_nonland_mv_x100,
                impact: format!(
                    "battlecruiser curve ({:.2}) signals slower pacing",
                    f64::from(avg_nonland_mv_x100) / 100.0
                ),
            });
        }
    }

    // Base tier from composite score.
    let mut bracket = if score >= 120 {
        Bracket::Cedh5
    } else if score >= 45 {
        Bracket::Optimized4
    } else if score >= 14 {
        Bracket::Upgraded3
    } else if score >= 4 || (nonland_count > 0 && avg_nonland_mv_x100 < 340) {
        Bracket::Core2
    } else {
        Bracket::Exhibition1
    };

    // Structural bracket floors matching Commander Bracket guidelines.
    if mass_land_denial >= 1 || game_changers >= 1 || extra_turns >= 2 || free_interaction >= 2 {
        bracket = bracket.max(Bracket::Upgraded3);
    }
    if mass_land_denial >= 2 || game_changers >= 4 || (tutors >= 4 && fast_mana >= 3) {
        bracket = bracket.max(Bracket::Optimized4);
    }
    if free_interaction >= 3
        && fast_mana >= 5
        && tutors >= 4
        && nonland_count > 0
        && avg_nonland_mv_x100 <= 235
    {
        bracket = Bracket::Cedh5;
        reasons.push(BracketReason {
            factor: "cedh_profile".to_string(),
            count: 1,
            impact: "meets dense fast mana + tutors + free interaction + low curve threshold"
                .to_string(),
        });
    }

    if reasons.is_empty() {
        reasons.push(BracketReason {
            factor: "baseline".to_string(),
            count: 0,
            impact: "no high-impact power factors detected".to_string(),
        });
    }

    BracketEstimate {
        bracket,
        score,
        factors: BracketFactors {
            fast_mana,
            tutors,
            free_interaction,
            extra_turns,
            mass_land_denial,
            game_changers,
            combo_pieces,
            avg_nonland_mv_x100,
            deck_size: deck.playable_card_count(),
            land_count,
        },
        reasons,
    }
}
