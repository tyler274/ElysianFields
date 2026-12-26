//! Comprehensive tests for `ef-design-workbench`.

use std::collections::BTreeSet;

use ef_design_workbench::{
    AbilitySpec, CardBlueprint, CardSupertype, CardType, DesignPack, EncounterBlueprint,
    EncounterPhase, LintSeverity, PackHeader, PreconBlueprint, PreconCardSlot, RelicBlueprint,
    RelicKind, SpellEffectTiming, SpoilerPolicy, ValidationIssueKind, analyze_balance,
    lint_design_pack_text, merge_design_packs, showcase_design_workbench,
    showcase_design_workbench_json, validate_design_pack,
};
use ef_format_ruleset_engine::{FormatId, LobbyRulesetOverride};
use ef_hsr_sets::{CardRarity, ElementalType, PathIdentity};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality, ManaCost, ManaSymbol};

fn cid(colors: &[Color]) -> ColorIdentity {
    colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    })
}

fn empty_pack(pack_id: &str, set_code: &str, lane: &str) -> DesignPack {
    DesignPack {
        header: PackHeader {
            pack_id: pack_id.to_owned(),
            set_code: set_code.to_owned(),
            title: format!("Pack {pack_id}"),
            planet_arc: "Astral Frontier".to_owned(),
            version: "0.1.0".to_owned(),
            author_lane: lane.to_owned(),
        },
        cards: Vec::new(),
        precons: Vec::new(),
        encounters: Vec::new(),
        relics: Vec::new(),
    }
}

fn creature_card(
    id: &str,
    collector: &str,
    name: &str,
    cost: Vec<ManaSymbol>,
    colors: &[Color],
    rarity: CardRarity,
    stats: (i32, i32),
) -> CardBlueprint {
    let (power, toughness) = stats;
    CardBlueprint {
        collector_number: collector.to_owned(),
        card_id: CardDefId::new(id),
        name: name.to_owned(),
        mana_cost: ManaCost::new(cost),
        color_identity: cid(colors),
        supertypes: Vec::new(),
        card_types: vec![CardType::Creature],
        subtypes: vec!["Soldier".to_owned()],
        rarity,
        power: Some(power),
        toughness: Some(toughness),
        loyalty: None,
        keywords: Vec::new(),
        abilities: Vec::new(),
        rules_text: String::new(),
        flavor_text: "A quiet line of steel beneath starlight.".to_owned(),
        art_prompt: "armored sentinel holding glowing lance".to_owned(),
        summon_vfx_cue_id: Some(format!("vfx.test.{id}")),
        path_tag: Some(PathIdentity::Preservation),
        element_tag: Some(ElementalType::Physical),
        commander_legality: CommanderLegality::NotEligible,
        rule0_custom: false,
        min_spoiler_book: Some(1),
    }
}

fn commander_card(
    id: &str,
    collector: &str,
    name: &str,
    cost: Vec<ManaSymbol>,
    colors: &[Color],
    legality: CommanderLegality,
) -> CardBlueprint {
    let mut card = creature_card(
        id,
        collector,
        name,
        cost,
        colors,
        CardRarity::Mythic,
        (3, 4),
    );
    card.supertypes.push(CardSupertype::Legendary);
    card.commander_legality = legality;
    card
}

#[test]
fn pack_json_roundtrip_all_ability_variants() {
    let mut pack = empty_pack("lane-json", "AST", "lane-01");
    let mut card = commander_card(
        "ast-001",
        "001",
        "Starlight Navigator",
        vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::Blue),
        ],
        &[Color::White, Color::Blue],
        CommanderLegality::Single,
    );
    card.abilities = vec![
        AbilitySpec::Etb {
            summary: "scry 2.".to_owned(),
            effect_tags: vec!["scry".to_owned()],
        },
        AbilitySpec::Triggered {
            trigger: "Whenever you draw".to_owned(),
            summary: "gain 1 life.".to_owned(),
            effect_tags: vec!["lifegain".to_owned()],
        },
        AbilitySpec::Activated {
            cost: "{2}, {T}".to_owned(),
            summary: "draw a card.".to_owned(),
            effect_tags: vec!["draw".to_owned()],
        },
        AbilitySpec::Static {
            summary: "Creatures you control have vigilance.".to_owned(),
            layer_hint: Some(6),
        },
        AbilitySpec::Modal {
            choose_count: 1,
            modes: vec!["Draw a card.".to_owned(), "Create a 1/1 token.".to_owned()],
        },
        AbilitySpec::SpellEffect {
            timing: SpellEffectTiming::Instant,
            summary: "Counter target spell.".to_owned(),
            effect_tags: vec!["counter".to_owned()],
        },
    ];
    pack.cards.push(card);
    pack.encounters.push(EncounterBlueprint {
        encounter_id: "enc-001".to_owned(),
        title: "Orbital Gatekeeper".to_owned(),
        boss_name: "Sentinel Prime".to_owned(),
        phases: vec![EncounterPhase {
            phase_number: 1,
            title: "Barrier Online".to_owned(),
            trigger_hp_bps: 10_000,
            modifier_summary: "Starts with 2 shield counters.".to_owned(),
            music_stem_cue: "ost.ast.gatekeeper.p1".to_owned(),
        }],
        starting_emblems: vec!["Low Orbit".to_owned()],
        deck_ref: None,
        arena_cue_id: Some("stage.ast.orbital_ring".to_owned()),
    });
    pack.relics.push(RelicBlueprint {
        relic_id: "rel-001".to_owned(),
        title: "Starlight Astrolabe".to_owned(),
        kind: RelicKind::Curio,
        rarity: CardRarity::Rare,
        path_tag: Some(PathIdentity::Erudition),
        effect_summary: "First spell each turn costs {1} less.".to_owned(),
        hook_id: "hook.curio.astrolabe".to_owned(),
        flavor_text: "Points toward unmapped skies.".to_owned(),
    });

    let json = pack.to_json_pretty().expect("serialize");
    let decoded = DesignPack::from_json(&json).expect("deserialize");
    assert_eq!(pack, decoded);
}

