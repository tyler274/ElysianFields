//! Integration tests verifying `HSS` and `BLB` design packs, balance analytics,
//! spoiler/clean-room hygiene, Commander legality, encounters, relics, and deck exports.

use std::collections::BTreeSet;

use ef_design_workbench::{
    DesignPack, LintSeverity, RelicKind, SpoilerPolicy, analyze_balance, lint_design_pack_text,
    merge_design_packs, validate_design_pack, validate_merged_packs,
};
use ef_format_ruleset_engine::{
    EffectiveRuleset, FormatId, builtin_ruleset, default_extended_catalog,
    validate_deck_against_ruleset,
};
use ef_hsr_set_herta_belobog::{
    belobog::BLB_PRECON_ID, belobog_jarilo_pack, export_precons_moxfield, export_precons_mtga,
    herta_space_station_pack, herta_station::HSS_PRECON_ID, showcase_herta_belobog_sets,
    showcase_herta_belobog_sets_json,
};
use ef_mtg_deckbuilder::is_basic_land_name;

#[test]
fn hss_pack_passes_validation_with_zero_issues() {
    let pack = herta_space_station_pack();
    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(report.is_valid, "HSS issues: {:?}", report.issues);
    assert!(
        report.issues.is_empty(),
        "expected zero HSS errors/warnings, got {:?}",
        report.issues
    );
}

#[test]
fn blb_pack_passes_validation_with_zero_issues() {
    let pack = belobog_jarilo_pack();
    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(report.is_valid, "BLB issues: {:?}", report.issues);
    assert!(
        report.issues.is_empty(),
        "expected zero BLB errors/warnings, got {:?}",
        report.issues
    );
}

#[test]
fn merged_packs_have_zero_collisions_and_pass_validation() {
    let packs = vec![herta_space_station_pack(), belobog_jarilo_pack()];
    let policy = SpoilerPolicy::default();
    let report = validate_merged_packs(&packs, &default_extended_catalog(), &policy);
    assert!(report.is_valid, "merged issues: {:?}", report.issues);
    assert!(
        report.issues.is_empty(),
        "expected zero merged errors/warnings, got {:?}",
        report.issues
    );

    let merged = merge_design_packs(&packs, &policy).expect("must merge cleanly");
    assert_eq!(
        merged.pack_ids,
        vec!["blb-eternal-freeze", "hss-curio-vault"]
    );
    assert_eq!(merged.cards.len(), 60);
    assert_eq!(merged.precons.len(), 2);
    assert_eq!(merged.encounters.len(), 2);
    assert_eq!(merged.relics.len(), 10);
}

#[test]
fn hss_pack_card_count_and_required_roster() {
    let pack = herta_space_station_pack();
    assert!(pack.cards.len() >= 24);
    assert_eq!(pack.cards.len(), 30);

    let names: BTreeSet<&str> = pack.cards.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names.len(), pack.cards.len(), "card names must be unique");
    for required in [
        "Stelle — Galactic Baseballer",
        "Herta — Puppet Genius",
        "Asta — Lead Astronomer",
        "Arlan — Security Chief",
        "Silver Wolf — Aether Editor",
        "Kafka — Whisper of Elio",
        "Doomsday Beast",
        "Curio: Society Ticket",
        "Curio: Cheese of Amber",
        "Curio: Laurel Crown of Planar Shifts",
        "Master Control Zone",
        "Storage Zone Curio Vault",
    ] {
        assert!(
            names.contains(required),
            "missing required HSS card: {required}"
        );
    }
}

#[test]
fn blb_pack_card_count_and_required_roster() {
    let pack = belobog_jarilo_pack();
    assert!(pack.cards.len() >= 24);
    assert_eq!(pack.cards.len(), 30);

    let names: BTreeSet<&str> = pack.cards.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names.len(), pack.cards.len(), "card names must be unique");
    for required in [
        "Bronya — Supreme Guardian",
        "Seele — Wildfire Phantom",
        "Gepard — Silvermane Bulwark",
        "Clara & Svarog",
        "Serval — Feverish Mechanic",
        "Natasha — Underworld Doctor",
        "Sampo — Cold Feet Broker",
        "Cocolia — Mother of Deception",
        "Engine of Creation",
        "Belobog Administrative District",
        "Qlipoth Fort",
        "Wildfire Uprising",
    ] {
        assert!(
            names.contains(required),
            "missing required BLB card: {required}"
        );
    }
}

