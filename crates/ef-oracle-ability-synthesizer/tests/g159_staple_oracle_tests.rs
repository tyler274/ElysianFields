#![forbid(unsafe_code)]

use ef_oracle_ability_synthesizer::{
    CompilationGrade, KeywordAbility, OracleAbilitySynthesizer, OracleCardInput,
    ReplacementEffectIr, TriggerEvent, compute_ir_digest, parse_single_keyword,
};

fn g159_staple_cards() -> Vec<OracleCardInput> {
    vec![
        OracleCardInput::new(
            "Thespian's Stage",
            "Land",
            "{T}: Add {C}.\n{2}, {T}: Thespian's Stage becomes a copy of target land, except it has this ability.",
        ),
        OracleCardInput::new(
            "Griselbrand",
            "Legendary Creature - Demon",
            "Flying, lifelink\nPay 7 life: Draw seven cards.",
        )
        .with_mana_cost("{4}{B}{B}{B}{B}"),
        OracleCardInput::new(
            "Wasteland",
            "Land",
            "{T}: Add {C}.\n{T}, Sacrifice Wasteland: Destroy target nonbasic land.",
        ),
        OracleCardInput::new(
            "Strip Mine",
            "Land",
            "{T}: Add {C}.\n{T}, Sacrifice Strip Mine: Destroy target land.",
        ),
        OracleCardInput::new(
            "Splinter Twin",
            "Enchantment - Aura",
            "Enchant creature\nEnchanted creature has \"{T}: Create a token that's a copy of this creature, except it has haste. Exile it at the beginning of the next end step.\"",
        )
        .with_mana_cost("{2}{R}{R}"),
        OracleCardInput::new(
            "Phantasmal Image",
            "Creature - Illusion",
            "You may have Phantasmal Image enter the battlefield as a copy of any creature on the battlefield, except it's an Illusion in addition to its other types and it has \"When this creature becomes the target of a spell or ability, sacrifice it.\"",
        )
        .with_mana_cost("{1}{U}"),
        OracleCardInput::new(
            "Phyrexian Metamorph",
            "Artifact Creature - Phyrexian Shapeshifter",
            "You may have Phyrexian Metamorph enter the battlefield as a copy of any artifact or creature on the battlefield, except it's an artifact in addition to its other types.",
        )
        .with_mana_cost("{3}{U/P}"),
        OracleCardInput::new(
            "Sakashima the Impostor",
            "Legendary Creature - Human Rogue",
            "You may have Sakashima the Impostor enter the battlefield as a copy of any creature on the battlefield, except its name is Sakashima the Impostor, it's legendary in addition to its other types, and it has \"{2}{U}{U}: Return Sakashima the Impostor to its owner's hand at the beginning of the next end step.\"",
        )
        .with_mana_cost("{2}{U}{U}"),
        OracleCardInput::new(
            "Rishadan Port",
            "Land",
            "{T}: Add {C}.\n{1}, {T}: Tap target land.",
        ),
        OracleCardInput::new(
            "Maze of Ith",
            "Land",
            "{T}: Untap target attacking creature. Prevent all combat damage that would be dealt to and dealt by that creature this turn.",
        ),
        OracleCardInput::new(
            "Tolaria West",
            "Land",
            "Tolaria West enters the battlefield tapped.\n{T}: Add {U}.\nTransmute {1}{U}{U}",
        ),
        OracleCardInput::new(
            "Academy Ruins",
            "Legendary Land",
            "{T}: Add {C}.\n{1}{U}, {T}: Put target artifact card from your graveyard on top of your library.",
        ),
        OracleCardInput::new(
            "Volrath's Stronghold",
            "Legendary Land",
            "{T}: Add {C}.\n{1}{B}, {T}: Put target creature card from your graveyard on top of your library.",
        ),
        OracleCardInput::new(
            "Phyrexian Tower",
            "Legendary Land",
            "{T}: Add {C}.\n{T}, Sacrifice a creature: Add {B}{B}.",
        ),
        OracleCardInput::new(
            "High Market",
            "Land",
            "{T}: Add {C}.\n{T}, Sacrifice a creature: You gain 1 life.",
        ),
        OracleCardInput::new(
            "City of Traitors",
            "Land",
            "When you play another land, sacrifice City of Traitors.\n{T}: Add {C}{C}.",
        ),
        OracleCardInput::new(
            "Ancient Tomb",
            "Land",
            "{T}: Add {C}{C}. Ancient Tomb deals 2 damage to you.",
        ),
        OracleCardInput::new(
            "Scavenging Ooze",
            "Creature - Ooze",
            "{G}: Exile target card from a graveyard. If it was a creature card, put a +1/+1 counter on Scavenging Ooze and you gain 1 life.",
        )
        .with_mana_cost("{1}{G}"),
        OracleCardInput::new(
            "Tarmogoyf",
            "Creature - Lhurgoyf",
            "Tarmogoyf's power is equal to the number of card types among cards in all graveyards and its toughness is equal to that number plus 1.",
        )
        .with_mana_cost("{1}{G}"),
        OracleCardInput::new(
            "Dark Confidant",
            "Creature - Human Wizard",
            "At the beginning of your upkeep, reveal the top card of your library and put that card into your hand. You lose life equal to its mana value.",
        )
        .with_mana_cost("{1}{B}"),
        OracleCardInput::new(
            "Stoneforge Mystic",
            "Creature - Kor Artificer",
            "When Stoneforge Mystic enters the battlefield, you may search your library for an Equipment card, reveal it, put it into your hand, then shuffle.\n{1}{W}, {T}: You may put an Equipment card from your hand onto the battlefield.",
        )
        .with_mana_cost("{1}{W}"),
        OracleCardInput::new(
            "Sword of Feast and Famine",
            "Artifact - Equipment",
            "Equipped creature gets +2/+2 and has protection from black and from green.\nWhenever equipped creature deals combat damage to a player, that player discards a card and you untap all lands you control.\nEquip {2}",
        )
        .with_mana_cost("{3}"),
        OracleCardInput::new(
            "Skullclamp",
            "Artifact - Equipment",
            "Equipped creature gets +1/-1.\nWhenever equipped creature dies, draw two cards.\nEquip {1}",
        )
        .with_mana_cost("{1}"),
        OracleCardInput::new(
            "Umezawa's Jitte",
            "Legendary Artifact - Equipment",
            "Whenever equipped creature deals combat damage, put two charge counters on Umezawa's Jitte.\nRemove a charge counter from Umezawa's Jitte: Choose one - Equipped creature gets +2/+2 until end of turn; or target creature gets -1/-1 until end of turn; or you gain 2 life.\nEquip {2}",
        )
        .with_mana_cost("{2}"),
        OracleCardInput::new(
            "Sensei's Divining Top",
            "Artifact",
            "{1}: Look at the top three cards of your library, then put them back in any order.\n{T}: Draw a card, then put Sensei's Divining Top on top of its owner's library.",
        )
        .with_mana_cost("{1}"),
        OracleCardInput::new(
            "Birthing Pod",
            "Artifact",
            "{1}{G/P}, {T}, Sacrifice a creature: Search your library for a creature card with mana value equal to 1 plus the sacrificed creature's mana value, put that card onto the battlefield, then shuffle. Activate only as a sorcery.",
        )
        .with_mana_cost("{3}{G/P}"),
        OracleCardInput::new(
            "Survival of the Fittest",
            "Enchantment",
            "{G}, Discard a creature card: Search your library for a creature card, reveal it, put it into your hand, then shuffle.",
        )
        .with_mana_cost("{1}{G}"),
        OracleCardInput::new(
            "Aluren",
            "Enchantment",
            "Any player may cast creature spells with mana value 3 or less without paying their mana costs and as though they had flash.",
        )
        .with_mana_cost("{2}{G}{G}"),
        OracleCardInput::new(
            "Food Chain",
            "Enchantment",
            "Exile a creature you control: Add X mana of any one color, where X is 1 plus the exiled creature's mana value. Spend this mana only to cast creature spells.",
        )
        .with_mana_cost("{2}{G}"),
        OracleCardInput::new(
            "Sneak Attack",
            "Enchantment",
            "{R}: You may put a creature card from your hand onto the battlefield. That creature gains haste. Sacrifice the creature at the beginning of the next end step.",
        )
        .with_mana_cost("{3}{R}"),
        OracleCardInput::new(
            "Show and Tell",
            "Sorcery",
            "Each player may put an artifact, creature, enchantment, or land card from their hand onto the battlefield.",
        )
        .with_mana_cost("{2}{U}"),
        OracleCardInput::new(
            "Omniscience",
            "Enchantment",
            "You may cast spells from your hand without paying their mana costs.",
        )
        .with_mana_cost("{7}{U}{U}{U}"),
        OracleCardInput::new(
            "Natural Order",
            "Sorcery",
            "As an additional cost to cast this spell, sacrifice a green creature.\nSearch your library for a green creature card, put it onto the battlefield, then shuffle.",
        )
        .with_mana_cost("{2}{G}{G}"),
        OracleCardInput::new(
            "Green Sun's Zenith",
            "Sorcery",
            "Search your library for a green creature card with mana value X or less, put it onto the battlefield, then shuffle. Shuffle Green Sun's Zenith into its owner's library.",
        )
        .with_mana_cost("{X}{G}"),
        OracleCardInput::new(
            "Chord of Calling",
            "Instant",
            "Convoke\nSearch your library for a creature card with mana value X or less, put it onto the battlefield, then shuffle.",
        )
        .with_mana_cost("{X}{G}{G}{G}"),
        OracleCardInput::new(
            "Finale of Devastation",
            "Sorcery",
            "Search your library and/or graveyard for a creature card with mana value X or less and put it onto the battlefield. If you search your library this way, shuffle. If X is 10 or more, creatures you control get +X/+X and gain haste until end of turn.",
        )
        .with_mana_cost("{X}{G}{G}"),
        OracleCardInput::new(
            "Gamble",
            "Sorcery",
            "Search your library for a card, put that card into your hand, discard a card at random, then shuffle.",
        )
        .with_mana_cost("{R}"),
        OracleCardInput::new(
            "Buried Alive",
            "Sorcery",
            "Search your library for up to three creature cards, put them into your graveyard, then shuffle.",
        )
        .with_mana_cost("{2}{B}"),
        OracleCardInput::new(
            "Entomb",
            "Instant",
            "Search your library for a card, put that card into your graveyard, then shuffle.",
        )
        .with_mana_cost("{B}"),
        OracleCardInput::new(
            "Reanimate",
            "Sorcery",
            "Put target creature card from a graveyard onto the battlefield under your control. You lose life equal to its mana value.",
        )
        .with_mana_cost("{B}"),
        OracleCardInput::new(
            "Animate Dead",
            "Enchantment - Aura",
            "Enchant creature card in a graveyard\nWhen Animate Dead enters the battlefield, if it's on the battlefield, it loses \"enchant creature card in a graveyard\" and gains \"enchant creature put onto the battlefield with Animate Dead.\" Return enchanted creature card to the battlefield under your control and attach Animate Dead to it. When Animate Dead leaves the battlefield, that creature's controller sacrifices it.",
        )
        .with_mana_cost("{1}{B}"),
        OracleCardInput::new(
            "Necromancy",
            "Enchantment",
            "You may cast Necromancy as though it had flash. If you cast it any time a sorcery couldn't have been cast, the controller of the permanent it becomes sacrifices it at the beginning of the next cleanup step.\nWhen Necromancy enters the battlefield, if it's on the battlefield, it becomes an Aura with \"enchant creature put onto the battlefield with Necromancy.\" Put target creature card from a graveyard onto the battlefield under your control and attach Necromancy to it.",
        )
        .with_mana_cost("{2}{B}"),
        OracleCardInput::new(
            "Living Death",
            "Sorcery",
            "Each player exiles all creature cards from their graveyard, then sacrifices all creatures they control, then puts all cards they exiled this way onto the battlefield.",
        )
        .with_mana_cost("{3}{B}{B}"),
        OracleCardInput::new(
            "Damnation",
            "Sorcery",
            "Destroy all creatures. They can't be regenerated.",
        )
        .with_mana_cost("{2}{B}{B}"),
        OracleCardInput::new(
            "Toxic Deluge",
            "Sorcery",
            "As an additional cost to cast this spell, pay X life.\nAll creatures get -X/-X until end of turn.",
        )
        .with_mana_cost("{2}{B}"),
        OracleCardInput::new(
            "Fire Covenant",
            "Instant",
            "As an additional cost to cast this spell, pay X life.\nFire Covenant deals X damage divided as you choose among any number of target creatures.",
        )
        .with_mana_cost("{1}{B}{R}"),
        OracleCardInput::new(
            "Aetherflux Reservoir",
            "Artifact",
            "Whenever you cast a spell, you gain 1 life for each spell you've cast this turn.\nPay 50 life: Aetherflux Reservoir deals 50 damage to any target.",
        )
        .with_mana_cost("{4}"),
        OracleCardInput::new(
            "Bolas's Citadel",
            "Legendary Artifact",
            "You may look at the top card of your library any time.\nYou may play lands and cast spells from the top of your library. If you cast a spell this way, pay life equal to its mana value rather than pay its mana cost.\n{T}, Sacrifice ten nonland permanents: Each opponent loses 10 life.",
        )
        .with_mana_cost("{3}{B}{B}{B}"),
        OracleCardInput::new(
            "Ad Nauseam",
            "Instant",
            "Reveal the top card of your library and put that card into your hand. You lose life equal to its mana value. You may repeat this process any number of times.",
        )
        .with_mana_cost("{3}{B}{B}"),
        OracleCardInput::new(
            "Kiki-Jiki, Mirror Breaker",
            "Legendary Creature - Goblin Shaman",
            "Haste\n{T}: Create a token that's a copy of target nonlegendary creature you control, except it has haste. Sacrifice it at the beginning of the next end step.",
        )
        .with_mana_cost("{2}{R}{R}{R}"),
    ]
}

