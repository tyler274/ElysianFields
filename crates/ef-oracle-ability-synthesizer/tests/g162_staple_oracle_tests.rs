#![forbid(unsafe_code)]

use ef_oracle_ability_synthesizer::{
    AtomicEffect, KeywordAbility, OracleAbilitySynthesizer, OracleCardInput, ReplacementEffectIr,
    TriggerEvent, compute_ir_digest, parse_single_keyword,
};

fn g162_staple_cards() -> Vec<OracleCardInput> {
    vec![
        OracleCardInput::new(
            "Black Lotus",
            "Artifact",
            "{T}, Sacrifice Black Lotus: Add three mana of any one color.",
        )
        .with_mana_cost("{0}"),
        OracleCardInput::new(
            "Gilded Lotus",
            "Artifact",
            "{T}: Add three mana of any one color.",
        )
        .with_mana_cost("{5}"),
        OracleCardInput::new(
            "Bloom Tender",
            "Creature - Elf Druid",
            "{T}: For each color among permanents you control, add one mana of that color.",
        )
        .with_mana_cost("{1}{G}"),
        OracleCardInput::new(
            "Blightsteel Colossus",
            "Artifact Creature - Phyrexian Golem",
            "Trample, infect, indestructible\nIf Blightsteel Colossus would be put into a graveyard from anywhere, reveal Blightsteel Colossus and shuffle it into its owner's library instead.",
        )
        .with_mana_cost("{12}"),
        OracleCardInput::new(
            "Birds of Paradise",
            "Creature - Bird",
            "Flying\n{T}: Add one mana of any color.",
        )
        .with_mana_cost("{G}"),
        OracleCardInput::new(
            "Manamorphose",
            "Instant",
            "Add two mana in any combination of colors.\nDraw a card.",
        )
        .with_mana_cost("{1}{R/G}"),
        OracleCardInput::new(
            "Stifle",
            "Instant",
            "Counter target activated or triggered ability.",
        )
        .with_mana_cost("{U}"),
        OracleCardInput::new(
            "Disallow",
            "Instant",
            "Counter target spell, activated ability, or triggered ability.",
        )
        .with_mana_cost("{1}{U}{U}"),
        OracleCardInput::new(
            "Tale's End",
            "Instant",
            "Counter target activated ability, triggered ability, or legendary spell.",
        )
        .with_mana_cost("{1}{U}"),
        OracleCardInput::new(
            "Voidslime",
            "Instant",
            "Counter target spell, activated ability, or triggered ability.",
        )
        .with_mana_cost("{G}{U}{U}"),
        OracleCardInput::new(
            "Trickbind",
            "Instant",
            "Split second\nCounter target activated or triggered ability. If a permanent's ability is countered this way, activated abilities of that permanent can't be activated this turn.",
        )
        .with_mana_cost("{1}{U}"),
        OracleCardInput::new(
            "Smuggler's Copter",
            "Artifact - Vehicle",
            "Flying\nWhenever Smuggler's Copter attacks or blocks, you may draw a card. If you do, discard a card.\nCrew 1",
        )
        .with_mana_cost("{2}"),
        OracleCardInput::new(
            "Heart of Kiran",
            "Legendary Artifact - Vehicle",
            "Flying, vigilance\nCrew 3\nYou may remove a loyalty counter from a planeswalker you control rather than pay Heart of Kiran's crew cost.",
        )
        .with_mana_cost("{2}"),
        OracleCardInput::new(
            "Esika's Chariot",
            "Legendary Artifact - Vehicle",
            "When Esika's Chariot enters the battlefield, create two 2/2 green Cat creature tokens.\nWhenever Esika's Chariot attacks, create a token that's a copy of target token you control.\nCrew 4",
        )
        .with_mana_cost("{3}{G}"),
        OracleCardInput::new(
            "The Wandering Emperor",
            "Legendary Planeswalker",
            "Flash\n+1: Put a +1/+1 counter on up to one target creature. It gains first strike until end of turn.\n-1: Create a 2/2 white Samurai creature token with vigilance.\n-2: Exile target tapped creature. You gain 2 life.",
        )
        .with_mana_cost("{2}{W}{W}")
        .with_loyalty("3"),
        OracleCardInput::new(
            "Teferi, Hero of Dominaria",
            "Legendary Planeswalker - Teferi",
            "+1: Draw a card. At the beginning of the next end step, untap two lands.\n-3: Put target nonland permanent into its owner's library third from the top.\n-8: You get an emblem with \"Whenever you draw a card, exile target permanent an opponent controls.\"",
        )
        .with_mana_cost("{3}{W}{U}")
        .with_loyalty("4"),
        OracleCardInput::new(
            "Teferi, Time Raveler",
            "Legendary Planeswalker - Teferi",
            "Each opponent can cast spells only any time they could cast a sorcery.\n+1: Until your next turn, you may cast sorcery spells as though they had flash.\n-3: Return up to one target artifact, creature, or enchantment to its owner's hand. Draw a card.",
        )
        .with_mana_cost("{1}{W}{U}")
        .with_loyalty("4"),
        OracleCardInput::new(
            "Wrenn and Six",
            "Legendary Planeswalker - Wrenn",
            "+1: Return up to one target land card from your graveyard to your hand.\n-1: Wrenn and Six deals 1 damage to any target.\n-7: You get an emblem with \"Instant and sorcery cards in your graveyard have retrace.\"",
        )
        .with_mana_cost("{R}{G}")
        .with_loyalty("3"),
        OracleCardInput::new(
            "Oko, Thief of Crowns",
            "Legendary Planeswalker - Oko",
            "+2: Create a Food token.\n+1: Target artifact or creature loses all abilities and becomes a green Elk creature with base power and toughness 3/3.\n-5: Exchange control of target artifact or creature you control and target creature an opponent controls with power 3 or less.",
        )
        .with_mana_cost("{1}{G}{U}")
        .with_loyalty("4"),
        OracleCardInput::new(
            "Ragavan, Nimble Pilferer",
            "Legendary Creature - Monkey Pirate",
            "Whenever Ragavan, Nimble Pilferer deals combat damage to a player, create a Treasure token and exile the top card of that player's library. Until end of turn, you may cast that card.\nDash {1}{R}",
        )
        .with_mana_cost("{R}"),
        OracleCardInput::new(
            "Orcish Bowmasters",
            "Creature - Orc Archer",
            "Flash\nWhen Orcish Bowmasters enters the battlefield and whenever an opponent draws a card except the first one they draw in each of their draw steps, Orcish Bowmasters deals 1 damage to any target. Then amass Orcs 1.",
        )
        .with_mana_cost("{1}{B}"),
        OracleCardInput::new(
            "Sheoldred, the Apocalypse",
            "Legendary Creature - Phyrexian Praetor",
            "Deathtouch\nWhenever you draw a card, you gain 2 life.\nWhenever an opponent draws a card, they lose 2 life.",
        )
        .with_mana_cost("{2}{B}{B}"),
        OracleCardInput::new(
            "The One Ring",
            "Legendary Artifact",
            "Indestructible\nWhen The One Ring enters the battlefield, if you cast it, you gain protection from everything until your next turn.\nAt the beginning of your upkeep, you lose 1 life for each burden counter on The One Ring.\n{T}: Put a burden counter on The One Ring, then draw a card for each burden counter on The One Ring.",
        )
        .with_mana_cost("{4}"),
        OracleCardInput::new(
            "Uro, Titan of Nature's Wrath",
            "Legendary Creature - Elder Giant",
            "When Uro enters the battlefield, sacrifice it unless it escaped.\nWhenever Uro enters the battlefield or attacks, you gain 3 life and draw a card, then you may put a land card from your hand onto the battlefield.\nEscape {G}{G}{U}{U}",
        )
        .with_mana_cost("{1}{G}{U}"),
        OracleCardInput::new(
            "Kroxa, Titan of Death's Hunger",
            "Legendary Creature - Elder Giant",
            "When Kroxa enters the battlefield, sacrifice it unless it escaped.\nWhenever Kroxa enters the battlefield or attacks, each opponent discards a card, then each opponent who didn't discard a nonland card this way loses 3 life.\nEscape {B}{B}{R}{R}",
        )
        .with_mana_cost("{B}{R}"),
        OracleCardInput::new(
            "Fable of the Mirror-Breaker",
            "Enchantment - Saga",
            "I - Create a 2/2 red Goblin Shaman creature token with \"Whenever this creature attacks, create a Treasure token.\"\nII - You may discard up to two cards. If you do, draw that many cards.\nIII - Exile this Saga, then return it to the battlefield transformed under your control.",
        )
        .with_mana_cost("{2}{R}"),
        OracleCardInput::new(
            "Ledger Shredder",
            "Creature - Bird Advisor",
            "Flying\nWhenever a player casts their second spell each turn, Ledger Shredder connives.",
        )
        .with_mana_cost("{1}{U}"),
        OracleCardInput::new(
            "Murktide Regent",
            "Creature - Dragon",
            "Delve\nFlying\nMurktide Regent enters the battlefield with a +1/+1 counter on it for each instant and sorcery card exiled with it.",
        )
        .with_mana_cost("{5}{U}{U}"),
        OracleCardInput::new(
            "Dragon's Rage Channeler",
            "Creature - Human Shaman",
            "Whenever you cast a noncreature spell, surveil 1.\nDelirium - As long as there are four or more card types among cards in your graveyard, Dragon's Rage Channeler gets +2/+2, has flying, and attacks each combat if able.",
        )
        .with_mana_cost("{R}"),
        OracleCardInput::new(
            "Unholy Heat",
            "Instant",
            "Unholy Heat deals 2 damage to target creature or planeswalker.\nDelirium - Unholy Heat deals 6 damage instead if there are four or more card types among cards in your graveyard.",
        )
        .with_mana_cost("{R}"),
        OracleCardInput::new(
            "Expressive Iteration",
            "Sorcery",
            "Look at the top three cards of your library. Put one of them into your hand, put one of them on the bottom of your library, and exile one of them. You may play the exiled card this turn.",
        )
        .with_mana_cost("{U}{R}"),
        OracleCardInput::new(
            "Lorien Revealed",
            "Sorcery",
            "Draw three cards.\nIslandcycling {1}",
        )
        .with_mana_cost("{3}{U}{U}"),
        OracleCardInput::new(
            "Troll of Khazad-dum",
            "Creature - Troll",
            "Troll of Khazad-dum can't be blocked except by three or more creatures.\nSwampcycling {1}",
        )
        .with_mana_cost("{5}{B}"),
        OracleCardInput::new(
            "Oliphaunt",
            "Creature - Elephant",
            "Trample\nWhenever Oliphaunt attacks, another target creature you control gets +2/+0 and gains trample until end of turn.\nMountaincycling {1}",
        )
        .with_mana_cost("{5}{R}"),
        OracleCardInput::new(
            "Generous Ent",
            "Creature - Treefolk",
            "Reach\nWhen Generous Ent enters the battlefield, create a Food token.\nForestcycling {1}",
        )
        .with_mana_cost("{5}{G}"),
        OracleCardInput::new(
            "Grief",
            "Creature - Elemental Incarnation",
            "Menace\nWhen Grief enters the battlefield, target opponent reveals their hand. You choose a nonland card from it. That player discards that card.\nEvoke - Exile a black card from your hand.",
        )
        .with_mana_cost("{2}{B}{B}"),
        OracleCardInput::new(
            "Solitude",
            "Creature - Elemental Incarnation",
            "Flash\nLifelink\nWhen Solitude enters the battlefield, exile up to one other target creature. That creature's controller gains life equal to its power.\nEvoke - Exile a white card from your hand.",
        )
        .with_mana_cost("{3}{W}{W}"),
        OracleCardInput::new(
            "Fury",
            "Creature - Elemental Incarnation",
            "Double strike\nWhen Fury enters the battlefield, it deals 4 damage divided as you choose among any number of target creatures and/or planeswalkers.\nEvoke - Exile a red card from your hand.",
        )
        .with_mana_cost("{3}{R}{R}"),
        OracleCardInput::new(
            "Subtlety",
            "Creature - Elemental Incarnation",
            "Flash\nFlying\nWhen Subtlety enters the battlefield, choose up to one target creature spell or planeswalker spell. Its owner puts it on the top or bottom of their library.\nEvoke - Exile a blue card from your hand.",
        )
        .with_mana_cost("{2}{U}{U}"),
        OracleCardInput::new(
            "Endurance",
            "Creature - Elemental Incarnation",
            "Flash\nReach\nWhen Endurance enters the battlefield, up to one target player puts all the cards from their graveyard on the bottom of their library in a random order.\nEvoke - Exile a green card from your hand.",
        )
        .with_mana_cost("{1}{G}{G}"),
        OracleCardInput::new(
            "Bridge from Below",
            "Enchantment",
            "Whenever a nontoken creature is put into your graveyard from the battlefield, if Bridge from Below is in your graveyard, create a 2/2 black Zombie creature token.\nWhen a creature is put into an opponent's graveyard from the battlefield, if Bridge from Below is in your graveyard, exile Bridge from Below.",
        )
        .with_mana_cost("{B}{B}{B}"),
        OracleCardInput::new(
            "Hogaak, Arisen Necropolis",
            "Legendary Creature - Avatar",
            "Convoke\nDelve\nTrample\nYou can't spend mana to cast this spell.",
        )
        .with_mana_cost("{5}{B/G}{B/G}"),
        OracleCardInput::new(
            "Vengevine",
            "Creature - Elemental",
            "Haste\nWhenever you cast a spell, if it's the second creature spell you cast this turn, you may return Vengevine from your graveyard to the battlefield.",
        )
        .with_mana_cost("{2}{G}{G}"),
        OracleCardInput::new(
            "Arclight Phoenix",
            "Creature - Phoenix",
            "Flying, haste\nAt the beginning of combat on your turn, if you've cast three or more instant and sorcery spells this turn, return Arclight Phoenix from your graveyard to the battlefield.",
        )
        .with_mana_cost("{3}{R}"),
        OracleCardInput::new(
            "Narcomoeba",
            "Creature - Illusion",
            "Flying\nWhen Narcomoeba is put into your graveyard from your library, you may put it onto the battlefield.",
        )
        .with_mana_cost("{1}{U}"),
        OracleCardInput::new(
            "Creeping Chill",
            "Sorcery",
            "Creeping Chill deals 3 damage to each opponent and you gain 3 life.\nWhen Creeping Chill is put into your graveyard from your library, you may exile it. If you do, Creeping Chill deals 3 damage to each opponent and you gain 3 life.",
        )
        .with_mana_cost("{3}{B}"),
        OracleCardInput::new(
            "Prized Amalgam",
            "Creature - Zombie",
            "Whenever a creature enters the battlefield, if it entered from your graveyard or you cast it from your graveyard, return Prized Amalgam from your graveyard to the battlefield tapped at the beginning of the next end step.",
        )
        .with_mana_cost("{1}{U}{B}"),
        OracleCardInput::new(
            "Bloodghast",
            "Creature - Vampire Spirit",
            "Bloodghast can't block.\nBloodghast has haste as long as an opponent has 10 or less life.\nLandfall - Whenever a land enters the battlefield under your control, you may return Bloodghast from your graveyard to the battlefield.",
        )
        .with_mana_cost("{B}{B}"),
        OracleCardInput::new(
            "Nether Spirit",
            "Creature - Spirit",
            "At the beginning of your upkeep, if Nether Spirit is the only creature card in your graveyard, you may return Nether Spirit to the battlefield.",
        )
        .with_mana_cost("{1}{B}{B}"),
        OracleCardInput::new(
            "Stinkweed Imp",
            "Creature - Imp",
            "Flying\nWhenever Stinkweed Imp deals combat damage to a creature, destroy that creature.\nDredge 5",
        )
        .with_mana_cost("{2}{B}"),
    ]
}