#[test]
fn both_packs_pass_color_pie_balance_without_warnings() {
    let hss_balance = analyze_balance(&[herta_space_station_pack()]);
    assert!(
        hss_balance.color_pie.imbalance_warnings.is_empty(),
        "HSS color-pie warnings: {:?}",
        hss_balance.color_pie.imbalance_warnings
    );

    let blb_balance = analyze_balance(&[belobog_jarilo_pack()]);
    assert!(
        blb_balance.color_pie.imbalance_warnings.is_empty(),
        "BLB color-pie warnings: {:?}",
        blb_balance.color_pie.imbalance_warnings
    );

    let merged_balance = analyze_balance(&[herta_space_station_pack(), belobog_jarilo_pack()]);
    assert!(
        merged_balance.color_pie.imbalance_warnings.is_empty(),
        "merged color-pie warnings: {:?}",
        merged_balance.color_pie.imbalance_warnings
    );
    assert!(merged_balance.mana_curve.total_nonland_cards >= 50);
    assert!(merged_balance.mana_curve.avg_mana_value_x100 > 150);
    assert!(merged_balance.mana_curve.avg_mana_value_x100 < 450);
}

#[test]
fn both_packs_have_zero_power_budget_anomalies() {
    let hss = analyze_balance(&[herta_space_station_pack()]);
    let blb = analyze_balance(&[belobog_jarilo_pack()]);
    assert!(
        hss.power_budget_anomalies.is_empty(),
        "HSS anomalies: {:?}",
        hss.power_budget_anomalies
    );
    assert!(
        blb.power_budget_anomalies.is_empty(),
        "BLB anomalies: {:?}",
        blb.power_budget_anomalies
    );
}

#[test]
fn merged_balance_report_is_deterministic() {
    let r1 = analyze_balance(&[herta_space_station_pack(), belobog_jarilo_pack()]);
    let r2 = analyze_balance(&[belobog_jarilo_pack(), herta_space_station_pack()]);
    assert_eq!(r1.determinism_hash, r2.determinism_hash);
    assert_eq!(r1.total_cards, 60);
    assert_eq!(r1.pack_ids, r2.pack_ids);
}

#[test]
fn hss_and_blb_pass_spoiler_and_clean_room_lint() {
    let policy = SpoilerPolicy::default();
    for pack in [herta_space_station_pack(), belobog_jarilo_pack()] {
        let findings = lint_design_pack_text(&pack, &policy);
        assert!(
            findings.is_empty(),
            "unexpected lint findings in {}: {:?}",
            pack.header.pack_id,
            findings
        );
    }
}

#[test]
fn strict_spoiler_book_one_policy_passes_cleanly() {
    let strict = SpoilerPolicy {
        max_allowed_book: 1,
        custom_blocked_terms: vec!["elios final secret".to_owned()],
        enforce_clean_room: true,
    };
    for pack in [herta_space_station_pack(), belobog_jarilo_pack()] {
        let findings = lint_design_pack_text(&pack, &strict);
        assert!(
            !findings.iter().any(|f| f.severity == LintSeverity::Error),
            "book-1 strict spoiler error in {}: {:?}",
            pack.header.pack_id,
            findings
        );
        assert!(
            findings.is_empty(),
            "expected zero book-1 warnings: {findings:?}"
        );
    }
}

#[test]
fn hss_precon_has_exact_100_cards_and_single_commander() {
    let pack = herta_space_station_pack();
    let precon = &pack.precons[0];
    assert_eq!(precon.precon_id, HSS_PRECON_ID);
    assert_eq!(precon.commanders, vec!["Herta — Puppet Genius"]);
    assert_eq!(precon.total_cards(), 100);
    assert_eq!(precon.format, FormatId::Commander);
}

