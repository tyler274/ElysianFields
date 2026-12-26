use ef_commander_deck_compiler::CardCatalogResolver;
use ef_deck_upgrade_advisor::{
    DeckDiff, DeckPillar, DeckUpgradeAdvisor, DeckUpgradeReport, ManaBaseAuditReport,
    RatioAuditReport, Severity, audit_commander_ratios, audit_mana_base, classify_card_pillars,
    diff_decklists, fnv1a_64_bytes, showcase_deck_upgrade_advisor,
    showcase_deck_upgrade_advisor_json,
};
use ef_decklist_import::{DecklistFormat, ImportedDecklist, import_decklist};
use ef_format_ruleset_engine::{
    EffectiveRuleset, FormatId, LobbyRulesetOverride, apply_ruleset_override, builtin_ruleset,
    is_card_legal_in_ruleset,
};
use ef_mtg_rules::ColorIdentity;

fn parse_deck(name: &str, text: &str) -> ImportedDecklist {
    let mut deck = import_decklist(text, Some(DecklistFormat::MtgaText)).expect("deck parses");
    deck.deck_name = Some(name.to_owned());
    deck
}

fn sample_v1_azorius() -> ImportedDecklist {
    parse_deck(
        "Azorius Draft v1",
        "\
Commander
1 Yorion, Sky Nomad

Deck
1 Sol Ring
1 Arcane Signet
1 Rhystic Study
1 Brainstorm
1 Swords to Plowshares
1 Counterspell
1 Lightning Greaves
1 Command Tower
1 Hallowed Fountain
10 Plains
5 Island
",
    )
}

fn sample_v2_atraxa() -> ImportedDecklist {
    parse_deck(
        "Atraxa Upgrade v2",
        "\
Commander
1 Atraxa, Praetors' Voice

Deck
1 Sol Ring
1 Arcane Signet
1 Rhystic Study
1 Brainstorm
1 Swords to Plowshares
1 Counterspell
1 Cultivate
1 Kodama's Reach
1 Assassin's Trophy
1 Wrath of God
1 Command Tower
1 Hallowed Fountain
1 Watery Grave
1 Overgrown Tomb
1 Temple Garden
8 Plains
5 Island
4 Swamp
4 Forest
",
    )
}

#[test]
fn diff_identical_decklists_is_empty() {
    let d = sample_v1_azorius();
    let diff = diff_decklists(&d, &d);
    assert!(diff.is_empty());
    assert!(diff.added.is_empty());
    assert!(diff.removed.is_empty());
    assert!(diff.quantity_changed.is_empty());
    assert!(!diff.commander_changed);
    assert_eq!(diff.land_count_delta, 0);
    assert_eq!(diff.avg_mv_delta_x100, 0);
    assert!(diff.color_identity_delta.added_colors.is_empty());
    assert!(diff.color_identity_delta.removed_colors.is_empty());
}

#[test]
fn diff_detects_added_removed_and_quantity_changes() {
    let old = sample_v1_azorius();
    let new = sample_v2_atraxa();
    let diff = diff_decklists(&old, &new);

    assert!(!diff.is_empty());
    assert!(diff.commander_changed);
    assert_eq!(diff.old_commanders, vec!["Yorion, Sky Nomad"]);
    assert_eq!(diff.new_commanders, vec!["Atraxa, Praetors' Voice"]);

    let added_names: Vec<&str> = diff.added.iter().map(|e| e.name.as_str()).collect();
    assert!(added_names.contains(&"Cultivate"));
    assert!(added_names.contains(&"Wrath of God"));
    assert!(added_names.contains(&"Swamp"));
    assert!(added_names.contains(&"Forest"));

    let removed_names: Vec<&str> = diff.removed.iter().map(|e| e.name.as_str()).collect();
    assert!(removed_names.contains(&"Lightning Greaves"));

    let plains = diff
        .quantity_changed
        .iter()
        .find(|e| e.name == "Plains" && e.section == "mainboard")
        .expect("plains quantity change recorded");
    assert_eq!(plains.old_quantity, 10);
    assert_eq!(plains.new_quantity, 8);
    assert_eq!(plains.delta, -2);
}

