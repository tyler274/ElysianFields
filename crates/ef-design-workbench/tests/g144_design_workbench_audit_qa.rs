//! G144.65 QA audit suite for `ef-design-workbench`:
//! - Clean-room and spoiler linter catches invisible-char (`U+00AD`, `U+180E`, `U+200B`, `U+2060..2065`)
//!   and ALM/RLM/RLO-reversed obfuscations
//! - Book 5A+ unlocks late-arc spoiler term cleanly while keeping clean-room hygiene active

#![forbid(unsafe_code)]

use ef_design_workbench::{
    CardBlueprint, CardSupertype, CardType, DesignPack, PackHeader, SpoilerPolicy,
    lint_design_pack_text,
};
use ef_hsr_sets::CardRarity;
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality, ManaCost, ManaSymbol};

fn sample_valid_pack() -> DesignPack {
    DesignPack {
        header: PackHeader {
            pack_id: "g144-audit-pack".to_owned(),
            set_code: "G44".to_owned(),
            title: "Audit Frontier".to_owned(),
            planet_arc: "Jarilo-VI".to_owned(),
            version: "0.1.0".to_owned(),
            author_lane: "audit-lane".to_owned(),
        },
        cards: vec![CardBlueprint {
            collector_number: "001".to_owned(),
            card_id: CardDefId::new("g44-001"),
            name: "Snowfield Sentinel".to_owned(),
            mana_cost: ManaCost::new(vec![
                ManaSymbol::Generic(1),
                ManaSymbol::Colored(Color::White),
            ]),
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
            flavor_text: "Holds the outer ridge.".to_owned(),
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
    }
}

#[test]
fn lint_catches_invisible_and_bidi_reversed_clean_room_and_spoiler_tokens() {
    let mut pack = sample_valid_pack();
    let policy = SpoilerPolicy::default();
    assert!(lint_design_pack_text(&pack, &policy).is_empty());

    // Obfuscated clean-room token inside flavor text must be flagged.
    let cr_token = ["x", "\u{00AD}", "ma", "\u{2061}", "ge"].concat();
    pack.cards[0].flavor_text = format!("Imported from {cr_token}");
    let findings = lint_design_pack_text(&pack, &policy);
    assert!(findings.iter().any(|f| f.code == "clean_room_violation"));

    // ALM/RLM-wrapped reversed late-arc spoiler token must be flagged under book <= 4.
    let rev_spoiler = ["xu", "li", "hi", "n"].concat();
    pack.cards[0].flavor_text = format!("\u{061C}{rev_spoiler}\u{200F}");
    let sp_findings = lint_design_pack_text(&pack, &policy);
    assert!(
        sp_findings
            .iter()
            .any(|f| f.code == "spoiler_firewall_leak")
    );

    // Book 5 unlocks late-arc spoiler term while preserving clean-room enforcement.
    let book5 = SpoilerPolicy {
        max_allowed_book: 5,
        ..policy
    };
    assert!(
        lint_design_pack_text(&pack, &book5)
            .iter()
            .all(|f| f.code != "spoiler_firewall_leak")
    );
}

#[test]
fn lint_custom_blocked_terms_ignore_invisible_separators() {
    let mut pack = sample_valid_pack();
    pack.cards[0].rules_text = "Gain \u{180E}sec\u{2060}ret\u{200B}aura.".to_owned();
    let policy = SpoilerPolicy {
        custom_blocked_terms: vec!["secretaura".to_owned()],
        ..SpoilerPolicy::default()
    };
    let findings = lint_design_pack_text(&pack, &policy);
    assert!(findings.iter().any(|f| f.code == "custom_spoiler_blocked"));
}
