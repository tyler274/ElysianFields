//! Comprehensive unit tests for `ef-oracle-ability-synthesizer`.

use crate::{
    AtomicEffect, CompilationGrade, CostAtom, EffectAmount, KeywordAbility,
    OracleAbilitySynthesizer, OracleCardInput, ReplacementEffectIr, TapAction, TriggerEvent,
    WipeAction, normalize_oracle_text, parse_single_keyword, showcase_oracle_ability_synthesizer,
    strip_reminder_text, synthesize_batch_report,
};

fn synth(name: &str, type_line: &str, oracle: &str) -> crate::CompiledAbilityIr {
    OracleAbilitySynthesizer::new().synthesize(&OracleCardInput::new(name, type_line, oracle))
}

#[test]
fn sol_ring_mana_ability() {
    let ir = synth("Sol Ring", "Artifact", "{T}: Add {C}{C}.");
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert_eq!(ir.activated.len(), 1);
    let act = &ir.activated[0];
    assert!(act.is_mana_ability);
    assert_eq!(act.costs, vec![CostAtom::Tap]);
    assert!(act.effects.iter().any(|e| matches!(
        e,
        AtomicEffect::AddMana { symbols } if symbols == "{C}{C}"
    )));
}

#[test]
fn rhystic_study_optional_trigger_with_unless() {
    let ir = synth(
        "Rhystic Study",
        "Enchantment",
        "Whenever an opponent casts a spell, you may draw a card unless that player pays {1}.",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert_eq!(ir.triggers.len(), 1);
    let trig = &ir.triggers[0];
    assert_eq!(trig.event, TriggerEvent::CastSpell);
    assert!(trig.optional);
    assert_eq!(trig.unless_clause.as_deref(), Some("that player pays {1}"));
    assert!(trig.effects.iter().any(|e| matches!(
        e,
        AtomicEffect::DrawCards {
            count: EffectAmount::Fixed(1),
            ..
        }
    )));
}

#[test]
fn cyclonic_rift_bounce_and_overload() {
    let ir = synth(
        "Cyclonic Rift",
        "Instant",
        "Return target nonland permanent you don't control to its owner's hand.\nOverload {6}{U} (You may cast this spell for its overload cost. If you do, change \"target\" in its text to \"each\".)",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert!(ir.has_alternate_cost);
    assert!(
        ir.keywords
            .contains(&KeywordAbility::Overload("{6}{U}".to_owned()))
    );
    assert!(
        ir.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::BounceToHand { .. }))
    );
}

#[test]
fn cryptic_command_modal_choose_two() {
    let ir = synth(
        "Cryptic Command",
        "Instant",
        "Choose two \u{2014}\n\u{2022} Counter target spell.\n\u{2022} Return target permanent to its owner's hand.\n\u{2022} Tap all creatures your opponents control.\n\u{2022} Draw a card.",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert_eq!(ir.modals.len(), 1);
    let m = &ir.modals[0];
    assert_eq!(m.min_choices, 2);
    assert_eq!(m.max_choices, 2);
    assert_eq!(m.modes.len(), 4);
    assert!(
        m.modes[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::CounterTargetSpell { .. }))
    );
    assert!(
        m.modes[1]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::BounceToHand { .. }))
    );
    assert!(m.modes[2].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::TapOrUntap {
            action: TapAction::Tap,
            ..
        }
    )));
    assert!(m.modes[3].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::DrawCards {
            count: EffectAmount::Fixed(1),
            ..
        }
    )));
}

#[test]
fn tendrils_of_agony_storm_life_swing() {
    let ir = synth(
        "Tendrils of Agony",
        "Sorcery",
        "Target player loses 2 life and you gain 2 life.\nStorm (When you cast this spell, copy it for each spell cast before it this turn.)",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert!(ir.keywords.contains(&KeywordAbility::Storm));
    assert!(ir.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::LoseLife {
            amount: EffectAmount::Fixed(2),
            ..
        }
    )));
    assert!(ir.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::GainLife {
            amount: EffectAmount::Fixed(2),
            ..
        }
    )));
}

