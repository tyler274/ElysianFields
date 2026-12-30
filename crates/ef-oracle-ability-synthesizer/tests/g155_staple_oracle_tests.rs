#![forbid(unsafe_code)]
//! Clean-room Oracle ability synthesis regression tests covering 45 additional
//! recurring staple cards added in the G155 static corpus parity pass.

use ef_oracle_ability_synthesizer::{
    CompilationGrade, KeywordAbility, OracleAbilitySynthesizer, OracleCardInput, compute_ir_digest,
};

fn g155_staple_cards() -> Vec<OracleCardInput> {
    vec![
        OracleCardInput::new(
            "Abrade",
            "Instant",
            "Choose one --\n* Abrade deals 3 damage to target creature.\n* Destroy target artifact.",
        )
        .with_mana_cost("{1}{R}"),
        OracleCardInput::new(
            "Aether Snap",
            "Sorcery",
            "Remove all counters from all permanents and exile all tokens.",
        )
        .with_mana_cost("{3}{B}{B}"),
        OracleCardInput::new(
            "Aether Vial",
            "Artifact",
            "At the beginning of your upkeep, you may put a charge counter on Aether Vial.\n{T}: You may put a creature card with mana value equal to the number of charge counters on Aether Vial from your hand onto the battlefield.",
        )
        .with_mana_cost("{1}"),
        OracleCardInput::new(
            "Agatha's Soul Cauldron",
            "Legendary Artifact",
            "You may spend mana as though it were mana of any color to activate abilities of creatures you control.\nCreatures you control with +1/+1 counters on them have all activated abilities of all creature cards exiled with Agatha's Soul Cauldron.\n{T}: Exile target card from a graveyard. When a creature card is exiled this way, put a +1/+1 counter on target creature you control.",
        )
        .with_mana_cost("{2}"),
        OracleCardInput::new(
            "Ajani, Caller of the Pride",
            "Legendary Planeswalker - Ajani",
            "+1: Put a +1/+1 counter on up to one target creature.\n-3: Target creature gains flying and double strike until end of turn.\n-8: Create X 2/2 white Cat creature tokens, where X is your life total.",
        )
        .with_mana_cost("{1}{W}{W}"),
        OracleCardInput::new(
            "Angelic Destiny",
            "Enchantment - Aura",
            "Enchant creature\nEnchanted creature gets +4/+4, has flying and first strike, and is an Angel in addition to its other types.\nWhen enchanted creature dies, return Angelic Destiny to its owner's hand.",
        )
        .with_mana_cost("{2}{W}{W}"),
        OracleCardInput::new(
            "Araumi of the Dead Tide",
            "Legendary Creature - Merfolk Wizard",
            "{T}, Exile X cards from your graveyard: Target creature card in your graveyard gains encore until end of turn. The encore cost is equal to its mana cost. X is the number of opponents you have. Activate only as a sorcery.",
        )
        .with_mana_cost("{1}{U}{B}")
        .with_pt("1", "4"),
        OracleCardInput::new(
            "Arcane Adaptation",
            "Enchantment",
            "As Arcane Adaptation enters, choose a creature type.\nCreatures you control are the chosen type in addition to their other types. The same is true for creature spells you control and creature cards you own that aren't on the battlefield.",
        )
        .with_mana_cost("{2}{U}"),
        OracleCardInput::new(
            "Archfiend of Despair",
            "Creature - Demon",
            "Flying\nYour opponents can't gain life.\nAt the beginning of each end step, each opponent loses life equal to the life they lost this turn.",
        )
        .with_mana_cost("{6}{B}{B}")
        .with_pt("6", "6"),
        OracleCardInput::new(
            "Asceticism",
            "Enchantment",
            "Creatures you control have hexproof.\n{1}{G}: Regenerate target creature.",
        )
        .with_mana_cost("{3}{G}{G}"),
        OracleCardInput::new(
            "Batterskull",
            "Artifact - Equipment",
            "Living weapon\nEquipped creature gets +4/+4 and has vigilance and lifelink.\n{3}: Return Batterskull to its owner's hand.\nEquip {5}",
        )
        .with_mana_cost("{5}"),
        OracleCardInput::new(
            "Bloodline Keeper",
            "Creature - Vampire",
            "Flying\n{T}: Create a 2/2 black Vampire creature token with flying.\n{B}: Transform Bloodline Keeper. Activate only if you control five or more Vampires.",
        )
        .with_mana_cost("{2}{B}{B}")
        .with_pt("3", "3"),
        OracleCardInput::new(
            "Bogardan Hellkite",
            "Creature - Dragon",
            "Flash\nFlying\nWhen Bogardan Hellkite enters, it deals 5 damage divided as you choose among any number of targets.",
        )
        .with_mana_cost("{6}{R}{R}")
        .with_pt("5", "5"),
        OracleCardInput::new(
            "Boros Reckoner",
            "Creature - Minotaur Wizard",
            "Whenever Boros Reckoner is dealt damage, it deals that much damage to any target.\n{R/W}: Boros Reckoner gains first strike until end of turn.",
        )
        .with_mana_cost("{R/W}{R/W}{R/W}")
        .with_pt("3", "3"),
        OracleCardInput::new(
            "Castle Garenbrig",
            "Land",
            "Castle Garenbrig enters tapped unless you control a Forest.\n{T}: Add {G}.\n{2}{G}{G}, {T}: Add six {G}. Spend this mana only to cast creature spells or activate abilities of creatures.",
        ),
        OracleCardInput::new(
            "Dark Depths",
            "Legendary Snow Land",
            "Dark Depths enters with ten ice counters on it.\n{3}: Remove an ice counter from Dark Depths.\nWhen Dark Depths has no ice counters on it, sacrifice it. If you do, create Marit Lage, a legendary 20/20 black Avatar creature token with flying and indestructible.",
        ),
        OracleCardInput::new(
            "Darksteel Mutation",
            "Enchantment - Aura",
            "Enchant creature\nEnchanted creature is an Insect artifact creature with base power and toughness 0/1 and has indestructible, and it loses all other abilities, card types, and creature types.",
        )
        .with_mana_cost("{1}{W}"),
        OracleCardInput::new(
            "Doran, the Siege Tower",
            "Legendary Creature - Treefolk Shaman",
            "Each creature assigns combat damage equal to its toughness rather than its power.",
        )
        .with_mana_cost("{W}{B}{G}")
        .with_pt("0", "5"),
        OracleCardInput::new(
            "Drifting Meadow",
            "Land",
            "Drifting Meadow enters tapped.\n{T}: Add {W}.\nCycling {W}",
        ),
        OracleCardInput::new(
            "Eidolon of Blossoms",
            "Enchantment Creature - Spirit",
            "Whenever Eidolon of Blossoms or another enchantment you control enters, draw a card.",
        )
        .with_mana_cost("{2}{G}{G}")
        .with_pt("2", "2"),
        OracleCardInput::new(
            "Expedition Map",
            "Artifact",
            "{2}, {T}, Sacrifice Expedition Map: Search your library for a land card, reveal it, put it into your hand, then shuffle.",
        )
        .with_mana_cost("{1}"),
        OracleCardInput::new(
            "Feed the Swarm",
            "Sorcery",
            "Destroy target creature or enchantment an opponent controls. You lose life equal to that permanent's mana value.",
        )
        .with_mana_cost("{1}{B}"),
        OracleCardInput::new(
            "Fireshrieker",
            "Artifact - Equipment",
            "Equipped creature has double strike.\nEquip {2}",
        )
        .with_mana_cost("{3}"),
        OracleCardInput::new(
            "Frost Titan",
            "Creature - Giant",
            "Whenever Frost Titan becomes the target of a spell or ability an opponent controls, counter that spell or ability unless its controller pays {2}.\nWhenever Frost Titan enters or attacks, tap target permanent. It doesn't untap during its controller's next untap step.",
        )
        .with_mana_cost("{4}{U}{U}")
        .with_pt("6", "6"),
        OracleCardInput::new(
            "Gingerbrute",
            "Artifact Creature - Food Golem",
            "Haste\n{1}: Gingerbrute can't be blocked this turn except by creatures with haste.\n{2}, {T}, Sacrifice Gingerbrute: You gain 3 life.",
        )
        .with_mana_cost("{1}")
        .with_pt("1", "1"),
        OracleCardInput::new(
            "Grasp of Fate",
            "Enchantment",
            "When Grasp of Fate enters, for each opponent, exile up to one target nonland permanent that player controls until Grasp of Fate leaves the battlefield.",
        )
        .with_mana_cost("{1}{W}{W}"),
        OracleCardInput::new(
            "Hedron Archive",
            "Artifact",
            "{T}: Add {C}{C}.\n{2}, {T}, Sacrifice Hedron Archive: Draw two cards.",
        )
        .with_mana_cost("{4}"),
        OracleCardInput::new(
            "Impact Tremors",
            "Enchantment",
            "Whenever a creature you control enters, Impact Tremors deals 1 damage to each opponent.",
        )
        .with_mana_cost("{1}{R}"),
        OracleCardInput::new(
            "Leonin Arbiter",
            "Creature - Cat Cleric",
            "Players can't search libraries. Any player may pay {2} for that player to ignore this effect until end of turn.",
        )
        .with_mana_cost("{1}{W}")
        .with_pt("2", "2"),
        OracleCardInput::new(
            "Lignify",
            "Kindred Enchantment - Treefolk Aura",
            "Enchant creature\nEnchanted creature is a Treefolk with base power and toughness 0/4 and loses all abilities.",
        )
        .with_mana_cost("{1}{G}"),
        OracleCardInput::new(
            "Mana Drain",
            "Instant",
            "Counter target spell. At the beginning of your next main phase, add an amount of {C} equal to that spell's mana value.",
        )
        .with_mana_cost("{U}{U}"),
        OracleCardInput::new(
            "Mirage Mirror",
            "Artifact",
            "{2}: Mirage Mirror becomes a copy of target artifact, creature, enchantment, or land until end of turn.",
        )
        .with_mana_cost("{3}"),
        OracleCardInput::new(
            "Pearl Medallion",
            "Artifact",
            "White spells you cast cost {1} less to cast.",
        )
        .with_mana_cost("{2}"),
        OracleCardInput::new(
            "Putrefy",
            "Instant",
            "Destroy target artifact or creature. It can't be regenerated.",
        )
        .with_mana_cost("{1}{B}{G}"),
        OracleCardInput::new(
            "Quicken",
            "Instant",
            "The next sorcery spell you cast this turn can be cast as though it had flash.\nDraw a card.",
        )
        .with_mana_cost("{U}"),
        OracleCardInput::new(
            "Restoration Angel",
            "Creature - Angel",
            "Flash\nFlying\nWhen Restoration Angel enters, you may exile target non-Angel creature you control, then return that card to the battlefield under your control.",
        )
        .with_mana_cost("{3}{W}")
        .with_pt("3", "4"),
        OracleCardInput::new(
            "Serum Visions",
            "Sorcery",
            "Draw a card. Scry 2.",
        )
        .with_mana_cost("{U}"),
        OracleCardInput::new(
            "Simian Spirit Guide",
            "Creature - Ape Spirit",
            "Exile Simian Spirit Guide from your hand: Add {R}.",
        )
        .with_mana_cost("{2}{R}")
        .with_pt("2", "2"),
        OracleCardInput::new(
            "Sword of Fire and Ice",
            "Artifact - Equipment",
            "Equipped creature gets +2/+2 and has protection from red and from blue.\nWhenever equipped creature deals combat damage to a player, Sword of Fire and Ice deals 2 damage to any target and you draw a card.\nEquip {2}",
        )
        .with_mana_cost("{3}"),
        OracleCardInput::new(
            "Talisman of Progress",
            "Artifact",
            "{T}: Add {C}.\n{T}: Add {W} or {U}. Talisman of Progress deals 1 damage to you.",
        )
        .with_mana_cost("{2}"),
        OracleCardInput::new(
            "Urza's Mine",
            "Land - Urza's Mine",
            "{T}: Add {C}. If you control an Urza's Power-Plant and an Urza's Tower, add {C}{C} instead.",
        ),
        OracleCardInput::new(
            "Urza's Power Plant",
            "Land - Urza's Power-Plant",
            "{T}: Add {C}. If you control an Urza's Mine and an Urza's Tower, add {C}{C} instead.",
        ),
        OracleCardInput::new(
            "Vandalblast",
            "Sorcery",
            "Destroy target artifact you don't control.\nOverload {4}{R}",
        )
        .with_mana_cost("{R}"),
        OracleCardInput::new(
            "Vindicate",
            "Sorcery",
            "Destroy target permanent.",
        )
        .with_mana_cost("{1}{W}{B}"),
        OracleCardInput::new(
            "Wood Elves",
            "Creature - Elf Scout",
            "When Wood Elves enters, search your library for a Forest card, put that card onto the battlefield, then shuffle.",
        )
        .with_mana_cost("{2}{G}")
        .with_pt("1", "1"),
    ]
}

