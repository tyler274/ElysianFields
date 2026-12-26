use std::collections::BTreeSet;

use ef_design_workbench::{
    DesignPack, LintSeverity, RelicKind, SpoilerPolicy, analyze_balance, lint_design_pack_text,
    merge_design_packs, validate_design_pack, validate_merged_packs,
};
use ef_format_ruleset_engine::{
    EffectiveRuleset, FormatId, builtin_ruleset, default_extended_catalog,
    validate_deck_against_ruleset,
};
use ef_hsr_set_luofu_penacony::{
    PENACONY_PACK_ID, PENACONY_PRECON_ID, PENACONY_SET_CODE, XIANZHOU_LUOFU_PACK_ID,
    XIANZHOU_LUOFU_PRECON_ID, XIANZHOU_LUOFU_SET_CODE, all_luofu_penacony_packs,
    export_precons_moxfield, export_precons_mtga, penacony_reverie_pack,
    showcase_luofu_penacony_sets, xianzhou_luofu_pack,
};
use ef_mtg_rules::Color;

fn strict_policy() -> SpoilerPolicy {
    SpoilerPolicy {
        max_allowed_book: 4,
        custom_blocked_terms: Vec::new(),
        enforce_clean_room: true,
    }
}

fn sum_decklist_lines(text: &str) -> u32 {
    text.lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty()
                || trimmed.eq_ignore_ascii_case("commander")
                || trimmed.eq_ignore_ascii_case("commander:")
                || trimmed.eq_ignore_ascii_case("deck")
                || trimmed.eq_ignore_ascii_case("sideboard")
                || trimmed.eq_ignore_ascii_case("companion")
            {
                return None;
            }
            let (qty, _) = trimmed.split_once(' ')?;
            qty.parse::<u32>().ok()
        })
        .sum()
}

#[test]
fn xlf_pack_has_at_least_24_distinct_cards_and_vfx_cues() {
    let pack = xianzhou_luofu_pack();
    assert!(pack.cards.len() >= 24);
    let ids: BTreeSet<&str> = pack.cards.iter().map(|c| c.card_id.as_str()).collect();
    assert_eq!(ids.len(), pack.cards.len());
    let collectors: BTreeSet<&str> = pack
        .cards
        .iter()
        .map(|c| c.collector_number.as_str())
        .collect();
    assert_eq!(collectors.len(), pack.cards.len());
    assert!(pack.cards.iter().all(|c| {
        c.summon_vfx_cue_id
            .as_deref()
            .is_some_and(|s| !s.is_empty())
    }));
}

#[test]
fn pnc_pack_has_at_least_24_distinct_cards_and_vfx_cues() {
    let pack = penacony_reverie_pack();
    assert!(pack.cards.len() >= 24);
    let ids: BTreeSet<&str> = pack.cards.iter().map(|c| c.card_id.as_str()).collect();
    assert_eq!(ids.len(), pack.cards.len());
    let collectors: BTreeSet<&str> = pack
        .cards
        .iter()
        .map(|c| c.collector_number.as_str())
        .collect();
    assert_eq!(collectors.len(), pack.cards.len());
    assert!(pack.cards.iter().all(|c| {
        c.summon_vfx_cue_id
            .as_deref()
            .is_some_and(|s| !s.is_empty())
    }));
}

#[test]
fn xlf_pack_passes_single_pack_validation() {
    let pack = xianzhou_luofu_pack();
    let report = validate_design_pack(&pack, &strict_policy());
    assert!(report.is_valid, "XLF issues: {:?}", report.issues);
    assert!(
        !report
            .issues
            .iter()
            .any(|i| i.severity == LintSeverity::Error)
    );
}

#[test]
fn pnc_pack_passes_single_pack_validation() {
    let pack = penacony_reverie_pack();
    let report = validate_design_pack(&pack, &strict_policy());
    assert!(report.is_valid, "PNC issues: {:?}", report.issues);
    assert!(
        !report
            .issues
            .iter()
            .any(|i| i.severity == LintSeverity::Error)
    );
}

