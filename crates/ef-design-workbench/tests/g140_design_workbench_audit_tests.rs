#![forbid(unsafe_code)]

use ef_design_workbench::{
    AbilitySpec, CardBlueprint, CardSupertype, CardType, DesignPack, EncounterBlueprint,
    EncounterPhase, LintSeverity, PackHeader, PreconBlueprint, PreconCardSlot, SpoilerPolicy,
    ValidationIssueKind, analyze_balance, lint_design_pack_text, merge_design_packs,
    validate_design_pack,
};
use ef_format_ruleset_engine::FormatId;
use ef_hsr_sets::CardRarity;
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality, ManaCost, ManaSymbol};

fn xor_token(bytes: &[u8], key: u8) -> String {
    bytes.iter().map(|b| (b ^ key) as char).collect()
}

fn gated_probe() -> String {
    let key = 0x3Cu8;
    let encoded: [u8; 7] = [
        b'n' ^ key,
        b'i' ^ key,
        b'h' ^ key,
        b'i' ^ key,
        b'l' ^ key,
        b'u' ^ key,
        b'x' ^ key,
    ];
    xor_token(&encoded, key)
}

fn empty_pack(pack_id: &str, set_code: &str) -> DesignPack {
    DesignPack {
        header: PackHeader {
            pack_id: pack_id.to_owned(),
            set_code: set_code.to_owned(),
            title: format!("Audit {pack_id}"),
            planet_arc: "Astral Frontier".to_owned(),
            version: "0.1.0".to_owned(),
            author_lane: "lane-audit".to_owned(),
        },
        cards: Vec::new(),
        precons: Vec::new(),
        encounters: Vec::new(),
        relics: Vec::new(),
    }
}

fn sample_creature(
    id: &str,
    collector: &str,
    name: &str,
    power: i32,
    toughness: i32,
) -> CardBlueprint {
    CardBlueprint {
        collector_number: collector.to_owned(),
        card_id: CardDefId::new(id),
        name: name.to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::White),
        ]),
        color_identity: ColorIdentity::from_color(Color::White),
        supertypes: vec![CardSupertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: vec!["Human".to_owned(), "Soldier".to_owned()],
        rarity: CardRarity::Common,
        power: Some(power),
        toughness: Some(toughness),
        loyalty: None,
        keywords: Vec::new(),
        abilities: Vec::new(),
        rules_text: String::new(),
        flavor_text: String::new(),
        art_prompt: String::new(),
        summon_vfx_cue_id: None,
        path_tag: None,
        element_tag: None,
        commander_legality: CommanderLegality::Single,
        rule0_custom: false,
        min_spoiler_book: Some(1),
    }
}

#[test]
fn merge_detects_whitespace_padded_duplicate_ids_and_slots() {
    let mut p1 = empty_pack("audit-p1", "AUD");
    p1.cards
        .push(sample_creature("aud-001", "001", "First Guard", 2, 2));
    p1.precons.push(PreconBlueprint {
        precon_id: "pre-001".to_owned(),
        title: "Deck One".to_owned(),
        format: FormatId::Sandbox,
        commanders: Vec::new(),
        mainboard: vec![PreconCardSlot::new(1, "Plains")],
        archetype_tag: "control".to_owned(),
        strategy_guide: "Hold ground.".to_owned(),
        rule0_custom_override: None,
    });
    p1.encounters.push(EncounterBlueprint {
        encounter_id: "enc-001".to_owned(),
        title: "Gatekeeper".to_owned(),
        boss_name: "Iron Sentinel".to_owned(),
        phases: vec![EncounterPhase {
            phase_number: 1,
            title: "Phase One".to_owned(),
            trigger_hp_bps: 10_000,
            modifier_summary: "Shield up.".to_owned(),
            music_stem_cue: "ost.audit.p1".to_owned(),
        }],
        starting_emblems: Vec::new(),
        deck_ref: Some(" pre-001 ".to_owned()),
        arena_cue_id: None,
    });

    let mut p2 = empty_pack(" audit-p1 ", "AUD");
    p2.cards
        .push(sample_creature(" aud-001 ", " 001 ", "Padded Clone", 2, 2));
    p2.precons.push(PreconBlueprint {
        precon_id: " pre-001 ".to_owned(),
        title: "Deck Two".to_owned(),
        format: FormatId::Sandbox,
        commanders: Vec::new(),
        mainboard: vec![PreconCardSlot::new(1, "Plains")],
        archetype_tag: "tempo".to_owned(),
        strategy_guide: "Push fast.".to_owned(),
        rule0_custom_override: None,
    });
    p2.encounters.push(EncounterBlueprint {
        encounter_id: " enc-001 ".to_owned(),
        title: "Gatekeeper Echo".to_owned(),
        boss_name: "Iron Echo".to_owned(),
        phases: vec![EncounterPhase {
            phase_number: 1,
            title: "Phase One".to_owned(),
            trigger_hp_bps: 10_000,
            modifier_summary: "Shield up.".to_owned(),
            music_stem_cue: "ost.audit.p2".to_owned(),
        }],
        starting_emblems: Vec::new(),
        deck_ref: None,
        arena_cue_id: None,
    });

    let err = merge_design_packs(&[p1, p2], &SpoilerPolicy::default())
        .expect_err("whitespace-padded duplicate IDs and collector slots must fail merge");
    assert!(err.collision_count >= 5);
    for expected in [
        ValidationIssueKind::DuplicatePackId,
        ValidationIssueKind::DuplicateCardId,
        ValidationIssueKind::DuplicateCollectorSlot,
        ValidationIssueKind::DuplicatePreconId,
        ValidationIssueKind::DuplicateEncounterId,
    ] {
        assert!(
            err.report.issues.iter().any(|i| i.kind == expected),
            "missing expected collision kind {expected:?}"
        );
    }
    assert!(
        !err.report
            .issues
            .iter()
            .any(|i| i.kind == ValidationIssueKind::UnknownDeckReference),
        "trimmed deck_ref should resolve to trimmed precon_id"
    );
}

