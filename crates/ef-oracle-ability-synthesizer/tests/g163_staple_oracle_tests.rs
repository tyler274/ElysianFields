#![forbid(unsafe_code)]

use ef_oracle_ability_synthesizer::{
    AtomicEffect, KeywordAbility, OracleAbilitySynthesizer, OracleCardInput, ReplacementEffectIr,
    TapAction, compute_ir_digest,
};

fn g163_staple_cards() -> Vec<OracleCardInput> {
    vec![
        OracleCardInput::new(
            "Invasion of Ikoria",
            "Battle - Siege",
            "When Invasion of Ikoria enters the battlefield, search your library and/or graveyard for a non-Human creature card with mana value X or less, put it onto the battlefield, then shuffle.\n(As a Siege enters, choose an opponent to protect it. You and others can attack it. When it's defeated, exile it, then cast it transformed.)",
        )
        .with_mana_cost("{X}{G}{G}"),
        OracleCardInput::new(
            "Invasion of Tarkir",
            "Battle - Siege",
            "When Invasion of Tarkir enters the battlefield, reveal any number of Dragon cards from your hand. When you do, Invasion of Tarkir deals X plus 2 damage to any target, where X is the number of cards revealed this way.",
        )
        .with_mana_cost("{1}{R}"),
        OracleCardInput::new(
            "Invasion of Segovia",
            "Battle - Siege",
            "When Invasion of Segovia enters the battlefield, create two 1/1 blue Kraken creature tokens with trample.",
        )
        .with_mana_cost("{2}{U}"),
        OracleCardInput::new(
            "Invasion of Zendikar",
            "Battle - Siege",
            "When Invasion of Zendikar enters the battlefield, search your library for up to two basic land cards, put them onto the battlefield tapped, then shuffle.",
        )
        .with_mana_cost("{3}{G}"),
        OracleCardInput::new(
            "Invasion of New Phyrexia",
            "Battle - Siege",
            "When Invasion of New Phyrexia enters the battlefield, create X 2/2 white and blue Knight creature tokens with vigilance.",
        )
        .with_mana_cost("{X}{W}{U}"),
        OracleCardInput::new(
            "Grapeshot",
            "Sorcery",
            "Grapeshot deals 1 damage to any target.\nStorm",
        )
        .with_mana_cost("{1}{R}"),
        OracleCardInput::new(
            "Empty the Warrens",
            "Sorcery",
            "Create two 1/1 red Goblin creature tokens.\nStorm",
        )
        .with_mana_cost("{3}{R}"),
        OracleCardInput::new(
            "Mind's Desire",
            "Sorcery",
            "Shuffle your library. Then exile the top card of your library. Until end of turn, you may play that card without paying its mana cost.\nStorm",
        )
        .with_mana_cost("{4}{U}{U}"),
        OracleCardInput::new(
            "Brain Freeze",
            "Instant",
            "Target player mills three cards.\nStorm",
        )
        .with_mana_cost("{1}{U}"),
        OracleCardInput::new(
            "Flusterstorm",
            "Instant",
            "Counter target instant or sorcery spell unless its controller pays {1}.\nStorm",
        )
        .with_mana_cost("{U}"),
        OracleCardInput::new(
            "Shardless Agent",
            "Artifact Creature - Human Rogue",
            "Cascade",
        )
        .with_mana_cost("{1}{G}{U}"),
        OracleCardInput::new(
            "Bloodbraid Elf",
            "Creature - Elf Berserker",
            "Haste\nCascade",
        )
        .with_mana_cost("{2}{R}{G}"),
        OracleCardInput::new(
            "Violent Outburst",
            "Instant",
            "Cascade\nCreatures you control get +1/+0 until end of turn.",
        )
        .with_mana_cost("{1}{R}{G}"),
        OracleCardInput::new(
            "Ancestral Vision",
            "Sorcery",
            "Suspend 4 - {U}\nTarget player draws three cards.",
        ),
        OracleCardInput::new(
            "Lotus Bloom",
            "Artifact",
            "Suspend 3 - {0}\n{T}, Sacrifice Lotus Bloom: Add three mana of any one color.",
        ),
        OracleCardInput::new(
            "Living End",
            "Sorcery",
            "Suspend 3 - {2}{B}{B}\nEach player exiles all creature cards from their graveyard, then sacrifices all creatures they control, then puts all cards they exiled this way onto the battlefield.",
        ),
        OracleCardInput::new(
            "Rift Bolt",
            "Sorcery",
            "Rift Bolt deals 3 damage to any target.\nSuspend 1 - {R}",
        )
        .with_mana_cost("{2}{R}"),
        OracleCardInput::new(
            "Ephemerate",
            "Instant",
            "Exile target creature you control, then return it to the battlefield under its owner's control.\nRebound",
        )
        .with_mana_cost("{W}"),
        OracleCardInput::new(
            "Terminus",
            "Sorcery",
            "Put all creatures on the bottoms of their owners' libraries.\nMiracle {W}",
        )
        .with_mana_cost("{4}{W}{W}"),
        OracleCardInput::new(
            "Temporal Mastery",
            "Sorcery",
            "Take an extra turn after this one. Exile Temporal Mastery.\nMiracle {1}{U}",
        )
        .with_mana_cost("{5}{U}{U}"),
        OracleCardInput::new(
            "Yuriko, the Tiger's Shadow",
            "Legendary Creature - Human Ninja",
            "Commander ninjutsu {U}{B}\nWhenever a Ninja you control deals combat damage to a player, reveal the top card of your library and put that card into your hand. Each opponent loses life equal to that card's mana value.",
        )
        .with_mana_cost("{1}{U}{B}"),
        OracleCardInput::new(
            "Satoru Umezawa",
            "Legendary Creature - Human Ninja",
            "Each creature card in your hand has ninjutsu {2}{U}{B}.\nWhenever you activate a ninjutsu ability, look at the top three cards of your library. Put one of them into your hand and the rest on the bottom of your library in any order.",
        )
        .with_mana_cost("{1}{U}{B}"),
        OracleCardInput::new(
            "Ninja of the Deep Hours",
            "Creature - Human Ninja",
            "Ninjutsu {1}{U}\nWhenever Ninja of the Deep Hours deals combat damage to a player, you may draw a card.",
        )
        .with_mana_cost("{3}{U}"),
        OracleCardInput::new(
            "Fallen Shinobi",
            "Creature - Zombie Ninja",
            "Ninjutsu {2}{U}{B}\nWhenever Fallen Shinobi deals combat damage to a player, that player exiles the top two cards of their library. Until end of turn, you may play those cards without paying their mana costs.",
        )
        .with_mana_cost("{3}{U}{B}"),
        OracleCardInput::new(
            "Mist-Syndicate Naga",
            "Creature - Snake Ninja",
            "Ninjutsu {2}{U}\nWhenever Mist-Syndicate Naga deals combat damage to a player, create a token that's a copy of Mist-Syndicate Naga.",
        )
        .with_mana_cost("{2}{U}"),
        OracleCardInput::new(
            "Sidar Jabari of Zhalfir",
            "Legendary Creature - Human Knight",
            "Flying\nFlanking\nWhenever Sidar Jabari of Zhalfir deals combat damage to a player, return target Knight creature card from your graveyard to the battlefield.",
        )
        .with_mana_cost("{1}{W}{U}{B}"),
        OracleCardInput::new(
            "Dauthi Voidwalker",
            "Creature - Dauthi Rogue",
            "Shadow\nIf a card would be put into an opponent's graveyard from anywhere, instead exile it with a void counter on it.",
        )
        .with_mana_cost("{B}{B}"),
        OracleCardInput::new(
            "Nether Shadow",
            "Creature - Spirit",
            "Haste\nAt the beginning of your upkeep, if Nether Shadow is in your graveyard with at least three creature cards above it, you may put Nether Shadow onto the battlefield.",
        )
        .with_mana_cost("{B}{B}"),
        OracleCardInput::new(
            "Sun Quan, Lord of Wu",
            "Legendary Creature - Human Soldier",
            "Creatures you control have horsemanship.",
        )
        .with_mana_cost("{4}{U}{U}"),
        OracleCardInput::new(
            "Konda, Lord of Eiganjo",
            "Legendary Creature - Human Samurai",
            "Vigilance, indestructible\nBushido 5",
        )
        .with_mana_cost("{5}{W}{W}"),
        OracleCardInput::new(
            "Time Warp",
            "Sorcery",
            "Target player takes an extra turn after this one.",
        )
        .with_mana_cost("{3}{U}{U}"),
        OracleCardInput::new(
            "Capture of Jingzhou",
            "Sorcery",
            "Take an extra turn after this one.",
        )
        .with_mana_cost("{3}{U}{U}"),
        OracleCardInput::new(
            "Temporal Manipulation",
            "Sorcery",
            "Take an extra turn after this one.",
        )
        .with_mana_cost("{3}{U}{U}"),
        OracleCardInput::new(
            "Expropriate",
            "Sorcery",
            "Council's dilemma - Starting with you, each player votes for time or money. For each time vote, take an extra turn after this one.",
        )
        .with_mana_cost("{7}{U}{U}"),
        OracleCardInput::new(
            "Nexus of Fate",
            "Instant",
            "Take an extra turn after this one.\nIf Nexus of Fate would be put into a graveyard from anywhere, reveal Nexus of Fate and shuffle it into its owner's library instead.",
        )
        .with_mana_cost("{5}{U}{U}"),
        OracleCardInput::new(
            "Rule of Law",
            "Enchantment",
            "Each player can't cast more than one spell each turn.",
        )
        .with_mana_cost("{2}{W}"),
        OracleCardInput::new(
            "Arcane Laboratory",
            "Enchantment",
            "Each player can't cast more than one spell each turn.",
        )
        .with_mana_cost("{2}{U}"),
        OracleCardInput::new(
            "Deafening Silence",
            "Enchantment",
            "Each player can't cast more than one noncreature spell each turn.",
        )
        .with_mana_cost("{W}"),
        OracleCardInput::new(
            "Archon of Emeria",
            "Creature - Archon",
            "Flying\nEach player can't cast more than one spell each turn.\nNonbasic lands your opponents control enter the battlefield tapped.",
        )
        .with_mana_cost("{2}{W}"),
        OracleCardInput::new(
            "Eidolon of Rhetoric",
            "Enchantment Creature - Spirit",
            "Each player can't cast more than one spell each turn.",
        )
        .with_mana_cost("{2}{W}"),
        OracleCardInput::new(
            "Fog",
            "Instant",
            "Prevent all combat damage that would be dealt this turn.",
        )
        .with_mana_cost("{G}"),
        OracleCardInput::new(
            "Holy Day",
            "Instant",
            "Prevent all combat damage that would be dealt this turn.",
        )
        .with_mana_cost("{W}"),
        OracleCardInput::new(
            "Darkness",
            "Instant",
            "Prevent all combat damage that would be dealt this turn.",
        )
        .with_mana_cost("{B}"),
        OracleCardInput::new(
            "Teferi's Protection",
            "Instant",
            "Until your next turn, your life total can't change and you gain protection from everything. All permanents you control phase out.",
        )
        .with_mana_cost("{2}{W}"),
        OracleCardInput::new(
            "Constant Mists",
            "Instant",
            "Buyback - Sacrifice a land.\nPrevent all combat damage that would be dealt this turn.",
        )
        .with_mana_cost("{1}{G}"),
        OracleCardInput::new(
            "Path to Exile",
            "Instant",
            "Exile target creature. Its controller may search their library for a basic land card, put that card onto the battlefield tapped, then shuffle.",
        )
        .with_mana_cost("{W}"),
        OracleCardInput::new(
            "Ghost Quarter",
            "Land",
            "{T}: Add {C}.\n{T}, Sacrifice Ghost Quarter: Destroy target land. Its controller may search their library for a basic land card, put it onto the battlefield, then shuffle.",
        ),
        OracleCardInput::new(
            "Field of Ruin",
            "Land",
            "{T}: Add {C}.\n{2}, {T}, Sacrifice Field of Ruin: Destroy target nonbasic land an opponent controls. Each player searches their library for a basic land card, puts it onto the battlefield, then shuffles.",
        ),
        OracleCardInput::new(
            "Assassin's Trophy",
            "Instant",
            "Destroy target permanent an opponent controls. Its controller may search their library for a basic land card, put it onto the battlefield tapped, then shuffle.",
        )
        .with_mana_cost("{B}{G}"),
        OracleCardInput::new(
            "Into the Roil",
            "Instant",
            "Kicker {1}{U}\nReturn target nonland permanent to its owner's hand. If it was kicked, draw a card.",
        )
        .with_mana_cost("{1}{U}"),
    ]
}