#[test]
fn maelstrom_wanderer_double_cascade_and_haste_grant() {
    let ir = synth(
        "Maelstrom Wanderer",
        "Legendary Creature \u{2014} Elemental",
        "Creatures you control have haste.\nCascade, cascade",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert!(ir.is_commander_candidate);
    let cascades = ir
        .keywords
        .iter()
        .filter(|k| matches!(k, KeywordAbility::Cascade))
        .count();
    assert_eq!(cascades, 2);
    assert!(ir.keywords.contains(&KeywordAbility::Haste));
}

#[test]
fn golgari_grave_troll_counters_regenerate_dredge() {
    let ir = synth(
        "Golgari Grave-Troll",
        "Creature \u{2014} Skeleton Troll",
        "This creature enters with a +1/+1 counter on it for each creature card in your graveyard.\n{1}, Remove a +1/+1 counter from this creature: Regenerate this creature.\nDredge 6 (If you would draw a card, you may mill six cards instead.)",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert!(ir.keywords.contains(&KeywordAbility::Dredge(6)));
    assert!(ir.replacements.iter().any(|r| matches!(
        r,
        ReplacementEffectIr::EntersWithCounters {
            count: EffectAmount::EachMatching(_),
            counter_type,
        } if counter_type == "+1/+1"
    )));
    assert_eq!(ir.activated.len(), 1);
    assert!(
        ir.activated[0]
            .costs
            .contains(&CostAtom::Mana("{1}".to_owned()))
    );
    assert!(
        ir.activated[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::Regenerate { .. }))
    );
}

#[test]
fn urzas_saga_chapters_i_ii_iii() {
    let ir = synth(
        "Urza's Saga",
        "Enchantment Land \u{2014} Urza's Saga",
        "I \u{2014} Urza's Saga gains \"{T}: Add {C}.\"\nII \u{2014} Urza's Saga gains \"{2}, {T}: Create a 0/0 colorless Construct artifact creature token.\"\nIII \u{2014} Search your library for an artifact card with mana cost {0} or {1}, put it onto the battlefield, then shuffle.",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert_eq!(ir.saga_chapters.len(), 3);
    assert_eq!(ir.saga_chapters[0].chapters, vec![1]);
    assert_eq!(ir.saga_chapters[1].chapters, vec![2]);
    assert_eq!(ir.saga_chapters[2].chapters, vec![3]);
    assert!(
        ir.saga_chapters[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::GrantAbility { .. }))
    );
    assert!(ir.saga_chapters[2].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::SearchLibrary { destination, shuffle: true, .. } if destination == "battlefield"
    )));
}

#[test]
fn saga_shared_chapter_numbers() {
    let ir = synth(
        "Sample Saga",
        "Enchantment \u{2014} Saga",
        "I, II \u{2014} Scry 2.\nIII \u{2014} Draw two cards.",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert_eq!(ir.saga_chapters.len(), 2);
    assert_eq!(ir.saga_chapters[0].chapters, vec![1, 2]);
    assert!(
        ir.saga_chapters[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::Scry { count: 2 }))
    );
    assert_eq!(ir.saga_chapters[1].chapters, vec![3]);
    assert!(ir.saga_chapters[1].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::DrawCards {
            count: EffectAmount::Fixed(2),
            ..
        }
    )));
}

#[test]
fn shahrazad_start_subgame() {
    let ir = synth(
        "Shahrazad",
        "Sorcery",
        "Players play a Magic subgame, using their libraries as their decks.",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert!(ir.spell_effects.contains(&AtomicEffect::StartSubgame));
}

#[test]
fn jace_the_mind_sculptor_loyalty_abilities_unicode_minus() {
    let ir = synth(
        "Jace, the Mind Sculptor",
        "Legendary Planeswalker \u{2014} Jace",
        "+2: Look at the top card of target player's library. You may put that card on the bottom of that player's library.\n0: Draw three cards, then put two cards from your hand on top of your library in any order.\n\u{2212}1: Return target creature to its owner's hand.\n\u{2212}12: Exile all cards from target player's library, then that player shuffles their hand into their library.",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert_eq!(ir.activated.len(), 4);
    let deltas: Vec<Option<i32>> = ir.activated.iter().map(|a| a.loyalty_delta).collect();
    assert_eq!(deltas, vec![Some(2), Some(0), Some(-1), Some(-12)]);
    assert!(ir.activated.iter().all(|a| a.sorcery_speed_only));
    assert!(
        ir.activated[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::LookAtTopLibrary { count: 1, .. }))
    );
    assert!(ir.activated[1].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::DrawCards {
            count: EffectAmount::Fixed(3),
            ..
        }
    )));
    assert!(
        ir.activated[2]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::BounceToHand { .. }))
    );
    assert!(
        ir.activated[3]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::ExileTarget { .. }))
    );
}

#[test]
fn lightning_greaves_equip_and_granted_keywords() {
    let ir = synth(
        "Lightning Greaves",
        "Artifact \u{2014} Equipment",
        "Equipped creature has haste and shroud.\nEquip {0}",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert!(
        ir.keywords
            .contains(&KeywordAbility::Equip("{0}".to_owned()))
    );
    assert!(ir.keywords.contains(&KeywordAbility::Haste));
    assert!(ir.keywords.contains(&KeywordAbility::Shroud));
}

#[test]
fn craterhoof_behemoth_etb_pump_and_haste() {
    let ir = synth(
        "Craterhoof Behemoth",
        "Creature \u{2014} Beast",
        "Haste\nWhen Craterhoof Behemoth enters, creatures you control gain trample and get +X/+X until end of turn, where X is the number of creatures you control.",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert!(ir.keywords.contains(&KeywordAbility::Haste));
    assert_eq!(ir.triggers.len(), 1);
    assert_eq!(ir.triggers[0].event, TriggerEvent::EntersBattlefield);
    assert!(ir.triggers[0].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::PumpCreature { until_end_of_turn: true, keywords, .. }
            if keywords.contains(&"trample".to_owned())
    )));
}