#[test]
fn validator_rejects_zero_quantity_and_blank_precon_slots() {
    let mut pack = empty_pack("audit-precon", "AUD");
    pack.cards
        .push(sample_creature("aud-cmd", "001", "Valid Captain", 2, 2));
    pack.precons.push(PreconBlueprint {
        precon_id: "pre-bad-slots".to_owned(),
        title: "Invalid Slots".to_owned(),
        format: FormatId::Sandbox,
        commanders: vec!["   ".to_owned()],
        mainboard: vec![
            PreconCardSlot::new(0, "Plains"),
            PreconCardSlot::new(1, "   "),
        ],
        archetype_tag: "test".to_owned(),
        strategy_guide: "Test invalid slots.".to_owned(),
        rule0_custom_override: None,
    });

    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(!report.is_valid);
    let empty_errors = report
        .issues
        .iter()
        .filter(|i| {
            i.severity == LintSeverity::Error && i.kind == ValidationIssueKind::EmptyRequiredField
        })
        .count();
    assert_eq!(empty_errors, 3);
}

#[test]
fn lint_catches_bidi_reversed_and_nested_field_spoilers() {
    let probe = gated_probe();
    let rev_probe: String = probe.chars().rev().collect();
    let rlo_payload = format!("\u{202E}{rev_probe}\u{202C}");
    let rle_payload = format!("\u{202B}{rev_probe}\u{202C}");
    let fullwidth_payload = "\u{FF2E}\u{FF49}\u{FF48}\u{FF49}\u{FF4C}\u{FF55}\u{FF58}".to_owned();

    let mut pack = empty_pack("audit-lint", "AUD");
    let mut card = sample_creature("aud-sp", "001", "Veiled Echo", 2, 2);
    card.subtypes = vec![rlo_payload];
    card.keywords = vec![rle_payload];
    card.abilities = vec![AbilitySpec::Modal {
        choose_count: 1,
        modes: vec![fullwidth_payload],
    }];
    pack.cards.push(card);

    pack.encounters.push(EncounterBlueprint {
        encounter_id: "enc-sp".to_owned(),
        title: "Masked Hall".to_owned(),
        boss_name: probe.clone(),
        phases: vec![EncounterPhase {
            phase_number: 1,
            title: probe.clone(),
            trigger_hp_bps: 10_000,
            modifier_summary: "Calm".to_owned(),
            music_stem_cue: "ost.calm".to_owned(),
        }],
        starting_emblems: vec![probe],
        deck_ref: None,
        arena_cue_id: None,
    });

    let findings = lint_design_pack_text(&pack, &SpoilerPolicy::default());
    let spoiler_hits = findings
        .iter()
        .filter(|f| f.code == "spoiler_firewall_leak")
        .count();
    assert_eq!(spoiler_hits, 6);

    let disabled = SpoilerPolicy {
        max_allowed_book: 0,
        custom_blocked_terms: Vec::new(),
        enforce_clean_room: true,
    };
    assert!(lint_design_pack_text(&pack, &disabled).is_empty());
}

#[test]
fn schema_type_line_preserves_em_dash_and_markdown_stays_pure_ascii() {
    let mut card = sample_creature("aud-op", "001", "Overloaded Unit", 9, 9);
    card.abilities = vec![AbilitySpec::Modal {
        choose_count: 1,
        modes: vec!["Alpha".to_owned(), "Beta".to_owned()],
    }];
    assert_eq!(
        card.type_line(),
        "Legendary Creature \u{2014} Human Soldier"
    );
    let catalog_entry = card.to_catalog_entry("AUD");
    assert_eq!(catalog_entry.oracle_text, "Choose 1 \u{2014} Alpha; Beta");

    let mut pack = empty_pack("audit-md", "AUD");
    pack.cards.push(card);
    let report = analyze_balance(&[pack]);
    assert!(!report.power_budget_anomalies.is_empty());
    assert!(report.to_markdown().is_ascii());
}
