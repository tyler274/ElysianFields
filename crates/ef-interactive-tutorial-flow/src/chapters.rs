//! Canonical 5-chapter progressive curriculum and initial board setups.
//!
//! Commentary is framed by Dan Heng, Himeko, and Stelle in a dry, grounded,
//! strictly spoiler-safe voice.

use crate::types::{
    ArrowDirection, BoardSnapshot, CoachMessage, HintPayload, HintTier, NarratorPersona, PulseHint,
    ScriptedOpponentEvent, SpotlightHighlight, StackEntry, TutorialCardRef, TutorialChapterId,
    TutorialPhase,
};

/// Declarative spec for a single guided step inside a tutorial chapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterStepSpec {
    /// Stable step identifier.
    pub id: String,
    /// Short title displayed in the step rail (`1 / 6`, etc.).
    pub title: String,
    /// Turn phase or screen mode active during this step.
    pub phase: TutorialPhase,
    /// Opening coach message when the player arrives at this step.
    pub prompt: CoachMessage,
    /// Exact UI widget spotlight directive for this step.
    pub spotlight: SpotlightHighlight,
    /// Three escalating hints: `[Nudge, Specific, ShowExactClick]`.
    pub hints: [String; 3],
    /// Optional MTG Comprehensive Rules citation.
    pub cr_reference: Option<String>,
    /// Deterministic opponent actions executed immediately after completing this step.
    pub opponent_follow_up: Vec<ScriptedOpponentEvent>,
}

impl ChapterStepSpec {
    /// Builds a structured [`HintPayload`] for the requested [`HintTier`].
    #[must_use]
    pub fn hint_for_tier(&self, tier: HintTier) -> HintPayload {
        let idx = tier.ordinal() as usize;
        let pulse = match tier {
            HintTier::Nudge => PulseHint::Gentle,
            HintTier::Specific => PulseHint::Attention,
            HintTier::ShowExactClick => PulseHint::ExactClick,
        };
        HintPayload {
            tier,
            text: self.hints[idx].clone(),
            spotlight: SpotlightHighlight::new(
                self.spotlight.target_widget_id.clone(),
                self.spotlight.arrow_direction,
                pulse,
            ),
            cr_reference: self.cr_reference.clone(),
        }
    }
}

/// Complete specification for one tutorial chapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterSpec {
    /// Chapter identifier.
    pub id: TutorialChapterId,
    /// Initial board snapshot loaded on chapter start or replay.
    pub initial_board: BoardSnapshot,
    /// Ordered guided steps.
    pub steps: Vec<ChapterStepSpec>,
    /// Completion message shown once the final step clears.
    pub completion_message: CoachMessage,
}

/// Canonical sample decklist used in Chapter 5's guided import step.
pub const SAMPLE_STARTER_DECKLIST: &str = "\
Commander
1 Astral Captain

Deck
1 Lightning Bolt
1 Counterspell
1 Sol Ring
1 Swords to Plowshares
1 Primeval Titan
1 Silver-Bordered Express Ticket
1 Steam Vents
1 Command Tower
";

/// Returns all five chapter specs in canonical progression order.
#[must_use]
pub fn ordered_chapter_specs() -> Vec<ChapterSpec> {
    TutorialChapterId::ALL
        .into_iter()
        .map(chapter_spec)
        .collect()
}

/// Builds the spec for a single chapter.
#[must_use]
pub fn chapter_spec(id: TutorialChapterId) -> ChapterSpec {
    match id {
        TutorialChapterId::LandsManaCasting => build_chapter_1(),
        TutorialChapterId::CombatBlockingKeywords => build_chapter_2(),
        TutorialChapterId::InstantSpeedStack => build_chapter_3(),
        TutorialChapterId::CommanderCommandZone => build_chapter_4(),
        TutorialChapterId::DeckbuildingImportsRule0 => build_chapter_5(),
    }
}

fn card(
    instance_id: &str,
    name: &str,
    mana_cost: &str,
    card_kind: &str,
    pt: Option<(i32, i32)>,
    keywords: &[&str],
    colors: &[&str],
) -> TutorialCardRef {
    TutorialCardRef {
        instance_id: instance_id.to_owned(),
        name: name.to_owned(),
        mana_cost: mana_cost.to_owned(),
        card_kind: card_kind.to_owned(),
        power: pt.map(|p| p.0),
        toughness: pt.map(|p| p.1),
        keywords: keywords.iter().map(|k| (*k).to_owned()).collect(),
        color_identity: colors.iter().map(|c| (*c).to_owned()).collect(),
    }
}

fn msg(
    speaker: NarratorPersona,
    headline: &str,
    body: &str,
    cr_reference: Option<&str>,
) -> CoachMessage {
    CoachMessage {
        speaker,
        headline: headline.to_owned(),
        body: body.to_owned(),
        cr_reference: cr_reference.map(str::to_owned),
        is_mistake_pause: false,
    }
}