#[test]
fn wrath_of_god_board_wipe_cant_regenerate() {
    let ir = synth(
        "Wrath of God",
        "Sorcery",
        "Destroy all creatures. They can't be regenerated.",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert!(ir.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::BoardWipe {
            filter,
            action: WipeAction::Destroy,
            cant_regenerate: true,
        } if filter.contains("creatures")
    )));
}

#[test]
fn counterspell_basic() {
    let ir = synth("Counterspell", "Instant", "Counter target spell.");
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert!(ir.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::CounterTargetSpell {
            conditional_cost: None,
            ..
        }
    )));
}

#[test]
fn demonic_tutor_search_library_to_hand_shuffle() {
    let ir = synth(
        "Demonic Tutor",
        "Sorcery",
        "Search your library for a card, put that card into your hand, then shuffle.",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert!(ir.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::SearchLibrary {
            destination,
            shuffle: true,
            ..
        } if destination == "hand"
    )));
}

#[test]
fn farewell_modal_choose_one_or_more() {
    let ir = synth(
        "Farewell",
        "Sorcery",
        "Choose one or more \u{2014}\n\u{2022} Exile all artifacts.\n\u{2022} Exile all creatures.\n\u{2022} Exile all enchantments.\n\u{2022} Exile all graveyards.",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert_eq!(ir.modals.len(), 1);
    let m = &ir.modals[0];
    assert_eq!(m.min_choices, 1);
    assert_eq!(m.max_choices, u8::MAX);
    assert_eq!(m.modes.len(), 4);
    for mode in &m.modes {
        assert!(mode.effects.iter().any(|e| matches!(
            e,
            AtomicEffect::BoardWipe {
                action: WipeAction::Exile,
                ..
            }
        )));
    }
}

#[test]
fn commander_partner_background_and_companion() {
    let partner = synth(
        "Thrasios, Triton Hero",
        "Legendary Creature \u{2014} Merfolk Wizard",
        "Partner",
    );
    assert!(partner.keywords.contains(&KeywordAbility::Partner));
    assert!(partner.is_commander_candidate);

    let partner_with = synth(
        "Pir, Imaginative Rascal",
        "Legendary Creature \u{2014} Human",
        "Partner with Toothy, Imaginary Friend",
    );
    assert!(partner_with.keywords.contains(&KeywordAbility::PartnerWith(
        "Toothy, Imaginary Friend".to_owned()
    )));

    let bg = synth(
        "Wilson, Refined Grizzly",
        "Legendary Creature \u{2014} Bear Warrior",
        "Choose a Background",
    );
    assert!(bg.keywords.contains(&KeywordAbility::ChooseABackground));

    let comp = synth(
        "Lurrus of the Dream-Den",
        "Legendary Creature \u{2014} Cat Nightmare",
        "Companion \u{2014} Each permanent card in your starting deck has mana value 2 or less.\nLifelink",
    );
    assert!(
        comp.keywords
            .iter()
            .any(|k| matches!(k, KeywordAbility::Companion(_)))
    );
    assert!(comp.keywords.contains(&KeywordAbility::Lifelink));
}

#[test]
fn evergreen_keyword_line_parsing() {
    let ir = synth(
        "Akroma, Angel of Wrath",
        "Legendary Creature \u{2014} Angel",
        "Flying, first strike, vigilance, trample, haste, protection from black and from red",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert!(ir.keywords.contains(&KeywordAbility::Flying));
    assert!(ir.keywords.contains(&KeywordAbility::FirstStrike));
    assert!(ir.keywords.contains(&KeywordAbility::Vigilance));
    assert!(ir.keywords.contains(&KeywordAbility::Trample));
    assert!(ir.keywords.contains(&KeywordAbility::Haste));
    assert!(
        ir.keywords
            .iter()
            .any(|k| matches!(k, KeywordAbility::ProtectionFrom(_)))
    );
}

#[test]
fn defensive_and_combat_keywords_complete() {
    assert_eq!(
        parse_single_keyword("Double strike"),
        Some(KeywordAbility::DoubleStrike)
    );
    assert_eq!(
        parse_single_keyword("Deathtouch"),
        Some(KeywordAbility::Deathtouch)
    );
    assert_eq!(parse_single_keyword("Reach"), Some(KeywordAbility::Reach));
    assert_eq!(parse_single_keyword("Menace"), Some(KeywordAbility::Menace));
    assert_eq!(
        parse_single_keyword("Indestructible"),
        Some(KeywordAbility::Indestructible)
    );
    assert_eq!(
        parse_single_keyword("Hexproof"),
        Some(KeywordAbility::Hexproof)
    );
    assert_eq!(
        parse_single_keyword("Ward {2}"),
        Some(KeywordAbility::Ward("{2}".to_owned()))
    );
    assert_eq!(parse_single_keyword("Flash"), Some(KeywordAbility::Flash));
    assert_eq!(
        parse_single_keyword("Defender"),
        Some(KeywordAbility::Defender)
    );
    assert_eq!(parse_single_keyword("Infect"), Some(KeywordAbility::Infect));
    assert_eq!(
        parse_single_keyword("Toxic 3"),
        Some(KeywordAbility::Toxic(3))
    );
    assert_eq!(
        parse_single_keyword("Annihilator 4"),
        Some(KeywordAbility::Annihilator(4))
    );
    assert_eq!(
        parse_single_keyword("Crew 2"),
        Some(KeywordAbility::Crew(2))
    );
}

#[test]
fn cost_reduction_and_alternate_cost_keywords() {
    assert_eq!(
        parse_single_keyword("Kicker {1}{R}"),
        Some(KeywordAbility::Kicker("{1}{R}".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Multikicker {G}"),
        Some(KeywordAbility::Multikicker("{G}".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Flashback {2}{U}"),
        Some(KeywordAbility::Flashback("{2}{U}".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Madness {B}"),
        Some(KeywordAbility::Madness("{B}".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Affinity for artifacts"),
        Some(KeywordAbility::AffinityFor("artifacts".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Convoke"),
        Some(KeywordAbility::Convoke)
    );
    assert_eq!(parse_single_keyword("Delve"), Some(KeywordAbility::Delve));
    assert_eq!(
        parse_single_keyword("Cycling {2}"),
        Some(KeywordAbility::Cycling("{2}".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Unearth {1}{B}"),
        Some(KeywordAbility::Unearth("{1}{B}".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Prowess"),
        Some(KeywordAbility::Prowess)
    );
}

#[test]
fn landfall_and_constellation_ability_words() {
    let ir_land = synth(
        "Scute Swarm",
        "Creature \u{2014} Insect",
        "Landfall \u{2014} Whenever a land you control enters, create a 1/1 green Insect creature token.",
    );
    assert_eq!(ir_land.grade, CompilationGrade::Full);
    assert!(ir_land.keywords.contains(&KeywordAbility::Landfall));
    assert_eq!(ir_land.triggers[0].event, TriggerEvent::Landfall);
    assert!(ir_land.triggers[0].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::CreateTokens {
            count: EffectAmount::Fixed(1),
            power: Some(1),
            toughness: Some(1),
            ..
        }
    )));

    let ir_const = synth(
        "Eidolon of Blossoms",
        "Enchantment Creature \u{2014} Spirit",
        "Constellation \u{2014} Whenever an enchantment you control enters, draw a card.",
    );
    assert_eq!(ir_const.grade, CompilationGrade::Full);
    assert!(ir_const.keywords.contains(&KeywordAbility::Constellation));
    assert_eq!(ir_const.triggers[0].event, TriggerEvent::EntersBattlefield);
}

#[test]
fn trigger_event_variants_coverage() {
    let dies = synth(
        "Zulaport Cutthroat",
        "Creature \u{2014} Human Rogue Ally",
        "Whenever a creature you control dies, each opponent loses 1 life and you gain 1 life.",
    );
    assert_eq!(dies.triggers[0].event, TriggerEvent::Dies);

    let atk = synth(
        "Hero of Bladehold",
        "Creature \u{2014} Human Knight",
        "Whenever Hero of Bladehold attacks, create two 1/1 white Soldier creature tokens.",
    );
    assert_eq!(atk.triggers[0].event, TriggerEvent::Attacks);

    let dmg = synth(
        "Edric",
        "Legendary Creature \u{2014} Elf Rogue",
        "Whenever a creature deals combat damage to one of your opponents, draw a card.",
    );
    assert_eq!(dmg.triggers[0].event, TriggerEvent::DealsCombatDamage);

    let upkeep = synth(
        "Phyrexian Arena",
        "Enchantment",
        "At the beginning of your upkeep, you draw a card and you lose 1 life.",
    );
    assert_eq!(upkeep.triggers[0].event, TriggerEvent::Upkeep);

    let end_step = synth(
        "Consecrated Sphinx",
        "Creature \u{2014} Sphinx",
        "At the beginning of your end step, draw a card.",
    );
    assert_eq!(end_step.triggers[0].event, TriggerEvent::EndStep);

    let draw = synth(
        "Psychosis Crawler",
        "Artifact Creature \u{2014} Phyrexian Construct",
        "Whenever you draw a card, each opponent loses 1 life.",
    );
    assert_eq!(draw.triggers[0].event, TriggerEvent::DrawCard);
}

#[test]
fn monarch_initiative_extra_turn_mill_surveil_scry() {
    let ir = synth(
        "Grand Finale",
        "Sorcery",
        "You become the monarch. Take the initiative. Take an extra turn after this one. Target player mills 4 cards. Scry 2. Surveil 3.",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert!(ir.spell_effects.contains(&AtomicEffect::BecomeMonarch));
    assert!(ir.spell_effects.contains(&AtomicEffect::TakeInitiative));
    assert!(
        ir.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::ExtraTurn { .. }))
    );
    assert!(ir.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::Mill {
            count: EffectAmount::Fixed(4),
            ..
        }
    )));
    assert!(ir.spell_effects.contains(&AtomicEffect::Scry { count: 2 }));
    assert!(
        ir.spell_effects
            .contains(&AtomicEffect::Surveil { count: 3 })
    );
}

#[test]
fn replacement_enters_tapped_counters_and_would_instead() {
    let ir = synth(
        "Doubling Relic",
        "Artifact",
        "Doubling Relic enters tapped.\nDoubling Relic enters with three +1/+1 counters on it.\nIf you would draw a card, draw two cards instead.",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert!(ir.replacements.contains(&ReplacementEffectIr::EntersTapped));
    assert!(ir.replacements.iter().any(|r| matches!(
        r,
        ReplacementEffectIr::EntersWithCounters {
            count: EffectAmount::Fixed(3),
            counter_type,
        } if counter_type == "+1/+1"
    )));
    assert!(
        ir.replacements
            .iter()
            .any(|r| matches!(r, ReplacementEffectIr::WouldReplace { .. }))
    );
}

#[test]
fn return_from_graveyard_and_damage_effects() {
    let reanim = synth(
        "Reanimate",
        "Sorcery",
        "Return target creature card from a graveyard to the battlefield under your control.",
    );
    assert_eq!(reanim.grade, CompilationGrade::Full);
    assert!(reanim.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::ReturnFromGraveyard { destination, .. } if destination == "battlefield"
    )));

    let bolt = synth(
        "Lightning Bolt",
        "Instant",
        "Lightning Bolt deals 3 damage to any target.",
    );
    assert_eq!(bolt.grade, CompilationGrade::Full);
    assert!(bolt.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::DealDamage {
            amount: EffectAmount::Fixed(3),
            ..
        }
    )));
}

#[test]
fn reminder_text_and_normalization_helpers() {
    let stripped = strip_reminder_text("Flying (This creature can't be blocked.)  Haste (Quick.)");
    assert_eq!(stripped, "Flying Haste");

    let norm = normalize_oracle_text(
        "Urza, Lord High Artificer",
        "Urza\u{2019}s power: \u{2212}1 \u{2014} Urza smiles.",
    );
    assert!(norm.contains("~"));
    assert!(norm.contains("-1"));
    assert!(norm.contains("\u{2014}"));
}

#[test]
fn vanilla_creature_is_full_and_gibberish_is_fallback() {
    let vanilla = synth("Grizzly Bears", "Creature \u{2014} Bear", "");
    assert_eq!(vanilla.grade, CompilationGrade::Full);
    assert!(vanilla.unsupported_clauses.is_empty());

    let gibberish = synth(
        "Mystery Playtest Card",
        "Enchantment",
        "Blorbulate the astral flibber.",
    );
    assert_eq!(gibberish.grade, CompilationGrade::Fallback);
    assert_eq!(gibberish.unsupported_clauses.len(), 1);
}

#[test]
fn batch_coverage_telemetry_mixed_grades_and_determinism() {
    let cards = vec![
        OracleCardInput::new("Sol Ring", "Artifact", "{T}: Add {C}{C}."),
        OracleCardInput::new(
            "Partial Card",
            "Creature \u{2014} Weird",
            "Flying\nFlorb the quantum pancake.",
        ),
        OracleCardInput::new("Fallback Card", "Artifact", "Unrecognized esoteric ritual."),
        OracleCardInput::new("Counterspell", "Instant", "Counter target spell."),
    ];
    let r1 = synthesize_batch_report(&cards);
    let r2 = synthesize_batch_report(&cards);
    assert_eq!(r1.total_cards, 4);
    assert_eq!(r1.fully_compiled_count, 2);
    assert_eq!(r1.partially_compiled_count, 1);
    assert_eq!(r1.fallback_count, 1);
    // (2 * 10000 + 1 * 5000) / 4 = 6250 bps
    assert_eq!(r1.coverage_bps, 6250);
    assert_eq!(r1.unsupported_diagnostics.len(), 2);
    assert_eq!(r1.batch_digest, r2.batch_digest);
    assert_ne!(r1.batch_digest, 0);
    assert!(*r1.mechanic_histogram.get("flying").unwrap_or(&0) >= 1);
    assert!(*r1.mechanic_histogram.get("mana_ability").unwrap_or(&0) >= 1);
}

#[test]
fn empty_batch_report_is_well_defined() {
    let report = synthesize_batch_report(&[]);
    assert_eq!(report.total_cards, 0);
    assert_eq!(report.coverage_bps, 10_000);
    assert_eq!(report.fallback_count, 0);
}

#[test]
fn ir_serde_json_round_trip() {
    let ir = synth(
        "Cryptic Command",
        "Instant",
        "Choose two \u{2014}\n\u{2022} Counter target spell.\n\u{2022} Draw a card.",
    );
    let json = serde_json::to_string(&ir).expect("serialize IR");
    let back: crate::CompiledAbilityIr = serde_json::from_str(&json).expect("deserialize IR");
    assert_eq!(ir, back);
}

#[test]
fn showcase_helper_passes_all_invariants() {
    let summary = showcase_oracle_ability_synthesizer();
    assert!(summary.all_ok);
    assert_eq!(summary.showcase_card_count, 8);
    assert_eq!(summary.fully_compiled_count, 8);
    assert_eq!(summary.coverage_bps, 10_000);
    assert!(summary.distinct_mechanics >= 8);
    assert_ne!(summary.batch_digest, 0);
}

#[test]
fn single_line_planeswalker_starting_loyalty_and_bracketed_abilities() {
    let ir = synth(
        "Sample Planeswalker",
        "Legendary Planeswalker - Sample",
        "Starting loyalty 3. [+2]: Each player draws a card. [-1]: Target player draws a card. [-10]: Target player mills 20 cards.",
    );
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert!(ir.replacements.iter().any(|r| matches!(
        r,
        ReplacementEffectIr::EntersWithCounters {
            count: EffectAmount::Fixed(3),
            counter_type,
        } if counter_type == "loyalty"
    )));
    assert_eq!(ir.activated.len(), 3);
    assert_eq!(ir.activated[0].loyalty_delta, Some(2));
    assert_eq!(ir.activated[1].loyalty_delta, Some(-1));
    assert_eq!(ir.activated[2].loyalty_delta, Some(-10));
}

#[test]
fn single_line_keyword_trigger_and_mana_choice_symbols() {
    let snap = synth(
        "Sample Flash Creature",
        "Creature - Wizard",
        "Flash. When Sample Flash Creature enters, draw a card.",
    );
    assert_eq!(snap.grade, CompilationGrade::Full);
    assert!(snap.keywords.contains(&KeywordAbility::Flash));
    assert_eq!(snap.triggers.len(), 1);
    assert_eq!(snap.triggers[0].event, TriggerEvent::EntersBattlefield);

    let dual = synth("Sample Dual", "Land", "Enters tapped. {T}: Add {R} or {W}.");
    assert_eq!(dual.grade, CompilationGrade::Full);
    assert!(
        dual.replacements
            .contains(&ReplacementEffectIr::EntersTapped)
    );
    assert!(dual.activated[0].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::AddMana { symbols } if symbols == "{R} or {W}"
    )));
}

#[test]
fn aura_enchant_split_mid_sentence_wipe_and_plural_sacrifice() {
    let aura = synth(
        "Sample Control Aura",
        "Enchantment - Aura",
        "Enchant creature You control enchanted creature.",
    );
    assert_eq!(aura.grade, CompilationGrade::Full);
    assert_eq!(aura.spell_effects.len(), 2);

    let wipe = synth(
        "Sample Wipe Creature",
        "Creature - Elemental",
        "When Sample Wipe Creature enters, destroy all artifacts and enchantments.",
    );
    assert_eq!(wipe.grade, CompilationGrade::Full);
    assert!(wipe.triggers[0].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::BoardWipe {
            action: WipeAction::Destroy,
            ..
        }
    )));

    let edict = synth(
        "Sample Edict",
        "Sorcery",
        "Each opponent sacrifices a creature.",
    );
    assert_eq!(edict.grade, CompilationGrade::Full);
    assert!(edict.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::SacrificePermanent { target, .. } if target == "each opponent"
    )));
}

#[test]
fn investigate_discard_hand_dynamic_damage_and_that_much_life() {
    let clue = synth("Sample Clue Spell", "Instant", "Investigate.");
    assert_eq!(clue.grade, CompilationGrade::Full);
    assert!(clue.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::CreateTokens {
            count: EffectAmount::Fixed(1),
            name_or_types,
            ..
        } if name_or_types == "Clue artifact token"
    )));

    let disc = synth("Sample Wheel", "Sorcery", "Discard your hand.");
    assert_eq!(disc.grade, CompilationGrade::Full);
    assert!(disc.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::DiscardCards {
            count: EffectAmount::VariableX,
            ..
        }
    )));

    let fight_dmg = synth(
        "Sample Bite",
        "Instant",
        "Target creature you control deals damage equal to its power to target creature.",
    );
    assert_eq!(fight_dmg.grade, CompilationGrade::Full);
    assert!(fight_dmg.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::DealDamage {
            amount: EffectAmount::EachMatching(_),
            ..
        }
    )));

    let drain = synth(
        "Sample Drain Engine",
        "Enchantment",
        "Whenever you gain life, target opponent loses that much life.",
    );
    assert_eq!(drain.grade, CompilationGrade::Full);
    assert!(drain.triggers[0].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::LoseLife {
            amount: EffectAmount::EachMatching(s),
            target,
        } if s == "dynamic life change" && target == "target opponent"
    )));
}

