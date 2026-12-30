#![forbid(unsafe_code)]
//! Clean-room Oracle ability synthesis regression tests covering 50 distinct
//! staple cards and the G158 parser improvements (copy replacement, landcycling,
//! hyphenated keyword costs, `casts` triggers, modal headers, and counter-gated
//! `enters with` parsing).

use ef_oracle_ability_synthesizer::{
    CompilationGrade, KeywordAbility, OracleAbilitySynthesizer, OracleCardInput,
    ReplacementEffectIr, TriggerEvent, compute_ir_digest, parse_single_keyword,
};

fn g158_staple_cards() -> Vec<OracleCardInput> {
    vec![
        OracleCardInput::new(
            "Clone",
            "Creature - Shapeshifter",
            "You may have Clone enter the battlefield as a copy of any creature on the battlefield.",
        )
        .with_mana_cost("{3}{U}")
        .with_pt("0", "0"),
        OracleCardInput::new(
            "Vesuva",
            "Land",
            "You may have Vesuva enter tapped as a copy of any land on the battlefield.",
        ),
        OracleCardInput::new(
            "Vesuvan Doppelganger",
            "Creature - Shapeshifter",
            "You may have Vesuvan Doppelganger enter as a copy of any creature on the battlefield.",
        )
        .with_mana_cost("{3}{U}{U}")
        .with_pt("0", "0"),
        OracleCardInput::new(
            "Moritte of the Frost",
            "Legendary Snow Creature - Shapeshifter",
            "Changeling\nYou may have Moritte of the Frost enter as a copy of a permanent you control.",
        )
        .with_mana_cost("{2}{G}{U}{U}")
        .with_pt("0", "0"),
        OracleCardInput::new(
            "Priest of Titania",
            "Creature - Elf Druid",
            "{T}: Add {G} for each Elf on the battlefield.",
        )
        .with_mana_cost("{1}{G}")
        .with_pt("1", "1"),
        OracleCardInput::new(
            "Purphoros, God of the Forge",
            "Legendary Enchantment Creature - God",
            "Indestructible\nWhenever another creature you control enters, Purphoros deals 2 damage to each opponent.",
        )
        .with_mana_cost("{3}{R}")
        .with_pt("6", "5"),
        OracleCardInput::new(
            "Rune-Scarred Demon",
            "Creature - Demon",
            "Flying\nWhen Rune-Scarred Demon enters, search your library for a card, put it into your hand, then shuffle.",
        )
        .with_mana_cost("{5}{B}{B}")
        .with_pt("6", "6"),
        OracleCardInput::new(
            "World at War",
            "Sorcery",
            "After the first postcombat main phase this turn, there's an additional combat phase followed by an additional main phase.",
        )
        .with_mana_cost("{3}{R}{R}"),
        OracleCardInput::new(
            "Training Grounds",
            "Enchantment",
            "Activated abilities of creatures you control cost {2} less to activate.",
        )
        .with_mana_cost("{U}"),
        OracleCardInput::new(
            "Shelldock Isle",
            "Land",
            "Shelldock Isle enters tapped.\n{T}: Add {U}.",
        ),
        OracleCardInput::new(
            "Monastery Flock",
            "Creature - Bird",
            "Defender, flying\nMorph {U}",
        )
        .with_mana_cost("{2}{U}")
        .with_pt("0", "5"),
        OracleCardInput::new(
            "Narset, Enlightened Master",
            "Legendary Creature - Human Monk",
            "First strike, hexproof\nWhenever Narset, Enlightened Master attacks, exile the top four cards of your library.",
        )
        .with_mana_cost("{3}{U}{R}{W}")
        .with_pt("3", "2"),
        OracleCardInput::new(
            "Living Wall",
            "Artifact Creature - Wall",
            "Defender\n{1}: Regenerate Living Wall.",
        )
        .with_mana_cost("{4}")
        .with_pt("0", "6"),
        OracleCardInput::new(
            "Noxious Ghoul",
            "Creature - Zombie",
            "Whenever Noxious Ghoul or another Zombie enters, all non-Zombie creatures get -1/-1 until end of turn.",
        )
        .with_mana_cost("{3}{B}{B}")
        .with_pt("3", "3"),
        OracleCardInput::new(
            "Balthor the Defiled",
            "Legendary Creature - Zombie Dwarf",
            "{B}{B}{B}, Exile Balthor the Defiled: Each player returns all black and all red creature cards from their graveyard to the battlefield.",
        )
        .with_mana_cost("{2}{B}{B}")
        .with_pt("2", "2"),
        OracleCardInput::new(
            "Absorb",
            "Instant",
            "Counter target spell. You gain 3 life.",
        )
        .with_mana_cost("{W}{U}{U}"),
        OracleCardInput::new(
            "Aetherspouts",
            "Instant",
            "For each attacking creature, its owner puts it on the top or bottom of their library.",
        )
        .with_mana_cost("{3}{U}{U}"),
        OracleCardInput::new(
            "Baba Lysaga, Night Witch",
            "Legendary Creature - Human Warlock",
            "{T}, Sacrifice up to three permanents: Each opponent loses 3 life, you gain 3 life, and you draw three cards.",
        )
        .with_mana_cost("{1}{B}{G}")
        .with_pt("3", "3"),
        OracleCardInput::new(
            "Boseiju, Who Shelters All",
            "Legendary Land",
            "Boseiju, Who Shelters All enters tapped.\n{T}, Pay 2 life: Add {C}.",
        ),
        OracleCardInput::new(
            "Behemoth Sledge",
            "Artifact - Equipment",
            "Equipped creature gets +2/+2 and has lifelink and trample.\nEquip {3}",
        )
        .with_mana_cost("{1}{G}{W}"),
        OracleCardInput::new(
            "Cauldron Familiar",
            "Creature - Cat",
            "When Cauldron Familiar enters, each opponent loses 1 life and you gain 1 life.\nSacrifice a Food: Return Cauldron Familiar from your graveyard to the battlefield.",
        )
        .with_mana_cost("{B}")
        .with_pt("1", "1"),
        OracleCardInput::new(
            "Pilgrim's Eye",
            "Artifact Creature - Thopter",
            "Flying\nWhen Pilgrim's Eye enters, you may search your library for a basic land card, reveal it, put it into your hand, then shuffle.",
        )
        .with_mana_cost("{3}")
        .with_pt("1", "1"),
        OracleCardInput::new(
            "Steel Overseer",
            "Artifact Creature - Construct",
            "{T}: Put a +1/+1 counter on each artifact creature you control.",
        )
        .with_mana_cost("{2}")
        .with_pt("1", "1"),
        OracleCardInput::new(
            "Shadowborn Apostle",
            "Creature - Human Cleric",
            "{B}, Sacrifice six creatures named Shadowborn Apostle: Search your library for a Demon creature card, put it onto the battlefield, then shuffle.",
        )
        .with_mana_cost("{B}")
        .with_pt("1", "1"),
        OracleCardInput::new(
            "Tidehollow Sculler",
            "Artifact Creature - Zombie",
            "When Tidehollow Sculler enters, target opponent reveals their hand and you choose a nonland card from it. Exile that card.",
        )
        .with_mana_cost("{W}{B}")
        .with_pt("2", "2"),
        OracleCardInput::new(
            "Worldgorger Dragon",
            "Creature - Nightmare Dragon",
            "Flying, trample\nWhen Worldgorger Dragon enters, exile all other permanents you control.",
        )
        .with_mana_cost("{3}{R}{R}{R}")
        .with_pt("7", "7"),
        OracleCardInput::new(
            "Dance of the Dead",
            "Enchantment - Aura",
            "Enchant creature card in a graveyard\nWhen Dance of the Dead enters, put enchanted creature onto the battlefield tapped under your control.",
        )
        .with_mana_cost("{1}{B}"),
        OracleCardInput::new(
            "Hydroid Krasis",
            "Creature - Jellyfish Hydra Beast",
            "Flying, trample\nHydroid Krasis enters with X +1/+1 counters on it.",
        )
        .with_mana_cost("{X}{G}{U}")
        .with_pt("0", "0"),
        OracleCardInput::new(
            "Thoughtcast",
            "Sorcery",
            "Affinity for artifacts\nDraw two cards.",
        )
        .with_mana_cost("{4}{U}"),
        OracleCardInput::new(
            "Flame Rift",
            "Sorcery",
            "Flame Rift deals 4 damage to each player.",
        )
        .with_mana_cost("{1}{R}"),
        OracleCardInput::new(
            "Saheeli, Sublime Artificer",
            "Legendary Planeswalker - Saheeli",
            "Whenever you cast a noncreature spell, create a 1/1 colorless Servo artifact creature token.\n-2: Target artifact you control becomes a copy of another target artifact or creature you control until end of turn.",
        )
        .with_mana_cost("{1}{U/R}{U/R}")
        .with_loyalty("5"),
        OracleCardInput::new(
            "Roil Elemental",
            "Creature - Elemental",
            "Flying\nLandfall - Whenever a land you control enters, you may gain control of target creature for as long as you control Roil Elemental.",
        )
        .with_mana_cost("{3}{U}{U}{U}")
        .with_pt("3", "2"),
        OracleCardInput::new(
            "Ivy Lane Denizen",
            "Creature - Elf Warrior",
            "Whenever another green creature you control enters, put a +1/+1 counter on target creature.",
        )
        .with_mana_cost("{3}{G}")
        .with_pt("2", "3"),
        OracleCardInput::new(
            "Karakas",
            "Legendary Land",
            "{T}: Add {W}.\n{T}: Return target legendary creature to its owner's hand.",
        ),
        OracleCardInput::new(
            "Port Town",
            "Land",
            "Port Town enters tapped.\n{T}: Add {W} or {U}.",
        ),
        OracleCardInput::new(
            "Cascading Cataracts",
            "Land",
            "Indestructible\n{T}: Add {C}.\n{5}, {T}: Add five mana in any combination of colors.",
        ),
        OracleCardInput::new(
            "Peer Through Depths",
            "Instant - Arcane",
            "Look at the top five cards of your library. You may reveal an instant or sorcery card from among them and put it into your hand.",
        )
        .with_mana_cost("{1}{U}"),
        OracleCardInput::new(
            "Sift Through Sands",
            "Instant - Arcane",
            "Draw two cards, then discard a card.",
        )
        .with_mana_cost("{1}{U}{U}"),
        OracleCardInput::new(
            "Auramancer",
            "Creature - Human Wizard",
            "When Auramancer enters, you may return target enchantment card from your graveyard to your hand.",
        )
        .with_mana_cost("{2}{W}")
        .with_pt("2", "2"),
        OracleCardInput::new(
            "Blighted Agent",
            "Creature - Phyrexian Human Rogue",
            "Infect\nBlighted Agent can't be blocked.",
        )
        .with_mana_cost("{1}{U}")
        .with_pt("1", "1"),
        OracleCardInput::new(
            "Stranglehold",
            "Enchantment",
            "Your opponents can't search libraries.",
        )
        .with_mana_cost("{3}{R}"),
        OracleCardInput::new(
            "Suppression Field",
            "Enchantment",
            "Activated abilities cost {2} more to activate unless they're mana abilities.",
        )
        .with_mana_cost("{1}{W}"),
        OracleCardInput::new(
            "Tormented Soul",
            "Creature - Spirit",
            "Tormented Soul can't block and can't be blocked.",
        )
        .with_mana_cost("{B}")
        .with_pt("1", "1"),
        OracleCardInput::new(
            "Wound Reflection",
            "Enchantment",
            "At the beginning of each end step, each opponent loses life equal to the life they lost this turn.",
        )
        .with_mana_cost("{5}{B}"),
        OracleCardInput::new(
            "Wild Defiance",
            "Enchantment",
            "Whenever a creature you control becomes the target of an instant or sorcery spell, that creature gets +3/+3 until end of turn.",
        )
        .with_mana_cost("{2}{G}"),
        OracleCardInput::new(
            "Willbreaker",
            "Creature - Human Wizard",
            "Whenever a creature an opponent controls becomes the target of a spell or ability you control, gain control of that creature for as long as you control Willbreaker.",
        )
        .with_mana_cost("{3}{U}{U}")
        .with_pt("2", "3"),
        OracleCardInput::new(
            "Supernatural Stamina",
            "Instant",
            "Until end of turn, target creature gets +2/+0 and gains \"When this creature dies, return it to the battlefield tapped under its owner's control.\"",
        )
        .with_mana_cost("{B}"),
        OracleCardInput::new(
            "Storm's Wrath",
            "Sorcery",
            "Storm's Wrath deals 4 damage to each creature and each planeswalker.",
        )
        .with_mana_cost("{2}{R}{R}"),
        OracleCardInput::new(
            "Eternal Witness",
            "Creature - Human Shaman",
            "When Eternal Witness enters, you may return target card from your graveyard to your hand.",
        )
        .with_mana_cost("{1}{G}{G}")
        .with_pt("2", "1"),
        OracleCardInput::new(
            "Sakura-Tribe Elder",
            "Creature - Snake Shaman",
            "Sacrifice Sakura-Tribe Elder: Search your library for a basic land card, put that card onto the battlefield tapped, then shuffle.",
        )
        .with_mana_cost("{1}{G}")
        .with_pt("1", "1"),
    ]
}

