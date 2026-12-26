use std::collections::BTreeSet;

use ef_design_workbench::{
    DesignPack, RelicKind, SpoilerPolicy, analyze_balance, lint_design_pack_text,
    merge_design_packs, showcase_design_workbench, validate_design_pack, validate_merged_packs,
};
use ef_format_ruleset_engine::{
    EffectiveRuleset, FormatId, builtin_ruleset, default_extended_catalog,
    validate_deck_against_ruleset,
};
use ef_hsr_set_amphoreus_cosmos::{
    AMPHOREUS_PRECON_ID, AMPHOREUS_SET_CODE, COSMIC_PATHS_PRECON_ID, COSMIC_PATHS_SET_CODE,
    amphoreus_flamechase_pack, cosmic_paths_pack, export_precons_moxfield, export_precons_mtga,
    showcase_amphoreus_cosmos_sets, showcase_amphoreus_cosmos_sets_json,
};

fn assert_commander_format_legal(pack: &DesignPack, format: FormatId) {
    let base_catalog = default_extended_catalog();
    let report = validate_merged_packs(
        std::slice::from_ref(pack),
        &base_catalog,
        &SpoilerPolicy::default(),
    );
    assert!(
        report.is_valid,
        "pack validation failed: {:?}",
        report.issues
    );
    assert_eq!(report.precon_reports.len(), 1);
    assert!(
        report.precon_reports[0].is_legal,
        "precon report illegal: {:?}",
        report.precon_reports[0]
    );

    let merged = merge_design_packs(std::slice::from_ref(pack), &SpoilerPolicy::default())
        .expect("pack must merge cleanly");
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(format));
    let deck = pack.precons[0].to_deck_list();
    let legality = validate_deck_against_ruleset(&deck, &ruleset, &merged.catalog_snapshot);
    assert!(
        legality.is_legal,
        "precon `{}` failed {format}: deck={:?}, card={:?}",
        pack.precons[0].precon_id, legality.deck_issues, legality.card_issues
    );
}

#[test]
fn amphoreus_pack_has_at_least_24_distinct_cards_and_iconic_cast() {
    let pack = amphoreus_flamechase_pack();
    assert_eq!(pack.header.set_code, AMPHOREUS_SET_CODE);
    assert!(pack.cards.len() >= 24);

    let names: BTreeSet<&str> = pack.cards.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names.len(), pack.cards.len());
    for expected in [
        "Aglaea, Weaver of Gold",
        "Tribbie, Messenger of Passage",
        "Mydei, Undying Heir",
        "Castorice, Hand of Thanatos",
        "Anaxa, Scholar of Reason",
        "Phainon, Dawnmaker",
        "Mem, Remembrance Sprite",
        "Okhema, Sanctum of Dawn",
        "Castrum Kremnos, Iron Bastion",
        "Coreflame of Strife",
    ] {
        assert!(
            names.contains(expected),
            "missing Amphoreus card: {expected}"
        );
    }

    let vfx_count = pack
        .cards
        .iter()
        .filter(|c| c.summon_vfx_cue_id.is_some())
        .count();
    assert!(
        vfx_count >= 12,
        "expected rich 3D VFX cues, got {vfx_count}"
    );
}

#[test]
fn cosmic_paths_pack_has_at_least_24_distinct_cards_and_iconic_cast() {
    let pack = cosmic_paths_pack();
    assert_eq!(pack.header.set_code, COSMIC_PATHS_SET_CODE);
    assert!(pack.cards.len() >= 24);

    let names: BTreeSet<&str> = pack.cards.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names.len(), pack.cards.len());
    for expected in [
        "Pom-Pom, Express Conductor",
        "Himeko, Navigator of the Express",
        "Welt Yang, Sovereign of Gravity",
        "March 7th, Six-Phased Blade",
        "Dan Heng, Archivist of the Express",
        "Screwllum #76, Planetoid Savant",
        "Dr. Veritas Ratio, Chalk Arbiter",
        "Ruan Mei, Life-Loom Researcher",
        "Aeon Aspect of Preservation",
        "Aeon Aspect of Destruction",
        "Aeon Aspect of the Hunt",
        "Aeon Aspect of Erudition",
        "Aeon Aspect of Harmony",
        "Aeon Aspect of Elation",
        "Astral Express Locomotive",
        "Parlor Car, Astral Express",
    ] {
        assert!(
            names.contains(expected),
            "missing Cosmic Paths card: {expected}"
        );
    }

    let vfx_count = pack
        .cards
        .iter()
        .filter(|c| c.summon_vfx_cue_id.is_some())
        .count();
    assert!(
        vfx_count >= 14,
        "expected rich 3D VFX cues, got {vfx_count}"
    );
}