#[test]
fn inline_modal_cost_reduction_additional_land_and_tap_cost() {
    let modal = synth(
        "Sample Inline Modal",
        "Instant",
        "Choose one - Destroy target artifact. - Draw two cards.",
    );
    assert_eq!(modal.grade, CompilationGrade::Full);
    assert_eq!(modal.modals.len(), 1);
    assert_eq!(modal.modals[0].modes.len(), 2);

    let red = synth(
        "Sample Medallion",
        "Artifact",
        "Artifact spells you cast cost {1} less to cast.",
    );
    assert_eq!(red.grade, CompilationGrade::Full);

    let land_plus = synth(
        "Sample Scout",
        "Creature - Elf",
        "You may play an additional land on each of your turns.",
    );
    assert_eq!(land_plus.grade, CompilationGrade::Full);

    let tap_cost = synth(
        "Sample Tapper",
        "Artifact",
        "Tap an untapped creature you control: Draw a card.",
    );
    assert_eq!(tap_cost.grade, CompilationGrade::Full);
    assert_eq!(tap_cost.activated.len(), 1);
}

#[test]
fn extended_standalone_keywords_and_add_word_mana() {
    for kw in [
        "Devoid",
        "Intimidate.",
        "Swampwalk",
        "Evolve",
        "Exalted",
        "Fear.",
    ] {
        let ir = synth("Sample Kw", "Creature", kw);
        assert_eq!(ir.grade, CompilationGrade::Full, "failed on {kw}");
    }

    let word_mana = synth("Sample Ritual", "Instant", "Add seven {R}.");
    assert_eq!(word_mana.grade, CompilationGrade::Full);
    assert!(word_mana.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::AddMana { symbols } if symbols == "{R}"
    )));
}

