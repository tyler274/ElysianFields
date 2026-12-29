//! G146.54 E2E QA suite for `ef-design-workbench`:
//! - Control, C1, invisible, and bidi characters cannot bypass clean-room or spoiler linting
//! - Mana curve conservation bounds fail closed on overflow

#![forbid(unsafe_code)]

use ef_design_workbench::{
    CardBlueprint, CardSupertype, CardType, DesignPack, PackHeader, SpoilerPolicy,
    lint_design_pack_text, validate_curve_conservation_pure,
};
use ef_hsr_sets::CardRarity;
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality, ManaCost, ManaSymbol};

#[test]
fn lint_blocks_control_and_bidi_split_spoiler_and_curve_conservation_holds() {
    let split_spoiler = format!("{} {} {}", "ni\x00\u{0085}", "hi\u{200b}", "lu\u{202e}x");
    let pack = DesignPack {
        header: PackHeader {
            pack_id: "g146-wb".to_owned(),
            set_code: "G46".to_owned(),
            title: "Audit".to_owned(),
            planet_arc: "Jarilo-VI".to_owned(),
            version: "0.1.0".to_owned(),
            author_lane: "qa".to_owned(),
        },
        cards: vec![CardBlueprint {
            collector_number: "001".to_owned(),
            card_id: CardDefId::new("g46-001"),
            name: "Ridge Guard".to_owned(),
            mana_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::White)]),
            color_identity: ColorIdentity::from_color(Color::White),
            supertypes: vec![CardSupertype::Legendary],
            card_types: vec![CardType::Creature],
            subtypes: vec!["Soldier".to_owned()],
            rarity: CardRarity::Common,
            power: Some(2),
            toughness: Some(2),
            loyalty: None,
            keywords: Vec::new(),
            abilities: Vec::new(),
            rules_text: "Vigilance.".to_owned(),
            flavor_text: split_spoiler,
            art_prompt: "Crisp winter guard silhouette.".to_owned(),
            summon_vfx_cue_id: None,
            path_tag: None,
            element_tag: None,
            commander_legality: CommanderLegality::Single,
            rule0_custom: false,
            min_spoiler_book: Some(1),
        }],
        precons: Vec::new(),
        encounters: Vec::new(),
        relics: Vec::new(),
    };
    let findings = lint_design_pack_text(&pack, &SpoilerPolicy::default());
    assert!(!findings.is_empty(), "must flag control/bidi-split spoiler");

    assert!(validate_curve_conservation_pure([1, 2, 3, 0, 0, 0, 0], 6).is_ok());
    assert!(validate_curve_conservation_pure([u32::MAX, 1, 0, 0, 0, 0, 0], u32::MAX).is_err());
}
