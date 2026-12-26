use ef_commander_deck_compiler::{CardCatalogResolver, expanded_commander_staples};
use ef_deck_upgrade_advisor::{
    DeckDiff, DeckPillar, DeckUpgradeAdvisor, DeckUpgradeReport, ManaBaseAuditReport,
    RatioAuditReport, RevisionAdviceReport, Severity,
};
use ef_decklist_import::{DeckEntry, DecklistFormat, ImportedDecklist, import_decklist};
use ef_design_workbench::{SpoilerPolicy, merge_design_packs};
use ef_format_ruleset_engine::{
    EffectiveRuleset, FormatId, LobbyRulesetOverride, apply_ruleset_override, builtin_ruleset,
    default_extended_catalog, is_card_legal_in_ruleset,
};
use ef_hsr_set_dfc_sagas::{
    EFX_PRECON_KAFKA_ID, EFX_PRECON_SAM_ID, efx_dfc_sagas_pack, export_precons_moxfield,
    export_precons_mtga,
};
use ef_mtg_deckbuilder::CardCatalogSnapshot;
use ef_mtg_rules::{Color, ColorIdentity};

fn build_efx_resolver() -> CardCatalogResolver {
    let pack = efx_dfc_sagas_pack();
    let merged = merge_design_packs(std::slice::from_ref(&pack), &SpoilerPolicy::default())
        .expect("EFX pack merges cleanly");
    let mut combined_entries = default_extended_catalog().cards().to_vec();
    combined_entries.extend(merged.catalog_snapshot.cards().iter().cloned());
    let combined = CardCatalogSnapshot::new(combined_entries);
    CardCatalogResolver::from_catalog_and_staples(&combined, expanded_commander_staples())
}

fn load_precon_mtga(precon_id: &str, title: &str) -> ImportedDecklist {
    let exports = export_precons_mtga();
    let raw = exports.get(precon_id).expect("EFX MTGA export present");
    let mut deck = import_decklist(raw, Some(DecklistFormat::MtgaText))
        .expect("EFX MTGA decklist imports cleanly");
    deck.deck_name = Some(title.to_owned());
    deck
}

fn load_precon_moxfield(precon_id: &str, title: &str) -> ImportedDecklist {
    let exports = export_precons_moxfield();
    let raw = exports.get(precon_id).expect("EFX Moxfield export present");
    let mut deck = import_decklist(raw, Some(DecklistFormat::MoxfieldText))
        .expect("EFX Moxfield decklist imports cleanly");
    deck.deck_name = Some(title.to_owned());
    deck
}

fn assert_all_recs_legal_and_on_color(
    label: &str,
    report: &RatioAuditReport,
    expected_ci: ColorIdentity,
    deck: &ImportedDecklist,
    resolver: &CardCatalogResolver,
    ruleset: &EffectiveRuleset,
) {
    let snapshot = resolver.snapshot_with_extra(&[]);
    let existing_names: std::collections::BTreeSet<String> = deck
        .commanders
        .iter()
        .chain(deck.mainboard.iter())
        .map(|e| e.normalized_name.to_ascii_lowercase())
        .collect();

    for rec in &report.recommendations {
        let resolved = resolver
            .resolve(&rec.card_name)
            .unwrap_or_else(|| panic!("[{label}] recommended card `{}` missing", rec.card_name));
        let card_ci = resolved.record.catalog_entry.color_identity;
        assert!(
            card_ci.is_subset_of(expected_ci),
            "[{label}] off-color upgrade leaked: `{}` ({card_ci}) outside `{expected_ci}`",
            rec.card_name
        );
        let legality = is_card_legal_in_ruleset(&rec.card_name, expected_ci, ruleset, &snapshot);
        assert!(
            legality.is_legal,
            "[{label}] illegal/banned upgrade leaked: `{}` -> {legality:?}",
            rec.card_name
        );
        assert!(
            !existing_names.contains(&rec.card_name.to_ascii_lowercase()),
            "[{label}] duplicate upgrade already in deck: `{}`",
            rec.card_name
        );
    }
}

fn set_basic_qty(deck: &mut ImportedDecklist, name: &str, new_qty: u32) {
    for entry in &mut deck.mainboard {
        if entry.normalized_name.eq_ignore_ascii_case(name)
            || entry.raw_name.eq_ignore_ascii_case(name)
        {
            entry.quantity = new_qty;
        }
    }
}