fn build_chapter_1() -> ChapterSpec {
    let initial_board = BoardSnapshot {
        turn: 1,
        phase: TutorialPhase::Main1,
        active_player: "player".to_owned(),
        player_life: 20,
        opponent_life: 20,
        player_mana_available: 0,
        player_land_dropped: false,
        hand: vec![
            card("island_1", "Island", "", "land", None, &[], &["U"]),
            card(
                "trail_scout",
                "Express Trail Scout",
                "{1}{U}",
                "creature",
                Some((2, 2)),
                &[],
                &["U"],
            ),
            card(
                "star_archive",
                "Astral Archive",
                "{3}{U}",
                "sorcery",
                None,
                &[],
                &["U"],
            ),
        ],
        player_battlefield: vec![card("plains_1", "Plains", "", "land", None, &[], &["W"])],
        opponent_battlefield: vec![],
        graveyard: vec![],
        command_zone: vec![],
        commander_tax: 0,
        commander_damage_dealt: 0,
        stack: vec![],
        tapped_ids: vec![],
        combat_preview: None,
        imported_deck_format: None,
        imported_card_count: 0,
        deck_issues: vec![],
        rule0_override_enabled: false,
        rule0_note: None,
        commander_color_identity: vec![],
    };

    let steps = vec![
        ChapterStepSpec {
            id: "c1_play_land".to_owned(),
            title: "Play a Land".to_owned(),
            phase: TutorialPhase::Main1,
            prompt: msg(
                NarratorPersona::Himeko,
                "Start with Mana Foundations",
                "You may play one land on each of your turns. Place your Island onto the battlefield before casting spells.",
                Some("CR 305.1"),
            ),
            spotlight: SpotlightHighlight::new(
                "hand.card.island_1",
                ArrowDirection::Up,
                PulseHint::ExactClick,
            ),
            hints: [
                "Look at the blue land card resting in your hand.".to_owned(),
                "Playing a land costs zero mana and unlocks your two-mana creature this turn."
                    .to_owned(),
                "Click `hand.card.island_1` (Island) to put it onto the battlefield.".to_owned(),
            ],
            cr_reference: Some("CR 305.1".to_owned()),
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c1_tap_land_1".to_owned(),
            title: "Tap Island for Mana".to_owned(),
            phase: TutorialPhase::Main1,
            prompt: msg(
                NarratorPersona::DanHeng,
                "Generate Blue Mana",
                "Lands stay on the battlefield. Tap your Island to add one blue mana to your pool.",
                Some("CR 605.3"),
            ),
            spotlight: SpotlightHighlight::new(
                "battlefield.player.island_1",
                ArrowDirection::Down,
                PulseHint::ExactClick,
            ),
            hints: [
                "Your newly played land is still untapped.".to_owned(),
                "Tap `Island` to generate {U} toward Express Trail Scout's {1}{U} cost.".to_owned(),
                "Click `battlefield.player.island_1` to tap it for 1 mana.".to_owned(),
            ],
            cr_reference: Some("CR 605.3".to_owned()),
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c1_tap_land_2".to_owned(),
            title: "Tap Plains for Mana".to_owned(),
            phase: TutorialPhase::Main1,
            prompt: msg(
                NarratorPersona::DanHeng,
                "Cover the Generic Cost",
                "Now tap your Plains so you have 2 total mana floating - enough to cover {1}{U}.",
                Some("CR 107.4"),
            ),
            spotlight: SpotlightHighlight::new(
                "battlefield.player.plains_1",
                ArrowDirection::Down,
                PulseHint::ExactClick,
            ),
            hints: [
                "You need one more mana to reach 2 total.".to_owned(),
                "The `{1}` symbol can be paid with any color, including white from Plains."
                    .to_owned(),
                "Click `battlefield.player.plains_1` to tap your Plains for 1 mana.".to_owned(),
            ],
            cr_reference: Some("CR 107.4".to_owned()),
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c1_cast_creature".to_owned(),
            title: "Cast Your First Creature".to_owned(),
            phase: TutorialPhase::Main1,
            prompt: msg(
                NarratorPersona::Stelle,
                "Deploy Someone Useful",
                "Two mana floating. Express Trail Scout costs {1}{U}. Try putting a body on the board instead of admiring the wallpaper.",
                Some("CR 601.2"),
            ),
            spotlight: SpotlightHighlight::new(
                "hand.card.trail_scout",
                ArrowDirection::Up,
                PulseHint::ExactClick,
            ),
            hints: [
                "Check which spell in hand costs 2 mana.".to_owned(),
                "Astral Archive costs 4 mana; Express Trail Scout fits your 2-mana pool exactly."
                    .to_owned(),
                "Click `hand.card.trail_scout` (Express Trail Scout) to cast it.".to_owned(),
            ],
            cr_reference: Some("CR 601.2".to_owned()),
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c1_pass_turn".to_owned(),
            title: "Pass the Turn".to_owned(),
            phase: TutorialPhase::EndStep,
            prompt: msg(
                NarratorPersona::Himeko,
                "Hand Priority Over",
                "Your creature is on the board with summoning sickness until next turn. Pass the turn and watch your opponent respond.",
                Some("CR 513.1"),
            ),
            spotlight: SpotlightHighlight::new(
                "hud.button.pass_turn",
                ArrowDirection::Left,
                PulseHint::ExactClick,
            ),
            hints: [
                "There are no more affordable plays left in your hand.".to_owned(),
                "Passing ends your turn so your opponent takes their turn and your lands untap next cycle.".to_owned(),
                "Click `hud.button.pass_turn` to end your turn.".to_owned(),
            ],
            cr_reference: Some("CR 513.1".to_owned()),
            opponent_follow_up: vec![
                ScriptedOpponentEvent {
                    turn: 1,
                    description: "Opponent plays Swamp and taps it.".to_owned(),
                    action_kind: "play_land".to_owned(),
                    stack_spell: None,
                    damage_dealt: 0,
                },
                ScriptedOpponentEvent {
                    turn: 1,
                    description: "Opponent casts Voidranger Reaver (1/1).".to_owned(),
                    action_kind: "cast_creature".to_owned(),
                    stack_spell: Some("Voidranger Reaver".to_owned()),
                    damage_dealt: 0,
                },
            ],
        },
        ChapterStepSpec {
            id: "c1_acknowledge_turn2".to_owned(),
            title: "Untap for Turn 2".to_owned(),
            phase: TutorialPhase::Main1,
            prompt: msg(
                NarratorPersona::Stelle,
                "Lands Untapped",
                "See? Everything stands back up on your next turn. You survived basic arithmetic. Ready for combat?",
                Some("CR 502.3"),
            ),
            spotlight: SpotlightHighlight::new(
                "coach.button.continue",
                ArrowDirection::Center,
                PulseHint::Attention,
            ),
            hints: [
                "Just confirm you noticed your untapped lands.".to_owned(),
                "Acknowledging finishes Chapter 1 and unlocks Combat, Blocking & Keywords."
                    .to_owned(),
                "Click `coach.button.continue` to finish Chapter 1.".to_owned(),
            ],
            cr_reference: Some("CR 502.3".to_owned()),
            opponent_follow_up: vec![],
        },
    ];

    ChapterSpec {
        id: TutorialChapterId::LandsManaCasting,
        initial_board,
        steps,
        completion_message: msg(
            NarratorPersona::Himeko,
            "Chapter 1 Complete",
            "Clean mana curve, first creature deployed, and Turn 2 unlocked. Chapter 2 - Combat, Blocking & Keywords - is ready whenever you are.",
            None,
        ),
    }
}