#[test]
fn fifty_distinct_g162_staples_synthesize_deterministically() {
    let synth = OracleAbilitySynthesizer::new();
    let cards = g162_staple_cards();
    assert_eq!(cards.len(), 50);

    let report_a = synth.synthesize_batch(&cards);
    let report_b = synth.synthesize_batch(&cards);
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.total_cards, 50);

    let by_name = |name: &str| {
        let card = cards
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("missing fixture {name}"));
        synth.synthesize(card)
    };

    let lotus = by_name("Black Lotus");
    assert!(lotus.activated.iter().any(|a| {
        a.effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::AddMana { symbols } if symbols == "ANY"))
    }));
    assert_eq!(lotus.ir_digest, compute_ir_digest(&lotus));

    let manamorphose = by_name("Manamorphose");
    assert!(
        manamorphose
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::AddMana { symbols } if symbols == "ANY"))
    );

    let stifle = by_name("Stifle");
    assert!(stifle.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::CounterTargetSpell { target, .. } if target == "target ability"
    )));

    let trickbind = by_name("Trickbind");
    assert!(trickbind.keywords.contains(&KeywordAbility::SplitSecond));
    assert!(
        trickbind
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::CounterTargetSpell { .. }))
    );

    let solitude = by_name("Solitude");
    assert!(solitude.keywords.contains(&KeywordAbility::Flash));
    assert!(solitude.keywords.contains(&KeywordAbility::Lifelink));
    assert!(solitude.triggers.iter().any(|t| {
        t.effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::ExileTarget { .. }))
    }));

    let narcomoeba = by_name("Narcomoeba");
    assert!(
        narcomoeba
            .triggers
            .iter()
            .any(|t| t.event == TriggerEvent::Dies)
    );

    let hogaak = by_name("Hogaak, Arisen Necropolis");
    assert!(hogaak.keywords.contains(&KeywordAbility::Convoke));
    assert!(hogaak.keywords.contains(&KeywordAbility::Delve));
    assert!(hogaak.keywords.contains(&KeywordAbility::Trample));

    let stinkweed = by_name("Stinkweed Imp");
    assert!(stinkweed.keywords.contains(&KeywordAbility::Flying));
    assert!(stinkweed.keywords.contains(&KeywordAbility::Dredge(5)));

    let lorien = by_name("Lorien Revealed");
    assert!(
        lorien
            .keywords
            .iter()
            .any(|k| matches!(k, KeywordAbility::Cycling(c) if c.starts_with("islandcycling")))
    );

    let bloodghast = by_name("Bloodghast");
    assert!(
        bloodghast
            .triggers
            .iter()
            .any(|t| t.event == TriggerEvent::Landfall)
    );

    assert!(
        report_a.coverage_bps >= 5_000,
        "expected >= 50% coverage across 50 staples, got {} (fallback={})",
        report_a.coverage_bps,
        report_a.fallback_count
    );
}

