//! Integration tests for Commander CI subset facets, gem/intaglio filters,
//! Rule-0 banlist legality filters, starter-deck protection, and mechanic tag chips.

use ef_card_search_filter::{
    ColorSet, CommanderLapidaryFacetQuery, FacetGemCutTier, FacetIntaglioTier, FacetLegalityStatus,
    FacetedCommanderCard, GemFacetFilter, Rule0LegalityFilter, StarterProtectionFilter,
    color_identity_is_subset, matches_rule0_legality, search_commander_lapidary_facets,
};

fn sample_faceted_catalog() -> Vec<FacetedCommanderCard> {
    vec![
        FacetedCommanderCard {
            card_id: "c-1".to_owned(),
            name: "Astral Archon".to_owned(),
            mana_value: 4,
            color_identity: ColorSet::from_letters("WU").unwrap(),
            has_gem_socket: true,
            cut_tier: FacetGemCutTier::Flawless,
            intaglio_tier: FacetIntaglioTier::EssexCrystalMasterwork,
            legality: FacetLegalityStatus::Legal,
            is_soulbound_starter: false,
            is_commander_eligible: true,
            mechanic_tags: vec!["flying".to_owned(), "ward".to_owned()],
        },
        FacetedCommanderCard {
            card_id: "c-2".to_owned(),
            name: "Command Tower".to_owned(),
            mana_value: 0,
            color_identity: ColorSet::EMPTY,
            has_gem_socket: true,
            cut_tier: FacetGemCutTier::Prismatic,
            intaglio_tier: FacetIntaglioTier::FrontSignet,
            legality: FacetLegalityStatus::Legal,
            is_soulbound_starter: true,
            is_commander_eligible: false,
            mechanic_tags: vec!["mana_fixing".to_owned()],
        },
        FacetedCommanderCard {
            card_id: "c-3".to_owned(),
            name: "Forbidden Relic".to_owned(),
            mana_value: 0,
            color_identity: ColorSet::EMPTY,
            has_gem_socket: true,
            cut_tier: FacetGemCutTier::Flawless,
            intaglio_tier: FacetIntaglioTier::ReversePavilion,
            legality: FacetLegalityStatus::Rule0Unbanned,
            is_soulbound_starter: false,
            is_commander_eligible: false,
            mechanic_tags: vec!["ramp".to_owned()],
        },
        FacetedCommanderCard {
            card_id: "c-4".to_owned(),
            name: "House Banned Titan".to_owned(),
            mana_value: 6,
            color_identity: ColorSet::from_letters("BR").unwrap(),
            has_gem_socket: false,
            cut_tier: FacetGemCutTier::Unslotted,
            intaglio_tier: FacetIntaglioTier::None,
            legality: FacetLegalityStatus::HouseBanned,
            is_soulbound_starter: false,
            is_commander_eligible: true,
            mechanic_tags: vec!["trample".to_owned(), "goad".to_owned()],
        },
    ]
}

#[test]
fn wubrg_subset_and_rule0_legality_predicates_are_exact() {
    let wu = ColorSet::from_letters("WU").unwrap();
    let wub = ColorSet::from_letters("WUB").unwrap();
    let br = ColorSet::from_letters("BR").unwrap();

    assert!(color_identity_is_subset(ColorSet::EMPTY, wu));
    assert!(color_identity_is_subset(wu, wub));
    assert!(!color_identity_is_subset(br, wub));

    assert!(matches_rule0_legality(
        FacetLegalityStatus::Rule0Unbanned,
        Rule0LegalityFilter::LegalOrRule0
    ));
    assert!(!matches_rule0_legality(
        FacetLegalityStatus::HouseBanned,
        Rule0LegalityFilter::LegalOrRule0
    ));
    assert!(!matches_rule0_legality(
        FacetLegalityStatus::Rule0Unbanned,
        Rule0LegalityFilter::BaselineLegalOnly
    ));
    assert!(matches_rule0_legality(
        FacetLegalityStatus::HouseBanned,
        Rule0LegalityFilter::BannedOrHouseBanned
    ));
}

#[test]
fn facet_search_filters_ci_reverse_intaglio_starter_and_mechanic_chips() {
    let catalog = sample_faceted_catalog();

    // Reverse intaglio + WUB CI subset + LegalOrRule0 matches Astral Archon and Forbidden Relic.
    let q = CommanderLapidaryFacetQuery {
        commander_ci_limit: Some(ColorSet::from_letters("WUB").unwrap()),
        gem_filter: GemFacetFilter {
            require_gem_socket: true,
            min_cut_tier: Some(FacetGemCutTier::Flawless),
            required_intaglio: None,
            reverse_intaglio_only: true,
        },
        legality_filter: Rule0LegalityFilter::LegalOrRule0,
        starter_filter: StarterProtectionFilter::ExcludeSoulboundStarter,
        ..CommanderLapidaryFacetQuery::default()
    };
    let res = search_commander_lapidary_facets(&catalog, &q);
    assert_eq!(res.total_matches, 2);
    assert_eq!(res.matches[0].name, "Astral Archon"); // higher intaglio rank + commander
    assert_eq!(res.matches[1].name, "Forbidden Relic");
    assert_eq!(
        res.intaglio_counts.get("essex_crystal_masterwork"),
        Some(&1)
    );
    assert_eq!(res.intaglio_counts.get("reverse_pavilion"), Some(&1));
    assert_eq!(res.legality_counts.get("rule0_unbanned"), Some(&1));
    assert_ne!(res.digest_fnv1a, 0);

    // Starter protection filter isolates Command Tower.
    let starter_q = CommanderLapidaryFacetQuery {
        starter_filter: StarterProtectionFilter::SoulboundStarterOnly,
        ..CommanderLapidaryFacetQuery::default()
    };
    let starter_res = search_commander_lapidary_facets(&catalog, &starter_q);
    assert_eq!(starter_res.total_matches, 1);
    assert_eq!(starter_res.matches[0].name, "Command Tower");

    // Required mechanic tags filter with AND semantics.
    let mech_q = CommanderLapidaryFacetQuery {
        required_mechanic_tags: vec!["FLYING".to_owned(), "ward".to_owned()],
        ..CommanderLapidaryFacetQuery::default()
    };
    let mech_res = search_commander_lapidary_facets(&catalog, &mech_q);
    assert_eq!(mech_res.total_matches, 1);
    assert_eq!(mech_res.matches[0].name, "Astral Archon");
    assert_eq!(mech_res.mechanic_chips.len(), 2);

    // Digest determinism.
    let res_again = search_commander_lapidary_facets(&catalog, &q);
    assert_eq!(res.digest_fnv1a, res_again.digest_fnv1a);
}