#[test]
fn fifty_distinct_g159_staples_synthesize_deterministically() {
    let synth = OracleAbilitySynthesizer::new();
    let cards = g159_staple_cards();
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

    let griselbrand = by_name("Griselbrand");
    assert!(griselbrand.keywords.contains(&KeywordAbility::Flying));
    assert!(griselbrand.keywords.contains(&KeywordAbility::Lifelink));
    assert!(!griselbrand.activated.is_empty());
    assert_eq!(griselbrand.ir_digest, compute_ir_digest(&griselbrand));

    let clone_image = by_name("Phantasmal Image");
    assert!(
        clone_image
            .replacements
            .iter()
            .any(|r| matches!(r, ReplacementEffectIr::WouldReplace { condition, .. } if condition == "enters as a copy")),
        "Phantasmal Image should emit copy replacement IR: {:?}",
        clone_image.replacements
    );

    let metamorph = by_name("Phyrexian Metamorph");
    assert!(
        metamorph
            .replacements
            .iter()
            .any(|r| matches!(r, ReplacementEffectIr::WouldReplace { condition, .. } if condition == "enters as a copy"))
    );

    let damnation = by_name("Damnation");
    assert_ne!(damnation.grade, CompilationGrade::Fallback);
    assert!(!damnation.spell_effects.is_empty());

    let chord = by_name("Chord of Calling");
    assert!(chord.keywords.contains(&KeywordAbility::Convoke));

    let reservoir = by_name("Aetherflux Reservoir");
    assert!(
        reservoir
            .triggers
            .iter()
            .any(|t| t.event == TriggerEvent::CastSpell),
        "Aetherflux Reservoir should parse cast trigger: {:?}",
        reservoir.triggers
    );
    assert!(!reservoir.activated.is_empty());

    let kiki = by_name("Kiki-Jiki, Mirror Breaker");
    assert!(kiki.keywords.contains(&KeywordAbility::Haste));
    assert!(!kiki.activated.is_empty());

    let skullclamp = by_name("Skullclamp");
    assert!(
        skullclamp
            .keywords
            .iter()
            .any(|k| matches!(k, KeywordAbility::Equip(cost) if cost == "{1}"))
    );
    assert!(
        skullclamp
            .triggers
            .iter()
            .any(|t| t.event == TriggerEvent::Dies)
    );

    let tolaria = by_name("Tolaria West");
    assert!(
        tolaria
            .replacements
            .contains(&ReplacementEffectIr::EntersTapped)
    );

    assert!(
        report_a.coverage_bps >= 5_000,
        "expected >= 50% coverage across 50 staples, got {} (fallback={})",
        report_a.coverage_bps,
        report_a.fallback_count
    );
}