#[test]
fn wave36_reanimation_stax_reveal_and_replacement_patterns() {
    let reanim = synth(
        "Sample Reanimation",
        "Sorcery",
        "Put target creature card from a graveyard onto the battlefield under your control.",
    );
    assert_eq!(reanim.grade, CompilationGrade::Full);
    assert!(reanim.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::ReturnFromGraveyard { destination, .. } if destination == "battlefield"
    )));

    let stax = [
        "Each player can't cast more than one spell each turn.",
        "Each opponent can't draw more than one card each turn.",
        "You can't lose the game this turn.",
        "Nonbasic lands are Mountains.",
        "Each land is a Swamp in addition to its other land types.",
        "End the turn.",
        "All creatures able to block target creature this turn do so.",
        "Reveal the top five cards of your library.",
    ];
    for text in stax {
        let ir = synth("Sample Stax", "Enchantment", text);
        assert_eq!(ir.grade, CompilationGrade::Full, "failed on {text}");
    }

    let panharm = synth(
        "Sample Multiplier",
        "Artifact",
        "If an artifact or creature entering the battlefield causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time.",
    );
    assert_eq!(panharm.grade, CompilationGrade::Full);
    assert!(!panharm.replacements.is_empty());
}

#[test]
fn wave36_ability_word_stripping_and_gibberish_still_fallback() {
    let imprint = synth(
        "Sample Imprint Artifact",
        "Artifact",
        "Imprint - When Sample Imprint Artifact enters, you may exile an instant card from your hand.",
    );
    assert_eq!(imprint.triggers.len(), 1);
    assert_eq!(imprint.triggers[0].event, TriggerEvent::EntersBattlefield);

    let nonsense = synth(
        "Unknown Test Card",
        "Artifact",
        "Quorple the zintabulator twice.",
    );
    assert_eq!(nonsense.grade, CompilationGrade::Fallback);
}