#[test]
fn single_valid_planetary_pack_passes() {
    let mut pack = empty_pack("planet-jrl-a", "JRL", "lane-a");
    pack.cards.push(creature_card(
        "jrl-001",
        "001",
        "Frostwall Lancer",
        vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::White)],
        &[Color::White],
        CardRarity::Common,
        (2, 2),
    ));
    pack.cards.push(creature_card(
        "jrl-002",
        "002",
        "Ember Runner",
        vec![ManaSymbol::Colored(Color::Red)],
        &[Color::Red],
        CardRarity::Uncommon,
        (2, 1),
    ));

    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(report.is_valid, "unexpected issues: {:?}", report.issues);
    assert_eq!(report.balance.total_cards, 2);
}

#[test]
fn merge_three_parallel_packs_succeeds_without_collisions() {
    let mut p1 = empty_pack("lane-1", "PNC", "lane-1-white");
    p1.cards.push(commander_card(
        "pnc-001",
        "001",
        "Dreamstage Conductor",
        vec![ManaSymbol::Generic(2), ManaSymbol::Colored(Color::White)],
        &[Color::White],
        CommanderLegality::Single,
    ));

    let mut p2 = empty_pack("lane-2", "PNC", "lane-2-blue");
    p2.cards.push(creature_card(
        "pnc-002",
        "002",
        "Prism Diver",
        vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::Blue)],
        &[Color::Blue],
        CardRarity::Common,
        (1, 3),
    ));

    let mut p3 = empty_pack("lane-3", "PNC", "lane-3-boss");
    p3.cards.push(creature_card(
        "pnc-003",
        "003",
        "Velvet Watchman",
        vec![ManaSymbol::Generic(2), ManaSymbol::Colored(Color::Black)],
        &[Color::Black],
        CardRarity::Rare,
        (3, 2),
    ));
    p3.relics.push(RelicBlueprint {
        relic_id: "rel-pnc-001".to_owned(),
        title: "Golden Ticket".to_owned(),
        kind: RelicKind::WeightedCurio,
        rarity: CardRarity::Mythic,
        path_tag: Some(PathIdentity::Elation),
        effect_summary: "Double coin rewards; enemies gain +1 attack.".to_owned(),
        hook_id: "hook.curio.ticket".to_owned(),
        flavor_text: "Admission is never free.".to_owned(),
    });

    let merged = merge_design_packs(&[p3, p1, p2], &SpoilerPolicy::default())
        .expect("three disjoint parallel packs should merge cleanly");
    assert_eq!(merged.pack_ids, vec!["lane-1", "lane-2", "lane-3"]);
    assert_eq!(merged.cards.len(), 3);
    assert_eq!(merged.relics.len(), 1);
    assert!(merged.report.is_valid);
}

#[test]
fn merge_three_parallel_packs_detects_duplicate_card_id() {
    let mut p1 = empty_pack("lane-1", "AMP", "lane-1");
    p1.cards.push(creature_card(
        "amp-shared",
        "001",
        "Titan A",
        vec![ManaSymbol::Generic(2), ManaSymbol::Colored(Color::White)],
        &[Color::White],
        CardRarity::Common,
        (2, 2),
    ));

    let mut p2 = empty_pack("lane-2", "AMP", "lane-2");
    p2.cards.push(creature_card(
        "amp-unique",
        "002",
        "Titan B",
        vec![ManaSymbol::Generic(2), ManaSymbol::Colored(Color::Blue)],
        &[Color::Blue],
        CardRarity::Common,
        (2, 2),
    ));

    let mut p3 = empty_pack("lane-3", "AMP", "lane-3");
    p3.cards.push(creature_card(
        "amp-shared",
        "003",
        "Titan C",
        vec![ManaSymbol::Generic(2), ManaSymbol::Colored(Color::Green)],
        &[Color::Green],
        CardRarity::Common,
        (2, 2),
    ));

    let err = merge_design_packs(&[p1, p2, p3], &SpoilerPolicy::default())
        .expect_err("duplicate card_id must fail merge");
    assert_eq!(err.collision_count, 1);
    assert!(
        err.report
            .issues
            .iter()
            .any(|i| i.kind == ValidationIssueKind::DuplicateCardId)
    );
}

