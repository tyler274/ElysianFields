#![forbid(unsafe_code)]
//! Clean-room Oracle ability synthesis regression tests covering 48 additional
//! recurring staple cards drawn from the remaining top-100 missing corpus set
//! (completely disjoint from `g150_top100_staple_oracle_tests.rs`).

use ef_oracle_ability_synthesizer::{
    AtomicEffect, CompilationGrade, CostAtom, KeywordAbility, OracleAbilitySynthesizer,
    OracleCardInput, ReplacementEffectIr, TriggerEvent, compute_ir_digest,
};

fn next_48_staple_cards() -> Vec<OracleCardInput> {
    vec![
        // 1. Omnath, Locus of Mana
        OracleCardInput::new(
            "Omnath, Locus of Mana",
            "Legendary Creature - Elemental",
            "You don't lose unspent green mana as steps and phases end.\nOmnath, Locus of Mana gets +1/+1 for each unspent green mana you have.",
        )
        .with_mana_cost("{2}{G}")
        .with_pt("1", "1"),
        // 2. Palace Guard
        OracleCardInput::new(
            "Palace Guard",
            "Creature - Human Soldier",
            "Palace Guard can block any number of creatures each combat.",
        )
        .with_mana_cost("{2}{W}")
        .with_pt("1", "4"),
        // 3. Pearled Unicorn
        OracleCardInput::new("Pearled Unicorn", "Creature - Unicorn", "")
            .with_mana_cost("{2}{W}")
            .with_pt("2", "2"),
        // 4. Pir, Imaginative Rascal
        OracleCardInput::new(
            "Pir, Imaginative Rascal",
            "Legendary Creature - Human",
            "Partner with Toothy, Imaginary Friend\nIf one or more counters would be put on a permanent your team controls, that many plus one of each of those kinds of counters are put on that permanent instead.",
        )
        .with_mana_cost("{2}{G}")
        .with_pt("1", "1"),
        // 5. Prey Upon
        OracleCardInput::new(
            "Prey Upon",
            "Sorcery",
            "Target creature you control fights target creature you don't control.",
        )
        .with_mana_cost("{G}"),
        // 6. Secret Plans
        OracleCardInput::new(
            "Secret Plans",
            "Enchantment",
            "Face-down creatures you control get +0/+1.\nWhenever a permanent you control is turned face up, draw a card.",
        )
        .with_mana_cost("{G}{U}"),
        // 7. Sejiri Shelter
        OracleCardInput::new(
            "Sejiri Shelter",
            "Instant",
            "Target creature you control gains protection from the color of your choice until end of turn.",
        )
        .with_mana_cost("{1}{W}"),
        // 8. Shambling Ghoul
        OracleCardInput::new(
            "Shambling Ghoul",
            "Creature - Zombie",
            "Shambling Ghoul enters tapped.",
        )
        .with_mana_cost("{1}{B}")
        .with_pt("2", "3"),
        // 9. Tangled Florahedron
        OracleCardInput::new(
            "Tangled Florahedron",
            "Creature - Elemental",
            "{T}: Add {G}.",
        )
        .with_mana_cost("{1}{G}")
        .with_pt("1", "1"),
        // 10. The Wretched
        OracleCardInput::new(
            "The Wretched",
            "Creature - Demon",
            "At end of combat, gain control of all creatures blocking The Wretched for as long as you control The Wretched.",
        )
        .with_mana_cost("{3}{B}{B}")
        .with_pt("2", "5"),
        // 11. Venom Sliver
        OracleCardInput::new(
            "Venom Sliver",
            "Creature - Sliver",
            "Sliver creatures you control have deathtouch.",
        )
        .with_mana_cost("{1}{G}")
        .with_pt("1", "1"),
        // 12. Wall of Pine Needles
        OracleCardInput::new(
            "Wall of Pine Needles",
            "Creature - Plant Wall",
            "Defender\n{G}: Regenerate Wall of Pine Needles.",
        )
        .with_mana_cost("{3}{G}")
        .with_pt("3", "3"),
        // 13. Whitesun's Passage
        OracleCardInput::new("Whitesun's Passage", "Instant", "You gain 5 life.")
            .with_mana_cost("{1}{W}"),
        // 14. Wind Drake
        OracleCardInput::new("Wind Drake", "Creature - Drake", "Flying")
            .with_mana_cost("{2}{U}")
            .with_pt("2", "2"),
        // 15. Acolyte of Bahamut
        OracleCardInput::new(
            "Acolyte of Bahamut",
            "Legendary Enchantment - Background",
            "Commander creatures you own have \"The first Dragon spell you cast each turn costs {2} less to cast.\"",
        )
        .with_mana_cost("{1}{G}"),
        // 16. Aerial Responder
        OracleCardInput::new(
            "Aerial Responder",
            "Creature - Dwarf Soldier",
            "Flying, vigilance, lifelink",
        )
        .with_mana_cost("{1}{W}{W}")
        .with_pt("2", "3"),
        // 17. Aether Spellbomb
        OracleCardInput::new(
            "Aether Spellbomb",
            "Artifact",
            "{U}, Sacrifice Aether Spellbomb: Return target creature to its owner's hand.\n{1}, Sacrifice Aether Spellbomb: Draw a card.",
        )
        .with_mana_cost("{1}"),
        // 18. Ageless Guardian
        OracleCardInput::new("Ageless Guardian", "Creature - Spirit Soldier", "")
            .with_mana_cost("{1}{W}")
            .with_pt("1", "4"),
        // 19. Alchemist's Greeting
        OracleCardInput::new(
            "Alchemist's Greeting",
            "Sorcery",
            "Alchemist's Greeting deals 4 damage to target creature.\nMadness {1}{R}",
        )
        .with_mana_cost("{4}{R}"),
        // 20. Angel of the God-Pharaoh
        OracleCardInput::new(
            "Angel of the God-Pharaoh",
            "Creature - Angel",
            "Flying\nCycling {2}",
        )
        .with_mana_cost("{4}{W}{W}")
        .with_pt("4", "4"),
        // 21. Anointer Priest
        OracleCardInput::new(
            "Anointer Priest",
            "Creature - Human Cleric",
            "Whenever a creature token you control enters, you gain 1 life.",
        )
        .with_mana_cost("{1}{W}")
        .with_pt("1", "3"),
        // 22. Arcanis the Omnipotent
        OracleCardInput::new(
            "Arcanis the Omnipotent",
            "Legendary Creature - Wizard",
            "{T}: Draw three cards.\n{2}{U}{U}: Return Arcanis the Omnipotent to its owner's hand.",
        )
        .with_mana_cost("{3}{U}{U}{U}")
        .with_pt("3", "4"),
        // 23. Archangel Avacyn
        OracleCardInput::new(
            "Archangel Avacyn",
            "Legendary Creature - Angel",
            "Flash\nFlying, vigilance\nWhen Archangel Avacyn enters, creatures you control gain indestructible until end of turn.",
        )
        .with_mana_cost("{3}{W}{W}")
        .with_pt("4", "4"),
        // 24. Atalya, Samite Master
        OracleCardInput::new(
            "Atalya, Samite Master",
            "Legendary Creature - Human Cleric",
            "{X}, {T}: Choose one -\n* Prevent the next X damage that would be dealt to target creature this turn.\n* You gain X life.",
        )
        .with_mana_cost("{3}{W}{W}")
        .with_pt("2", "3"),
        // 25. Baral, Chief of Compliance
        OracleCardInput::new(
            "Baral, Chief of Compliance",
            "Legendary Creature - Human Wizard",
            "Instant and sorcery spells you cast cost {1} less to cast.\nWhenever a spell or ability you control counters a spell, you may draw a card. If you do, discard a card.",
        )
        .with_mana_cost("{1}{U}")
        .with_pt("1", "3"),
        // 26. Beast Attack
        OracleCardInput::new(
            "Beast Attack",
            "Instant",
            "Create a 4/4 green Beast creature token.\nFlashback {2}{G}{G}{G}",
        )
        .with_mana_cost("{2}{G}{G}{G}"),
        // 27. Beloved Chaplain
        OracleCardInput::new(
            "Beloved Chaplain",
            "Creature - Human Cleric",
            "Protection from creatures",
        )
        .with_mana_cost("{1}{W}")
        .with_pt("1", "1"),
        // 28. Birthday Escape
        OracleCardInput::new(
            "Birthday Escape",
            "Sorcery",
            "Draw a card.",
        )
        .with_mana_cost("{U}"),
        // 29. Black Sun's Zenith
        OracleCardInput::new(
            "Black Sun's Zenith",
            "Sorcery",
            "Put X -1/-1 counters on each creature. Shuffle Black Sun's Zenith into its owner's library.",
        )
        .with_mana_cost("{X}{B}{B}"),
        // 30. Blind Hunter
        OracleCardInput::new(
            "Blind Hunter",
            "Creature - Bat",
            "Flying\nWhen Blind Hunter enters, target player loses 2 life and you gain 2 life.",
        )
        .with_mana_cost("{2}{W}{B}")
        .with_pt("2", "2"),
        // 31. Boggart Brute
        OracleCardInput::new("Boggart Brute", "Creature - Goblin Warrior", "Menace")
            .with_mana_cost("{2}{R}")
            .with_pt("3", "2"),
        // 32. Bontu the Glorified
        OracleCardInput::new(
            "Bontu the Glorified",
            "Legendary Creature - God",
            "Menace, indestructible\n{1}{B}, Sacrifice another creature: Scry 1. Each opponent loses 1 life and you gain 1 life.",
        )
        .with_mana_cost("{2}{B}")
        .with_pt("4", "6"),
        // 33. Brilliant Plan
        OracleCardInput::new("Brilliant Plan", "Sorcery", "Draw three cards.")
            .with_mana_cost("{4}{U}"),
        // 34. Canopy Vista
        OracleCardInput::new(
            "Canopy Vista",
            "Land - Forest Plains",
            "Canopy Vista enters tapped unless you control two or more basic lands.\n{T}: Add {G} or {W}.",
        ),
        // 35. Catalog
        OracleCardInput::new(
            "Catalog",
            "Instant",
            "Draw two cards, then discard a card.",
        )
        .with_mana_cost("{2}{U}"),
        // 36. Conspicuous Snoop
        OracleCardInput::new(
            "Conspicuous Snoop",
            "Creature - Goblin Rogue",
            "Play with the top card of your library revealed.\nYou may cast Goblin spells from the top of your library.",
        )
        .with_mana_cost("{R}{R}")
        .with_pt("2", "2"),
        // 37. Contagion
        OracleCardInput::new(
            "Contagion",
            "Instant",
            "Distribute two -2/-1 counters among one or two target creatures.",
        )
        .with_mana_cost("{3}{B}{B}"),
        // 38. Crusade
        OracleCardInput::new(
            "Crusade",
            "Enchantment",
            "White creatures get +1/+1.",
        )
        .with_mana_cost("{W}{W}"),
        // 39. Curse of the Swine
        OracleCardInput::new(
            "Curse of the Swine",
            "Sorcery",
            "Exile X target creatures. For each creature exiled this way, its controller creates a 2/2 green Boar creature token.",
        )
        .with_mana_cost("{X}{U}{U}"),
        // 40. Defiant Elf
        OracleCardInput::new("Defiant Elf", "Creature - Elf", "Trample")
            .with_mana_cost("{G}")
            .with_pt("1", "1"),
        // 41. Eight-and-a-Half-Tails
        OracleCardInput::new(
            "Eight-and-a-Half-Tails",
            "Legendary Creature - Fox Cleric",
            "{1}{W}: Target permanent you control gains protection from white until end of turn.\n{1}: Target spell or permanent becomes white until end of turn.",
        )
        .with_mana_cost("{W}{W}")
        .with_pt("2", "2"),
        // 42. Elvish Archers
        OracleCardInput::new("Elvish Archers", "Creature - Elf Archer", "First strike")
            .with_mana_cost("{1}{G}")
            .with_pt("2", "1"),
        // 43. Eyes in the Skies
        OracleCardInput::new(
            "Eyes in the Skies",
            "Instant",
            "Create two 1/1 white Bird creature tokens with flying.",
        )
        .with_mana_cost("{3}{W}"),
        // 44. Fiery Justice
        OracleCardInput::new(
            "Fiery Justice",
            "Sorcery",
            "Fiery Justice deals 5 damage divided as you choose among any number of targets. Target opponent gains 5 life.",
        )
        .with_mana_cost("{R}{G}{W}"),
        // 45. Golos, Tireless Pilgrim
        OracleCardInput::new(
            "Golos, Tireless Pilgrim",
            "Legendary Artifact Creature - Scout",
            "When Golos, Tireless Pilgrim enters, you may search your library for a land card, put that card onto the battlefield tapped, then shuffle.\n{2}{W}{U}{B}{R}{G}: Exile the top three cards of your library. You may play them this turn without paying their mana costs.",
        )
        .with_mana_cost("{5}")
        .with_pt("3", "5"),
        // 46. Hideous End
        OracleCardInput::new(
            "Hideous End",
            "Instant",
            "Destroy target nonblack creature. Its controller loses 2 life.",
        )
        .with_mana_cost("{1}{B}{B}"),
        // 47. Junji, the Midnight Sky
        OracleCardInput::new(
            "Junji, the Midnight Sky",
            "Legendary Creature - Dragon Spirit",
            "Flying, menace\nWhen Junji, the Midnight Sky dies, choose one -\n* Each opponent discards two cards and loses 2 life.\n* Put target non-Dragon creature card from a graveyard onto the battlefield under your control. You lose 2 life.",
        )
        .with_mana_cost("{3}{B}{B}")
        .with_pt("5", "5"),
        // 48. Kalonian Behemoth
        OracleCardInput::new("Kalonian Behemoth", "Creature - Beast", "Shroud")
            .with_mana_cost("{5}{G}{G}")
            .with_pt("9", "9"),
    ]
}