#[test]
fn blb_precon_has_exact_100_cards_and_single_commander() {
    let pack = belobog_jarilo_pack();
    let precon = &pack.precons[0];
    assert_eq!(precon.precon_id, BLB_PRECON_ID);
    assert_eq!(precon.commanders, vec!["Bronya — Supreme Guardian"]);
    assert_eq!(precon.total_cards(), 100);
    assert_eq!(precon.format, FormatId::Commander);
}

#[test]
fn hss_precon_passes_commander_and_hsr_planar_legality() {
    let merged = merge_design_packs(&[herta_space_station_pack()], &SpoilerPolicy::default())
        .expect("HSS pack must merge");
    let precon = &merged.precons[0];
    let deck = precon.to_deck_list();

    for fmt in [FormatId::Commander, FormatId::HsrPlanarCommander] {
        let ruleset = EffectiveRuleset::from_base(builtin_ruleset(fmt));
        let legality = validate_deck_against_ruleset(&deck, &ruleset, &merged.catalog_snapshot);
        assert!(
            legality.is_legal,
            "HSS precon failed {fmt}: deck={:?}, cards={:?}",
            legality.deck_issues, legality.card_issues
        );
        assert_eq!(legality.commander_count, 1);
        assert_eq!(legality.mainboard_count, 99);
    }
}

#[test]
fn blb_precon_passes_commander_and_hsr_planar_legality() {
    let merged = merge_design_packs(&[belobog_jarilo_pack()], &SpoilerPolicy::default())
        .expect("BLB pack must merge");
    let precon = &merged.precons[0];
    let deck = precon.to_deck_list();

    for fmt in [FormatId::Commander, FormatId::HsrPlanarCommander] {
        let ruleset = EffectiveRuleset::from_base(builtin_ruleset(fmt));
        let legality = validate_deck_against_ruleset(&deck, &ruleset, &merged.catalog_snapshot);
        assert!(
            legality.is_legal,
            "BLB precon failed {fmt}: deck={:?}, cards={:?}",
            legality.deck_issues, legality.card_issues
        );
        assert_eq!(legality.commander_count, 1);
        assert_eq!(legality.mainboard_count, 99);
    }
}

#[test]
fn precons_enforce_singleton_for_non_basic_cards() {
    for pack in [herta_space_station_pack(), belobog_jarilo_pack()] {
        let precon = &pack.precons[0];
        let mut seen = BTreeSet::new();
        for cmd in &precon.commanders {
            assert!(seen.insert(cmd.clone()), "duplicate commander {cmd}");
        }
        for slot in &precon.mainboard {
            if !is_basic_land_name(&slot.card_name) {
                assert_eq!(
                    slot.quantity, 1,
                    "non-basic {} must be singleton",
                    slot.card_name
                );
                assert!(
                    seen.insert(slot.card_name.clone()),
                    "duplicate non-basic {} in {}",
                    slot.card_name,
                    precon.precon_id
                );
            }
        }
    }
}

#[test]
fn hss_doomsday_beast_encounter_is_multi_phase_and_linked() {
    let pack = herta_space_station_pack();
    assert_eq!(pack.encounters.len(), 1);
    let enc = &pack.encounters[0];
    assert_eq!(enc.boss_name, "Doomsday Beast");
    assert_eq!(enc.phases.len(), 3);
    assert_eq!(enc.phases[0].trigger_hp_bps, 10_000);
    assert!(enc.phases[1].trigger_hp_bps < enc.phases[0].trigger_hp_bps);
    assert!(enc.phases[2].trigger_hp_bps < enc.phases[1].trigger_hp_bps);
    assert_eq!(enc.deck_ref.as_deref(), Some(HSS_PRECON_ID));
    assert!(enc.arena_cue_id.is_some());
}