fn build_chapter_2() -> ChapterSpec {
    let initial_board = BoardSnapshot {
        turn: 3,
        phase: TutorialPhase::CombatDeclareAttackers,
        active_player: "player".to_owned(),
        player_life: 20,
        opponent_life: 8,
        player_mana_available: 0,
        player_land_dropped: true,
        hand: vec![],
        player_battlefield: vec![
            card(
                "express_guard",
                "Express Vanguard",
                "{2}{W}",
                "creature",
                Some((4, 4)),
                &[],
                &["W"],
            ),
            card(
                "star_kite",
                "Star Kite",
                "{2}{U}",
                "creature",
                Some((3, 2)),
                &["Flying", "Lifelink"],
                &["U"],
            ),
            card(
                "trail_behemoth",
                "Trail Behemoth",
                "{4}{G}",
                "creature",
                Some((5, 5)),
                &["Trample"],
                &["G"],
            ),
            card(
                "canopy_archer",
                "Canopy Archer",
                "{2}{G}",
                "creature",
                Some((2, 3)),
                &["Reach", "First Strike"],
                &["G"],
            ),
        ],
        opponent_battlefield: vec![
            card(
                "mire_viper",
                "Mire Viper",
                "{B}",
                "creature",
                Some((1, 1)),
                &["Deathtouch"],
                &["B"],
            ),
            card(
                "moss_wall",
                "Moss Wall",
                "{1}{G}",
                "creature",
                Some((0, 2)),
                &["Defender"],
                &["G"],
            ),
            card(
                "dusk_glider",
                "Dusk Glider",
                "{1}{B}",
                "creature",
                Some((2, 2)),
                &["Flying"],
                &["B"],
            ),
        ],
        graveyard: vec![],
        command_zone: vec![],
        commander_tax: 0,
        commander_damage_dealt: 0,
        stack: vec![],
        tapped_ids: vec![],
        combat_preview: None,
        imported_deck_format: None,
        imported_card_count: 0,
        deck_issues: vec![],
        rule0_override_enabled: false,
        rule0_note: None,
        commander_color_identity: vec![],
    };

    let steps = vec![
        ChapterStepSpec {
            id: "c2_inspect_deathtouch".to_owned(),
            title: "Read Lethal Preview vs Deathtouch".to_owned(),
            phase: TutorialPhase::CombatDeclareAttackers,
            prompt: msg(
                NarratorPersona::DanHeng,
                "Check Before Swinging",
                "Opponent controls Mire Viper (1/1 Deathtouch). Any single point of its damage is lethal. Preview Express Vanguard attacking into it first.",
                Some("CR 702.2b"),
            ),
            spotlight: SpotlightHighlight::new(
                "combat.preview.express_guard_vs_mire_viper",
                ArrowDirection::Down,
                PulseHint::ExactClick,
            ),
            hints: [
                "Inspect the matchup before declaring Express Vanguard as an attacker.".to_owned(),
                "A 1/1 Deathtouch blocker trades evenly with a 4/4 ground attacker.".to_owned(),
                "Click `combat.preview.express_guard_vs_mire_viper` to open the lethal preview."
                    .to_owned(),
            ],
            cr_reference: Some("CR 702.2b".to_owned()),
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c2_declare_evasion_and_trample".to_owned(),
            title: "Attack with Flying & Trample".to_owned(),
            phase: TutorialPhase::CombatDeclareAttackers,
            prompt: msg(
                NarratorPersona::Stelle,
                "Go Over or Go Through",
                "Leave the Vanguard home. Send Star Kite (Flying + Lifelink) and Trail Behemoth (Trample) to punish them cleanly.",
                Some("CR 702.9 / CR 702.19"),
            ),
            spotlight: SpotlightHighlight::new(
                "combat.button.declare_attackers",
                ArrowDirection::Up,
                PulseHint::ExactClick,
            ),
            hints: [
                "Choose attackers that either evade ground blockers or push excess damage through."
                    .to_owned(),
                "Select `star_kite` (Flying, Lifelink) and `trail_behemoth` (Trample). Do NOT send `express_guard` into Mire Viper.".to_owned(),
                "Select `star_kite` and `trail_behemoth`, then click `combat.button.declare_attackers`.".to_owned(),
            ],
            cr_reference: Some("CR 702.19b".to_owned()),
            opponent_follow_up: vec![
                ScriptedOpponentEvent {
                    turn: 3,
                    description: "Opponent blocks Trail Behemoth with Moss Wall (0/2); 3 Trample damage rolls through and Star Kite hits for 3 Lifelink.".to_owned(),
                    action_kind: "combat_block".to_owned(),
                    stack_spell: None,
                    damage_dealt: 0,
                },
                ScriptedOpponentEvent {
                    turn: 4,
                    description: "On opponent's turn, Dusk Glider (2/2 Flying) swings back in the air.".to_owned(),
                    action_kind: "declare_attackers".to_owned(),
                    stack_spell: None,
                    damage_dealt: 0,
                },
            ],
        },
        ChapterStepSpec {
            id: "c2_assign_reach_blocker".to_owned(),
            title: "Block Flying with Reach".to_owned(),
            phase: TutorialPhase::CombatDeclareBlockers,
            prompt: msg(
                NarratorPersona::DanHeng,
                "Intercept the Flyer",
                "Dusk Glider has Flying. Only creatures with Flying or Reach can block it. Assign Canopy Archer (2/3 Reach, First Strike).",
                Some("CR 702.17b"),
            ),
            spotlight: SpotlightHighlight::new(
                "battlefield.player.canopy_archer",
                ArrowDirection::Up,
                PulseHint::ExactClick,
            ),
            hints: [
                "Look for the Reach keyword badge on your green archer.".to_owned(),
                "Assign `canopy_archer` to block `dusk_glider`; Express Vanguard cannot block flyers."
                    .to_owned(),
                "Click `battlefield.player.canopy_archer` and drag to `battlefield.opponent.dusk_glider`.".to_owned(),
            ],
            cr_reference: Some("CR 702.17b".to_owned()),
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c2_preview_first_strike".to_owned(),
            title: "Confirm First Strike Math".to_owned(),
            phase: TutorialPhase::CombatDeclareBlockers,
            prompt: msg(
                NarratorPersona::Himeko,
                "Preview Combat Survival",
                "Check the lethal preview to confirm Canopy Archer's First Strike defeats Dusk Glider before normal damage happens.",
                Some("CR 702.7b"),
            ),
            spotlight: SpotlightHighlight::new(
                "combat.preview.canopy_archer_vs_dusk_glider",
                ArrowDirection::Down,
                PulseHint::ExactClick,
            ),
            hints: [
                "First Strike deals damage in an earlier combat step.".to_owned(),
                "2 First Strike damage equals Dusk Glider's 2 toughness, so Canopy Archer takes zero damage.".to_owned(),
                "Click `combat.preview.canopy_archer_vs_dusk_glider` to verify the survival preview.".to_owned(),
            ],
            cr_reference: Some("CR 702.7b".to_owned()),
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c2_resolve_combat".to_owned(),
            title: "Resolve Combat Damage".to_owned(),
            phase: TutorialPhase::CombatDamage,
            prompt: msg(
                NarratorPersona::DanHeng,
                "Execute Damage Step",
                "Both combat previews check out. Resolve combat damage to apply First Strike, confirm zero losses, and secure board control.",
                Some("CR 510.1"),
            ),
            spotlight: SpotlightHighlight::new(
                "combat.button.resolve_damage",
                ArrowDirection::Left,
                PulseHint::ExactClick,
            ),
            hints: [
                "Your blocker assignment is locked in and favorable.".to_owned(),
                "Click the resolve button to step through First Strike and regular damage."
                    .to_owned(),
                "Click `combat.button.resolve_damage` to complete combat.".to_owned(),
            ],
            cr_reference: Some("CR 510.1".to_owned()),
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c2_pass_turn".to_owned(),
            title: "Close Out Combat".to_owned(),
            phase: TutorialPhase::EndStep,
            prompt: msg(
                NarratorPersona::Stelle,
                "Clean Sweep",
                "Their flyer is gone, our board survived, and you didn't feed a 4/4 to a snake. Pass the turn.",
                None,
            ),
            spotlight: SpotlightHighlight::new(
                "hud.button.pass_turn",
                ArrowDirection::Left,
                PulseHint::ExactClick,
            ),
            hints: [
                "Finish the skirmish by passing the turn.".to_owned(),
                "Passing closes Chapter 2 and unlocks Instant Speed & The Stack.".to_owned(),
                "Click `hud.button.pass_turn` to complete Chapter 2.".to_owned(),
            ],
            cr_reference: None,
            opponent_follow_up: vec![],
        },
    ];

    ChapterSpec {
        id: TutorialChapterId::CombatBlockingKeywords,
        initial_board,
        steps,
        completion_message: msg(
            NarratorPersona::DanHeng,
            "Chapter 2 Complete",
            "Flying, Reach, Trample, Deathtouch, Lifelink, and First Strike - plus reading lethal previews - are locked in. Chapter 3 awaits.",
            None,
        ),
    }
}