#[test]
fn g155_45_staples_compile_deterministically_with_expected_ir() {
    let synth = OracleAbilitySynthesizer::new();
    let cards = g155_staple_cards();
    assert_eq!(cards.len(), 45);

    let report_a = synth.synthesize_batch(&cards);
    let report_b = synth.synthesize_batch(&cards);
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.total_cards, 45);
    assert_eq!(
        report_a.fully_compiled_count + report_a.partially_compiled_count + report_a.fallback_count,
        report_a.total_cards
    );

    let by_name = |name: &str| {
        let card = cards
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("missing fixture {name}"));
        let ir = synth.synthesize(card);
        assert_eq!(
            ir.ir_digest,
            compute_ir_digest(&ir),
            "digest mismatch for {name}"
        );
        ir
    };

    let archfiend = by_name("Archfiend of Despair");
    assert!(archfiend.keywords.contains(&KeywordAbility::Flying));
    assert!(!archfiend.triggers.is_empty());

    let keeper = by_name("Bloodline Keeper");
    assert!(keeper.keywords.contains(&KeywordAbility::Flying));
    assert!(!keeper.activated.is_empty());

    let hellkite = by_name("Bogardan Hellkite");
    assert!(hellkite.keywords.contains(&KeywordAbility::Flash));
    assert!(hellkite.keywords.contains(&KeywordAbility::Flying));
    assert!(!hellkite.triggers.is_empty());

    let angel = by_name("Restoration Angel");
    assert!(angel.keywords.contains(&KeywordAbility::Flash));
    assert!(angel.keywords.contains(&KeywordAbility::Flying));
    assert!(!angel.triggers.is_empty());

    let ginger = by_name("Gingerbrute");
    assert!(ginger.keywords.contains(&KeywordAbility::Haste));
    assert!(!ginger.activated.is_empty());

    let eidolon = by_name("Eidolon of Blossoms");
    assert!(!eidolon.triggers.is_empty());

    let tremors = by_name("Impact Tremors");
    assert!(!tremors.triggers.is_empty());

    let elves = by_name("Wood Elves");
    assert!(!elves.triggers.is_empty());

    let archive = by_name("Hedron Archive");
    assert!(archive.activated.len() >= 2);
    assert_ne!(archive.grade, CompilationGrade::Fallback);

    let talisman = by_name("Talisman of Progress");
    assert!(!talisman.activated.is_empty());
    assert_ne!(talisman.grade, CompilationGrade::Fallback);

    let map = by_name("Expedition Map");
    assert!(!map.activated.is_empty());

    let meadow = by_name("Drifting Meadow");
    assert!(!meadow.activated.is_empty());

    let vindicate = by_name("Vindicate");
    assert!(!vindicate.spell_effects.is_empty());
    assert_ne!(vindicate.grade, CompilationGrade::Fallback);

    let putrefy = by_name("Putrefy");
    assert!(!putrefy.spell_effects.is_empty());

    let mana_drain = by_name("Mana Drain");
    assert!(!mana_drain.spell_effects.is_empty());

    let serum = by_name("Serum Visions");
    assert!(!serum.spell_effects.is_empty());

    let vandal = by_name("Vandalblast");
    assert!(!vandal.spell_effects.is_empty());

    let feed = by_name("Feed the Swarm");
    assert!(!feed.spell_effects.is_empty());

    let mine = by_name("Urza's Mine");
    assert!(!mine.activated.is_empty());

    let plant = by_name("Urza's Power Plant");
    assert!(!plant.activated.is_empty());

    assert!(
        report_a.fallback_count < cards.len() / 2,
        "expected majority of G155 staples to parse; fallback={}/{}",
        report_a.fallback_count,
        cards.len()
    );
    assert!(
        report_a.coverage_bps >= 5_000,
        "expected >= 50% coverage bps, got {}",
        report_a.coverage_bps
    );
}
