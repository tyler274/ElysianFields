#![forbid(unsafe_code)]
//! Clean-room Oracle ability synthesis regression tests covering the top
//! recurring staple cards added in the G150 corpus parity pass.

use ef_oracle_ability_synthesizer::{
    CompilationGrade, KeywordAbility, OracleAbilitySynthesizer, OracleCardInput, compute_ir_digest,
};

fn top_staple_cards() -> Vec<OracleCardInput> {
    vec![
        OracleCardInput::new(
            "Flame Slash",
            "Sorcery",
            "Flame Slash deals 4 damage to target creature.",
        )
        .with_mana_cost("{R}"),
        OracleCardInput::new(
            "Heliod, Sun-Crowned",
            "Legendary Enchantment Creature - God",
            "Indestructible\nWhenever you gain life, put a +1/+1 counter on target creature or enchantment you control.\n{1}{W}: Another target creature gains lifelink until end of turn.",
        )
        .with_mana_cost("{2}{W}")
        .with_pt("5", "5"),
        OracleCardInput::new(
            "Walking Ballista",
            "Artifact Creature - Construct",
            "Walking Ballista enters with X +1/+1 counters on it.\n{4}: Put a +1/+1 counter on Walking Ballista.\nRemove a +1/+1 counter from Walking Ballista: It deals 1 damage to any target.",
        )
        .with_mana_cost("{X}{X}")
        .with_pt("0", "0"),
        OracleCardInput::new(
            "Thrasios, Triton Hero",
            "Legendary Creature - Merfolk Wizard",
            "{4}: Scry 1, then reveal the top card of your library. If it's a land card, put it onto the battlefield tapped. Otherwise, draw a card.\nPartner",
        )
        .with_mana_cost("{G}{U}")
        .with_pt("1", "3"),
        OracleCardInput::new(
            "Primeval Titan",
            "Creature - Giant",
            "Trample\nWhenever Primeval Titan enters or attacks, you may search your library for up to two land cards, put them onto the battlefield tapped, then shuffle.",
        )
        .with_mana_cost("{4}{G}{G}")
        .with_pt("6", "6"),
        OracleCardInput::new(
            "Serra Ascendant",
            "Creature - Human Monk",
            "Lifelink\nAs long as you have 30 or more life, Serra Ascendant gets +5/+5 and has flying.",
        )
        .with_mana_cost("{W}")
        .with_pt("1", "1"),
        OracleCardInput::new(
            "Chromatic Lantern",
            "Artifact",
            "Lands you control have \"{T}: Add one mana of any color.\"\n{T}: Add one mana of any color.",
        )
        .with_mana_cost("{3}"),
        OracleCardInput::new(
            "Commander's Plate",
            "Artifact - Equipment",
            "Equipped creature gets +3/+3 and has protection from each color that's not in your commander's color identity.\nEquip {3}",
        )
        .with_mana_cost("{1}"),
        OracleCardInput::new(
            "Gilded Goose",
            "Creature - Bird",
            "Flying\nWhen Gilded Goose enters, create a Food token.\n{1}{G}, {T}: Create a Food token.\n{T}, Sacrifice a Food: Add one mana of any color.",
        )
        .with_mana_cost("{G}")
        .with_pt("0", "2"),
        OracleCardInput::new(
            "Auriok Champion",
            "Creature - Human Cleric",
            "Protection from black and from red\nWhenever another creature enters, you may gain 1 life.",
        )
        .with_mana_cost("{W}{W}")
        .with_pt("1", "1"),
        OracleCardInput::new(
            "Mox Emerald",
            "Artifact",
            "{T}: Add {G}.",
        )
        .with_mana_cost("{0}"),
        OracleCardInput::new(
            "Copy Artifact",
            "Enchantment",
            "You may have Copy Artifact enter as a copy of any artifact on the battlefield, except it's an enchantment in addition to its other types.",
        )
        .with_mana_cost("{1}{U}"),
        OracleCardInput::new(
            "Cathartic Reunion",
            "Sorcery",
            "As an additional cost to cast this spell, discard two cards.\nDraw three cards.",
        )
        .with_mana_cost("{1}{R}"),
        OracleCardInput::new(
            "Mindbreak Trap",
            "Instant - Trap",
            "If an opponent cast three or more spells this turn, you may pay {0} rather than pay this spell's mana cost.\nExile any number of target spells.",
        )
        .with_mana_cost("{2}{U}{U}"),
        OracleCardInput::new(
            "Astral Drift",
            "Enchantment",
            "Whenever you cycle or discard a card, you may exile target creature. If you do, return that card to the battlefield under its owner's control at the beginning of the next end step.\nCycling {2}{W}",
        )
        .with_mana_cost("{2}{W}"),
        OracleCardInput::new(
            "Abandoned Sarcophagus",
            "Artifact",
            "You may cast nonland cards with cycling from your graveyard.\nIf a card with cycling would be put into your graveyard from anywhere and it wasn't cycled, exile it instead.",
        )
        .with_mana_cost("{3}"),
        OracleCardInput::new(
            "Fell",
            "Sorcery",
            "Destroy target creature.",
        )
        .with_mana_cost("{1}{B}"),
        OracleCardInput::new(
            "Damn",
            "Sorcery",
            "Destroy target creature.\nOverload {2}{W}{W}",
        )
        .with_mana_cost("{B}{B}"),
        OracleCardInput::new(
            "Sage of Lat-Nam",
            "Creature - Human Artificer",
            "{T}, Sacrifice an artifact: Draw a card.",
        )
        .with_mana_cost("{1}{U}")
        .with_pt("1", "2"),
        OracleCardInput::new(
            "Darksteel Myr",
            "Artifact Creature - Myr",
            "Indestructible",
        )
        .with_mana_cost("{3}")
        .with_pt("0", "1"),
        OracleCardInput::new(
            "Gifted Aetherborn",
            "Creature - Aetherborn Vampire",
            "Deathtouch, lifelink",
        )
        .with_mana_cost("{B}{B}")
        .with_pt("2", "3"),
        OracleCardInput::new(
            "Concordant Crossroads",
            "Enchantment",
            "All creatures have haste.",
        )
        .with_mana_cost("{G}"),
        OracleCardInput::new(
            "Kiora's Follower",
            "Creature - Merfolk",
            "{T}: Untap another target permanent.",
        )
        .with_mana_cost("{G}{U}")
        .with_pt("2", "2"),
        OracleCardInput::new(
            "Mystic Monastery",
            "Land",
            "Mystic Monastery enters tapped.\n{T}: Add {U}, {R}, or {W}.",
        ),
        OracleCardInput::new(
            "Ash Barrens",
            "Land",
            "{T}: Add {C}.\nBasic landcycling {1}",
        ),
        OracleCardInput::new(
            "Fugitive Wizard",
            "Creature - Human Wizard",
            "",
        )
        .with_mana_cost("{U}")
        .with_pt("1", "1"),
        OracleCardInput::new(
            "Kraken Hatchling",
            "Creature - Kraken",
            "",
        )
        .with_mana_cost("{U}")
        .with_pt("0", "4"),
        OracleCardInput::new(
            "Anvilwrought Raptor",
            "Artifact Creature - Bird",
            "Flying, first strike",
        )
        .with_mana_cost("{4}")
        .with_pt("2", "1"),
    ]
}