#[test]
fn merge_three_parallel_packs_detects_collector_slot_collision() {
    let mut p1 = empty_pack("lane-1", "XLU", "lane-1");
    p1.cards.push(creature_card(
        "xlu-a",
        "010",
        "Cloud Knight",
        vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::White)],
        &[Color::White],
        CardRarity::Common,
        (2, 2),
    ));

    let mut p2 = empty_pack("lane-2", "XLU", "lane-2");
    p2.cards.push(creature_card(
        "xlu-b",
        "011",
        "Jade Scholar",
        vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::Blue)],
        &[Color::Blue],
        CardRarity::Common,
        (1, 3),
    ));

    let mut p3 = empty_pack("lane-3", "XLU", "lane-3");
    p3.cards.push(creature_card(
        "xlu-c",
        "010",
        "Lantern Guard",
        vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::Red)],
        &[Color::Red],
        CardRarity::Common,
        (2, 1),
    ));

    let err = merge_design_packs(&[p1, p2, p3], &SpoilerPolicy::default())
        .expect_err("duplicate set_code + collector_number must fail merge");
    assert_eq!(err.collision_count, 1);
    assert!(
        err.report
            .issues
            .iter()
            .any(|i| i.kind == ValidationIssueKind::DuplicateCollectorSlot)
    );
}

#[test]
fn merge_detects_duplicate_pack_precon_encounter_and_relic_ids() {
    let mut p1 = empty_pack("dup-pack", "HSS", "lane-1");
    p1.precons.push(PreconBlueprint {
        precon_id: "dup-precon".to_owned(),
        title: "Deck One".to_owned(),
        format: FormatId::Sandbox,
        commanders: Vec::new(),
        mainboard: vec![PreconCardSlot::new(1, "Plains")],
        archetype_tag: "test".to_owned(),
        strategy_guide: "Test".to_owned(),
        rule0_custom_override: None,
    });
    p1.encounters.push(EncounterBlueprint {
        encounter_id: "dup-enc".to_owned(),
        title: "Boss One".to_owned(),
        boss_name: "Boss".to_owned(),
        phases: vec![EncounterPhase {
            phase_number: 1,
            title: "P1".to_owned(),
            trigger_hp_bps: 10_000,
            modifier_summary: "None".to_owned(),
            music_stem_cue: "ost.p1".to_owned(),
        }],
        starting_emblems: Vec::new(),
        deck_ref: None,
        arena_cue_id: None,
    });
    p1.relics.push(RelicBlueprint {
        relic_id: "dup-rel".to_owned(),
        title: "Relic One".to_owned(),
        kind: RelicKind::Curio,
        rarity: CardRarity::Common,
        path_tag: None,
        effect_summary: "Gain 1 life.".to_owned(),
        hook_id: "hook.1".to_owned(),
        flavor_text: String::new(),
    });

    let p2 = p1.clone();
    let err = merge_design_packs(&[p1, p2], &SpoilerPolicy::default())
        .expect_err("all four duplicate IDs must fail merge");
    let kinds: BTreeSet<ValidationIssueKind> = err.report.issues.iter().map(|i| i.kind).collect();
    assert!(kinds.contains(&ValidationIssueKind::DuplicatePackId));
    assert!(kinds.contains(&ValidationIssueKind::DuplicatePreconId));
    assert!(kinds.contains(&ValidationIssueKind::DuplicateEncounterId));
    assert!(kinds.contains(&ValidationIssueKind::DuplicateRelicId));
}

#[test]
fn valid_100_card_commander_precon_passes_format_engine() {
    let mut pack = empty_pack("cmd-valid", "JRL", "lane-cmd");
    pack.cards.push(commander_card(
        "jrl-cmd",
        "001",
        "Gepard, Bastion Shield",
        vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::Blue),
        ],
        &[Color::White, Color::Blue],
        CommanderLegality::Single,
    ));
    pack.cards.push(creature_card(
        "jrl-ally",
        "002",
        "Silvermane Sentry",
        vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::White)],
        &[Color::White],
        CardRarity::Common,
        (2, 2),
    ));
    pack.precons.push(PreconBlueprint {
        precon_id: "precon-gepard".to_owned(),
        title: "Silvermane Wall".to_owned(),
        format: FormatId::Commander,
        commanders: vec!["Gepard, Bastion Shield".to_owned()],
        mainboard: vec![
            PreconCardSlot::with_printing(1, "Silvermane Sentry", "JRL", "002"),
            PreconCardSlot::new(1, "Sol Ring"),
            PreconCardSlot::new(49, "Plains"),
            PreconCardSlot::new(48, "Island"),
        ],
        archetype_tag: "control".to_owned(),
        strategy_guide: "Defend early and outvalue late.".to_owned(),
        rule0_custom_override: None,
    });

    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(report.is_valid, "issues: {:?}", report.issues);
    assert_eq!(report.precon_reports.len(), 1);
    assert!(report.precon_reports[0].is_legal);
    assert_eq!(report.precon_reports[0].total_cards, 100);
    assert!(!report.precon_reports[0].rule0_applied);
}