#[test]
fn g162_parser_fixes_mana_counters_triggers_and_hyphen_keywords() {
    assert_eq!(
        parse_single_keyword("Multikicker - {1}{W}"),
        Some(KeywordAbility::Multikicker("{1}{W}".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Dredge - 4"),
        Some(KeywordAbility::Dredge(4))
    );
    assert_eq!(
        parse_single_keyword("Crew - 3"),
        Some(KeywordAbility::Crew(3))
    );
    assert_eq!(
        parse_single_keyword("Annihilator - 2"),
        Some(KeywordAbility::Annihilator(2))
    );
    assert_eq!(
        parse_single_keyword("Toxic - 1"),
        Some(KeywordAbility::Toxic(1))
    );

    let synth = OracleAbilitySynthesizer::new();

    // Legacy "end of each turn" trigger maps to EndStep
    let end_turn_card = OracleCardInput::new(
        "Test Legacy End Step",
        "Enchantment",
        "At the end of each turn, draw a card.",
    );
    let end_ir = synth.synthesize(&end_turn_card);
    assert!(
        end_ir
            .triggers
            .iter()
            .any(|t| t.event == TriggerEvent::EndStep),
        "expected EndStep trigger in {:?}",
        end_ir.triggers
    );

    // "Destroy up to ..." and "Exile up to ..."
    let destroy_up_to = OracleCardInput::new(
        "Test Up To Destroy",
        "Sorcery",
        "Destroy up to one target artifact.",
    );
    assert!(
        synth
            .synthesize(&destroy_up_to)
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::DestroyTarget { .. }))
    );

    // New counter type recognition
    let finality_card = OracleCardInput::new(
        "Test Finality Shrine",
        "Creature - Spirit",
        "Test Finality Shrine enters with a finality counter on it.",
    );
    assert!(
        synth
            .synthesize(&finality_card)
            .replacements
            .iter()
            .any(|r| matches!(
                r,
                ReplacementEffectIr::EntersWithCounters { counter_type, .. } if counter_type == "finality"
            ))
    );

    let brick_card = OracleCardInput::new(
        "Test Brick Monument",
        "Artifact",
        "Test Brick Monument enters with two brick counters on it.",
    );
    assert!(
        synth
            .synthesize(&brick_card)
            .replacements
            .iter()
            .any(|r| matches!(
                r,
                ReplacementEffectIr::EntersWithCounters { counter_type, .. } if counter_type == "brick"
            ))
    );
}