#[test]
fn wave37_legacy_mill_mana_doublers_opponent_search_and_inline_kw() {
    let legacy_mill = synth(
        "Sample Miller",
        "Creature - Zombie",
        "When Sample Miller enters, put the top three cards of your library into your graveyard.",
    );
    assert_eq!(legacy_mill.grade, CompilationGrade::Full);
    assert!(legacy_mill.triggers[0].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::Mill {
            count: EffectAmount::Fixed(3),
            ..
        }
    )));

    let doubler = synth(
        "Sample Flare",
        "Enchantment",
        "Whenever a player taps a land for mana, that player adds one mana of any type that land produced.",
    );
    assert_eq!(doubler.grade, CompilationGrade::Full);
    assert!(
        doubler.triggers[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::AddMana { .. }))
    );

    let opp_tutor = synth(
        "Sample Bribe",
        "Sorcery",
        "Search target opponent's library for an artifact card and put that card onto the battlefield under your control.",
    );
    assert_eq!(opp_tutor.grade, CompilationGrade::Full);
    assert!(opp_tutor.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::SearchLibrary { destination, .. } if destination == "battlefield"
    )));

    let inline_kw = synth("Sample Vehicle", "Artifact - Vehicle", "Menace Crew 4");
    assert_eq!(inline_kw.grade, CompilationGrade::Full);
    assert!(inline_kw.keywords.contains(&KeywordAbility::Menace));
    assert!(inline_kw.keywords.contains(&KeywordAbility::Crew(4)));

    let nonsense2 = synth("Gibberish Two", "Sorcery", "Zorptastic flux capacitor.");
    assert_eq!(nonsense2.grade, CompilationGrade::Fallback);
}