#[test]
fn precon_wrong_size_fails_commander_legality() {
    let mut pack = empty_pack("cmd-99", "JRL", "lane-cmd");
    pack.cards.push(commander_card(
        "jrl-cmd99",
        "001",
        "Serval, Pulse Architect",
        vec![ManaSymbol::Generic(2), ManaSymbol::Colored(Color::Blue)],
        &[Color::Blue],
        CommanderLegality::Single,
    ));
    pack.precons.push(PreconBlueprint {
        precon_id: "precon-99".to_owned(),
        title: "Short Deck".to_owned(),
        format: FormatId::Commander,
        commanders: vec!["Serval, Pulse Architect".to_owned()],
        mainboard: vec![PreconCardSlot::new(98, "Island")],
        archetype_tag: "tempo".to_owned(),
        strategy_guide: "Missing one land.".to_owned(),
        rule0_custom_override: None,
    });

    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(!report.is_valid);
    assert!(!report.precon_reports[0].is_legal);
    assert_eq!(report.precon_reports[0].total_cards, 99);
}

#[test]
fn precon_zero_and_three_commanders_fail_validation() {
    let mut pack = empty_pack("cmd-count", "JRL", "lane-cmd");
    for (idx, name) in ["Cmd One", "Cmd Two", "Cmd Three"].iter().enumerate() {
        pack.cards.push(commander_card(
            &format!("jrl-c{idx}"),
            &format!("00{}", idx + 1),
            name,
            vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::White)],
            &[Color::White],
            CommanderLegality::Partner,
        ));
    }
    pack.precons.push(PreconBlueprint {
        precon_id: "precon-zero".to_owned(),
        title: "Zero Cmd".to_owned(),
        format: FormatId::Commander,
        commanders: Vec::new(),
        mainboard: vec![PreconCardSlot::new(100, "Plains")],
        archetype_tag: "invalid".to_owned(),
        strategy_guide: "None".to_owned(),
        rule0_custom_override: None,
    });
    pack.precons.push(PreconBlueprint {
        precon_id: "precon-three".to_owned(),
        title: "Three Cmd".to_owned(),
        format: FormatId::Commander,
        commanders: vec![
            "Cmd One".to_owned(),
            "Cmd Two".to_owned(),
            "Cmd Three".to_owned(),
        ],
        mainboard: vec![PreconCardSlot::new(97, "Plains")],
        archetype_tag: "invalid".to_owned(),
        strategy_guide: "Too many".to_owned(),
        rule0_custom_override: None,
    });

    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(!report.is_valid);
    let size_errors = report
        .issues
        .iter()
        .filter(|i| i.kind == ValidationIssueKind::PreconSizeInvalid)
        .count();
    assert_eq!(size_errors, 2);
}

#[test]
fn precon_color_identity_violation_caught() {
    let mut pack = empty_pack("cmd-color", "JRL", "lane-cmd");
    pack.cards.push(commander_card(
        "jrl-wu",
        "001",
        "Bronya, Supreme Envoy",
        vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::Blue),
        ],
        &[Color::White, Color::Blue],
        CommanderLegality::Single,
    ));
    pack.cards.push(creature_card(
        "jrl-red",
        "002",
        "Off-Color Pyro",
        vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::Red)],
        &[Color::Red],
        CardRarity::Common,
        (2, 1),
    ));
    pack.precons.push(PreconBlueprint {
        precon_id: "precon-offcolor".to_owned(),
        title: "Off Color".to_owned(),
        format: FormatId::Commander,
        commanders: vec!["Bronya, Supreme Envoy".to_owned()],
        mainboard: vec![
            PreconCardSlot::new(1, "Off-Color Pyro"),
            PreconCardSlot::new(49, "Plains"),
            PreconCardSlot::new(49, "Island"),
        ],
        archetype_tag: "control".to_owned(),
        strategy_guide: "Contains red card illegally.".to_owned(),
        rule0_custom_override: None,
    });

    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(!report.is_valid);
    assert!(!report.precon_reports[0].is_legal);
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.message.contains("ColorIdentityViolation"))
    );
}

