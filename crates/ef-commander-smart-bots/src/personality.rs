//! Five distinct HSR character AI personalities and integer basis-point weight profiles.

use ef_commander_live_session::DeckId;
use serde::{Deserialize, Serialize};

/// Character-driven tactical AI personality for 4-player Commander seats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotPersonality {
    /// Holds mana for instant-speed interaction, targets highest-threat engine,
    /// prioritizes card draw and mana ramp.
    HertaComboControl,
    /// Curves out efficiently, protects board presence, swings into open or leading opponents.
    BronyaTempoMidrange,
    /// Maximizes board presence, attacks aggressively, prioritizes commander deployment.
    JingYuanTokenAggro,
    /// Targets the table leader or monarch, makes opportunistic threat-balanced plays and deals.
    AventurineHighRollPolitics,
    /// Makes chaotic high-value plays, punishes tapped-out players, and delivers deadpan barks.
    StelleTrashPandaOpportunist,
}

impl BotPersonality {
    /// All five canonical personalities in deterministic order.
    pub const ALL: [Self; 5] = [
        Self::HertaComboControl,
        Self::BronyaTempoMidrange,
        Self::JingYuanTokenAggro,
        Self::AventurineHighRollPolitics,
        Self::StelleTrashPandaOpportunist,
    ];

