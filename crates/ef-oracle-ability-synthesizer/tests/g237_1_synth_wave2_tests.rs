#![forbid(unsafe_code)]

use ef_oracle_ability_synthesizer::{
    AtomicEffect, CompilationGrade, EffectAmount, KeywordAbility, OracleAbilitySynthesizer,
    OracleCardInput, StaticEffectIr, StaticRestrictionKind, TapAction, WipeAction,
    compute_ir_digest, parse_single_keyword,
};

fn synth(
    name: &str,
    type_line: &str,
    oracle: &str,
) -> ef_oracle_ability_synthesizer::CompiledAbilityIr {
    OracleAbilitySynthesizer::new().synthesize(&OracleCardInput::new(name, type_line, oracle))
}

#[test]
fn wave2_standalone_keywords_parse_cleanly() {
    assert_eq!(
        parse_single_keyword("Entwine {2}"),
        Some(KeywordAbility::Entwine("{2}".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Megamorph {5}{B}{B}"),
        Some(KeywordAbility::Megamorph("{5}{B}{B}".to_owned()))
    );
    assert_eq!(parse_single_keyword("Ascend"), Some(KeywordAbility::Ascend));
    assert_eq!(
        parse_single_keyword("Doctor's companion"),
        Some(KeywordAbility::DoctorsCompanion)
    );
    assert_eq!(
        parse_single_keyword("Soulshift 8"),
        Some(KeywordAbility::Soulshift(8))
    );
    assert_eq!(
        parse_single_keyword("Improvise"),
        Some(KeywordAbility::Improvise)
    );
    assert_eq!(parse_single_keyword("Fuse"), Some(KeywordAbility::Fuse));
    assert_eq!(
        parse_single_keyword("Prototype {1}{U}{U} - 2/1"),
        Some(KeywordAbility::Prototype("{1}{U}{U} - 2/1".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Start your engines!"),
        Some(KeywordAbility::StartYourEngines)
    );
    assert_eq!(
        parse_single_keyword("Fabricate 2"),
        Some(KeywordAbility::Fabricate(2))
    );
    assert_eq!(
        parse_single_keyword("Rampage 3"),
        Some(KeywordAbility::Rampage(3))
    );
    assert_eq!(
        parse_single_keyword("Modular 1"),
        Some(KeywordAbility::Modular("1".to_owned()))
    );
    assert_eq!(
        parse_single_keyword("Modular\u{2014}Sunburst"),
        Some(KeywordAbility::Modular("Sunburst".to_owned()))
    );

    let comp = synth("Time Ally", "Creature", "Doctor's companion");
    assert_eq!(comp.grade, CompilationGrade::Full);
    assert!(comp.is_commander_candidate);
    let ent = synth("Dual Spell", "Instant", "Entwine {2}\nDraw a card.");
    assert!(ent.has_alternate_cost);
}

#[test]
fn wave2_high_count_effect_tails_and_cr611_separation() {
    let aura = synth(
        "Untap Aura",
        "Enchantment - Aura",
        "Enchant creature\nWhen this Aura enters, untap enchanted creature.",
    );
    assert_eq!(aura.grade, CompilationGrade::Full);
    assert!(aura.triggers[0].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::TapOrUntap {
            action: TapAction::Untap,
            ..
        }
    )));

    let exile_ltb = synth(
        "Banisher",
        "Creature",
        "When this creature leaves the battlefield, return all cards exiled with it to the battlefield.",
    );
    assert_eq!(exile_ltb.grade, CompilationGrade::Full);
    assert!(exile_ltb.triggers[0].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::MoveZone { from, to, .. } if from == "exile" && to == "battlefield"
    )));

    let aether = synth(
        "Wave Bounce",
        "Instant",
        "Return all attacking creatures to their owner's hand.",
    );
    assert_eq!(aether.grade, CompilationGrade::Full);
    assert!(aether.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::BoardWipe {
            action: WipeAction::Bounce,
            ..
        }
    )));

    // One-shot switch spell compiles Full WITHOUT polluting static_effects (CR 611.2).
    let switch_spell = synth(
        "Swap Spell",
        "Instant",
        "Switch target creature's power and toughness until end of turn.",
    );
    assert_eq!(switch_spell.grade, CompilationGrade::Full);
    assert!(switch_spell.static_effects.is_empty());

    let energy = synth(
        "Energy Hitter",
        "Creature",
        "Whenever this creature deals combat damage to a player, you get that many {E}.",
    );
    assert_eq!(energy.grade, CompilationGrade::Full);
    assert!(energy.triggers[0].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::PutCounters {
            count: EffectAmount::VariableX,
            counter_type,
            ..
        } if counter_type == "energy"
    )));

    let susp = synth(
        "Clear Suspicion",
        "Creature",
        "When this creature enters, all suspected creatures are no longer suspected.",
    );
    assert_eq!(susp.grade, CompilationGrade::Full);
}

#[test]
fn wave2_card_frame_static_lines_levelers_and_stations() {
    let pw = synth(
        "Commander Walker",
        "Legendary Planeswalker",
        "Commander Walker can be your commander.",
    );
    assert_eq!(pw.grade, CompilationGrade::Full);
    assert!(pw.is_commander_candidate);
    assert!(pw.static_effects.iter().any(|s| matches!(
        s,
        StaticEffectIr::Restriction {
            kind: StaticRestrictionKind::Other,
            ..
        }
    )));

    let block_only = synth(
        "Sky Guard",
        "Creature",
        "This creature can block only creatures with flying.",
    );
    assert_eq!(block_only.grade, CompilationGrade::Full);
    assert!(block_only.static_effects.iter().any(|s| matches!(
        s,
        StaticEffectIr::Restriction {
            kind: StaticRestrictionKind::CantBlock,
            ..
        }
    )));

    let devotion = synth(
        "Temple God",
        "Legendary Enchantment Creature",
        "As long as your devotion to white and black is less than seven, Temple God isn't a creature.",
    );
    assert_eq!(devotion.grade, CompilationGrade::Full);

    let leveler = synth(
        "Step Mage",
        "Creature",
        "Level up {1}\nLEVEL 1-3\n2/3\nFlying",
    );
    assert_eq!(leveler.grade, CompilationGrade::Full);

    let station = synth(
        "Orbital Craft",
        "Artifact - Spacecraft",
        "Station\n8+ | Flying",
    );
    assert_eq!(station.grade, CompilationGrade::Full);
    assert_eq!(station.ir_digest, compute_ir_digest(&station));

    let cast_only = synth(
        "Combat Trick",
        "Instant",
        "Cast this spell only before the combat damage step.",
    );
    assert_eq!(cast_only.grade, CompilationGrade::Full);
    assert!(cast_only.static_effects.is_empty());

    // Genuine Un-set / Sticker / Pig Latin quirks must still stay honest Fallback/Partial!
    let sticker = synth("Hot Dog Sticker", "Stickers", "{TK}{TK} \u{2014} 1/4");
    assert_ne!(sticker.grade, CompilationGrade::Full);
}