#[test]
fn precon_duplicate_singleton_violation_caught() {
    let mut pack = empty_pack("cmd-dup", "JRL", "lane-cmd");
    pack.cards.push(commander_card(
        "jrl-mono-w",
        "001",
        "Lynx, Field Explorer",
        vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::White)],
        &[Color::White],
        CommanderLegality::Single,
    ));
    pack.precons.push(PreconBlueprint {
        precon_id: "precon-dup".to_owned(),
        title: "Double Sol Ring".to_owned(),
        format: FormatId::Commander,
        commanders: vec!["Lynx, Field Explorer".to_owned()],
        mainboard: vec![
            PreconCardSlot::new(2, "Sol Ring"),
            PreconCardSlot::new(97, "Plains"),
        ],
        archetype_tag: "ramp".to_owned(),
        strategy_guide: "Illegal 2 copies of Sol Ring.".to_owned(),
        rule0_custom_override: None,
    });

    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(!report.is_valid);
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.message.contains("CopyLimitExceeded"))
    );
}

#[test]
fn precon_banned_card_fails_unless_rule0_override() {
    let mut pack = empty_pack("cmd-ban", "JRL", "lane-cmd");
    pack.cards.push(commander_card(
        "jrl-cmd-ban",
        "001",
        "Pela, Record Officer",
        vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::Blue)],
        &[Color::Blue],
        CommanderLegality::Single,
    ));
    pack.precons.push(PreconBlueprint {
        precon_id: "precon-banned".to_owned(),
        title: "Forbidden Vault".to_owned(),
        format: FormatId::Commander,
        commanders: vec!["Pela, Record Officer".to_owned()],
        mainboard: vec![
            PreconCardSlot::new(1, "Black Lotus"),
            PreconCardSlot::new(98, "Island"),
        ],
        archetype_tag: "combo".to_owned(),
        strategy_guide: "Contains banned staple.".to_owned(),
        rule0_custom_override: None,
    });

    let strict_report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(!strict_report.is_valid);
    assert!(
        strict_report
            .issues
            .iter()
            .any(|i| i.message.contains("Banned"))
    );

    let mut unbanned = BTreeSet::new();
    unbanned.insert("Black Lotus".to_owned());
    pack.precons[0].rule0_custom_override = Some(LobbyRulesetOverride {
        unbanned_cards: unbanned,
        ..LobbyRulesetOverride::default()
    });

    let rule0_report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(rule0_report.is_valid, "issues: {:?}", rule0_report.issues);
    assert!(rule0_report.precon_reports[0].rule0_applied);
}

#[test]
fn precon_rule0_custom_card_flag_exempts_from_default_banlist() {
    let mut pack = empty_pack("cmd-r0-card", "JRL", "lane-cmd");
    pack.cards.push(commander_card(
        "jrl-r0-cmd",
        "001",
        "Clara, Iron Guardian",
        vec![ManaSymbol::Generic(2), ManaSymbol::Colored(Color::White)],
        &[Color::White],
        CommanderLegality::Single,
    ));
    let mut custom_lotus = CardBlueprint {
        collector_number: "002".to_owned(),
        card_id: CardDefId::new("jrl-r0-lotus"),
        name: "Black Lotus".to_owned(),
        mana_cost: ManaCost::default(),
        color_identity: ColorIdentity::EMPTY,
        supertypes: Vec::new(),
        card_types: vec![CardType::Artifact],
        subtypes: Vec::new(),
        rarity: CardRarity::Mythic,
        power: None,
        toughness: None,
        loyalty: None,
        keywords: Vec::new(),
        abilities: Vec::new(),
        rules_text: "Rule-0 custom prototype artifact.".to_owned(),
        flavor_text: String::new(),
        art_prompt: String::new(),
        summon_vfx_cue_id: None,
        path_tag: None,
        element_tag: None,
        commander_legality: CommanderLegality::NotEligible,
        rule0_custom: true,
        min_spoiler_book: None,
    };
    pack.cards.push(custom_lotus.clone());
    pack.precons.push(PreconBlueprint {
        precon_id: "precon-r0".to_owned(),
        title: "Rule Zero Prototype".to_owned(),
        format: FormatId::Commander,
        commanders: vec!["Clara, Iron Guardian".to_owned()],
        mainboard: vec![
            PreconCardSlot::new(1, "Black Lotus"),
            PreconCardSlot::new(98, "Plains"),
        ],
        archetype_tag: "prototype".to_owned(),
        strategy_guide: "Custom Rule-0 test.".to_owned(),
        rule0_custom_override: None,
    });

    let ok_report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(ok_report.is_valid, "issues: {:?}", ok_report.issues);
    assert!(ok_report.precon_reports[0].rule0_applied);

    custom_lotus.rule0_custom = false;
    pack.cards[1] = custom_lotus;
    let fail_report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(!fail_report.is_valid);
}

