#![forbid(unsafe_code)]

use ef_commander_deck_harvester::{
    ARCHIDEKT_DECK_FIXTURE, EDHREC_AVG_DECK_FIXTURE, MOXFIELD_V2_FIXTURE,
    MOXFIELD_V3_PARTNER_FIXTURE, SPELLBOOK_COMBOS_FIXTURE, format_color_identity,
    is_color_identity_subset, link_combos_to_deck, parse_archidekt_deck_json,
    parse_color_identity_str, parse_edhrec_average_deck_json, parse_moxfield_deck_json,
    parse_spellbook_variants_json, union_color_identities,
};

#[test]
fn built_in_fixtures_parse_deterministically_and_link_combos() {
    let mox2_a = parse_moxfield_deck_json(MOXFIELD_V2_FIXTURE).expect("moxfield v2 a");
    let mox2_b = parse_moxfield_deck_json(MOXFIELD_V2_FIXTURE).expect("moxfield v2 b");
    assert_eq!(mox2_a, mox2_b);
    assert!(!mox2_a.commander_names.is_empty());

    let mox3 = parse_moxfield_deck_json(MOXFIELD_V3_PARTNER_FIXTURE).expect("moxfield v3");
    assert!(!mox3.commander_names.is_empty());
    assert!(!mox3.partner_names.is_empty());

    let arch = parse_archidekt_deck_json(ARCHIDEKT_DECK_FIXTURE).expect("archidekt");
    assert!(!arch.cards.is_empty());

    let edhrec = parse_edhrec_average_deck_json(EDHREC_AVG_DECK_FIXTURE).expect("edhrec");
    assert!(!edhrec.commander_names.is_empty());

    let combos = parse_spellbook_variants_json(SPELLBOOK_COMBOS_FIXTURE).expect("spellbook");
    let mut deck_a = mox2_a.clone();
    let mut deck_b = mox2_a;
    let linked_a = link_combos_to_deck(&mut deck_a, &combos);
    let linked_b = link_combos_to_deck(&mut deck_b, &combos);
    assert_eq!(linked_a, linked_b);
    assert_eq!(deck_a.combo_tags, deck_b.combo_tags);
}

#[test]
fn color_identity_helpers_normalize_union_and_reject_invalid_tokens() {
    let wu = parse_color_identity_str("qa", "UW").expect("wu");
    assert_eq!(format_color_identity(&wu), "WU");
    let bg = parse_color_identity_str("qa", "GB").expect("bg");
    let wubg = union_color_identities([wu.as_slice(), bg.as_slice()]);
    assert_eq!(format_color_identity(&wubg), "WUBG");
    assert!(is_color_identity_subset(&wu, &wubg));
    assert!(!is_color_identity_subset(&wubg, &wu));
    assert!(parse_color_identity_str("qa", "WZ").is_err());
}