fn build_chapter_3() -> ChapterSpec {
    let initial_board = BoardSnapshot {
        turn: 4,
        phase: TutorialPhase::EndStep,
        active_player: "player".to_owned(),
        player_life: 20,
        opponent_life: 14,
        player_mana_available: 3,
        player_land_dropped: true,
        hand: vec![
            card(
                "negate_spark",
                "Negate Spark",
                "{1}{U}",
                "instant",
                None,
                &[],
                &["U"],
            ),
            card(
                "phase_shift",
                "Phase Shift",
                "{U}",
                "instant",
                None,
                &[],
                &["U"],
            ),
        ],
        player_battlefield: vec![
            card(
                "star_kite",
                "Star Kite",
                "{2}{U}",
                "creature",
                Some((3, 2)),
                &["Flying"],
                &["U"],
            ),
            card("sol_ring_1", "Sol Ring", "{1}", "artifact", None, &[], &[]),
        ],
        opponent_battlefield: vec![card(
            "mountain_opp",
            "Mountain",
            "",
            "land",
            None,
            &[],
            &["R"],
        )],
        graveyard: vec![],
        command_zone: vec![],
        commander_tax: 0,
        commander_damage_dealt: 0,
        stack: vec![],
        tapped_ids: vec![],
        combat_preview: None,
        imported_deck_format: None,
        imported_card_count: 0,
        deck_issues: vec![],
        rule0_override_enabled: false,
        rule0_note: None,
        commander_color_identity: vec![],
    };

    let steps = vec![
        ChapterStepSpec {
            id: "c3_pass_to_opponent".to_owned(),
            title: "Hold Mana Open & Pass".to_owned(),
            phase: TutorialPhase::EndStep,
            prompt: msg(
                NarratorPersona::DanHeng,
                "Keep Blue Mana Ready",
                "Instants can be cast even on your opponent's turn. Pass the turn with 3 mana open and wait for them to commit a spell.",
                Some("CR 117.1a"),
            ),
            spotlight: SpotlightHighlight::new(
                "hud.button.pass_turn",
                ArrowDirection::Left,
                PulseHint::ExactClick,
            ),
            hints: [
                "You don't need to cast anything on your own turn yet.".to_owned(),
                "Passing lets the opponent put a removal spell on the stack so you can respond."
                    .to_owned(),
                "Click `hud.button.pass_turn` to leave mana open.".to_owned(),
            ],
            cr_reference: Some("CR 117.1a".to_owned()),
            opponent_follow_up: vec![ScriptedOpponentEvent {
                turn: 4,
                description: "Opponent casts Voidflare Blast targeting your Star Kite!".to_owned(),
                action_kind: "stack_spell".to_owned(),
                stack_spell: Some("Voidflare Blast".to_owned()),
                damage_dealt: 0,
            }],
        },
        ChapterStepSpec {
            id: "c3_counterspell_response".to_owned(),
            title: "Counter on the LIFO Stack".to_owned(),
            phase: TutorialPhase::StackResponse,
            prompt: msg(
                NarratorPersona::Himeko,
                "Respond Before Resolution",
                "Voidflare Blast is waiting on the stack. Respond with Negate Spark - last in, first out (LIFO) - to stop it cold.",
                Some("CR 405.5"),
            ),
            spotlight: SpotlightHighlight::new(
                "hand.card.negate_spark",
                ArrowDirection::Up,
                PulseHint::ExactClick,
            ),
            hints: [
                "Do not pass priority - Star Kite would be destroyed.".to_owned(),
                "Cast `negate_spark` targeting stack item `opp_blast_1` (Voidflare Blast)."
                    .to_owned(),
                "Click `hand.card.negate_spark`, then target `stack.entry.opp_blast_1`.".to_owned(),
            ],
            cr_reference: Some("CR 405.5".to_owned()),
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c3_resolve_counter".to_owned(),
            title: "Resolve LIFO Counterspell".to_owned(),
            phase: TutorialPhase::StackResponse,
            prompt: msg(
                NarratorPersona::DanHeng,
                "Top Item Resolves First",
                "Negate Spark sits above Voidflare Blast. Resolve the top of the stack to counter their spell before it touches Star Kite.",
                Some("CR 405.5"),
            ),
            spotlight: SpotlightHighlight::new(
                "stack.button.resolve_top",
                ArrowDirection::Right,
                PulseHint::ExactClick,
            ),
            hints: [
                "The stack resolves from the newest spell down to the oldest.".to_owned(),
                "Resolving Negate Spark counters Voidflare Blast and sends both to graveyards."
                    .to_owned(),
                "Click `stack.button.resolve_top` to resolve Negate Spark.".to_owned(),
            ],
            cr_reference: Some("CR 405.5".to_owned()),
            opponent_follow_up: vec![ScriptedOpponentEvent {
                turn: 4,
                description: "Opponent tries Shatter Relic targeting your Sol Ring!".to_owned(),
                action_kind: "stack_spell".to_owned(),
                stack_spell: Some("Shatter Relic".to_owned()),
                damage_dealt: 0,
            }],
        },
        ChapterStepSpec {
            id: "c3_fizzle_target".to_owned(),
            title: "Make Opponent's Spell Fizzle".to_owned(),
            phase: TutorialPhase::StackResponse,
            prompt: msg(
                NarratorPersona::Stelle,
                "Can't Break What Isn't There",
                "They aimed Shatter Relic at your Sol Ring. Cast Phase Shift to temporarily remove its target so their spell fizzles.",
                Some("CR 608.2b"),
            ),
            spotlight: SpotlightHighlight::new(
                "hand.card.phase_shift",
                ArrowDirection::Up,
                PulseHint::ExactClick,
            ),
            hints: [
                "You still have 1 blue mana left for Phase Shift.".to_owned(),
                "Removing the sole target of a spell causes it to fail to resolve (fizzle) under CR 608.2b.".to_owned(),
                "Click `hand.card.phase_shift` targeting `stack.entry.opp_shatter_2`.".to_owned(),
            ],
            cr_reference: Some("CR 608.2b".to_owned()),
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c3_resolve_fizzle".to_owned(),
            title: "Confirm Target Fizzle".to_owned(),
            phase: TutorialPhase::StackResponse,
            prompt: msg(
                NarratorPersona::DanHeng,
                "Watch CR 608.2b in Action",
                "Resolve the stack. Phase Shift protects Sol Ring, leaving Shatter Relic with zero legal targets - so it fizzles straight to the graveyard.",
                Some("CR 608.2b"),
            ),
            spotlight: SpotlightHighlight::new(
                "stack.button.resolve_top",
                ArrowDirection::Right,
                PulseHint::ExactClick,
            ),
            hints: [
                "Phase Shift sits on top of the stack.".to_owned(),
                "Click resolve to watch Phase Shift take effect and Shatter Relic fizzle."
                    .to_owned(),
                "Click `stack.button.resolve_top` to complete Chapter 3.".to_owned(),
            ],
            cr_reference: Some("CR 608.2b".to_owned()),
            opponent_follow_up: vec![],
        },
    ];

    ChapterSpec {
        id: TutorialChapterId::InstantSpeedStack,
        initial_board,
        steps,
        completion_message: msg(
            NarratorPersona::Stelle,
            "Chapter 3 Complete",
            "Two spells denied, zero permanents lost, and the opponent looks personally offended. Commander is up next.",
            None,
        ),
    }
}