#[test]
fn fifty_distinct_g158_staples_synthesize_deterministically() {
    let synth = OracleAbilitySynthesizer::new();
    let cards = g158_staple_cards();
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

    // Copy replacement fixes
    let clone = by_name("Clone");
    assert!(
        clone
            .replacements
            .iter()
            .any(|r| matches!(r, ReplacementEffectIr::WouldReplace { condition, .. } if condition == "enters as a copy")),
        "Clone should emit copy replacement IR: {:?}",
        clone.replacements
    );
    let moritte = by_name("Moritte of the Frost");
    assert!(moritte.keywords.contains(&KeywordAbility::Changeling));
    assert!(
        moritte
            .replacements
            .iter()
            .any(|r| matches!(r, ReplacementEffectIr::WouldReplace { condition, .. } if condition == "enters as a copy"))
    );

    // Enters-with-counters requires "counter" keyword
    let krasis = by_name("Hydroid Krasis");
    assert!(
        krasis
            .replacements
            .iter()
            .any(|r| matches!(r, ReplacementEffectIr::EntersWithCounters { .. }))
    );

    // Trigger/keyword/activated sanity checks
    let purph = by_name("Purphoros, God of the Forge");
    assert!(purph.keywords.contains(&KeywordAbility::Indestructible));
    assert!(!purph.triggers.is_empty());
    assert_eq!(purph.ir_digest, compute_ir_digest(&purph));

    let saheeli = by_name("Saheeli, Sublime Artificer");
    assert!(
        saheeli
            .triggers
            .iter()
            .any(|t| t.event == TriggerEvent::CastSpell),
        "Saheeli should parse casts-noncreature trigger: {:?}",
        saheeli.triggers
    );
    assert!(!saheeli.activated.is_empty());

    let absorb = by_name("Absorb");
    assert_ne!(absorb.grade, CompilationGrade::Fallback);
    assert!(!absorb.spell_effects.is_empty());

    let ste = by_name("Sakura-Tribe Elder");
    assert!(!ste.activated.is_empty());

    let agent = by_name("Blighted Agent");
    assert!(agent.keywords.contains(&KeywordAbility::Infect));

    let cataracts = by_name("Cascading Cataracts");
    assert!(cataracts.keywords.contains(&KeywordAbility::Indestructible));
    assert!(cataracts.activated.len() >= 2);

    assert!(
        report_a.coverage_bps >= 5_000,
        "expected >= 50% coverage across 50 staples, got {} (fallback={})",
        report_a.coverage_bps,
        report_a.fallback_count
    );
}

#[test]
fn g158_parser_handles_landcycling_hyphen_costs_and_modal_headers() {
    assert_eq!(
        parse_single_keyword("Basic landcycling {1}"),
        Some(KeywordAbility::Cycling("basic landcycling {1}".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Plainscycling {2}"),
        Some(KeywordAbility::Cycling("plainscycling {2}".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Ward - Pay 2 life"),
        Some(KeywordAbility::Ward("Pay 2 life".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Flashback - {3}{U}"),
        Some(KeywordAbility::Flashback("{3}{U}".to_owned()))
    );

    let synth = OracleAbilitySynthesizer::new();
    let modal_card = OracleCardInput::new(
        "Test Choice Command",
        "Instant",
        "Choose up to one - Destroy target artifact.\nChoose two or more -\n- Draw a card.\n- Gain 2 life.",
    );
    let ir = synth.synthesize(&modal_card);
    assert!(
        !ir.modals.is_empty(),
        "expected modal headers parsed: {:?}",
        ir.modals
    );
}