#[test]
fn precon_partner_pair_100_cards_passes() {
    let mut pack = empty_pack("cmd-partner", "PNC", "lane-partner");
    pack.cards.push(commander_card(
        "pnc-p1",
        "001",
        "Topaz, Field Auditor",
        vec![ManaSymbol::Generic(2), ManaSymbol::Colored(Color::Red)],
        &[Color::Red],
        CommanderLegality::Partner,
    ));
    pack.cards.push(commander_card(
        "pnc-p2",
        "002",
        "Numby, Star Seeker",
        vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::White)],
        &[Color::White],
        CommanderLegality::Partner,
    ));
    pack.precons.push(PreconBlueprint {
        precon_id: "precon-partners".to_owned(),
        title: "IPC Dividends".to_owned(),
        format: FormatId::HsrPlanarCommander,
        commanders: vec![
            "Topaz, Field Auditor".to_owned(),
            "Numby, Star Seeker".to_owned(),
        ],
        mainboard: vec![
            PreconCardSlot::new(49, "Mountain"),
            PreconCardSlot::new(49, "Plains"),
        ],
        archetype_tag: "tokens".to_owned(),
        strategy_guide: "Generate treasures and swarm.".to_owned(),
        rule0_custom_override: None,
    });

    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(report.is_valid, "issues: {:?}", report.issues);
    assert_eq!(report.precon_reports[0].commander_count, 2);
    assert_eq!(report.precon_reports[0].total_cards, 100);
}

#[test]
fn precon_mtga_and_moxfield_exports() {
    let precon = PreconBlueprint {
        precon_id: "exp-1".to_owned(),
        title: "Export Check".to_owned(),
        format: FormatId::Commander,
        commanders: vec!["Captain Star".to_owned()],
        mainboard: vec![
            PreconCardSlot::with_printing(1, "Frost Shield", "JRL", "012"),
            PreconCardSlot::new(98, "Plains"),
        ],
        archetype_tag: "control".to_owned(),
        strategy_guide: "Guide".to_owned(),
        rule0_custom_override: None,
    };

    let mtga = precon.export_mtga();
    assert!(mtga.contains("Commander\n1 Captain Star"));
    assert!(mtga.contains("1 Frost Shield (JRL) 012"));
    assert!(mtga.contains("98 Plains"));

    let moxfield = precon.export_moxfield();
    assert!(moxfield.starts_with("COMMANDER:\n1 Captain Star"));
    assert!(moxfield.contains("1 Frost Shield (JRL) 012"));
}

#[test]
fn card_schema_catches_color_identity_mismatch() {
    let mut pack = empty_pack("bad-cid", "JRL", "lane-a");
    pack.cards.push(creature_card(
        "jrl-bad-cid",
        "001",
        "Mistagged Mystic",
        vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::Blue)],
        &[Color::White],
        CardRarity::Common,
        (2, 2),
    ));

    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(!report.is_valid);
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.kind == ValidationIssueKind::ColorIdentityMismatch)
    );
}

#[test]
fn card_schema_catches_missing_creature_and_planeswalker_stats() {
    let mut pack = empty_pack("bad-stats", "JRL", "lane-a");
    let mut c = creature_card(
        "jrl-nopt",
        "001",
        "Statless Knight",
        vec![ManaSymbol::Generic(2)],
        &[],
        CardRarity::Common,
        (2, 2),
    );
    c.power = None;
    pack.cards.push(c);

    pack.cards.push(CardBlueprint {
        collector_number: "002".to_owned(),
        card_id: CardDefId::new("jrl-noloy"),
        name: "Loyaltyless Walker".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(3),
            ManaSymbol::Colored(Color::Blue),
        ]),
        color_identity: cid(&[Color::Blue]),
        supertypes: vec![CardSupertype::Legendary],
        card_types: vec![CardType::Planeswalker],
        subtypes: vec!["Sage".to_owned()],
        rarity: CardRarity::Mythic,
        power: None,
        toughness: None,
        loyalty: None,
        keywords: Vec::new(),
        abilities: Vec::new(),
        rules_text: String::new(),
        flavor_text: String::new(),
        art_prompt: String::new(),
        summon_vfx_cue_id: None,
        path_tag: None,
        element_tag: None,
        commander_legality: CommanderLegality::NotEligible,
        rule0_custom: false,
        min_spoiler_book: None,
    });

    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(!report.is_valid);
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.kind == ValidationIssueKind::MissingCreatureStats)
    );
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.kind == ValidationIssueKind::MissingPlaneswalkerLoyalty)
    );
}