#[test]
fn fifty_distinct_g163_staples_synthesize_deterministically() {
    let synth = OracleAbilitySynthesizer::new();
    let cards = g163_staple_cards();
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

    let grapeshot = by_name("Grapeshot");
    assert!(grapeshot.keywords.contains(&KeywordAbility::Storm));
    assert_eq!(grapeshot.ir_digest, compute_ir_digest(&grapeshot));

    let shardless = by_name("Shardless Agent");
    assert!(shardless.keywords.contains(&KeywordAbility::Cascade));

    let ephemerate = by_name("Ephemerate");
    assert!(ephemerate.keywords.contains(&KeywordAbility::Rebound));

    let voidwalker = by_name("Dauthi Voidwalker");
    assert!(voidwalker.keywords.contains(&KeywordAbility::Shadow));

    let time_warp = by_name("Time Warp");
    assert!(
        time_warp
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::ExtraTurn { .. }))
    );

    let fog = by_name("Fog");
    assert!(
        fog.replacements
            .iter()
            .any(|r| matches!(r, ReplacementEffectIr::PreventDamage { .. }))
    );

    let path = by_name("Path to Exile");
    assert!(
        path.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::ExileTarget { .. }))
    );
    assert!(
        path.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::SearchLibrary { .. })),
        "Path to Exile should parse 'search their library': {:?}",
        path.spell_effects
    );

    let into_roil = by_name("Into the Roil");
    assert!(
        into_roil
            .keywords
            .iter()
            .any(|k| matches!(k, KeywordAbility::Kicker(c) if c == "{1}{U}"))
    );
    assert!(
        into_roil
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::BounceToHand { .. }))
    );

    assert!(
        report_a.coverage_bps >= 5_000,
        "expected >= 50% coverage across 50 staples, got {} (fallback={})",
        report_a.coverage_bps,
        report_a.fallback_count
    );
}