#[test]
fn amphoreus_pack_validates_with_zero_issues() {
    let pack = amphoreus_flamechase_pack();
    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(report.is_valid, "AMP invalid: {:?}", report.issues);
    assert!(
        report.issues.is_empty(),
        "expected zero AMP issues, got {:?}",
        report.issues
    );
}

#[test]
fn cosmic_paths_pack_validates_with_zero_issues() {
    let pack = cosmic_paths_pack();
    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(report.is_valid, "COS invalid: {:?}", report.issues);
    assert!(
        report.issues.is_empty(),
        "expected zero COS issues, got {:?}",
        report.issues
    );
}

#[test]
fn merged_packs_validate_with_zero_collisions_and_zero_issues() {
    let packs = [amphoreus_flamechase_pack(), cosmic_paths_pack()];
    let report = validate_merged_packs(
        &packs,
        &default_extended_catalog(),
        &SpoilerPolicy::default(),
    );
    assert!(report.is_valid, "merged invalid: {:?}", report.issues);
    assert!(
        report.issues.is_empty(),
        "expected zero merged issues, got {:?}",
        report.issues
    );
    assert_eq!(report.precon_reports.len(), 2);
}

#[test]
fn merge_design_packs_combines_all_entities() {
    let packs = [amphoreus_flamechase_pack(), cosmic_paths_pack()];
    let merged = merge_design_packs(&packs, &SpoilerPolicy::default())
        .expect("AMP and COS packs must merge without collisions");
    assert_eq!(merged.pack_ids.len(), 2);
    assert_eq!(merged.cards.len(), 56);
    assert_eq!(merged.precons.len(), 2);
    assert_eq!(merged.encounters.len(), 2);
    assert_eq!(merged.relics.len(), 8);
}

#[test]
fn amphoreus_balance_is_healthy_and_deterministic() {
    let pack = amphoreus_flamechase_pack();
    let a = analyze_balance(std::slice::from_ref(&pack));
    let b = analyze_balance(std::slice::from_ref(&pack));
    assert_eq!(a.determinism_hash, b.determinism_hash);
    assert!(
        a.power_budget_anomalies.is_empty(),
        "AMP anomalies: {:?}",
        a.power_budget_anomalies
    );
    assert!(
        a.color_pie.imbalance_warnings.is_empty(),
        "AMP color warnings: {:?}",
        a.color_pie.imbalance_warnings
    );
    assert!(a.mana_curve.total_nonland_cards >= 22);
}

#[test]
fn cosmic_paths_balance_is_healthy_and_deterministic() {
    let pack = cosmic_paths_pack();
    let a = analyze_balance(std::slice::from_ref(&pack));
    let b = analyze_balance(std::slice::from_ref(&pack));
    assert_eq!(a.determinism_hash, b.determinism_hash);
    assert!(
        a.power_budget_anomalies.is_empty(),
        "COS anomalies: {:?}",
        a.power_budget_anomalies
    );
    assert!(
        a.color_pie.imbalance_warnings.is_empty(),
        "COS color warnings: {:?}",
        a.color_pie.imbalance_warnings
    );
    assert!(a.mana_curve.total_nonland_cards >= 22);
}