#[test]
fn blb_cocolia_encounter_has_two_phases_and_wildfire_cue() {
    let pack = belobog_jarilo_pack();
    assert_eq!(pack.encounters.len(), 1);
    let enc = &pack.encounters[0];
    assert_eq!(enc.boss_name, "Cocolia — Mother of Deception");
    assert_eq!(enc.phases.len(), 2);
    assert_eq!(enc.phases[0].trigger_hp_bps, 10_000);
    assert_eq!(enc.phases[1].trigger_hp_bps, 5_000);
    assert!(
        enc.phases[1].music_stem_cue.contains("wildfire"),
        "expected Wildfire cue in phase 2, got {}",
        enc.phases[1].music_stem_cue
    );
    assert_eq!(enc.deck_ref.as_deref(), Some(BLB_PRECON_ID));
}

#[test]
fn both_packs_include_diverse_relic_blueprints() {
    for pack in [herta_space_station_pack(), belobog_jarilo_pack()] {
        assert!(pack.relics.len() >= 4);
        assert!(pack.relics.iter().any(|r| r.kind == RelicKind::Curio));
        assert!(
            pack.relics
                .iter()
                .any(|r| r.kind == RelicKind::WeightedCurio)
        );
        assert!(pack.relics.iter().any(|r| r.kind == RelicKind::Equation));
        assert!(pack.relics.iter().any(|r| r.kind == RelicKind::Blessing));
    }
}

#[test]
fn export_precons_mtga_formats_commander_and_mainboard() {
    let exports = export_precons_mtga();
    assert_eq!(exports.len(), 2);
    let hss = exports.get(HSS_PRECON_ID).expect("missing HSS MTGA export");
    let blb = exports.get(BLB_PRECON_ID).expect("missing BLB MTGA export");
    assert!(hss.contains("Herta — Puppet Genius"));
    assert!(hss.contains("Stelle — Galactic Baseballer"));
    assert!(hss.contains("Sol Ring"));
    assert!(blb.contains("Bronya — Supreme Guardian"));
    assert!(blb.contains("Engine of Creation"));
    assert!(blb.contains("Command Tower"));
}

#[test]
fn export_precons_moxfield_formats_commander_section() {
    let exports = export_precons_moxfield();
    assert_eq!(exports.len(), 2);
    for (precon_id, commander) in [
        (HSS_PRECON_ID, "1 Herta — Puppet Genius"),
        (BLB_PRECON_ID, "1 Bronya — Supreme Guardian"),
    ] {
        let text = exports.get(precon_id).expect("missing Moxfield export");
        assert!(
            text.starts_with("COMMANDER:\n"),
            "missing COMMANDER header in {precon_id}"
        );
        assert!(
            text.contains(commander),
            "missing commander line in {precon_id}"
        );
        assert!(
            text.lines().count() >= 40,
            "unexpectedly short Moxfield export"
        );
    }
}

#[test]
fn showcase_herta_belobog_sets_matches_merged_counts_and_json_roundtrips() {
    let showcase = showcase_herta_belobog_sets();
    assert!(showcase.merge_valid);
    assert_eq!(showcase.total_cards, 60);
    assert_eq!(showcase.precon_count, 2);
    assert_eq!(showcase.encounter_count, 2);
    assert_eq!(showcase.relic_count, 10);
    assert_eq!(showcase.mtga_line_counts.len(), 2);
    assert_eq!(showcase.moxfield_line_counts.len(), 2);
    assert!(
        showcase
            .markdown_summary
            .contains("# Design Balance Report")
    );

    let json = showcase_herta_belobog_sets_json();
    let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid showcase JSON");
    assert_eq!(parsed["total_cards"], 60);
    assert_eq!(parsed["merge_valid"], true);
}

#[test]
fn both_packs_roundtrip_via_json_and_carry_vfx_cues() {
    for pack in [herta_space_station_pack(), belobog_jarilo_pack()] {
        let json = pack.to_json_pretty().expect("serialize pack");
        let restored = DesignPack::from_json(&json).expect("deserialize pack");
        assert_eq!(restored, pack);

        let vfx_count = pack
            .cards
            .iter()
            .filter(|c| c.summon_vfx_cue_id.is_some())
            .count();
        assert!(
            vfx_count >= 12,
            "expected at least 12 3D VFX cues in {}, found {vfx_count}",
            pack.header.set_code
        );
    }
}