#[test]
fn both_efx_100_card_precons_load_from_mtga_and_moxfield_equivalently() {
    let resolver = build_efx_resolver();
    let advisor = DeckUpgradeAdvisor::new(
        resolver,
        EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander)),
    );

    for (id, title, expected_ci) in [
        (EFX_PRECON_SAM_ID, "SAM's Superbreak Burn", "WBR"),
        (EFX_PRECON_KAFKA_ID, "Kafka's Stellaron Control", "UBR"),
    ] {
        let mtga = load_precon_mtga(id, title);
        let mox = load_precon_moxfield(id, title);
        assert_eq!(mtga.commanders.len(), 1);
        assert_eq!(
            mtga.mainboard.iter().map(|e| e.quantity).sum::<u32>(),
            99,
            "{title} mainboard must total 99 cards"
        );

        let diff = advisor.diff_decklists(&mtga, &mox);
        assert!(
            diff.is_empty(),
            "MTGA vs Moxfield export mismatch for {title}: {diff:?}"
        );
        assert_eq!(diff.old_total_cards, 100);
        assert_eq!(diff.new_total_cards, 100);
        assert_eq!(diff.color_identity_delta.old_identity, expected_ci);
        assert_eq!(diff.color_identity_delta.new_identity, expected_ci);
    }
}

#[test]
fn efx_cross_precon_diff_tracks_commander_color_and_land_deltas() {
    let resolver = build_efx_resolver();
    let advisor = DeckUpgradeAdvisor::new(
        resolver,
        EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander)),
    );

    let sam = load_precon_mtga(EFX_PRECON_SAM_ID, "SAM's Superbreak Burn");
    let kafka = load_precon_mtga(EFX_PRECON_KAFKA_ID, "Kafka's Stellaron Control");

    let forward = advisor.diff_decklists(&sam, &kafka);
    assert!(forward.commander_changed);
    assert_eq!(forward.old_commanders, vec!["Firefly, Dreamscape Stowaway"]);
    assert_eq!(
        forward.new_commanders,
        vec!["Kafka, Thread of Elio's Script"]
    );
    assert_eq!(forward.color_identity_delta.old_identity, "WBR");
    assert_eq!(forward.color_identity_delta.new_identity, "UBR");
    assert_eq!(forward.color_identity_delta.added_colors, vec!["U"]);
    assert_eq!(forward.color_identity_delta.removed_colors, vec!["W"]);
    assert_eq!(forward.old_total_cards, 100);
    assert_eq!(forward.new_total_cards, 100);
    assert!(!forward.added.is_empty());
    assert!(!forward.removed.is_empty());
    assert!(
        forward
            .added
            .iter()
            .any(|e| e.section == "mainboard" && e.name == "Island")
    );
    assert!(
        forward
            .removed
            .iter()
            .any(|e| e.section == "mainboard" && e.name == "Plains")
    );

    let md = forward.to_markdown();
    assert!(md.contains("SAM's Superbreak Burn -> Kafka's Stellaron Control"));
    assert!(md.contains("`+20 Island`"));
    assert!(md.contains("`-21 Plains`"));

    let reverse = advisor.diff_decklists(&kafka, &sam);
    assert_eq!(reverse.color_identity_delta.added_colors, vec!["W"]);
    assert_eq!(reverse.color_identity_delta.removed_colors, vec!["U"]);
    assert_ne!(forward.digest, reverse.digest);
    assert_eq!(forward.land_count_delta, -reverse.land_count_delta);
}