fn build_chapter_4() -> ChapterSpec {
    let initial_board = BoardSnapshot {
        turn: 5,
        phase: TutorialPhase::Main1,
        active_player: "player".to_owned(),
        player_life: 40,
        opponent_life: 32,
        player_mana_available: 10,
        player_land_dropped: true,
        hand: vec![],
        player_battlefield: vec![card(
            "steam_vents_1",
            "Steam Vents",
            "",
            "land",
            None,
            &[],
            &["U", "R"],
        )],
        opponent_battlefield: vec![],
        graveyard: vec![],
        command_zone: vec![card(
            "cmd_astral_captain",
            "Astral Captain",
            "{2}{U}{R}",
            "commander",
            Some((5, 5)),
            &["Haste", "Flying"],
            &["U", "R"],
        )],
        commander_tax: 0,
        commander_damage_dealt: 16,
        stack: vec![],
        tapped_ids: vec![],
        combat_preview: None,
        imported_deck_format: None,
        imported_card_count: 0,
        deck_issues: vec![],
        rule0_override_enabled: false,
        rule0_note: None,
        commander_color_identity: vec!["U".to_owned(), "R".to_owned()],
    };

    let steps = vec![
        ChapterStepSpec {
            id: "c4_briefing".to_owned(),
            title: "Commander Format Rules".to_owned(),
            phase: TutorialPhase::Main1,
            prompt: msg(
                NarratorPersona::Stelle,
                "Welcome to 100-Card Singleton",
                "40 life, 100-card singleton, and every card must fit your Commander's Blue/Red (UR) color identity. Your boss sits ready in the Command Zone.",
                Some("CR 903.5"),
            ),
            spotlight: SpotlightHighlight::new(
                "coach.button.continue",
                ArrowDirection::Center,
                PulseHint::Attention,
            ),
            hints: [
                "Read the quick recap of singleton and color identity.".to_owned(),
                "Your Commander starts outside your library in the Command Zone.".to_owned(),
                "Click `coach.button.continue` to prepare your first Commander cast.".to_owned(),
            ],
            cr_reference: Some("CR 903.5".to_owned()),
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c4_cast_commander_first".to_owned(),
            title: "Cast Commander (Tax +0)".to_owned(),
            phase: TutorialPhase::Main1,
            prompt: msg(
                NarratorPersona::Himeko,
                "First Cast From Command Zone",
                "Astral Captain costs {2}{U}{R} (4 mana) with 0 commander tax on the first cast. Bring them out!",
                Some("CR 903.8"),
            ),
            spotlight: SpotlightHighlight::new(
                "zone.command.cmd_astral_captain",
                ArrowDirection::Right,
                PulseHint::ExactClick,
            ),
            hints: [
                "Check the Command Zone pedestal on the left side of the board.".to_owned(),
                "Casting costs 4 mana right now because commander tax is +0.".to_owned(),
                "Click `zone.command.cmd_astral_captain` to cast Astral Captain.".to_owned(),
            ],
            cr_reference: Some("CR 903.8".to_owned()),
            opponent_follow_up: vec![ScriptedOpponentEvent {
                turn: 5,
                description: "Opponent casts Doom Bolt, destroying Astral Captain! CR 903.9a replacement prompt opened.".to_owned(),
                action_kind: "command_zone_prompt".to_owned(),
                stack_spell: Some("Doom Bolt".to_owned()),
                damage_dealt: 0,
            }],
        },
        ChapterStepSpec {
            id: "c4_command_zone_replacement".to_owned(),
            title: "CR 903.9a Return Choice".to_owned(),
            phase: TutorialPhase::CommandZoneChoice,
            prompt: msg(
                NarratorPersona::DanHeng,
                "State-Based Replacement Prompt",
                "Your Commander hit the graveyard. Under CR 903.9a, you may return them to the Command Zone instead of leaving them buried.",
                Some("CR 903.9a"),
            ),
            spotlight: SpotlightHighlight::new(
                "modal.command_zone.return_yes",
                ArrowDirection::Up,
                PulseHint::ExactClick,
            ),
            hints: [
                "Leaving your Commander in the graveyard cuts off easy recasting.".to_owned(),
                "Choosing 'Return to Command Zone' keeps Astral Captain accessible (with +2 tax)."
                    .to_owned(),
                "Click `modal.command_zone.return_yes` to send Astral Captain back.".to_owned(),
            ],
            cr_reference: Some("CR 903.9a".to_owned()),
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c4_recast_with_tax".to_owned(),
            title: "Recast With +2 Commander Tax".to_owned(),
            phase: TutorialPhase::Main1,
            prompt: msg(
                NarratorPersona::DanHeng,
                "Pay the +2 Tax",
                "Each prior cast from the Command Zone adds {2} generic mana. Astral Captain now costs {4}{U}{R} (6 total). You have 6 mana left - recast!",
                Some("CR 903.8"),
            ),
            spotlight: SpotlightHighlight::new(
                "zone.command.cmd_astral_captain",
                ArrowDirection::Right,
                PulseHint::ExactClick,
            ),
            hints: [
                "Base cost 4 + commander tax 2 = 6 total mana.".to_owned(),
                "Recasting again later would cost +4 tax (8 total), and so on.".to_owned(),
                "Click `zone.command.cmd_astral_captain` to recast with +2 tax.".to_owned(),
            ],
            cr_reference: Some("CR 903.8".to_owned()),
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c4_commander_damage_attack".to_owned(),
            title: "Swing for 21 Commander Damage".to_owned(),
            phase: TutorialPhase::CombatDeclareAttackers,
            prompt: msg(
                NarratorPersona::Stelle,
                "Math Says Goodbye",
                "Their life is 32, which doesn't matter because your Commander already dealt 16 combat damage. Five more hits 21 - instant win.",
                Some("CR 903.10a"),
            ),
            spotlight: SpotlightHighlight::new(
                "battlefield.player.cmd_astral_captain",
                ArrowDirection::Up,
                PulseHint::ExactClick,
            ),
            hints: [
                "Astral Captain has Haste and Flying, so it can swing immediately.".to_owned(),
                "16 + 5 = 21 cumulative combat damage from the same Commander.".to_owned(),
                "Select `cmd_astral_captain` and click `combat.button.declare_attackers`."
                    .to_owned(),
            ],
            cr_reference: Some("CR 903.10a".to_owned()),
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c4_resolve_commander_win".to_owned(),
            title: "Confirm 21-Damage Victory".to_owned(),
            phase: TutorialPhase::CombatDamage,
            prompt: msg(
                NarratorPersona::Himeko,
                "Seal the Win",
                "Resolve combat damage to push cumulative commander damage to 21 and unlock the final chapter: Deckbuilding, Imports & Rule-0.",
                Some("CR 903.10a"),
            ),
            spotlight: SpotlightHighlight::new(
                "combat.button.resolve_damage",
                ArrowDirection::Left,
                PulseHint::ExactClick,
            ),
            hints: [
                "No blockers can stop your Flying Commander.".to_owned(),
                "Resolve combat to trigger the CR 903.10a state-based victory.".to_owned(),
                "Click `combat.button.resolve_damage` to finish Chapter 4.".to_owned(),
            ],
            cr_reference: Some("CR 903.10a".to_owned()),
            opponent_follow_up: vec![],
        },
    ];

    ChapterSpec {
        id: TutorialChapterId::CommanderCommandZone,
        initial_board,
        steps,
        completion_message: msg(
            NarratorPersona::Stelle,
            "Chapter 4 Complete",
            "Commander tax paid, CR 903.9a respected, and 21 damage delivered with style. One chapter left: fixing a decklist and talking to the table.",
            None,
        ),
    }
}