#[test]
fn wave38_self_name_keyword_guard_dual_keywords_and_triggers() {
    // Card name equal to lowercase keyword must not turn granted keyword into "~".
    let lifelink_aura = synth(
        "lifelink",
        "Enchantment - Aura",
        "Enchanted creature has lifelink.",
    );
    assert_eq!(lifelink_aura.grade, CompilationGrade::Full);
    assert!(lifelink_aura.keywords.contains(&KeywordAbility::Lifelink));

    // "are indestructible" static clause.
    let forge = synth(
        "Sample Forge",
        "Artifact",
        "Artifacts you control are indestructible.",
    );
    assert_eq!(forge.grade, CompilationGrade::Full);
    assert!(forge.keywords.contains(&KeywordAbility::Indestructible));

    // Comma-separated mixed evergreen + non-IR keyword line.
    let dual_kw = synth("Sample Shade", "Creature - Shade", "Flying, fear.");
    assert_eq!(dual_kw.grade, CompilationGrade::Full);

    // Inline keyword + Daybound / Disturb pair.
    let day_pair = synth("Sample Traveler", "Creature - Human", "Menace Daybound");
    assert_eq!(day_pair.grade, CompilationGrade::Full);
    assert!(day_pair.keywords.contains(&KeywordAbility::Menace));

    // Trigger with "deals that much damage".
    let reflect = synth(
        "Sample Reckoner",
        "Creature - Minotaur",
        "Whenever Sample Reckoner is dealt damage, it deals that much damage to any target.",
    );
    assert_eq!(reflect.grade, CompilationGrade::Full);
    assert!(
        reflect.triggers[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::DealDamage { .. }))
    );

    // Trigger with "counter that spell".
    let chalice = synth(
        "Sample Chalice",
        "Artifact",
        "Whenever a player casts a spell with mana value equal to the number of charge counters on Sample Chalice, counter that spell.",
    );
    assert_eq!(chalice.grade, CompilationGrade::Full);
    assert!(
        chalice.triggers[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::CounterTargetSpell { .. }))
    );

    // Gibberish remains strictly Fallback.
    let nonsense3 = synth("Gibberish Three", "Instant", "Blargh snoodleflux wibble.");
    assert_eq!(nonsense3.grade, CompilationGrade::Fallback);
}