#[test]
fn merged_balance_covers_all_five_colors_and_rarities() {
    let packs = [amphoreus_flamechase_pack(), cosmic_paths_pack()];
    let report = analyze_balance(&packs);
    assert!(report.power_budget_anomalies.is_empty());
    assert!(report.color_pie.imbalance_warnings.is_empty());
    for color in ["W", "U", "B", "R", "G"] {
        assert!(
            *report.color_pie.counts.get(color).unwrap_or(&0) >= 8,
            "low count for {color}"
        );
    }
    for rarity in ["common", "uncommon", "rare", "mythic"] {
        assert!(
            *report.rarity_distribution.counts.get(rarity).unwrap_or(&0) >= 6,
            "low count for {rarity}"
        );
    }
    let md = report.to_markdown();
    assert!(md.contains("# Design Balance Report"));
}

#[test]
fn lint_design_pack_text_passes_default_policy_for_both_packs() {
    let policy = SpoilerPolicy::default();
    let amp_findings = lint_design_pack_text(&amphoreus_flamechase_pack(), &policy);
    let cos_findings = lint_design_pack_text(&cosmic_paths_pack(), &policy);
    assert!(
        amp_findings.is_empty(),
        "AMP lint findings: {amp_findings:?}"
    );
    assert!(
        cos_findings.is_empty(),
        "COS lint findings: {cos_findings:?}"
    );
}

#[test]
fn lint_design_pack_text_passes_stricter_book_gates() {
    let strict_cos = SpoilerPolicy {
        max_allowed_book: 3,
        custom_blocked_terms: Vec::new(),
        enforce_clean_room: true,
    };
    let findings = lint_design_pack_text(&cosmic_paths_pack(), &strict_cos);
    assert!(
        findings.is_empty(),
        "COS strict lint findings: {findings:?}"
    );

    let strict_amp = SpoilerPolicy {
        max_allowed_book: 4,
        custom_blocked_terms: Vec::new(),
        enforce_clean_room: true,
    };
    let amp_findings = lint_design_pack_text(&amphoreus_flamechase_pack(), &strict_amp);
    assert!(
        amp_findings.is_empty(),
        "AMP strict lint findings: {amp_findings:?}"
    );
}

#[test]
fn amphoreus_precon_is_100_card_commander_legal() {
    let pack = amphoreus_flamechase_pack();
    assert_eq!(pack.precons[0].total_cards(), 100);
    assert_eq!(pack.precons[0].commanders.len(), 1);
    assert_commander_format_legal(&pack, FormatId::Commander);
}

#[test]
fn cosmic_paths_precon_is_100_card_commander_legal() {
    let pack = cosmic_paths_pack();
    assert_eq!(pack.precons[0].total_cards(), 100);
    assert_eq!(pack.precons[0].commanders.len(), 1);
    assert_commander_format_legal(&pack, FormatId::Commander);
}

#[test]
fn both_precons_are_hsr_planar_commander_legal() {
    assert_commander_format_legal(&amphoreus_flamechase_pack(), FormatId::HsrPlanarCommander);
    assert_commander_format_legal(&cosmic_paths_pack(), FormatId::HsrPlanarCommander);
}

#[test]
fn nikador_encounter_has_three_valid_phases() {
    let pack = amphoreus_flamechase_pack();
    assert_eq!(pack.encounters.len(), 1);
    let enc = &pack.encounters[0];
    assert!(enc.boss_name.contains("Nikador"));
    assert_eq!(enc.phases.len(), 3);
    assert_eq!(enc.phases[0].phase_number, 1);
    assert_eq!(enc.phases[1].phase_number, 2);
    assert_eq!(enc.phases[2].phase_number, 3);
    assert_eq!(enc.deck_ref.as_deref(), Some(AMPHOREUS_PRECON_ID));
    assert!(enc.arena_cue_id.is_some());
}

#[test]
fn swarm_true_sting_encounter_has_three_valid_phases() {
    let pack = cosmic_paths_pack();
    assert_eq!(pack.encounters.len(), 1);
    let enc = &pack.encounters[0];
    assert!(enc.boss_name.contains("True Sting"));
    assert_eq!(enc.phases.len(), 3);
    assert_eq!(enc.deck_ref.as_deref(), Some(COSMIC_PATHS_PRECON_ID));
    assert!(enc.arena_cue_id.is_some());
}