#[test]
fn diff_computes_land_delta_avg_mv_and_color_identity_delta() {
    let old = sample_v1_azorius();
    let new = sample_v2_atraxa();
    let diff = diff_decklists(&old, &new);

    // old lands: Command Tower + Hallowed Fountain + 10 Plains + 5 Island = 17
    // new lands: 5 nonbasics + 8 + 5 + 4 + 4 = 26
    assert_eq!(diff.old_land_count, 17);
    assert_eq!(diff.new_land_count, 26);
    assert_eq!(diff.land_count_delta, 9);

    assert_eq!(diff.color_identity_delta.old_identity, "WU");
    assert_eq!(diff.color_identity_delta.new_identity, "WUBG");
    assert_eq!(diff.color_identity_delta.added_colors, vec!["B", "G"]);
    assert!(diff.color_identity_delta.removed_colors.is_empty());
    assert_ne!(diff.old_avg_mv_x100, diff.new_avg_mv_x100);
    assert_eq!(
        diff.avg_mv_delta_x100,
        diff.new_avg_mv_x100 as i32 - diff.old_avg_mv_x100 as i32
    );
}

#[test]
fn diff_markdown_changelog_contains_all_sections() {
    let md = diff_decklists(&sample_v1_azorius(), &sample_v2_atraxa()).to_markdown();
    assert!(md.contains("# Deck Changelog: Azorius Draft v1 -> Atraxa Upgrade v2"));
    assert!(md.contains("**Commander Changed**: yes"));
    assert!(md.contains("## Added"));
    assert!(md.contains("## Removed"));
    assert!(md.contains("## Quantity Changed"));
    assert!(md.contains("`+1 Wrath of God`"));
    assert!(md.contains("`-1 Lightning Greaves`"));
    assert!(md.contains("`-2 Plains`"));
}

#[test]
fn diff_handles_case_and_whitespace_normalization() {
    let old = parse_deck(
        "Case v1",
        "Commander\n1 atraxa, praetors' voice\nDeck\n1 sol ring\n",
    );
    let new = parse_deck(
        "Case v2",
        "Commander\n1 Atraxa, Praetors' Voice\nDeck\n1 Sol Ring\n",
    );
    let diff = diff_decklists(&old, &new);
    assert!(diff.is_empty());
}

#[test]
fn diff_aggregates_duplicate_lines_within_same_section() {
    let old = parse_deck(
        "Dup v1",
        "Commander\n1 Atraxa, Praetors' Voice\nDeck\n1 Forest\n1 Forest\n",
    );
    let new = parse_deck(
        "Dup v2",
        "Commander\n1 Atraxa, Praetors' Voice\nDeck\n2 Forest\n",
    );
    let diff = diff_decklists(&old, &new);
    assert!(diff.is_empty());
}

#[test]
fn diff_detects_sideboard_and_maybeboard_changes() {
    let mut old = sample_v1_azorius();
    let mut new = sample_v1_azorius();
    old.sideboard
        .push(ef_decklist_import::DeckEntry::new(1, "Swan Song"));
    new.maybeboard
        .push(ef_decklist_import::DeckEntry::new(1, "Dovin's Veto"));

    let diff = diff_decklists(&old, &new);
    assert!(
        diff.removed
            .iter()
            .any(|e| e.section == "sideboard" && e.name == "Swan Song")
    );
    assert!(
        diff.added
            .iter()
            .any(|e| e.section == "maybeboard" && e.name == "Dovin's Veto")
    );
}

#[test]
fn ratio_audit_flags_critical_land_ramp_draw_removal_and_wipe_shortfalls() {
    let sparse = parse_deck(
        "Sparse Deck",
        "\
Commander
1 Yorion, Sky Nomad

Deck
1 Sol Ring
1 Swords to Plowshares
10 Plains
10 Island
",
    );
    let report = audit_commander_ratios(&sparse);

    let find = |pillar: DeckPillar| {
        report
            .pillars
            .iter()
            .find(|p| p.pillar == pillar)
            .expect("pillar present")
    };
    assert_eq!(find(DeckPillar::Lands).count, 20);
    assert_eq!(
        find(DeckPillar::Lands).finding.as_ref().map(|f| f.severity),
        Some(Severity::Critical)
    );
    assert_eq!(
        find(DeckPillar::Ramp).finding.as_ref().map(|f| f.severity),
        Some(Severity::Critical)
    );
    assert_eq!(
        find(DeckPillar::CardDraw)
            .finding
            .as_ref()
            .map(|f| f.severity),
        Some(Severity::Critical)
    );
    assert_eq!(
        find(DeckPillar::SingleTargetRemoval)
            .finding
            .as_ref()
            .map(|f| f.severity),
        Some(Severity::Critical)
    );
    assert_eq!(
        find(DeckPillar::BoardWipes)
            .finding
            .as_ref()
            .map(|f| f.severity),
        Some(Severity::Critical)
    );
}