#[test]
fn g151_next_48_staples_compile_deterministically_with_specific_ir() {
    let synth = OracleAbilitySynthesizer::new();
    let cards = next_48_staple_cards();
    assert!(
        cards.len() >= 40,
        "expected >= 40 cards, got {}",
        cards.len()
    );

    let report_a = synth.synthesize_batch(&cards);
    let report_b = synth.synthesize_batch(&cards);
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.total_cards, 48);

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

    // Keyword & vanilla coverage
    let unicorn = by_name("Pearled Unicorn");
    assert_eq!(unicorn.grade, CompilationGrade::Full);
    assert!(unicorn.keywords.is_empty());

    let guardian = by_name("Ageless Guardian");
    assert_eq!(guardian.grade, CompilationGrade::Full);

    let wind_drake = by_name("Wind Drake");
    assert_eq!(wind_drake.grade, CompilationGrade::Full);
    assert!(wind_drake.keywords.contains(&KeywordAbility::Flying));

    let responder = by_name("Aerial Responder");
    assert_eq!(responder.grade, CompilationGrade::Full);
    assert!(responder.keywords.contains(&KeywordAbility::Flying));
    assert!(responder.keywords.contains(&KeywordAbility::Vigilance));
    assert!(responder.keywords.contains(&KeywordAbility::Lifelink));

    let chaplain = by_name("Beloved Chaplain");
    assert_eq!(chaplain.grade, CompilationGrade::Full);
    assert!(
        chaplain
            .keywords
            .contains(&KeywordAbility::ProtectionFrom("creatures".to_owned()))
    );

    let boggart = by_name("Boggart Brute");
    assert_eq!(boggart.grade, CompilationGrade::Full);
    assert!(boggart.keywords.contains(&KeywordAbility::Menace));

    let elf = by_name("Defiant Elf");
    assert_eq!(elf.grade, CompilationGrade::Full);
    assert!(elf.keywords.contains(&KeywordAbility::Trample));

    let archers = by_name("Elvish Archers");
    assert_eq!(archers.grade, CompilationGrade::Full);
    assert!(archers.keywords.contains(&KeywordAbility::FirstStrike));

    let behemoth = by_name("Kalonian Behemoth");
    assert_eq!(behemoth.grade, CompilationGrade::Full);
    assert!(behemoth.keywords.contains(&KeywordAbility::Shroud));

    // Alternate cost & partner
    let pir = by_name("Pir, Imaginative Rascal");
    assert!(pir.is_commander_candidate);
    assert!(pir.keywords.contains(&KeywordAbility::PartnerWith(
        "Toothy, Imaginary Friend".to_owned()
    )));
    assert!(
        pir.replacements
            .iter()
            .any(|r| matches!(r, ReplacementEffectIr::WouldReplace { .. }))
    );

    let greeting = by_name("Alchemist's Greeting");
    assert!(greeting.has_alternate_cost);
    assert!(
        greeting
            .keywords
            .contains(&KeywordAbility::Madness("{1}{R}".to_owned()))
    );
    assert!(
        greeting
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::DealDamage { .. }))
    );

    let angel = by_name("Angel of the God-Pharaoh");
    assert!(angel.has_alternate_cost);
    assert!(angel.keywords.contains(&KeywordAbility::Flying));
    assert!(
        angel
            .keywords
            .contains(&KeywordAbility::Cycling("{2}".to_owned()))
    );

    let beast_attack = by_name("Beast Attack");
    assert!(beast_attack.has_alternate_cost);
    assert!(
        beast_attack
            .keywords
            .contains(&KeywordAbility::Flashback("{2}{G}{G}{G}".to_owned()))
    );
    assert!(
        beast_attack
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::CreateTokens { .. }))
    );

    // Replacement effects
    let ghoul = by_name("Shambling Ghoul");
    assert_eq!(ghoul.grade, CompilationGrade::Full);
    assert!(
        ghoul
            .replacements
            .contains(&ReplacementEffectIr::EntersTapped)
    );

    let vista = by_name("Canopy Vista");
    assert!(
        vista
            .replacements
            .contains(&ReplacementEffectIr::EntersTapped)
    );
    assert_eq!(vista.activated.len(), 1);
    assert!(vista.activated[0].is_mana_ability);

    // Activated abilities & mana abilities
    let florahedron = by_name("Tangled Florahedron");
    assert_eq!(florahedron.grade, CompilationGrade::Full);
    assert_eq!(florahedron.activated.len(), 1);
    assert!(florahedron.activated[0].is_mana_ability);
    assert!(florahedron.activated[0].costs.contains(&CostAtom::Tap));

    let wall = by_name("Wall of Pine Needles");
    assert_eq!(wall.grade, CompilationGrade::Full);
    assert!(wall.keywords.contains(&KeywordAbility::Defender));
    assert_eq!(wall.activated.len(), 1);
    assert!(
        wall.activated[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::Regenerate { .. }))
    );

    let spellbomb = by_name("Aether Spellbomb");
    assert_eq!(spellbomb.grade, CompilationGrade::Full);
    assert_eq!(spellbomb.activated.len(), 2);
    assert!(
        spellbomb.activated[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::BounceToHand { .. }))
    );
    assert!(
        spellbomb.activated[1]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::DrawCards { .. }))
    );

    let arcanis = by_name("Arcanis the Omnipotent");
    assert!(arcanis.is_commander_candidate);
    assert_eq!(arcanis.activated.len(), 2);
    assert!(
        arcanis.activated[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::DrawCards { .. }))
    );

    let bontu = by_name("Bontu the Glorified");
    assert!(bontu.is_commander_candidate);
    assert!(bontu.keywords.contains(&KeywordAbility::Menace));
    assert!(bontu.keywords.contains(&KeywordAbility::Indestructible));
    assert_eq!(bontu.activated.len(), 1);
    assert!(
        bontu.activated[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::Scry { count: 1 }))
    );
    assert!(
        bontu.activated[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::LoseLife { .. }))
    );
    assert!(
        bontu.activated[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::GainLife { .. }))
    );

    // Triggers
    let plans = by_name("Secret Plans");
    assert_eq!(plans.triggers.len(), 1);
    assert!(
        plans.triggers[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::DrawCards { .. }))
    );

    let priest = by_name("Anointer Priest");
    assert_eq!(priest.grade, CompilationGrade::Full);
    assert_eq!(priest.triggers[0].event, TriggerEvent::EntersBattlefield);
    assert!(
        priest.triggers[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::GainLife { .. }))
    );

    let avacyn = by_name("Archangel Avacyn");
    assert!(avacyn.is_commander_candidate);
    assert!(avacyn.keywords.contains(&KeywordAbility::Flash));
    assert!(avacyn.keywords.contains(&KeywordAbility::Flying));
    assert!(avacyn.keywords.contains(&KeywordAbility::Vigilance));
    assert_eq!(avacyn.triggers[0].event, TriggerEvent::EntersBattlefield);

    let blind_hunter = by_name("Blind Hunter");
    assert_eq!(blind_hunter.grade, CompilationGrade::Full);
    assert!(blind_hunter.keywords.contains(&KeywordAbility::Flying));
    assert_eq!(
        blind_hunter.triggers[0].event,
        TriggerEvent::EntersBattlefield
    );
    assert!(
        blind_hunter.triggers[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::LoseLife { .. }))
    );
    assert!(
        blind_hunter.triggers[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::GainLife { .. }))
    );

    let baral = by_name("Baral, Chief of Compliance");
    assert!(baral.is_commander_candidate);
    assert_eq!(baral.triggers.len(), 1);
    assert!(baral.triggers[0].optional);

    let golos = by_name("Golos, Tireless Pilgrim");
    assert!(golos.is_commander_candidate);
    assert_eq!(golos.triggers[0].event, TriggerEvent::EntersBattlefield);
    assert!(
        golos.triggers[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::SearchLibrary { shuffle: true, .. }))
    );
    assert_eq!(golos.activated.len(), 1);

    // Spells & static effects
    let passage = by_name("Whitesun's Passage");
    assert_eq!(passage.grade, CompilationGrade::Full);
    assert!(
        passage
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::GainLife { .. }))
    );

    let escape = by_name("Birthday Escape");
    assert_eq!(escape.grade, CompilationGrade::Full);
    assert!(
        escape
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::DrawCards { .. }))
    );

    let bsz = by_name("Black Sun's Zenith");
    assert!(
        bsz.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::PutCounters { .. }))
    );

    let plan = by_name("Brilliant Plan");
    assert_eq!(plan.grade, CompilationGrade::Full);
    assert!(
        plan.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::DrawCards { .. }))
    );

    let catalog = by_name("Catalog");
    assert_eq!(catalog.grade, CompilationGrade::Full);
    assert!(
        catalog
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::DrawCards { .. }))
    );
    assert!(
        catalog
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::DiscardCards { .. }))
    );

    let crusade = by_name("Crusade");
    assert_eq!(crusade.grade, CompilationGrade::Full);
    assert!(crusade.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::PumpCreature {
            power: 1,
            toughness: 1,
            ..
        }
    )));

    let venom = by_name("Venom Sliver");
    assert_eq!(venom.grade, CompilationGrade::Full);
    assert!(venom.keywords.contains(&KeywordAbility::Deathtouch));

    let eyes = by_name("Eyes in the Skies");
    assert_eq!(eyes.grade, CompilationGrade::Full);
    assert!(eyes.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::CreateTokens {
            power: Some(1),
            toughness: Some(1),
            ..
        }
    )));

    let fiery = by_name("Fiery Justice");
    assert_eq!(fiery.grade, CompilationGrade::Full);
    assert!(
        fiery
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::DealDamage { .. }))
    );
    assert!(
        fiery
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::GainLife { .. }))
    );

    let hideous = by_name("Hideous End");
    assert_eq!(hideous.grade, CompilationGrade::Full);
    assert!(
        hideous
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::DestroyTarget { .. }))
    );
    assert!(
        hideous
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::LoseLife { .. }))
    );

    let acolyte = by_name("Acolyte of Bahamut");
    assert!(acolyte.is_commander_candidate);

    let sejiri = by_name("Sejiri Shelter");
    assert_eq!(sejiri.grade, CompilationGrade::Full);
    assert!(sejiri.keywords.contains(&KeywordAbility::ProtectionFrom(
        "the color of your choice".to_owned()
    )));

    let contagion = by_name("Contagion");
    assert_eq!(contagion.grade, CompilationGrade::Full);
    assert!(contagion.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::PutCounters { counter_type, .. } if counter_type == "-2/-1"
    )));

    let curse = by_name("Curse of the Swine");
    assert_eq!(curse.grade, CompilationGrade::Full);
    assert!(
        curse
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::ExileTarget { .. }))
    );
    assert!(curse.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::CreateTokens {
            power: Some(2),
            toughness: Some(2),
            ..
        }
    )));

    let tails = by_name("Eight-and-a-Half-Tails");
    assert!(tails.is_commander_candidate);
    assert_eq!(tails.activated.len(), 2);

    assert!(
        report_a.fully_compiled_count >= 38,
        "expected >= 38 Full cards, got {} (partial={}, fallback={})",
        report_a.fully_compiled_count,
        report_a.partially_compiled_count,
        report_a.fallback_count
    );
    assert!(
        report_a.coverage_bps >= 8_300,
        "expected >= 83% coverage bps, got {}",
        report_a.coverage_bps
    );

    println!(
        "G151_NEXT_48_STATS total={} full={} partial={} fallback={} coverage_bps={} digest={:016x}",
        report_a.total_cards,
        report_a.fully_compiled_count,
        report_a.partially_compiled_count,
        report_a.fallback_count,
        report_a.coverage_bps,
        report_a.batch_digest
    );
    for diag in &report_a.unsupported_diagnostics {
        println!(
            "  DIAG {:?} {} -> {:?}",
            diag.grade, diag.card_name, diag.clauses
        );
    }
}

#[test]
fn g151_add_one_mana_of_any_color_is_mana_ability() {
    let synth = OracleAbilitySynthesizer::new();
    let signet = OracleCardInput::new(
        "Arcane Signet",
        "Artifact",
        "{T}: Add one mana of any color in your commander's color identity.",
    )
    .with_mana_cost("{2}");
    let ir = synth.synthesize(&signet);
    assert_eq!(ir.grade, CompilationGrade::Full);
    assert_eq!(ir.activated.len(), 1);
    assert!(ir.activated[0].is_mana_ability);
    assert!(ir.activated[0].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::AddMana { symbols } if symbols == "ANY"
    )));
}