#[test]
fn non_creature_with_stats_emits_warning() {
    let mut pack = empty_pack("warn-stats", "JRL", "lane-a");
    pack.cards.push(CardBlueprint {
        collector_number: "001".to_owned(),
        card_id: CardDefId::new("jrl-art-pt"),
        name: "Confused Chalice".to_owned(),
        mana_cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
        color_identity: ColorIdentity::EMPTY,
        supertypes: Vec::new(),
        card_types: vec![CardType::Artifact],
        subtypes: Vec::new(),
        rarity: CardRarity::Common,
        power: Some(1),
        toughness: Some(1),
        loyalty: None,
        keywords: Vec::new(),
        abilities: Vec::new(),
        rules_text: String::new(),
        flavor_text: String::new(),
        art_prompt: String::new(),
        summon_vfx_cue_id: None,
        path_tag: None,
        element_tag: None,
        commander_legality: CommanderLegality::NotEligible,
        rule0_custom: false,
        min_spoiler_book: None,
    });

    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(report.is_valid);
    assert!(report.issues.iter().any(|i| {
        i.kind == ValidationIssueKind::UnexpectedCreatureStats
            && i.severity == LintSeverity::Warning
    }));
}

#[test]
fn invalid_set_code_and_empty_fields_rejected() {
    let mut pack = empty_pack("", "bad", "lane-a");
    pack.cards.push(CardBlueprint {
        collector_number: String::new(),
        card_id: CardDefId::new(""),
        name: String::new(),
        mana_cost: ManaCost::default(),
        color_identity: ColorIdentity::EMPTY,
        supertypes: Vec::new(),
        card_types: Vec::new(),
        subtypes: Vec::new(),
        rarity: CardRarity::Common,
        power: None,
        toughness: None,
        loyalty: None,
        keywords: Vec::new(),
        abilities: Vec::new(),
        rules_text: String::new(),
        flavor_text: String::new(),
        art_prompt: String::new(),
        summon_vfx_cue_id: None,
        path_tag: None,
        element_tag: None,
        commander_legality: CommanderLegality::NotEligible,
        rule0_custom: false,
        min_spoiler_book: None,
    });

    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(!report.is_valid);
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.kind == ValidationIssueKind::InvalidSetCode)
    );
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.kind == ValidationIssueKind::EmptyRequiredField)
    );
}

#[test]
fn power_budget_catches_overpowered_and_pushed_creatures() {
    let mut pack = empty_pack("power-chk", "JRL", "lane-bal");
    // MV 1 Common allows max 5; 6/6 -> load 12 > 5 + 2 -> Error.
    pack.cards.push(creature_card(
        "jrl-op",
        "001",
        "Broken Behemoth",
        vec![ManaSymbol::Colored(Color::Green)],
        &[Color::Green],
        CardRarity::Common,
        (6, 6),
    ));
    // MV 2 Common allows max 7; 4/3 + Flying(1) -> load 8 -> Warning.
    let mut pushed = creature_card(
        "jrl-push",
        "002",
        "Pushed Drake",
        vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::Blue)],
        &[Color::Blue],
        CardRarity::Common,
        (4, 3),
    );
    pushed.keywords.push("Flying".to_owned());
    pack.cards.push(pushed);
    // MV 2 Common 2/2 -> load 4 <= 7 -> OK.
    pack.cards.push(creature_card(
        "jrl-ok",
        "003",
        "Honest Bear",
        vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::Green)],
        &[Color::Green],
        CardRarity::Common,
        (2, 2),
    ));

    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(!report.is_valid);
    assert_eq!(report.balance.power_budget_anomalies.len(), 2);
    assert!(
        report
            .balance
            .power_budget_anomalies
            .iter()
            .any(|a| { a.card_id == "jrl-op" && a.severity == LintSeverity::Error })
    );
    assert!(
        report
            .balance
            .power_budget_anomalies
            .iter()
            .any(|a| { a.card_id == "jrl-push" && a.severity == LintSeverity::Warning })
    );
}

#[test]
fn power_budget_rejects_negative_power_or_zero_toughness() {
    let mut pack = empty_pack("bad-pt", "JRL", "lane-bal");
    pack.cards.push(creature_card(
        "jrl-zero-t",
        "001",
        "Fragile Illusion",
        vec![ManaSymbol::Colored(Color::Blue)],
        &[Color::Blue],
        CardRarity::Common,
        (1, 0),
    ));
    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(!report.is_valid);
    assert_eq!(report.balance.power_budget_anomalies.len(), 1);
    assert_eq!(
        report.balance.power_budget_anomalies[0].severity,
        LintSeverity::Error
    );
}

#[test]
fn encounter_phase_validation_and_unknown_deck_ref() {
    let mut pack = empty_pack("enc-bad", "XLU", "lane-boss");
    pack.encounters.push(EncounterBlueprint {
        encounter_id: "enc-empty".to_owned(),
        title: "Empty Boss".to_owned(),
        boss_name: "Nobody".to_owned(),
        phases: Vec::new(),
        starting_emblems: Vec::new(),
        deck_ref: Some("missing-precon".to_owned()),
        arena_cue_id: None,
    });
    pack.encounters.push(EncounterBlueprint {
        encounter_id: "enc-order".to_owned(),
        title: "Bad Order Boss".to_owned(),
        boss_name: "Chronos".to_owned(),
        phases: vec![
            EncounterPhase {
                phase_number: 2,
                title: "Two".to_owned(),
                trigger_hp_bps: 12_000,
                modifier_summary: "Invalid HP threshold".to_owned(),
                music_stem_cue: String::new(),
            },
            EncounterPhase {
                phase_number: 1,
                title: "One".to_owned(),
                trigger_hp_bps: 5_000,
                modifier_summary: "Out of order".to_owned(),
                music_stem_cue: "ost.p1".to_owned(),
            },
        ],
        starting_emblems: Vec::new(),
        deck_ref: None,
        arena_cue_id: None,
    });

    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(!report.is_valid);
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.kind == ValidationIssueKind::InvalidEncounterPhase)
    );
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.kind == ValidationIssueKind::UnknownDeckReference)
    );
}