#[test]
fn ratio_audit_flags_excess_lands_and_wipes() {
    let flooded = parse_deck(
        "Too Many Lands",
        "\
Commander
1 Atraxa, Praetors' Voice

Deck
1 Wrath of God
1 Damnation
1 Farewell
1 Toxic Deluge
1 Blasphemous Act
1 Cyclonic Rift
1 Supreme Verdict
25 Plains
20 Island
",
    );
    let report = audit_commander_ratios(&flooded);
    let lands = report
        .pillars
        .iter()
        .find(|p| p.pillar == DeckPillar::Lands)
        .unwrap();
    assert!(lands.delta_from_band > 0);
    assert_eq!(
        lands.finding.as_ref().map(|f| f.severity),
        Some(Severity::Warning)
    );
}

#[test]
fn ratio_audit_never_recommends_off_color_or_banned_cards_for_azorius() {
    let deck = sample_v1_azorius();
    let resolver = CardCatalogResolver::default_offline();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander));
    let snapshot = resolver.snapshot_with_extra(&[]);
    let report = audit_commander_ratios(&deck);

    assert!(!report.recommendations.is_empty());
    let ci = ColorIdentity::from_color(ef_mtg_rules::Color::White)
        .union(ColorIdentity::from_color(ef_mtg_rules::Color::Blue));

    for rec in &report.recommendations {
        let resolved = resolver
            .resolve(&rec.card_name)
            .expect("recommendation exists in catalog");
        assert!(
            resolved
                .record
                .catalog_entry
                .color_identity
                .is_subset_of(ci),
            "off-color recommendation leaked: {} ({})",
            rec.card_name,
            resolved.record.catalog_entry.color_identity
        );
        let check = is_card_legal_in_ruleset(&rec.card_name, ci, &ruleset, &snapshot);
        assert!(
            check.is_legal,
            "illegal/banned recommendation leaked: {} -> {:?}",
            rec.card_name, check
        );
    }
}

#[test]
fn ratio_audit_never_recommends_cards_already_in_deck() {
    let deck = sample_v1_azorius();
    let report = audit_commander_ratios(&deck);
    for rec in &report.recommendations {
        let lower = rec.card_name.to_ascii_lowercase();
        assert_ne!(lower, "sol ring");
        assert_ne!(lower, "arcane signet");
        assert_ne!(lower, "swords to plowshares");
        assert_ne!(lower, "command tower");
        assert_ne!(lower, "plains");
    }
}

#[test]
fn ratio_audit_colorless_commander_restricts_recommendations_to_colorless() {
    let deck = parse_deck(
        "Colorless Draft",
        "\
Deck
1 Sol Ring
1 Reliquary Tower
1 Ancient Tomb
5 Wastes
",
    );
    let resolver = CardCatalogResolver::default_offline();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander));
    let snapshot = resolver.snapshot_with_extra(&[]);
    let report = audit_commander_ratios(&deck);

    assert_eq!(report.color_identity, "C");
    assert!(!report.recommendations.is_empty());
    for rec in &report.recommendations {
        assert_eq!(
            rec.color_identity, "C",
            "colored card suggested for colorless deck: {}",
            rec.card_name
        );
        assert!(
            is_card_legal_in_ruleset(&rec.card_name, ColorIdentity::EMPTY, &ruleset, &snapshot)
                .is_legal
        );
    }
}

#[test]
fn ratio_audit_tracks_unresolved_cards_without_panicking() {
    let deck = parse_deck(
        "Homebrew Check",
        "\
Commander
1 Yorion, Sky Nomad

Deck
1 Totally Imaginary Card XYZ
10 Plains
10 Island
",
    );
    let report = audit_commander_ratios(&deck);
    assert_eq!(report.unresolved_cards, vec!["Totally Imaginary Card XYZ"]);
}