#[test]
fn g159_parser_handles_hyphen_costs_modals_triggers_and_tapped_copy() {
    assert_eq!(
        parse_single_keyword("Equip - {3}"),
        Some(KeywordAbility::Equip("{3}".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Unearth - {1}{B}"),
        Some(KeywordAbility::Unearth("{1}{B}".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Buyback - {3}"),
        Some(KeywordAbility::Buyback("{3}".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Kicker - {1}{R}"),
        Some(KeywordAbility::Kicker("{1}{R}".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Madness - {B}"),
        Some(KeywordAbility::Madness("{B}".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Overload - {6}{U}"),
        Some(KeywordAbility::Overload("{6}{U}".to_owned()))
    );

    let synth = OracleAbilitySynthesizer::new();

    // Tapped copy replacement emits both EntersTapped and WouldReplace("enters as a copy")
    let tapped_copy = OracleCardInput::new(
        "Test Tapped Copy Land",
        "Land",
        "You may have Test Tapped Copy Land enter tapped as a copy of any land on the battlefield.",
    );
    let copy_ir = synth.synthesize(&tapped_copy);
    assert!(
        copy_ir
            .replacements
            .contains(&ReplacementEffectIr::EntersTapped),
        "expected EntersTapped in {:?}",
        copy_ir.replacements
    );
    assert!(
        copy_ir
            .replacements
            .iter()
            .any(|r| matches!(r, ReplacementEffectIr::WouldReplace { condition, .. } if condition == "enters as a copy")),
        "expected copy replacement in {:?}",
        copy_ir.replacements
    );

    // Plural "attack" trigger and "cast a" trigger
    let attack_card = OracleCardInput::new(
        "Test Swarm Banner",
        "Enchantment",
        "Whenever one or more creatures you control attack, draw a card.",
    );
    let attack_ir = synth.synthesize(&attack_card);
    assert!(
        attack_ir
            .triggers
            .iter()
            .any(|t| t.event == TriggerEvent::Attacks),
        "expected Attacks trigger in {:?}",
        attack_ir.triggers
    );

    let cast_card = OracleCardInput::new(
        "Test Spell Watch",
        "Enchantment",
        "Whenever you or an opponent cast a spell, gain 1 life.",
    );
    let cast_ir = synth.synthesize(&cast_card);
    assert!(
        cast_ir
            .triggers
            .iter()
            .any(|t| t.event == TriggerEvent::CastSpell),
        "expected CastSpell trigger in {:?}",
        cast_ir.triggers
    );

    // New modal headers (ordered longest-prefix first)
    let modal_card = OracleCardInput::new(
        "Test Grand Choice",
        "Sorcery",
        "Choose up to four -\n- Draw a card.\nChoose three or more -\n- Gain 2 life.\n- Scry 2.",
    );
    let modal_ir = synth.synthesize(&modal_card);
    assert_eq!(
        modal_ir.modals.len(),
        2,
        "expected 2 modal headers parsed: {:?}",
        modal_ir.modals
    );
    assert_eq!(modal_ir.modals[0].min_choices, 0);
    assert_eq!(modal_ir.modals[0].max_choices, 4);
    assert_eq!(modal_ir.modals[1].min_choices, 3);
    assert_eq!(modal_ir.modals[1].max_choices, u8::MAX);

    // New counter type recognition
    let flood_card = OracleCardInput::new(
        "Test Flooded Basin",
        "Land",
        "Test Flooded Basin enters with two flood counters on it.",
    );
    let flood_ir = synth.synthesize(&flood_card);
    assert!(
        flood_ir.replacements.iter().any(|r| matches!(
            r,
            ReplacementEffectIr::EntersWithCounters { counter_type, .. } if counter_type == "flood"
        )),
        "expected flood counter in {:?}",
        flood_ir.replacements
    );
}