#[test]
fn spoiler_firewall_and_clean_room_lint() {
    let late_spoiler = ["Ni", "hi", "lux"].concat();
    let clean_token = ["x", "ma", "ge"].concat();

    let mut pack = empty_pack("lint-test", "AMP", "lane-lore");
    let mut card = creature_card(
        "amp-spoil",
        "001",
        "Masked Wanderer",
        vec![ManaSymbol::Generic(2), ManaSymbol::Colored(Color::Black)],
        &[Color::Black],
        CardRarity::Rare,
        (2, 2),
    );
    card.flavor_text = format!("Whispers of {late_spoiler} echo through the hall.");
    card.art_prompt = format!("style ref from {clean_token} engine");
    card.min_spoiler_book = Some(5);
    pack.cards.push(card);

    let findings = lint_design_pack_text(&pack, &SpoilerPolicy::default());
    assert!(findings.iter().any(|f| f.code == "spoiler_firewall_leak"));
    assert!(findings.iter().any(|f| f.code == "clean_room_violation"));
    assert!(
        findings
            .iter()
            .any(|f| f.code == "spoiler_book_gate_exceeded")
    );

    let late_policy = SpoilerPolicy {
        max_allowed_book: 5,
        custom_blocked_terms: vec!["secret ending".to_owned()],
        enforce_clean_room: true,
    };
    let late_findings = lint_design_pack_text(&pack, &late_policy);
    assert!(
        !late_findings
            .iter()
            .any(|f| f.code == "spoiler_firewall_leak")
    );
    assert!(
        late_findings
            .iter()
            .any(|f| f.code == "clean_room_violation")
    );
    assert!(
        !late_findings
            .iter()
            .any(|f| f.code == "spoiler_book_gate_exceeded")
    );
}

#[test]
fn deterministic_balance_report_order_invariant_and_exports() {
    let mut p1 = empty_pack("bal-a", "HSS", "lane-a");
    for i in 0..10u32 {
        p1.cards.push(creature_card(
            &format!("hss-w-{i}"),
            &format!("{:03}", i + 1),
            &format!("White Unit {i}"),
            vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::White)],
            &[Color::White],
            CardRarity::Common,
            (2, 2),
        ));
    }

    let mut p2 = empty_pack("bal-b", "HSS", "lane-b");
    p2.cards.push(creature_card(
        "hss-u-1",
        "020",
        "Blue Scholar",
        vec![ManaSymbol::Generic(2), ManaSymbol::Colored(Color::Blue)],
        &[Color::Blue],
        CardRarity::Rare,
        (2, 3),
    ));

    let r1 = analyze_balance(&[p1.clone(), p2.clone()]);
    let r2 = analyze_balance(&[p2, p1]);
    assert_eq!(r1.determinism_hash, r2.determinism_hash);
    assert_eq!(r1.mana_curve.avg_mana_value_x100, 209); // (10*2 + 3)*100 / 11 = 209
    assert!(!r1.color_pie.imbalance_warnings.is_empty());
    assert_eq!(r1.rarity_distribution.counts.get("common"), Some(&10));
    assert_eq!(r1.rarity_distribution.counts.get("rare"), Some(&1));

    let json = r1.to_json_pretty().expect("balance json");
    assert!(json.contains("avg_mana_value_x100"));
    let md = r1.to_markdown();
    assert!(md.contains("# Design Balance Report"));
    assert!(md.contains("## Color Pie"));
    assert!(md.contains("## Rarity Distribution"));
}

#[test]
fn showcase_design_workbench_is_valid_and_deterministic() {
    let s1 = showcase_design_workbench();
    let s2 = showcase_design_workbench();
    assert_eq!(s1, s2);
    assert_eq!(s1.sample_pack_count, 2);
    assert_eq!(s1.merged_card_count, 6);
    assert_eq!(s1.precon_count, 1);
    assert_eq!(s1.encounter_count, 1);
    assert_eq!(s1.relic_count, 1);
    assert!(s1.merge_valid);
    assert!(s1.sample_precon_mtga_export_lines >= 5);
    assert!(s1.markdown_summary.contains("# Design Balance Report"));

    let json = showcase_design_workbench_json();
    assert!(json.contains("\"merge_valid\": true"));
}