#[test]
fn efx_precon_v1_to_v2_upgrade_diff_and_ratio_audit_zero_off_color_or_banned() {
    let resolver = build_efx_resolver();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander));
    let advisor = DeckUpgradeAdvisor::new(resolver.clone(), ruleset.clone());

    let sam_v1 = load_precon_mtga(EFX_PRECON_SAM_ID, "SAM's Superbreak Burn v1");
    let kafka_v1 = load_precon_mtga(EFX_PRECON_KAFKA_ID, "Kafka's Stellaron Control v1");

    let mardu_ci = ColorIdentity::from_color(Color::White)
        .union(ColorIdentity::from_color(Color::Black))
        .union(ColorIdentity::from_color(Color::Red));
    let grixis_ci = ColorIdentity::from_color(Color::Blue)
        .union(ColorIdentity::from_color(Color::Black))
        .union(ColorIdentity::from_color(Color::Red));

    // Audit stock v1 precons: both pack 60+ basics so Lands must be flagged as excessive.
    for (label, deck, ci) in [
        ("SAM v1", &sam_v1, mardu_ci),
        ("Kafka v1", &kafka_v1, grixis_ci),
    ] {
        let advice = advisor.advise(deck);
        assert_eq!(advice.ratio_audit.total_cards, 100);
        let lands = advice
            .ratio_audit
            .pillars
            .iter()
            .find(|p| p.pillar == DeckPillar::Lands)
            .unwrap();
        assert!(
            lands.count >= 60,
            "{label} expected >= 60 lands, got {}",
            lands.count
        );
        assert!(lands.delta_from_band > 0);
        assert_eq!(
            lands.finding.as_ref().map(|f| f.severity),
            Some(Severity::Warning)
        );
        assert_all_recs_legal_and_on_color(
            label,
            &advice.ratio_audit,
            ci,
            deck,
            &resolver,
            &ruleset,
        );

        // Mana-base must never attribute off-identity rainbow sources.
        for balance in &advice.mana_base_audit.balances {
            if !balance.in_color_identity {
                assert_eq!(
                    balance.mana_sources, 0,
                    "{label} off-identity color {} received spurious mana sources",
                    balance.color
                );
            }
        }
    }

    // Build an upgraded 100-card Mardu SAM v2: trim 27 basics and add 27 legal Mardu staples.
    let mut sam_v2 = sam_v1.clone();
    sam_v2.deck_name = Some("SAM's Superbreak Burn v2".to_owned());
    set_basic_qty(&mut sam_v2, "Plains", 12);
    set_basic_qty(&mut sam_v2, "Mountain", 12);
    set_basic_qty(&mut sam_v2, "Swamp", 12);
    for card in [
        "Wrath of God",
        "Damnation",
        "Farewell",
        "Toxic Deluge",
        "Blasphemous Act",
        "Smothering Tithe",
        "Lightning Greaves",
        "Swiftfoot Boots",
        "Mind Stone",
        "Thought Vessel",
        "Talisman of Conviction",
        "Talisman of Hierarchy",
        "Talisman of Indulgence",
        "Sign in Blood",
        "Night's Whisper",
        "Read the Bones",
        "Phyrexian Arena",
        "Esper Sentinel",
        "Anguished Unmaking",
        "Generous Gift",
        "Terminate",
        "Despark",
        "Wear // Tear",
        "Teferi's Protection",
        "Deflecting Swat",
        "Flawless Maneuver",
        "Chaos Warp",
    ] {
        sam_v2.mainboard.push(DeckEntry::new(1, card));
    }

    let report = advisor.compare_and_advise(&sam_v1, &sam_v2);
    assert!(!report.diff.commander_changed);
    assert_eq!(report.diff.old_total_cards, 100);
    assert_eq!(report.diff.new_total_cards, 100);
    assert_eq!(report.diff.land_count_delta, -27);
    assert_eq!(report.diff.quantity_changed.len(), 3);
    assert_eq!(report.diff.added.len(), 27);
    assert!(
        report.new_ratio_findings <= report.old_ratio_findings,
        "upgraded SAM v2 should not increase ratio findings ({} vs {})",
        report.new_ratio_findings,
        report.old_ratio_findings
    );
    assert_all_recs_legal_and_on_color(
        "SAM v2",
        &report.new_deck_advice.ratio_audit,
        mardu_ci,
        &sam_v2,
        &resolver,
        &ruleset,
    );

    // JSON round-trips for every report type.
    let diff_back: DeckDiff = serde_json::from_str(&report.diff.to_json_pretty().unwrap()).unwrap();
    assert_eq!(diff_back, report.diff);
    let ratio_back: RatioAuditReport =
        serde_json::from_str(&report.new_deck_advice.ratio_audit.to_json_pretty().unwrap())
            .unwrap();
    assert_eq!(ratio_back, report.new_deck_advice.ratio_audit);
    let mana_back: ManaBaseAuditReport = serde_json::from_str(
        &report
            .new_deck_advice
            .mana_base_audit
            .to_json_pretty()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(mana_back, report.new_deck_advice.mana_base_audit);
    let advice_back: DeckUpgradeReport =
        serde_json::from_str(&report.new_deck_advice.to_json_pretty().unwrap()).unwrap();
    assert_eq!(advice_back, report.new_deck_advice);
    let rev_json = serde_json::to_string_pretty(&report).unwrap();
    let rev_back: RevisionAdviceReport = serde_json::from_str(&rev_json).unwrap();
    assert_eq!(rev_back, report);
}