#[test]
fn merged_packs_pass_validate_merged_packs() {
    let packs = all_luofu_penacony_packs();
    let catalog = default_extended_catalog();
    let report = validate_merged_packs(&packs, &catalog, &strict_policy());
    assert!(report.is_valid, "merged issues: {:?}", report.issues);
    assert!(
        report.issues.is_empty(),
        "expected zero issues, got {:?}",
        report.issues
    );
    assert_eq!(report.precon_reports.len(), 2);
    assert!(report.precon_reports.iter().all(|p| p.is_legal));
}

#[test]
fn merge_design_packs_succeeds_without_collisions() {
    let packs = all_luofu_penacony_packs();
    let merged = merge_design_packs(&packs, &strict_policy()).expect("packs should merge cleanly");
    assert_eq!(
        merged.pack_ids,
        vec![
            PENACONY_PACK_ID.to_owned(),
            XIANZHOU_LUOFU_PACK_ID.to_owned()
        ]
    );
    assert_eq!(merged.cards.len(), 56);
    assert_eq!(merged.precons.len(), 2);
    assert_eq!(merged.encounters.len(), 2);
    assert_eq!(merged.relics.len(), 8);
    assert!(merged.report.is_valid);
}

#[test]
fn set_codes_are_unique_and_non_colliding() {
    let xlf = xianzhou_luofu_pack();
    let pnc = penacony_reverie_pack();
    assert_eq!(xlf.header.set_code, XIANZHOU_LUOFU_SET_CODE);
    assert_eq!(pnc.header.set_code, PENACONY_SET_CODE);
    assert_ne!(xlf.header.set_code, pnc.header.set_code);
    for reserved in ["HSS", "BLB", "AMP", "COS"] {
        assert_ne!(xlf.header.set_code, reserved);
        assert_ne!(pnc.header.set_code, reserved);
    }
}

#[test]
fn xlf_color_pie_is_balanced_across_all_five_colors() {
    let report = analyze_balance(&[xianzhou_luofu_pack()]);
    for color in Color::ALL {
        let key = color.code().to_string();
        let count = report.color_pie.counts.get(&key).copied().unwrap_or(0);
        assert!(count > 0, "XLF missing color {}", color.code());
    }
    assert!(
        report.color_pie.imbalance_warnings.is_empty(),
        "XLF color pie warnings: {:?}",
        report.color_pie.imbalance_warnings
    );
}

#[test]
fn pnc_color_pie_is_balanced_across_all_five_colors() {
    let report = analyze_balance(&[penacony_reverie_pack()]);
    for color in Color::ALL {
        let key = color.code().to_string();
        let count = report.color_pie.counts.get(&key).copied().unwrap_or(0);
        assert!(count > 0, "PNC missing color {}", color.code());
    }
    assert!(
        report.color_pie.imbalance_warnings.is_empty(),
        "PNC color pie warnings: {:?}",
        report.color_pie.imbalance_warnings
    );
}

#[test]
fn merged_balance_report_is_deterministic_with_zero_anomalies() {
    let packs = all_luofu_penacony_packs();
    let first = analyze_balance(&packs);
    let second = analyze_balance(&packs);
    assert_eq!(first.determinism_hash, second.determinism_hash);
    assert!(
        first.power_budget_anomalies.is_empty(),
        "unexpected power budget anomalies: {:?}",
        first.power_budget_anomalies
    );
    assert!(first.mana_curve.total_nonland_cards >= 46);
    assert!(first.mana_curve.avg_mana_value_x100 > 150);
    assert!(first.mana_curve.avg_mana_value_x100 < 450);
}

#[test]
fn xlf_passes_strict_spoiler_and_clean_room_lint() {
    let findings = lint_design_pack_text(&xianzhou_luofu_pack(), &strict_policy());
    assert!(findings.is_empty(), "XLF lint findings: {findings:?}");
}

