//! Built-in catalog of playable single-player story encounters and Commander pods.

use ef_mtg_rules::{Color, ColorIdentity, FormatRules, ObjectId, PlayerId};

use crate::bot::BotPersona;
use crate::encounter::{
    DeckSeatSpec, EncounterMode, GuidanceTierHint, Stage3dCueHook, StoryAssistProfile,
    StoryBeatTrigger, StoryEncounterSpec,
};

/// Returns the built-in catalog of playable encounters and Commander pods.
#[must_use]
pub fn story_catalog() -> Vec<StoryEncounterSpec> {
    vec![
        herta_space_station_doomsday_beast(),
        jarilo_cocolia(),
        astral_express_parlor_pod(),
    ]
}

/// Looks up a built-in encounter by its stable `encounter_id`.
#[must_use]
pub fn find_encounter(encounter_id: &str) -> Option<StoryEncounterSpec> {
    story_catalog()
        .into_iter()
        .find(|spec| spec.encounter_id == encounter_id)
}

fn identity_pair(first: Color, second: Color) -> ColorIdentity {
    ColorIdentity::from_color(first).union(ColorIdentity::from_color(second))
}

fn herta_space_station_doomsday_beast() -> StoryEncounterSpec {
    StoryEncounterSpec {
        encounter_id: "hss-act-00-doomsday-beast".to_owned(),
        title: "Act 0: Herta Space Station - The Awakening & Doomsday Beast".to_owned(),
        mode: EncounterMode::GuidedTutorial,
        format: FormatRules::HsrStoryDuel,
        seats: vec![
            DeckSeatSpec {
                seat_id: PlayerId(0),
                display_name: "Stelle".to_owned(),
                commander_name: "Stelle, Astral Awakening".to_owned(),
                color_identity: identity_pair(Color::White, Color::Red),
                deck_archetype: "Guided Combat & Momentum".to_owned(),
                bot_persona: None,
            },
            DeckSeatSpec {
                seat_id: PlayerId(1),
                display_name: "Antimatter Legion".to_owned(),
                commander_name: "Doomsday Beast, Engine of Ruin".to_owned(),
                color_identity: identity_pair(Color::Black, Color::Red),
                deck_archetype: "Legion Vanguard & Boss Phases".to_owned(),
                bot_persona: Some(BotPersona::TutorialSparringPartner),
            },
        ],
        stage3d_volume_id: "book-01".to_owned(),
        stage3d_act_number: 0,
        cue_hooks: vec![
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnDuelStart,
                volume_id: "book-01".to_owned(),
                act_number: 0,
                audio_cue_id: "hss-00-start".to_owned(),
                music_track_id: Some("hoyo-space-walk".to_owned()),
                boss_phase: None,
                caption_preview:
                    "Warning klaxons echo across the platform as the Legion breaches the viewport."
                        .to_owned(),
            },
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnTurnNumber(2),
                volume_id: "book-01".to_owned(),
                act_number: 0,
                audio_cue_id: "hss-00-turn-2".to_owned(),
                music_track_id: None,
                boss_phase: None,
                caption_preview:
                    "March 7th calls out from the bay: tap your lands and answer the advance."
                        .to_owned(),
            },
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnCommanderFirstCast(ObjectId(1)),
                volume_id: "book-01".to_owned(),
                act_number: 0,
                audio_cue_id: "hss-00-commander-cast".to_owned(),
                music_track_id: None,
                boss_phase: None,
                caption_preview:
                    "The Doomsday Beast descends onto the deck, wings blocking the starlight."
                        .to_owned(),
            },
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnPlayerLifeAtOrBelow {
                    player: PlayerId(1),
                    life: 20,
                },
                volume_id: "book-01".to_owned(),
                act_number: 0,
                audio_cue_id: "hss-00-boss-threshold".to_owned(),
                music_track_id: None,
                boss_phase: Some(2),
                caption_preview:
                    "Fractures race across the beast's shell as its antimatter core flares."
                        .to_owned(),
            },
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnBossPhaseShift { phase: 2 },
                volume_id: "book-01".to_owned(),
                act_number: 0,
                audio_cue_id: "hss-00-boss-phase-2".to_owned(),
                music_track_id: Some("hoyo-dawn-of-disaster".to_owned()),
                boss_phase: Some(2),
                caption_preview: "Phase 2 - The core ignites; brace for the Dawn of Disaster!"
                    .to_owned(),
            },
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnDuelVictory,
                volume_id: "book-01".to_owned(),
                act_number: 0,
                audio_cue_id: "hss-00-victory".to_owned(),
                music_track_id: Some("hoyo-take-the-journey".to_owned()),
                boss_phase: None,
                caption_preview:
                    "Dust settles beneath the open stars. Welcome aboard the Astral Express."
                        .to_owned(),
            },
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnDuelDefeat,
                volume_id: "book-01".to_owned(),
                act_number: 0,
                audio_cue_id: "hss-00-defeat".to_owned(),
                music_track_id: None,
                boss_phase: None,
                caption_preview:
                    "Stelle staggers back against the railing. Use Safe Rewind to replay the turn."
                        .to_owned(),
            },
        ],
        assist: StoryAssistProfile {
            safe_rewind_enabled: true,
            recommended_guidance_tier: GuidanceTierHint::HandHeld,
        },
    }
}