#[test]
fn ratio_audit_respects_custom_house_ban_in_ruleset() {
    let base = builtin_ruleset(FormatId::Commander);
    let mut ov = LobbyRulesetOverride::default();
    ov.house_banned_cards.insert("Cultivate".to_owned());
    let effective = apply_ruleset_override(&base, &ov, 0, 0).expect("override valid");
    let advisor = DeckUpgradeAdvisor::with_ruleset(effective);

    let deck = parse_deck(
        "Mono Green Draft",
        "\
Deck
1 Llanowar Elves
10 Forest
",
    );
    let report = advisor.audit_commander_ratios(&deck);
    assert!(
        report
            .recommendations
            .iter()
            .all(|r| r.card_name != "Cultivate"),
        "house-banned card must never be recommended"
    );
}

#[test]
fn ratio_audit_markdown_renders_table_and_recommendations() {
    let md = audit_commander_ratios(&sample_v1_azorius()).to_markdown();
    assert!(md.contains("## Commander Ratio Audit: Azorius Draft v1"));
    assert!(md.contains("| Lands |"));
    assert!(md.contains("| Ramp |"));
    assert!(md.contains("| Board Wipes |"));
    assert!(md.contains("### Legal Upgrade Recommendations"));
}

#[test]
fn classify_card_pillars_handles_multi_role_staples() {
    let resolver = CardCatalogResolver::default_offline();
    let rift = resolver.resolve("Cyclonic Rift").unwrap();
    let pillars = classify_card_pillars(&rift.record);
    assert!(pillars.contains(&DeckPillar::BoardWipes));
    assert!(pillars.contains(&DeckPillar::SingleTargetRemoval));

    let sol = resolver.resolve("Sol Ring").unwrap();
    assert!(classify_card_pillars(&sol.record).contains(&DeckPillar::Ramp));

    let rhystic = resolver.resolve("Rhystic Study").unwrap();
    assert!(classify_card_pillars(&rhystic.record).contains(&DeckPillar::CardDraw));

    let tower = resolver.resolve("Command Tower").unwrap();
    assert_eq!(
        classify_card_pillars(&tower.record),
        vec![DeckPillar::Lands]
    );

    let fierce = resolver.resolve("Fierce Guardianship").unwrap();
    assert!(classify_card_pillars(&fierce.record).contains(&DeckPillar::ProtectionOrCounter));
}

#[test]
fn mana_base_detects_missing_color_source_as_critical() {
    let skewed = parse_deck(
        "Zero Blue Sources",
        "\
Commander
1 Yorion, Sky Nomad

Deck
1 Brainstorm
1 Ponder
1 Counterspell
1 Cyclonic Rift
1 Rhystic Study
1 Mystic Remora
15 Plains
",
    );
    let report = audit_mana_base(&skewed);
    let blue = report.balances.iter().find(|b| b.color == "U").unwrap();
    assert!(blue.spell_pips > 0);
    assert_eq!(blue.mana_sources, 0);
    assert_eq!(blue.severity, Some(Severity::Critical));
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.color == "U" && f.code == "missing_color_source")
    );
}

#[test]
fn mana_base_detects_pip_vs_source_skew() {
    let skewed = parse_deck(
        "Heavy Blue Few Islands",
        "\
Commander
1 Yorion, Sky Nomad

Deck
1 Counterspell
1 Cyclonic Rift
1 Rhystic Study
1 Fierce Guardianship
1 Mystic Remora
1 Brainstorm
1 Ponder
1 Swan Song
1 Swords to Plowshares
18 Plains
2 Island
",
    );
    let report = audit_mana_base(&skewed);
    let blue = report.balances.iter().find(|b| b.color == "U").unwrap();
    let white = report.balances.iter().find(|b| b.color == "W").unwrap();
    assert!(blue.pip_share_bps > blue.source_share_bps);
    assert!(blue.delta_bps <= -1500);
    assert_eq!(blue.severity, Some(Severity::Critical));
    assert!(white.delta_bps >= 1500);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.color == "W" && f.code == "mana_skew_over")
    );
}

#[test]
fn mana_base_balanced_deck_has_no_critical_skew_and_filters_rainbow_lands() {
    let balanced = parse_deck(
        "Balanced Azorius",
        "\
Commander
1 Yorion, Sky Nomad

Deck
1 Counterspell
1 Swords to Plowshares
1 Brainstorm
1 Path to Exile
1 Command Tower
1 Hallowed Fountain
1 Flooded Strand
1 Arcane Signet
8 Plains
8 Island
",
    );
    let report = audit_mana_base(&balanced);
    assert_eq!(report.color_identity, "WU");
    // Rainbow sources (Command Tower, Arcane Signet) must NOT credit off-identity colors B/R/G.
    for off in ["B", "R", "G"] {
        let row = report.balances.iter().find(|b| b.color == off).unwrap();
        assert_eq!(row.mana_sources, 0, "{off} should not get spurious sources");
    }
    assert!(
        report
            .findings
            .iter()
            .all(|f| f.severity != Severity::Critical)
    );
    let md = report.to_markdown();
    assert!(md.contains("## Mana-Base Balance Audit: Balanced Azorius"));
}