#[test]
fn g163_parser_fixes_bounce_search_gain_tap_prevent_and_defense_counters() {
    let synth = OracleAbilitySynthesizer::new();

    // Up-to bounce with plural owners' hands
    let bounce_card = OracleCardInput::new(
        "Test Up To Bounce",
        "Instant",
        "Return up to two target creatures to their owners' hands.",
    );
    assert!(
        synth
            .synthesize(&bounce_card)
            .spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::BounceToHand { .. }))
    );

    // Non-self GainLife target
    let life_card = OracleCardInput::new(
        "Test Controller Life",
        "Instant",
        "Exile target creature. Its controller gains 3 life.",
    );
    assert!(synth.synthesize(&life_card).spell_effects.iter().any(|e| {
        matches!(e, AtomicEffect::GainLife { target, .. } if target == "its controller")
    }));

    // Embedded untap / tap up to
    let untap_card = OracleCardInput::new(
        "Test Draw Untap",
        "Instant",
        "Draw a card, untap target permanent.",
    );
    assert!(synth.synthesize(&untap_card).spell_effects.iter().any(|e| {
        matches!(
            e,
            AtomicEffect::TapOrUntap {
                action: TapAction::Untap,
                ..
            }
        )
    }));

    // Mid-sentence prevent all damage
    let prevent_card = OracleCardInput::new(
        "Test Mid Sentence Fog",
        "Instant",
        "You gain 1 life. Prevent all combat damage that would be dealt this turn.",
    );
    assert!(
        synth
            .synthesize(&prevent_card)
            .replacements
            .iter()
            .any(|r| matches!(r, ReplacementEffectIr::PreventDamage { .. }))
    );

    // Defense counter recognition for Battles / Sieges
    let battle_card = OracleCardInput::new(
        "Test Siege Entry",
        "Battle - Siege",
        "Test Siege Entry enters with five defense counters on it.",
    );
    assert!(
        synth
            .synthesize(&battle_card)
            .replacements
            .iter()
            .any(|r| matches!(
                r,
                ReplacementEffectIr::EntersWithCounters { counter_type, .. } if counter_type == "defense"
            ))
    );
}