    /// Short seat display name used in tables, logs, and showcases.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::HertaComboControl => "Herta - Curio Architect",
            Self::BronyaTempoMidrange => "Bronya - Supreme Commander",
            Self::JingYuanTokenAggro => "Jing Yuan - Vanguard General",
            Self::AventurineHighRollPolitics => "Aventurine - Cornerstone Gambler",
            Self::StelleTrashPandaOpportunist => "Stelle - Opportunist Trailblazer",
        }
    }

    /// Short stable identifier token.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::HertaComboControl => "herta_combo_control",
            Self::BronyaTempoMidrange => "bronya_tempo_midrange",
            Self::JingYuanTokenAggro => "jing_yuan_token_aggro",
            Self::AventurineHighRollPolitics => "aventurine_high_roll_politics",
            Self::StelleTrashPandaOpportunist => "stelle_trash_panda_opportunist",
        }
    }

    /// Recommended starter 100-card Commander deck pairing.
    #[must_use]
    pub const fn default_deck(self) -> DeckId {
        match self {
            Self::HertaComboControl => DeckId::PenaconyReverie,
            Self::BronyaTempoMidrange => DeckId::AstralExpress,
            Self::JingYuanTokenAggro => DeckId::XianzhouLuofu,
            Self::AventurineHighRollPolitics => DeckId::BelobogCitadel,
            Self::StelleTrashPandaOpportunist => DeckId::AstralExpress,
        }
    }

    /// Returns the integer basis-point tuning profile for this personality.
    #[must_use]
    pub const fn profile(self) -> PersonalityProfile {
        match self {
            Self::HertaComboControl => PersonalityProfile {
                // Threat weights (basis points; higher = reacts more strongly)
                life_weight_bps: 35,
                board_power_weight_bps: 260,
                board_toughness_weight_bps: 110,
                commander_on_board_bps: 1_900,
                commander_damage_weight_bps: 320,
                commander_damage_urgent_bps: 6_500,
                hand_size_weight_bps: 520,
                open_mana_weight_bps: 380,
                monarch_bps: 1_400,
                archenemy_bps: 2_600,
                tapped_out_pressure_bps: 450,
                deal_discount_bps: 900,
                // Strategic priorities
                ramp_priority_bps: 1_400,
                draw_priority_bps: 1_500,
                commander_priority_bps: 950,
                creature_priority_bps: 720,
                removal_priority_bps: 1_350,
                instant_hold_reserve_bps: 1_200,
                aggression_bps: 4_500,
                chaos_jitter_bps: 80,
                // Mulligan thresholds
                min_keep_lands: 3,
                max_keep_lands: 5,
                allow_two_land_with_early_play: true,
                // Interaction reserve policy
                hold_mana_for_interaction_pct: 65,
            },
            Self::BronyaTempoMidrange => PersonalityProfile {
                life_weight_bps: 50,
                board_power_weight_bps: 360,
                board_toughness_weight_bps: 160,
                commander_on_board_bps: 1_600,
                commander_damage_weight_bps: 300,
                commander_damage_urgent_bps: 6_200,
                hand_size_weight_bps: 280,
                open_mana_weight_bps: 240,
                monarch_bps: 1_700,
                archenemy_bps: 2_400,
                tapped_out_pressure_bps: 750,
                deal_discount_bps: 700,
                ramp_priority_bps: 1_100,
                draw_priority_bps: 1_050,
                commander_priority_bps: 1_200,
                creature_priority_bps: 1_150,
                removal_priority_bps: 1_150,
                instant_hold_reserve_bps: 500,
                aggression_bps: 6_800,
                chaos_jitter_bps: 100,
                min_keep_lands: 2,
                max_keep_lands: 5,
                allow_two_land_with_early_play: true,
                hold_mana_for_interaction_pct: 30,
            },
            Self::JingYuanTokenAggro => PersonalityProfile {
                life_weight_bps: 60,
                board_power_weight_bps: 400,
                board_toughness_weight_bps: 180,
                commander_on_board_bps: 1_500,
                commander_damage_weight_bps: 260,
                commander_damage_urgent_bps: 5_800,
                hand_size_weight_bps: 180,
                open_mana_weight_bps: 140,
                monarch_bps: 1_200,
                archenemy_bps: 1_900,
                tapped_out_pressure_bps: 850,
                deal_discount_bps: 300,
                ramp_priority_bps: 900,
                draw_priority_bps: 750,
                commander_priority_bps: 1_550,
                creature_priority_bps: 1_450,
                removal_priority_bps: 900,
                instant_hold_reserve_bps: 100,
                aggression_bps: 9_200,
                chaos_jitter_bps: 120,
                min_keep_lands: 2,
                max_keep_lands: 4,
                allow_two_land_with_early_play: true,
                hold_mana_for_interaction_pct: 0,
            },
            Self::AventurineHighRollPolitics => PersonalityProfile {
                life_weight_bps: 75,
                board_power_weight_bps: 320,
                board_toughness_weight_bps: 140,
                commander_on_board_bps: 1_800,
                commander_damage_weight_bps: 340,
                commander_damage_urgent_bps: 6_800,
                hand_size_weight_bps: 310,
                open_mana_weight_bps: 260,
                monarch_bps: 3_400,
                archenemy_bps: 3_600,
                tapped_out_pressure_bps: 650,
                deal_discount_bps: 2_800,
                ramp_priority_bps: 1_250,
                draw_priority_bps: 1_150,
                commander_priority_bps: 1_300,
                creature_priority_bps: 1_050,
                removal_priority_bps: 1_200,
                instant_hold_reserve_bps: 650,
                aggression_bps: 7_200,
                chaos_jitter_bps: 350,
                min_keep_lands: 2,
                max_keep_lands: 5,
                allow_two_land_with_early_play: true,
                hold_mana_for_interaction_pct: 40,
            },
            Self::StelleTrashPandaOpportunist => PersonalityProfile {
                life_weight_bps: 45,
                board_power_weight_bps: 300,
                board_toughness_weight_bps: 120,
                commander_on_board_bps: 1_700,
                commander_damage_weight_bps: 310,
                commander_damage_urgent_bps: 6_000,
                hand_size_weight_bps: 260,
                open_mana_weight_bps: 160,
                monarch_bps: 1_900,
                archenemy_bps: 2_300,
                tapped_out_pressure_bps: 2_400,
                deal_discount_bps: 500,
                ramp_priority_bps: 1_350,
                draw_priority_bps: 1_200,
                commander_priority_bps: 1_250,
                creature_priority_bps: 1_150,
                removal_priority_bps: 1_100,
                instant_hold_reserve_bps: 350,
                aggression_bps: 8_100,
                chaos_jitter_bps: 900,
                min_keep_lands: 2,
                max_keep_lands: 5,
                allow_two_land_with_early_play: true,
                hold_mana_for_interaction_pct: 20,
            },
        }
    }

    /// Context-sensitive in-character table-talk bark pool for a given situation.
    #[must_use]
    pub const fn barks_for(self, kind: BarkSituation) -> &'static [&'static str] {
        match (self, kind) {
            (Self::HertaComboControl, BarkSituation::MulliganKeep) => &[
                "Adequate variables. Proceed before I lose interest.",
                "Acceptable curve. Let's simulate your inevitable misplay.",
            ],
            (Self::HertaComboControl, BarkSituation::MulliganShip) => &[
                "Statistically offensive. Redrawing.",
                "Unusable opening sample. Discarding the hypothesis.",
            ],
            (Self::HertaComboControl, BarkSituation::CastCommander) => &[
                "Deploying the centerpiece. Try to keep up.",
                "Watch closely - I only demonstrate optimal lines once.",
            ],
            (Self::HertaComboControl, BarkSituation::CastSpell) => &[
                "Logging that resource into the archive.",
                "Efficient. Wait - you actually tapped out for THAT?",
            ],
            (Self::HertaComboControl, BarkSituation::HoldMana) => &[
                "Holding mana open. Go ahead, test your luck.",
                "Nothing to see here. Just... politely waiting.",
            ],
            (Self::HertaComboControl, BarkSituation::Attack) => &[
                "Calculated poke. Your threat engine is annoying me.",
                "Applying controlled pressure to the anomaly.",
            ],
            (Self::HertaComboControl, BarkSituation::Lethal) => &[
                "Q.E.D. That concludes the experiment.",
                "Your seat has been reclassified as 'resolved.'",
            ],
            (Self::HertaComboControl, BarkSituation::Block) => &[
                "Denying your thesis with minimal variance.",
                "Shielded. Submit a better proof next turn.",
            ],
            (Self::HertaComboControl, BarkSituation::Pass) => &[
                "Passing. Do try to make it interesting.",
                "Your turn. Don't waste my mana window.",
            ],

            (Self::BronyaTempoMidrange, BarkSituation::MulliganKeep) => &[
                "Lines are solid. We hold the formation.",
                "Balanced provisions. Ready to move on curve.",
            ],
            (Self::BronyaTempoMidrange, BarkSituation::MulliganShip) => &[
                "Supply line is compromised. Redeploying.",
                "Too unsteady to hold the front. Taking another look.",
            ],
            (Self::BronyaTempoMidrange, BarkSituation::CastCommander) => &[
                "The vanguard takes the field. Rally to the standard.",
                "Commander stepping onto the line - steady the flank.",
            ],
            (Self::BronyaTempoMidrange, BarkSituation::CastSpell) => &[
                "Reinforcing our tempo with clean timing.",
                "Securing the objective. Step by step.",
            ],
            (Self::BronyaTempoMidrange, BarkSituation::HoldMana) => &[
                "Keeping reserves ready in case the front breaks.",
                "Measured patience. We answer only what threatens us.",
            ],
            (Self::BronyaTempoMidrange, BarkSituation::Attack) => &[
                "Advance on the exposed flank. Press the advantage.",
                "Form ranks and push the table leader back.",
            ],
            (Self::BronyaTempoMidrange, BarkSituation::Lethal) => &[
                "Decisive breach. Victory is secured.",
                "The defense has fallen. Well fought.",
            ],
            (Self::BronyaTempoMidrange, BarkSituation::Block) => &[
                "Hold the wall. Protect the line at all costs.",
                "Intercepting cleanly - no wasted casualties.",
            ],
            (Self::BronyaTempoMidrange, BarkSituation::Pass) => &[
                "Holding formation. Over to you.",
                "Turn yielded. Our guards remain vigilant.",
            ],

            (Self::JingYuanTokenAggro, BarkSituation::MulliganKeep) => &[
                "The board looks lively. Deploy at once.",
                "Good tempo. I never refuse a fast opening.",
            ],
            (Self::JingYuanTokenAggro, BarkSituation::MulliganShip) => &[
                "A poor opening formation. Let's reset the pieces.",
                "Too slow for a decisive strike. Redrawing.",
            ],
            (Self::JingYuanTokenAggro, BarkSituation::CastCommander) => &[
                "Time for the master stroke - commander on the field.",
                "The vanguard answers the call. Brace yourselves.",
            ],
            (Self::JingYuanTokenAggro, BarkSituation::CastSpell) => &[
                "Another piece enters the formation.",
                "Strength in numbers. Let's keep pressing.",
            ],
            (Self::JingYuanTokenAggro, BarkSituation::HoldMana) => &[
                "A moment's pause before the storm.",
                "Keeping one tactic in reserve.",
            ],
            (Self::JingYuanTokenAggro, BarkSituation::Attack) => &[
                "Advance across the board! No hesitation.",
                "Strike while the formation holds momentum.",
            ],
            (Self::JingYuanTokenAggro, BarkSituation::Lethal) => &[
                "Checkmate. A clean campaign.",
                "Radiant victory - the board is decided.",
            ],
            (Self::JingYuanTokenAggro, BarkSituation::Block) => &[
                "Standing firm to keep the counterattack alive.",
                "A measured trade - my army will endure.",
            ],
            (Self::JingYuanTokenAggro, BarkSituation::Pass) => &[
                "Proceed. The vanguard awaits.",
                "Over to you. Mind the front line.",
            ],

            (Self::AventurineHighRollPolitics, BarkSituation::MulliganKeep) => &[
                "Nice hand. I like these odds already.",
                "Deal me in - every chip counts from turn one.",
            ],
            (Self::AventurineHighRollPolitics, BarkSituation::MulliganShip) => &[
                "House edge is too ugly here. New deal.",
                "Folding early. Smart gamblers know when to redraw.",
            ],
            (Self::AventurineHighRollPolitics, BarkSituation::CastCommander) => &[
                "Raising the stakes. All eyes on my side of the table.",
                "Time to put the crown jewel on the felt.",
            ],
            (Self::AventurineHighRollPolitics, BarkSituation::CastSpell) => &[
                "Just hedging my bet. Care to split the pot, friend?",
                "One clean investment against whoever holds the lead.",
            ],
            (Self::AventurineHighRollPolitics, BarkSituation::HoldMana) => &[
                "Leaving a few chips off the felt. Keep guessing.",
                "You sure you want to swing into open mana?",
            ],
            (Self::AventurineHighRollPolitics, BarkSituation::Attack) => &[
                "Nothing personal - just balancing the table leader's odds.",
                "All in on the monarch. Let's see what you have.",
            ],
            (Self::AventurineHighRollPolitics, BarkSituation::Lethal) => &[
                "Jackpot. Winner takes the seat.",
                "The house always collects in the end.",
            ],
            (Self::AventurineHighRollPolitics, BarkSituation::Block) => &[
                "Protecting my stake. No free payouts today.",
                "Calling your bluff with a calculated block.",
            ],
            (Self::AventurineHighRollPolitics, BarkSituation::Pass) => &[
                "Your bet, partner. Make it loud.",
                "Passing the dice. Don't blink.",
            ],

            (Self::StelleTrashPandaOpportunist, BarkSituation::MulliganKeep) => &[
                "Shiny. Looks like seven perfectly legal objects. Keeping.",
                "It has lands and weird cardboard. Good enough for me.",
            ],
            (Self::StelleTrashPandaOpportunist, BarkSituation::MulliganShip) => &[
                "Not a single shiny thing in here. Throwing it back.",
                "Zero curve, maximum tragedy. Redrawing.",
            ],
            (Self::StelleTrashPandaOpportunist, BarkSituation::CastCommander) => &[
                "Behold: my favorite large raccoon of a commander.",
                "Putting the boss on the table. Please clap politely.",
            ],
            (Self::StelleTrashPandaOpportunist, BarkSituation::CastSpell) => &[
                "That artifact looks like a great trash can. Mine now.",
                "Pressing the shiny button. Consequences are tomorrow's problem.",
            ],
            (Self::StelleTrashPandaOpportunist, BarkSituation::HoldMana) => &[
                "Staring ominously at my untapped lands. Definitely suspicious.",
                "Maybe I have interaction. Maybe I just forgot to tap. Who knows.",
            ],
            (Self::StelleTrashPandaOpportunist, BarkSituation::Attack) => &[
                "You tapped out. That's basically an invitation.",
                "Walking straight into your open lane with a baseball bat.",
            ],
            (Self::StelleTrashPandaOpportunist, BarkSituation::Lethal) => &[
                "Bonk. That looks lethal from here.",
                "Rules say you're out. I don't make the rules, I just hit things.",
            ],
            (Self::StelleTrashPandaOpportunist, BarkSituation::Block) => &[
                "Standing in front of the shiny damage. Respectfully, no.",
                "Nope. That one bounces off my slightly bigger trash lid.",
            ],
            (Self::StelleTrashPandaOpportunist, BarkSituation::Pass) => &[
                "Your turn. I'll be over here inspecting the recycling.",
                "Done. Do something funny so I can react to it.",
            ],
        }
    }
}