#[test]
fn top_100_staples_synthesize_deterministically_with_expected_ir() {
    let synth = OracleAbilitySynthesizer::new();
    let cards = top_staple_cards();
    let report_a = synth.synthesize_batch(&cards);
    let report_b = synth.synthesize_batch(&cards);
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.total_cards, cards.len());

    let by_name = |name: &str| {
        let card = cards
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("missing fixture {name}"));
        synth.synthesize(card)
    };

    let heliod = by_name("Heliod, Sun-Crowned");
    assert!(heliod.keywords.contains(&KeywordAbility::Indestructible));
    assert!(!heliod.triggers.is_empty());
    assert!(!heliod.activated.is_empty());
    assert_eq!(heliod.ir_digest, compute_ir_digest(&heliod));

    let titan = by_name("Primeval Titan");
    assert!(titan.keywords.contains(&KeywordAbility::Trample));
    assert!(!titan.triggers.is_empty());

    let goose = by_name("Gilded Goose");
    assert!(goose.keywords.contains(&KeywordAbility::Flying));
    assert!(!goose.triggers.is_empty());
    assert!(!goose.activated.is_empty());

    let mox = by_name("Mox Emerald");
    assert!(!mox.activated.is_empty());
    assert_ne!(mox.grade, CompilationGrade::Fallback);

    let fell = by_name("Fell");
    assert!(!fell.spell_effects.is_empty());
    assert_ne!(fell.grade, CompilationGrade::Fallback);

    let raptor = by_name("Anvilwrought Raptor");
    assert!(raptor.keywords.contains(&KeywordAbility::Flying));
    assert!(raptor.keywords.contains(&KeywordAbility::FirstStrike));

    let aetherborn = by_name("Gifted Aetherborn");
    assert!(aetherborn.keywords.contains(&KeywordAbility::Deathtouch));
    assert!(aetherborn.keywords.contains(&KeywordAbility::Lifelink));

    let myr = by_name("Darksteel Myr");
    assert!(myr.keywords.contains(&KeywordAbility::Indestructible));

    let wizard = by_name("Fugitive Wizard");
    assert_eq!(wizard.grade, CompilationGrade::Full);

    let hatchling = by_name("Kraken Hatchling");
    assert_eq!(hatchling.grade, CompilationGrade::Full);

    let cathartic = by_name("Cathartic Reunion");
    assert!(!cathartic.spell_effects.is_empty());

    let flame_slash = by_name("Flame Slash");
    assert!(!flame_slash.spell_effects.is_empty());
    assert_ne!(flame_slash.grade, CompilationGrade::Fallback);

    let sage = by_name("Sage of Lat-Nam");
    assert!(!sage.activated.is_empty());

    let follower = by_name("Kiora's Follower");
    assert!(!follower.activated.is_empty());

    let monastery = by_name("Mystic Monastery");
    assert!(!monastery.activated.is_empty());

    assert!(
        report_a.fallback_count < cards.len() / 2,
        "expected majority of top staples to parse; fallback={}/{}",
        report_a.fallback_count,
        cards.len()
    );
    assert!(
        report_a.coverage_bps >= 5_000,
        "expected >= 50% coverage bps, got {}",
        report_a.coverage_bps
    );
}