#[test]
fn pnc_passes_strict_spoiler_and_clean_room_lint() {
    let findings = lint_design_pack_text(&penacony_reverie_pack(), &strict_policy());
    assert!(findings.is_empty(), "PNC lint findings: {findings:?}");
}

#[test]
fn xlf_precon_passes_direct_commander_ruleset_engine_validation() {
    let merged = merge_design_packs(&[xianzhou_luofu_pack()], &strict_policy()).unwrap();
    let precon = &merged.precons[0];
    assert_eq!(precon.precon_id, XIANZHOU_LUOFU_PRECON_ID);
    assert_eq!(precon.commanders.len(), 1);
    assert_eq!(precon.total_cards(), 100);

    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander));
    let legality =
        validate_deck_against_ruleset(&precon.to_deck_list(), &ruleset, &merged.catalog_snapshot);
    assert!(
        legality.is_legal,
        "XLF precon illegal: deck={:?} card={:?}",
        legality.deck_issues, legality.card_issues
    );
    assert_eq!(legality.commander_count, 1);
    assert_eq!(legality.mainboard_count, 99);
}

#[test]
fn pnc_precon_passes_direct_commander_ruleset_engine_validation() {
    let merged = merge_design_packs(&[penacony_reverie_pack()], &strict_policy()).unwrap();
    let precon = &merged.precons[0];
    assert_eq!(precon.precon_id, PENACONY_PRECON_ID);
    assert_eq!(precon.commanders.len(), 1);
    assert_eq!(precon.total_cards(), 100);

    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander));
    let legality =
        validate_deck_against_ruleset(&precon.to_deck_list(), &ruleset, &merged.catalog_snapshot);
    assert!(
        legality.is_legal,
        "PNC precon illegal: deck={:?} card={:?}",
        legality.deck_issues, legality.card_issues
    );
    assert_eq!(legality.commander_count, 1);
    assert_eq!(legality.mainboard_count, 99);
}

#[test]
fn xlf_contains_all_required_signature_cards() {
    let names: BTreeSet<String> = xianzhou_luofu_pack()
        .cards
        .into_iter()
        .map(|c| c.name)
        .collect();
    for required in [
        "Jing Yuan, Arbiter-General",
        "Dan Heng, Imbibitor Lunae",
        "Fu Xuan, Master Diviner",
        "Jingliu, Transcendent Flash",
        "Blade, Stellaron Revenant",
        "Luocha, Coffin-Bearer",
        "Tingyun, Amicassador of Sky",
        "Phantylia, the Undying",
        "Summon the Lightning-Lord",
        "Seat of Divine Foresight",
        "Starskiff Haven",
        "Ambrosial Arbor Roots",
    ] {
        assert!(names.contains(required), "missing XLF card: {required}");
    }
}

#[test]
fn pnc_contains_all_required_signature_cards() {
    let names: BTreeSet<String> = penacony_reverie_pack()
        .cards
        .into_iter()
        .map(|c| c.name)
        .collect();
    for required in [
        "Acheron, Self-Annihilator",
        "Firefly, Glamoth's Iron Cavalry",
        "Aventurine, Cornerstone of Stratagems",
        "Robin, Harmonious Choir",
        "Sunday, Conductor of Order",
        "Black Swan, Memokeeper",
        "Boothill, Galaxy Ranger",
        "Sparkle, Masked Fool",
        "Gallagher, Hound of History",
        "Grand Theater of Penacony",
        "Golden Hour Boulevard",
        "Dreamflux Reef",
    ] {
        assert!(names.contains(required), "missing PNC card: {required}");
    }
}