#[test]
fn relics_and_divergent_equations_are_populated() {
    let amp = amphoreus_flamechase_pack();
    assert_eq!(amp.relics.len(), 4);
    assert!(amp.relics.iter().all(|r| !r.hook_id.is_empty()));

    let cos = cosmic_paths_pack();
    assert_eq!(cos.relics.len(), 4);
    assert!(cos.relics.iter().all(|r| r.kind == RelicKind::Equation));
}

#[test]
fn export_precons_mtga_contains_commander_and_deck_entries() {
    let exports = export_precons_mtga();
    assert_eq!(exports.len(), 2);
    for (id, expected_cmd) in [
        (AMPHOREUS_PRECON_ID, "1 Phainon, Dawnmaker"),
        (COSMIC_PATHS_PRECON_ID, "1 Pom-Pom, Express Conductor"),
    ] {
        let text = exports.get(id).expect("missing MTGA export");
        assert!(
            text.contains(expected_cmd),
            "missing commander line in {id}"
        );
        assert!(text.contains("1 Sol Ring"), "missing Sol Ring in {id}");
        assert!(text.contains("12 Plains"), "missing basics in {id}");
    }
}

#[test]
fn export_precons_moxfield_contains_commander_header() {
    let exports = export_precons_moxfield();
    assert_eq!(exports.len(), 2);
    for (id, expected_cmd) in [
        (AMPHOREUS_PRECON_ID, "1 Phainon, Dawnmaker"),
        (COSMIC_PATHS_PRECON_ID, "1 Pom-Pom, Express Conductor"),
    ] {
        let text = exports.get(id).expect("missing Moxfield export");
        assert!(
            text.starts_with("COMMANDER:\n"),
            "missing COMMANDER header in {id}"
        );
        assert!(
            text.contains(expected_cmd),
            "missing commander line in {id}"
        );
        assert!(
            text.contains("1 Arcane Signet"),
            "missing Arcane Signet in {id}"
        );
    }
}

#[test]
fn json_roundtrip_preserves_both_packs() {
    for pack in [amphoreus_flamechase_pack(), cosmic_paths_pack()] {
        let json = pack.to_json_pretty().expect("serialize pack");
        let parsed = DesignPack::from_json(&json).expect("deserialize pack");
        assert_eq!(pack, parsed);
    }
}

#[test]
fn showcase_output_and_json_are_deterministic() {
    let a = showcase_amphoreus_cosmos_sets();
    let b = showcase_amphoreus_cosmos_sets();
    assert_eq!(a, b);
    assert_eq!(a.set_codes, vec!["AMP".to_owned(), "COS".to_owned()]);
    assert_eq!(a.amphoreus_card_count, 28);
    assert_eq!(a.cosmic_paths_card_count, 28);
    assert_eq!(a.merged_card_count, 56);
    assert_eq!(a.precon_count, 2);
    assert_eq!(a.encounter_count, 2);
    assert_eq!(a.relic_count, 8);
    assert!(a.merge_valid);
    assert_eq!(a.warning_count, 0);

    let json = showcase_amphoreus_cosmos_sets_json();
    assert!(json.contains("\"AMP\""));
    assert!(json.contains("\"COS\""));
}

#[test]
fn set_codes_do_not_collide_with_existing_sets_or_workbench_showcase() {
    let wb = showcase_design_workbench();
    assert!(!wb.markdown_summary.contains("AMP"));
    assert!(!wb.markdown_summary.contains("COS"));
    for reserved in ["HSS", "BLB", "XLF", "PNC", "JRL", "XLU", "PLN", "FRT"] {
        assert_ne!(AMPHOREUS_SET_CODE, reserved);
        assert_ne!(COSMIC_PATHS_SET_CODE, reserved);
    }
}