#[test]
fn mana_base_flags_high_colorless_utility_land_ratio() {
    let deck = parse_deck(
        "Colorless Land Heavy",
        "\
Commander
1 Yorion, Sky Nomad

Deck
1 Ancient Tomb
1 Reliquary Tower
1 Plains
1 Island
1 Counterspell
1 Swords to Plowshares
",
    );
    let report = audit_mana_base(&deck);
    assert_eq!(report.colorless_only_lands, 2);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.code == "high_colorless_lands")
    );
}

#[test]
fn fnv1a_digest_is_deterministic_and_sensitive_to_changes() {
    let h1 = fnv1a_64_bytes(b"commander-advisor");
    let h2 = fnv1a_64_bytes(b"commander-advisor");
    let h3 = fnv1a_64_bytes(b"commander-advisoR");
    assert_eq!(h1, h2);
    assert_ne!(h1, h3);

    let d1 = diff_decklists(&sample_v1_azorius(), &sample_v2_atraxa());
    let d2 = diff_decklists(&sample_v1_azorius(), &sample_v2_atraxa());
    let d3 = diff_decklists(&sample_v2_atraxa(), &sample_v1_azorius());
    assert_eq!(d1.digest, d2.digest);
    assert_ne!(d1.digest, d3.digest);

    let r1 = audit_commander_ratios(&sample_v1_azorius());
    let r2 = audit_commander_ratios(&sample_v1_azorius());
    assert_eq!(r1.digest, r2.digest);
}

#[test]
fn json_round_trip_preserves_diff_ratio_and_mana_reports() {
    let advisor = DeckUpgradeAdvisor::default_commander();
    let diff = advisor.diff_decklists(&sample_v1_azorius(), &sample_v2_atraxa());
    let diff_json = diff.to_json_pretty().expect("diff serializes");
    let diff_back: DeckDiff = serde_json::from_str(&diff_json).expect("diff deserializes");
    assert_eq!(diff, diff_back);

    let advice = advisor.advise(&sample_v1_azorius());
    let advice_json = advice.to_json_pretty().expect("advice serializes");
    let advice_back: DeckUpgradeReport =
        serde_json::from_str(&advice_json).expect("advice deserializes");
    assert_eq!(advice, advice_back);

    let ratio_json = advice
        .ratio_audit
        .to_json_pretty()
        .expect("ratio serializes");
    let ratio_back: RatioAuditReport =
        serde_json::from_str(&ratio_json).expect("ratio deserializes");
    assert_eq!(advice.ratio_audit, ratio_back);

    let mana_json = advice
        .mana_base_audit
        .to_json_pretty()
        .expect("mana serializes");
    let mana_back: ManaBaseAuditReport =
        serde_json::from_str(&mana_json).expect("mana deserializes");
    assert_eq!(advice.mana_base_audit, mana_back);
}

#[test]
fn showcase_helper_and_json_produce_valid_summary() {
    let summary = showcase_deck_upgrade_advisor();
    assert!(summary.catalog_size > 100);
    assert!(summary.commander_changed);
    assert!(summary.added_count > 0);
    assert!(summary.land_count_delta > 0);
    assert_eq!(summary.color_identity_added, vec!["B", "G"]);
    assert!(!summary.markdown_preview.is_empty());
    assert_ne!(summary.digest, 0);

    let json = showcase_deck_upgrade_advisor_json();
    let parsed: serde_json::Value = serde_json::from_str(&json).expect("showcase json valid");
    assert_eq!(parsed["commander_changed"], true);
}