#[test]
fn phantylia_encounter_has_three_valid_phases_and_deck_ref() {
    let pack = xianzhou_luofu_pack();
    let enc = &pack.encounters[0];
    assert_eq!(enc.boss_name, "Phantylia, the Undying");
    assert_eq!(enc.phases.len(), 3);
    assert_eq!(
        enc.phases
            .iter()
            .map(|p| p.phase_number)
            .collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert_eq!(enc.deck_ref.as_deref(), Some(XIANZHOU_LUOFU_PRECON_ID));
    assert!(enc.arena_cue_id.is_some());
    assert!(enc.phases.iter().all(|p| !p.music_stem_cue.is_empty()));
}

#[test]
fn sunday_choir_encounter_has_three_valid_phases_and_deck_ref() {
    let pack = penacony_reverie_pack();
    let enc = &pack.encounters[0];
    assert_eq!(enc.boss_name, "Sunday, Conductor of Order");
    assert_eq!(enc.phases.len(), 3);
    assert_eq!(
        enc.phases
            .iter()
            .map(|p| p.phase_number)
            .collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert_eq!(enc.deck_ref.as_deref(), Some(PENACONY_PRECON_ID));
    assert!(enc.arena_cue_id.is_some());
    assert!(enc.phases.iter().all(|p| !p.music_stem_cue.is_empty()));
}

#[test]
fn both_packs_ship_all_four_relic_kinds() {
    for pack in all_luofu_penacony_packs() {
        let kinds: Vec<RelicKind> = pack.relics.iter().map(|r| r.kind).collect();
        assert_eq!(kinds.len(), 4);
        assert!(kinds.contains(&RelicKind::Curio));
        assert!(kinds.contains(&RelicKind::WeightedCurio));
        assert!(kinds.contains(&RelicKind::Equation));
        assert!(kinds.contains(&RelicKind::Blessing));
    }
}

#[test]
fn export_precons_mtga_outputs_100_cards_each() {
    let exports = export_precons_mtga();
    assert_eq!(exports.len(), 2);
    for (precon_id, text) in &exports {
        assert!(
            precon_id == XIANZHOU_LUOFU_PRECON_ID || precon_id == PENACONY_PRECON_ID,
            "unexpected precon id: {precon_id}"
        );
        assert!(
            text.contains("Commander"),
            "missing Commander header in {precon_id}"
        );
        assert!(text.contains("Deck"), "missing Deck header in {precon_id}");
        assert_eq!(
            sum_decklist_lines(text),
            100,
            "MTGA card sum mismatch for {precon_id}"
        );
    }
}

#[test]
fn export_precons_moxfield_outputs_100_cards_each_with_printings() {
    let exports = export_precons_moxfield();
    assert_eq!(exports.len(), 2);
    for (precon_id, text) in &exports {
        assert!(
            text.starts_with("COMMANDER:\n"),
            "missing COMMANDER: header in {precon_id}"
        );
        assert!(
            text.contains("(XLF)") || text.contains("(PNC)"),
            "expected pinned set printing markers in {precon_id}"
        );
        assert_eq!(
            sum_decklist_lines(text),
            100,
            "Moxfield card sum mismatch for {precon_id}"
        );
    }
}

#[test]
fn showcase_and_json_roundtrip_succeed() {
    let showcase = showcase_luofu_penacony_sets();
    assert!(showcase.merge_valid);
    assert!(showcase.all_precons_legal);
    assert_eq!(showcase.total_cards, 56);
    assert_eq!(showcase.total_precons, 2);
    assert_eq!(showcase.total_encounters, 2);
    assert_eq!(showcase.total_relics, 8);
    assert_eq!(showcase.mtga_line_counts.len(), 2);
    assert!(
        showcase
            .markdown_summary
            .contains("# Design Balance Report")
    );

    let raw_showcase = serde_json::to_string(&showcase).expect("showcase JSON serialize");
    assert!(raw_showcase.contains(XIANZHOU_LUOFU_PACK_ID));
    assert!(raw_showcase.contains(PENACONY_PACK_ID));

    for pack in all_luofu_penacony_packs() {
        let json = pack.to_json_pretty().expect("pack serialize");
        let parsed = DesignPack::from_json(&json).expect("pack deserialize");
        assert_eq!(parsed, pack);
    }
}