fn jarilo_cocolia() -> StoryEncounterSpec {
    StoryEncounterSpec {
        encounter_id: "jarilo-act-01-cocolia".to_owned(),
        title: "Act 1: Jarilo-VI - Under the Eternal Freeze".to_owned(),
        mode: EncounterMode::SinglePlayerStory,
        format: FormatRules::HsrStoryDuel,
        seats: vec![
            DeckSeatSpec {
                seat_id: PlayerId(0),
                display_name: "Stelle".to_owned(),
                commander_name: "Stelle, Lance of Preservation".to_owned(),
                color_identity: identity_pair(Color::White, Color::Red),
                deck_archetype: "Preservation Shields & Counterstrike".to_owned(),
                bot_persona: None,
            },
            DeckSeatSpec {
                seat_id: PlayerId(1),
                display_name: "Cocolia".to_owned(),
                commander_name: "Cocolia, Mother of Deception".to_owned(),
                color_identity: identity_pair(Color::Blue, Color::Black),
                deck_archetype: "Eternal Freeze Control & Stellaron Surge".to_owned(),
                bot_persona: Some(BotPersona::Control),
            },
        ],
        stage3d_volume_id: "book-01".to_owned(),
        stage3d_act_number: 1,
        cue_hooks: vec![
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnDuelStart,
                volume_id: "book-01".to_owned(),
                act_number: 1,
                audio_cue_id: "jarilo-01-start".to_owned(),
                music_track_id: Some("hoyo-eternal-freeze".to_owned()),
                boss_phase: None,
                caption_preview:
                    "Gale-force snow sweeps Everwinter Hill as Cocolia summons the frost."
                        .to_owned(),
            },
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnTurnNumber(3),
                volume_id: "book-01".to_owned(),
                act_number: 1,
                audio_cue_id: "jarilo-01-turn-3".to_owned(),
                music_track_id: None,
                boss_phase: None,
                caption_preview:
                    "Hold mana open or press the line - Cocolia's winter ward is ready to snap."
                        .to_owned(),
            },
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnCommanderFirstCast(ObjectId(2)),
                volume_id: "book-01".to_owned(),
                act_number: 1,
                audio_cue_id: "jarilo-01-commander-cast".to_owned(),
                music_track_id: None,
                boss_phase: None,
                caption_preview:
                    "Frost crystallizes around the Stellaron as Cocolia takes the ridge.".to_owned(),
            },
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnPlayerLifeAtOrBelow {
                    player: PlayerId(1),
                    life: 20,
                },
                volume_id: "book-01".to_owned(),
                act_number: 1,
                audio_cue_id: "jarilo-01-boss-threshold".to_owned(),
                music_track_id: None,
                boss_phase: Some(2),
                caption_preview:
                    "Ice shatters across the plaza as the Stellaron fractures the storm clouds."
                        .to_owned(),
            },
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnBossPhaseShift { phase: 2 },
                volume_id: "book-01".to_owned(),
                act_number: 1,
                audio_cue_id: "jarilo-01-boss-phase-2".to_owned(),
                music_track_id: Some("hoyo-wildfire".to_owned()),
                boss_phase: Some(2),
                caption_preview:
                    "Phase 2 - Wildfire rises as the flaming lance answers Stelle's resolve!"
                        .to_owned(),
            },
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnDuelVictory,
                volume_id: "book-01".to_owned(),
                act_number: 1,
                audio_cue_id: "jarilo-01-victory".to_owned(),
                music_track_id: Some("hoyo-thaw-of-everwinter".to_owned()),
                boss_phase: None,
                caption_preview:
                    "Golden light breaks through the blizzard over Belobog's frozen peaks."
                        .to_owned(),
            },
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnDuelDefeat,
                volume_id: "book-01".to_owned(),
                act_number: 1,
                audio_cue_id: "jarilo-01-defeat".to_owned(),
                music_track_id: None,
                boss_phase: None,
                caption_preview:
                    "Cold overtakes the crest. Rewind to your checkpoint to chart another answer."
                        .to_owned(),
            },
        ],
        assist: StoryAssistProfile {
            safe_rewind_enabled: true,
            recommended_guidance_tier: GuidanceTierHint::ContextualHints,
        },
    }
}