fn build_chapter_5() -> ChapterSpec {
    let initial_board = BoardSnapshot {
        turn: 1,
        phase: TutorialPhase::Deckbuilder,
        active_player: "player".to_owned(),
        player_life: 40,
        opponent_life: 40,
        player_mana_available: 0,
        player_land_dropped: false,
        hand: vec![],
        player_battlefield: vec![],
        opponent_battlefield: vec![],
        graveyard: vec![],
        command_zone: vec![card(
            "cmd_astral_captain",
            "Astral Captain",
            "{2}{U}{R}",
            "commander",
            Some((5, 5)),
            &["Haste", "Flying"],
            &["U", "R"],
        )],
        commander_tax: 0,
        commander_damage_dealt: 0,
        stack: vec![],
        tapped_ids: vec![],
        combat_preview: None,
        imported_deck_format: None,
        imported_card_count: 0,
        deck_issues: vec![],
        rule0_override_enabled: false,
        rule0_note: None,
        commander_color_identity: vec!["U".to_owned(), "R".to_owned()],
    };

    let steps = vec![
        ChapterStepSpec {
            id: "c5_import_decklist".to_owned(),
            title: "Import a Decklist".to_owned(),
            phase: TutorialPhase::Deckbuilder,
            prompt: msg(
                NarratorPersona::Himeko,
                "Bring Your Own Deck",
                "Paste a standard decklist into the importer. Don't worry - we intentionally slipped a couple of violations inside so you can practice fixing them.",
                None,
            ),
            spotlight: SpotlightHighlight::new(
                "deckbuilder.button.import_paste",
                ArrowDirection::Down,
                PulseHint::ExactClick,
            ),
            hints: [
                "Use the starter decklist text with the Import button.".to_owned(),
                "The importer auto-detects Moxfield, Archidekt, Arena, MTGO, and plain lists."
                    .to_owned(),
                "Click `deckbuilder.button.import_paste` with a non-empty decklist.".to_owned(),
            ],
            cr_reference: None,
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c5_fix_color_identity".to_owned(),
            title: "Fix Color-Identity Violation".to_owned(),
            phase: TutorialPhase::Deckbuilder,
            prompt: msg(
                NarratorPersona::DanHeng,
                "White Card in a Blue/Red Deck",
                "Swords to Plowshares is White ({W}), outside Astral Captain's Blue/Red (UR) color identity. Swap it for Lightning Bolt.",
                Some("CR 903.5c"),
            ),
            spotlight: SpotlightHighlight::new(
                "deckbuilder.issue.swords_to_plowshares.replace",
                ArrowDirection::Right,
                PulseHint::ExactClick,
            ),
            hints: [
                "Inspect the red validation badge flagged as a Color Identity violation."
                    .to_owned(),
                "Replace `Swords to Plowshares` with an on-color card like `Lightning Bolt`."
                    .to_owned(),
                "Click `deckbuilder.issue.swords_to_plowshares.replace` to swap in Lightning Bolt."
                    .to_owned(),
            ],
            cr_reference: Some("CR 903.5c".to_owned()),
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c5_remove_banned_card".to_owned(),
            title: "Remove Banned Card".to_owned(),
            phase: TutorialPhase::Deckbuilder,
            prompt: msg(
                NarratorPersona::DanHeng,
                "Banlist Cleanup",
                "Primeval Titan is banned in standard Commander pods. Remove it from the list before submitting your deck.",
                None,
            ),
            spotlight: SpotlightHighlight::new(
                "deckbuilder.issue.primeval_titan.remove",
                ArrowDirection::Right,
                PulseHint::ExactClick,
            ),
            hints: [
                "Check the remaining red banlist warning in the validator drawer.".to_owned(),
                "Remove `Primeval Titan` so only the casual Rule-0 card remains.".to_owned(),
                "Click `deckbuilder.issue.primeval_titan.remove` to drop it.".to_owned(),
            ],
            cr_reference: None,
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c5_enable_rule0".to_owned(),
            title: "Enable Lobby Admin Rule-0".to_owned(),
            phase: TutorialPhase::LobbyRule0,
            prompt: msg(
                NarratorPersona::Stelle,
                "Talk to the Table",
                "Silver-Bordered Express Ticket isn't tournament legal, which is why Rule-0 exists. Flip on the Lobby Admin Rule-0 Override with a short note so everyone agrees.",
                None,
            ),
            spotlight: SpotlightHighlight::new(
                "lobby.toggle.rule0_override",
                ArrowDirection::Left,
                PulseHint::ExactClick,
            ),
            hints: [
                "Open the Lobby Admin panel to approve the casual table card.".to_owned(),
                "Include a short pre-game note explaining what exception the pod approved."
                    .to_owned(),
                "Toggle `lobby.toggle.rule0_override` on with a non-empty agreement note."
                    .to_owned(),
            ],
            cr_reference: None,
            opponent_follow_up: vec![],
        },
        ChapterStepSpec {
            id: "c5_verify_deck_ready".to_owned(),
            title: "Validate & Graduate".to_owned(),
            phase: TutorialPhase::LobbyRule0,
            prompt: msg(
                NarratorPersona::Himeko,
                "Ready for a Real Pod",
                "Color identity is clean, banlist is cleared, and Rule-0 is transparent. Lock in your deck to complete the entire onboarding tutorial!",
                None,
            ),
            spotlight: SpotlightHighlight::new(
                "lobby.button.verify_deck_ready",
                ArrowDirection::Center,
                PulseHint::ExactClick,
            ),
            hints: [
                "Everything in the validation checklist is green or Rule-0 approved.".to_owned(),
                "Press Verify Deck Ready to save your graduation progress.".to_owned(),
                "Click `lobby.button.verify_deck_ready` to complete Chapter 5.".to_owned(),
            ],
            cr_reference: None,
            opponent_follow_up: vec![],
        },
    ];

    ChapterSpec {
        id: TutorialChapterId::DeckbuildingImportsRule0,
        initial_board,
        steps,
        completion_message: msg(
            NarratorPersona::Himeko,
            "Onboarding Complete",
            "All five chapters cleared. You know mana, combat math, the LIFO stack, Commander rules, and Rule-0 deckbuilding. See you at the table!",
            None,
        ),
    }
}

/// Returns a pre-seeded stack entry for scripted opponent responses in Chapter 3.
#[must_use]
pub fn scripted_stack_entry(step_id: &str) -> Option<StackEntry> {
    match step_id {
        "c3_pass_to_opponent" => Some(StackEntry {
            id: "opp_blast_1".to_owned(),
            spell_name: "Voidflare Blast".to_owned(),
            controller: "opponent".to_owned(),
            target: Some("star_kite".to_owned()),
            status: "pending".to_owned(),
        }),
        "c3_resolve_counter" => Some(StackEntry {
            id: "opp_shatter_2".to_owned(),
            spell_name: "Shatter Relic".to_owned(),
            controller: "opponent".to_owned(),
            target: Some("sol_ring_1".to_owned()),
            status: "pending".to_owned(),
        }),
        _ => None,
    }
}