#[test]
fn advisor_diff_raw_and_compare_and_advise_end_to_end() {
    let advisor = DeckUpgradeAdvisor::default_commander();
    let raw_old = "Commander\n1 Yorion, Sky Nomad\n\nDeck\n1 Sol Ring\n10 Plains\n5 Island\n";
    let raw_new = "Commander\n1 Atraxa, Praetors' Voice\n\nDeck\n1 Sol Ring\n1 Cultivate\n10 Plains\n5 Island\n4 Forest\n4 Swamp\n";

    let diff = advisor
        .diff_raw_decklists(raw_old, raw_new, Some(DecklistFormat::MtgaText))
        .expect("raw diff succeeds");
    assert!(diff.commander_changed);
    assert_eq!(diff.land_count_delta, 8);

    let err = advisor.diff_raw_decklists("", raw_new, None);
    assert!(err.is_err());

    let combined = advisor.compare_and_advise(&sample_v1_azorius(), &sample_v2_atraxa());
    assert!(combined.diff.commander_changed);
    assert_ne!(combined.digest, 0);
}

#[test]
fn all_user_facing_labels_markdown_and_reports_are_ascii_safe() {
    for &pillar in DeckPillar::ALL {
        assert!(
            pillar.label().is_ascii(),
            "non-ASCII pillar label: {:?}",
            pillar.label()
        );
        assert!(pillar.as_str().is_ascii());
    }
    for sev in [Severity::Suggestion, Severity::Warning, Severity::Critical] {
        assert!(sev.label().is_ascii());
        assert!(sev.as_str().is_ascii());
    }

    let advisor = DeckUpgradeAdvisor::default_commander();
    let combined = advisor.compare_and_advise(&sample_v1_azorius(), &sample_v2_atraxa());

    let diff_md = combined.diff.to_markdown();
    let ratio_md = combined.new_deck_advice.ratio_audit.to_markdown();
    let mana_md = combined.new_deck_advice.mana_base_audit.to_markdown();
    let combined_md = combined.new_deck_advice.to_markdown();
    assert!(diff_md.is_ascii(), "non-ASCII diff markdown:\n{diff_md}");
    assert!(ratio_md.is_ascii(), "non-ASCII ratio markdown:\n{ratio_md}");
    assert!(mana_md.is_ascii(), "non-ASCII mana markdown:\n{mana_md}");
    assert!(
        combined_md.is_ascii(),
        "non-ASCII combined markdown:\n{combined_md}"
    );

    for rec in &combined.new_deck_advice.ratio_audit.recommendations {
        assert!(rec.reason.is_ascii(), "non-ASCII rec reason: {:?}", rec);
    }
    for f in &combined.new_deck_advice.ratio_audit.findings {
        assert!(
            f.message.is_ascii(),
            "non-ASCII ratio finding message: {:?}",
            f
        );
    }
    for f in &combined.new_deck_advice.mana_base_audit.findings {
        assert!(
            f.message.is_ascii(),
            "non-ASCII mana finding message: {:?}",
            f
        );
    }
}

#[test]
fn deterministic_showcase_and_report_snapshot_regression() {
    let json_a = showcase_deck_upgrade_advisor_json();
    let json_b = showcase_deck_upgrade_advisor_json();
    assert_eq!(json_a, json_b, "showcase JSON must be byte-deterministic");
    assert!(json_a.is_ascii(), "showcase JSON must be ASCII-safe");

    let s1 = showcase_deck_upgrade_advisor();
    let s2 = showcase_deck_upgrade_advisor();
    assert_eq!(s1, s2);
    assert_eq!(s1.digest, s2.digest);
    assert_eq!(s1.old_deck_name, "Azorius Control v1");
    assert_eq!(s1.new_deck_name, "Atraxa Midrange v2");
    assert!(s1.commander_changed);
    assert_eq!(s1.color_identity_added, vec!["B", "G"]);
    assert!(s1.markdown_preview.is_ascii());

    let advisor = DeckUpgradeAdvisor::default_commander();
    let r1 = advisor.compare_and_advise(&sample_v1_azorius(), &sample_v2_atraxa());
    let r2 = advisor.compare_and_advise(&sample_v1_azorius(), &sample_v2_atraxa());
    let r1_json = serde_json::to_string_pretty(&r1).expect("report JSON 1");
    let r2_json = serde_json::to_string_pretty(&r2).expect("report JSON 2");
    assert_eq!(r1_json, r2_json);
    assert_eq!(r1.digest, r2.digest);
    // Rendered markdown outputs are always ASCII-safe even when canonical catalog
    // card names contain typographic punctuation (e.g. U+2019 apostrophes).
    assert!(r1.diff.to_markdown().is_ascii());
    assert!(r1.new_deck_advice.to_markdown().is_ascii());
}