fn astral_express_parlor_pod() -> StoryEncounterSpec {
    StoryEncounterSpec {
        encounter_id: "parlor-pod-01-astral-express".to_owned(),
        title: "Astral Express Parlor Table - 4-Player Commander Pod".to_owned(),
        mode: EncounterMode::MultiplayerCommanderPod { seat_count: 4 },
        format: FormatRules::Commander,
        seats: vec![
            DeckSeatSpec {
                seat_id: PlayerId(0),
                display_name: "Stelle".to_owned(),
                commander_name: "Stelle, Trailblazing Captain".to_owned(),
                color_identity: identity_pair(Color::White, Color::Red),
                deck_archetype: "Equipment & Combat Tempo".to_owned(),
                bot_persona: Some(BotPersona::Aggressive),
            },
            DeckSeatSpec {
                seat_id: PlayerId(1),
                display_name: "Dan Heng".to_owned(),
                commander_name: "Dan Heng, Archivist of the Cloud".to_owned(),
                color_identity: identity_pair(Color::Blue, Color::Green),
                deck_archetype: "Card Advantage & Midrange".to_owned(),
                bot_persona: Some(BotPersona::Control),
            },
            DeckSeatSpec {
                seat_id: PlayerId(2),
                display_name: "March 7th".to_owned(),
                commander_name: "March 7th, Six-Phased Shield".to_owned(),
                color_identity: identity_pair(Color::White, Color::Blue),
                deck_archetype: "Blink, Shields & Table Politics".to_owned(),
                bot_persona: Some(BotPersona::PoliticalCommander),
            },
            DeckSeatSpec {
                seat_id: PlayerId(3),
                display_name: "Welt".to_owned(),
                commander_name: "Welt Yang, Sovereign of Gravity".to_owned(),
                color_identity: identity_pair(Color::Black, Color::Blue),
                deck_archetype: "Control & Graveyard Recursion".to_owned(),
                bot_persona: Some(BotPersona::PoliticalCommander),
            },
        ],
        stage3d_volume_id: "book-01".to_owned(),
        stage3d_act_number: 2,
        cue_hooks: vec![
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnDuelStart,
                volume_id: "book-01".to_owned(),
                act_number: 2,
                audio_cue_id: "parlor-01-start".to_owned(),
                music_track_id: Some("hoyo-parlor-car-waltz".to_owned()),
                boss_phase: None,
                caption_preview:
                    "Teacups settle along the Parlor Car table as four Commanders draw seven."
                        .to_owned(),
            },
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnTurnNumber(4),
                volume_id: "book-01".to_owned(),
                act_number: 2,
                audio_cue_id: "parlor-01-turn-4".to_owned(),
                music_track_id: None,
                boss_phase: None,
                caption_preview:
                    "One full orbit around the table - alliances and threats take shape.".to_owned(),
            },
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnTurnNumber(20),
                volume_id: "book-01".to_owned(),
                act_number: 2,
                audio_cue_id: "parlor-01-turn-20".to_owned(),
                music_track_id: None,
                boss_phase: None,
                caption_preview:
                    "Pom-Pom rings the conductor's chime as the match hits its midgame stride."
                        .to_owned(),
            },
            Stage3dCueHook {
                trigger: StoryBeatTrigger::OnDuelVictory,
                volume_id: "book-01".to_owned(),
                act_number: 2,
                audio_cue_id: "parlor-01-victory".to_owned(),
                music_track_id: Some("hoyo-star-rail-theme".to_owned()),
                boss_phase: None,
                caption_preview:
                    "Cards return to deck boxes to warm applause across the Parlor Car.".to_owned(),
            },
        ],
        assist: StoryAssistProfile {
            safe_rewind_enabled: false,
            recommended_guidance_tier: GuidanceTierHint::CoachOnDemand,
        },
    }
}