#[test]
fn efx_house_ban_and_default_offline_fallback_never_leak_illegal_upgrades() {
    let resolver = build_efx_resolver();
    let base = builtin_ruleset(FormatId::Commander);
    let mut ov = LobbyRulesetOverride::default();
    for banned in [
        "Wrath of God",
        "Damnation",
        "Toxic Deluge",
        "Blasphemous Act",
        "Farewell",
        "Cyclonic Rift",
        "Rhystic Study",
        "Mind Stone",
    ] {
        ov.house_banned_cards.insert(banned.to_owned());
    }
    let house_rules = apply_ruleset_override(&base, &ov, 0, 0).expect("valid house override");
    let house_advisor = DeckUpgradeAdvisor::new(resolver.clone(), house_rules.clone());

    let sam = load_precon_mtga(EFX_PRECON_SAM_ID, "SAM House Rules");
    let kafka = load_precon_mtga(EFX_PRECON_KAFKA_ID, "Kafka House Rules");
    let mardu_ci = ColorIdentity::from_color(Color::White)
        .union(ColorIdentity::from_color(Color::Black))
        .union(ColorIdentity::from_color(Color::Red));
    let grixis_ci = ColorIdentity::from_color(Color::Blue)
        .union(ColorIdentity::from_color(Color::Black))
        .union(ColorIdentity::from_color(Color::Red));

    for (label, deck, ci) in [
        ("SAM house", &sam, mardu_ci),
        ("Kafka house", &kafka, grixis_ci),
    ] {
        let report = house_advisor.audit_commander_ratios(deck);
        assert_all_recs_legal_and_on_color(label, &report, ci, deck, &resolver, &house_rules);
        for banned in &ov.house_banned_cards {
            assert!(
                report
                    .recommendations
                    .iter()
                    .all(|r| !r.card_name.eq_ignore_ascii_case(banned)),
                "[{label}] house-banned card `{banned}` leaked into recommendations"
            );
        }
    }

    // Default offline resolver (without EFX pack loaded) fails safe to colorless identity.
    let default_advisor = DeckUpgradeAdvisor::default_commander();
    let default_report = default_advisor.audit_commander_ratios(&sam);
    assert_eq!(default_report.color_identity, "C");
    assert_all_recs_legal_and_on_color(
        "SAM default offline fallback",
        &default_report,
        ColorIdentity::EMPTY,
        &sam,
        default_advisor.resolver(),
        default_advisor.ruleset(),
    );
}

#[test]
fn efx_mana_base_audit_flags_missing_black_sources_when_removed_from_sam() {
    let resolver = build_efx_resolver();
    let advisor = DeckUpgradeAdvisor::new(
        resolver,
        EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander)),
    );

    let mut sam_no_black = load_precon_mtga(EFX_PRECON_SAM_ID, "SAM Missing Black");
    sam_no_black.mainboard.retain(|e| {
        let n = e.normalized_name.to_ascii_lowercase();
        !matches!(
            n.as_str(),
            "swamp"
                | "command tower"
                | "arcane signet"
                | "stellaron foundry"
                | "golden hour promenade"
                | "penacony grand crossroads"
                | "dark ritual"
        )
    });

    let mana = advisor.audit_mana_base(&sam_no_black);
    let black = mana.balances.iter().find(|b| b.color == "B").unwrap();
    assert!(black.in_color_identity);
    assert!(black.spell_pips > 0);
    assert_eq!(black.mana_sources, 0);
    assert_eq!(black.severity, Some(Severity::Critical));
    assert!(
        mana.findings
            .iter()
            .any(|f| f.color == "B" && f.code == "missing_color_source")
    );
    assert!(mana.to_markdown().contains("missing") || mana.to_markdown().contains("Critical"));
}