#[test]
fn wave39_proper_self_ref_trigger_punct_and_final_partials() {
    // Proper-noun self-reference normalizes Title Case while keeping lowercase prose intact.
    let intervention = synth(
        "divine intervention",
        "Enchantment",
        "At the beginning of your upkeep, remove an intervention counter from Divine Intervention.",
    );
    assert_eq!(intervention.grade, CompilationGrade::Full);
    assert!(
        intervention.triggers[0]
            .raw_text
            .contains("intervention counter from ~"),
        "raw_text={}",
        intervention.triggers[0].raw_text
    );

    // Lowercase keyword / keyword-action card names still refuse self-name replacement.
    let lifelink_aura = synth(
        "lifelink",
        "Enchantment - Aura",
        "Enchanted creature has lifelink.",
    );
    assert_eq!(lifelink_aura.grade, CompilationGrade::Full);
    assert!(lifelink_aura.keywords.contains(&KeywordAbility::Lifelink));

    let regen = synth("regenerate", "Instant", "Regenerate target creature.");
    assert_eq!(regen.grade, CompilationGrade::Full);
    assert!(
        regen
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::Regenerate { .. }))
    );

    // Period-separated trigger clause (no comma after "enters").
    let edict = synth(
        "plaguecrafter",
        "Creature - Human Shaman",
        "When Plaguecrafter enters. Each player sacrifices a creature or planeswalker. Each player who can't discards a card.",
    );
    assert_eq!(edict.grade, CompilationGrade::Full);
    assert!(
        edict.triggers[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::SacrificePermanent { .. }))
    );

    // Comma-less excess-damage follow-up trigger.
    let excess = synth(
        "sample inferno",
        "Instant",
        "When it deals excess damage this way destroy target artifact or enchantment.",
    );
    assert_eq!(excess.grade, CompilationGrade::Full);
    assert!(
        excess.triggers[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::DestroyTarget { .. }))
    );

    // "exile another target" emits ExileTarget.
    let drift = synth(
        "sample drift",
        "Enchantment",
        "Whenever you cycle a card, you may exile another target creature.",
    );
    assert_eq!(drift.grade, CompilationGrade::Full);
    assert!(
        drift.triggers[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::ExileTarget { .. }))
    );

    // Truncated trailing trigger stays Partial (never greenwashed), gibberish stays Fallback.
    let truncated = synth(
        "sample truncated",
        "Creature",
        "At the beginning of that turn's end step,",
    );
    assert_eq!(truncated.grade, CompilationGrade::Partial);

    let nonsense4 = synth("Gibberish Four", "Sorcery", "Snarfle quarkulate zizzle.");
    assert_eq!(nonsense4.grade, CompilationGrade::Fallback);
}