/// Situation tag used to pick in-character table-talk barks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BarkSituation {
    /// Kept an opening hand.
    MulliganKeep,
    /// Took a London Mulligan.
    MulliganShip,
    /// Cast commander from the command zone.
    CastCommander,
    /// Cast a spell or played a key card.
    CastSpell,
    /// Intentionally left mana open for interaction.
    HoldMana,
    /// Declared attackers.
    Attack,
    /// Executed or pushed a lethal combat swing.
    Lethal,
    /// Declared blockers.
    Block,
    /// Passed priority with nothing urgent to do.
    Pass,
}

/// Pure-integer basis-point weight profile defining a [`BotPersonality`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalityProfile {
    /// Threat weight per point of opponent life.
    pub life_weight_bps: i64,
    /// Threat weight per point of opponent battlefield creature power.
    pub board_power_weight_bps: i64,
    /// Threat weight per point of opponent battlefield creature toughness.
    pub board_toughness_weight_bps: i64,
    /// Threat spike when an opponent's commander is on the battlefield.
    pub commander_on_board_bps: i64,
    /// Threat weight per point of commander damage dealt by an opponent's commander.
    pub commander_damage_weight_bps: i64,
    /// Urgent threat spike when an opponent's commander has dealt `>= 15` damage.
    pub commander_damage_urgent_bps: i64,
    /// Threat weight per hidden card in an opponent's hand (`hand_count` only).
    pub hand_size_weight_bps: i64,
    /// Threat weight per open/untapped mana available to an opponent.
    pub open_mana_weight_bps: i64,
    /// Threat spike for the Monarch seat.
    pub monarch_bps: i64,
    /// Threat spike for the Archenemy / runaway table leader.
    pub archenemy_bps: i64,
    /// Extra pressure bonus against tapped-out opponents (`open_mana == 0`).
    pub tapped_out_pressure_bps: i64,
    /// Threat discount for an active political truce partner (ignored in 1v1 or emergencies).
    pub deal_discount_bps: i64,
    /// Main-phase score boost for mana ramp / fixing artifacts.
    pub ramp_priority_bps: i64,
    /// Main-phase score boost for card draw spells.
    pub draw_priority_bps: i64,
    /// Main-phase score boost for casting the commander.
    pub commander_priority_bps: i64,
    /// Main-phase score boost for casting creatures.
    pub creature_priority_bps: i64,
    /// Main-phase score boost for removal spells.
    pub removal_priority_bps: i64,
    /// Willingness to hold mana up for instant-speed interaction.
    pub instant_hold_reserve_bps: i64,
    /// Combat aggression scale (`0..=10_000` bps).
    pub aggression_bps: i64,
    /// Bounded seeded jitter amplitude for tie-breaking / opportunistic unpredictability.
    pub chaos_jitter_bps: i64,
    /// Minimum land count to keep on a 7-card opening hand.
    pub min_keep_lands: usize,
    /// Maximum land count to keep on a 7-card opening hand.
    pub max_keep_lands: usize,
    /// Whether to keep a 2-land hand backed by early plays or ramp.
    pub allow_two_land_with_early_play: bool,
    /// Percentage (`0..=100`) of games/states where an instant in hand should reserve mana.
    pub hold_mana_for_interaction_pct: u32,
}
