use std::collections::BTreeSet;

use ef_design_workbench::{
    AbilitySpec, CardType, DesignPack, RelicKind, SpoilerPolicy, analyze_balance,
    lint_design_pack_text, merge_design_packs, validate_design_pack, validate_merged_packs,
};
use ef_format_ruleset_engine::{
    EffectiveRuleset, FormatId, builtin_ruleset, default_extended_catalog,
    validate_deck_against_ruleset,
};
use ef_hsr_set_amphoreus_cosmos::{amphoreus_flamechase_pack, cosmic_paths_pack};
use ef_hsr_set_dfc_sagas::{
    EFX_ENCOUNTER_HUNTERS_ID, EFX_ENCOUNTER_SAM_ID, EFX_PACK_ID, EFX_PRECON_KAFKA_ID,
    EFX_PRECON_SAM_ID, EFX_SET_CODE, efx_dfc_sagas_pack, export_precons_moxfield,
    export_precons_mtga, showcase_hsr_dfc_sagas, showcase_hsr_dfc_sagas_json,
};
use ef_hsr_set_herta_belobog::{belobog_jarilo_pack, herta_space_station_pack};
use ef_hsr_set_luofu_penacony::{penacony_reverie_pack, xianzhou_luofu_pack};
use ef_mtg_deckbuilder::parse_decklist;

fn all_seven_packs() -> Vec<DesignPack> {
    vec![
        herta_space_station_pack(),
        belobog_jarilo_pack(),
        xianzhou_luofu_pack(),
        penacony_reverie_pack(),
        amphoreus_flamechase_pack(),
        cosmic_paths_pack(),
        efx_dfc_sagas_pack(),
    ]
}

fn assert_precon_direct_commander_legal(precon_id: &str) {
    let pack = efx_dfc_sagas_pack();
    let precon = pack
        .precons
        .iter()
        .find(|p| p.precon_id == precon_id)
        .expect("missing expected EFX precon");
    assert_eq!(precon.total_cards(), 100);
    assert_eq!(precon.commanders.len(), 1);

    let merged = merge_design_packs(std::slice::from_ref(&pack), &SpoilerPolicy::default())
        .expect("EFX pack must merge cleanly");
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander));
    let deck = precon.to_deck_list();
    let report = validate_deck_against_ruleset(&deck, &ruleset, &merged.catalog_snapshot);
    assert!(
        report.is_legal,
        "precon `{precon_id}` failed Commander legality: deck={:?}, card={:?}",
        report.deck_issues, report.card_issues
    );
}

#[test]
fn efx_pack_has_at_least_40_distinct_cards_and_unique_ids() {
    let pack = efx_dfc_sagas_pack();
    assert_eq!(pack.header.pack_id, EFX_PACK_ID);
    assert_eq!(pack.header.set_code, EFX_SET_CODE);
    assert!(
        pack.cards.len() >= 40,
        "expected >= 40 cards, got {}",
        pack.cards.len()
    );

    let names: BTreeSet<&str> = pack.cards.iter().map(|c| c.name.as_str()).collect();
    let ids: BTreeSet<&str> = pack.cards.iter().map(|c| c.card_id.as_str()).collect();
    let slots: BTreeSet<&str> = pack
        .cards
        .iter()
        .map(|c| c.collector_number.as_str())
        .collect();
    assert_eq!(names.len(), pack.cards.len());
    assert_eq!(ids.len(), pack.cards.len());
    assert_eq!(slots.len(), pack.cards.len());
    assert!(
        pack.cards
            .iter()
            .all(|c| c.card_id.as_str().starts_with("efx-"))
    );
}

#[test]
fn efx_contains_all_four_dfc_transform_commander_pairs() {
    let pack = efx_dfc_sagas_pack();
    let names: BTreeSet<&str> = pack.cards.iter().map(|c| c.name.as_str()).collect();
    for expected in [
        "Stelle, Galactic Trailblazer",
        "Stelle, Harmony Resonant",
        "Firefly, Dreamscape Stowaway",
        "SAM, Scorched Earth Armor",
        "Dan Heng, Quiet Archivist",
        "Imbibitor Lunae, Azure Sovereign",
        "March 7th, Six-Phased Scout",
        "March 7th, Swordmaster Prodigy",
    ] {
        assert!(names.contains(expected), "missing DFC face: {expected}");
    }

    let front_faces: Vec<_> = pack
        .cards
        .iter()
        .filter(|c| c.collector_number.ends_with('a'))
        .collect();
    let back_faces: Vec<_> = pack
        .cards
        .iter()
        .filter(|c| c.collector_number.ends_with('b'))
        .collect();
    assert_eq!(front_faces.len(), 4);
    assert_eq!(back_faces.len(), 4);
    assert!(
        front_faces
            .iter()
            .all(|c| c.is_legendary() && c.is_creature())
    );
    assert!(
        back_faces
            .iter()
            .all(|c| c.is_legendary() && c.is_creature())
    );
}

#[test]
fn efx_contains_three_planeswalker_commanders_with_loyalty() {
    let pack = efx_dfc_sagas_pack();
    let planeswalkers: Vec<_> = pack.cards.iter().filter(|c| c.is_planeswalker()).collect();
    assert_eq!(planeswalkers.len(), 3);
    for expected in [
        "Welt Yang, Sovereign of Black Holes",
        "Kafka, Thread of Elio's Script",
        "Aventurine, All or Nothing",
    ] {
        let pw = planeswalkers
            .iter()
            .find(|c| c.name == expected)
            .expect("missing expected planeswalker");
        assert!(pw.loyalty.unwrap_or(0) >= 4);
        assert!(pw.is_legendary());
        assert_eq!(
            pw.commander_legality,
            ef_mtg_rules::CommanderLegality::Single
        );
        assert!(pw.summon_vfx_cue_id.is_some());
        assert!(pw.rules_text.contains("can be your commander"));
    }
}

#[test]
fn efx_contains_four_iconic_lore_sagas_with_three_chapters() {
    let pack = efx_dfc_sagas_pack();
    let sagas: Vec<_> = pack
        .cards
        .iter()
        .filter(|c| c.card_types.contains(&CardType::Saga))
        .collect();
    assert_eq!(sagas.len(), 4);
    for expected in [
        "The Fall of Eternal Belobog",
        "The Ambrosial Arbor Awakening",
        "The Watchmaker's Legacy",
        "The Flame-Chase Prophecy",
    ] {
        let saga = sagas
            .iter()
            .find(|c| c.name == expected)
            .expect("missing expected saga");
        assert!(saga.card_types.contains(&CardType::Enchantment));
        assert_eq!(saga.abilities.len(), 3);
        assert!(saga.summon_vfx_cue_id.is_some());
    }
}

#[test]
fn efx_contains_modal_commands_and_iconic_spells() {
    let pack = efx_dfc_sagas_pack();
    for expected in [
        "Trailblaze Command",
        "Stellaron Hunters' Ultimatum",
        "Simulated Universe Reroll",
        "Astral Express Boarding",
    ] {
        let card = pack
            .cards
            .iter()
            .find(|c| c.name == expected)
            .expect("missing expected modal spell");
        assert!(
            card.abilities
                .iter()
                .any(|a| matches!(a, AbilitySpec::Modal { .. })),
            "expected modal ability on {expected}"
        );
        assert!(card.summon_vfx_cue_id.is_some());
    }
}

#[test]
fn efx_contains_dual_lands_path_artifacts_and_vfx_cues() {
    let pack = efx_dfc_sagas_pack();
    let lands = pack.cards.iter().filter(|c| c.is_land()).count();
    let artifacts = pack
        .cards
        .iter()
        .filter(|c| c.card_types.contains(&CardType::Artifact))
        .count();
    let vfx_cues = pack
        .cards
        .iter()
        .filter(|c| c.summon_vfx_cue_id.is_some())
        .count();
    assert!(lands >= 6, "expected >= 6 lands, got {lands}");
    assert!(artifacts >= 5, "expected >= 5 artifacts, got {artifacts}");
    assert!(vfx_cues >= 20, "expected >= 20 3D VFX cues, got {vfx_cues}");
}

#[test]
fn efx_single_pack_validates_with_zero_issues() {
    let pack = efx_dfc_sagas_pack();
    let report = validate_design_pack(&pack, &SpoilerPolicy::default());
    assert!(report.is_valid, "EFX invalid: {:?}", report.issues);
    assert!(
        report.issues.is_empty(),
        "expected zero EFX issues, got {:?}",
        report.issues
    );
    assert_eq!(report.precon_reports.len(), 2);
    assert!(report.precon_reports.iter().all(|p| p.is_legal));
}

#[test]
fn efx_balance_has_zero_power_budget_anomalies_and_zero_color_warnings() {
    let pack = efx_dfc_sagas_pack();
    let a = analyze_balance(std::slice::from_ref(&pack));
    let b = analyze_balance(std::slice::from_ref(&pack));
    assert_eq!(a.determinism_hash, b.determinism_hash);
    assert!(
        a.power_budget_anomalies.is_empty(),
        "EFX power-budget anomalies: {:?}",
        a.power_budget_anomalies
    );
    assert!(
        a.color_pie.imbalance_warnings.is_empty(),
        "EFX color-pie warnings: {:?}",
        a.color_pie.imbalance_warnings
    );
    assert_eq!(a.color_pie.counts.values().filter(|&&c| c > 0).count(), 5);
}

#[test]
fn efx_passes_spoiler_firewall_and_clean_room_lint() {
    let pack = efx_dfc_sagas_pack();
    let findings = lint_design_pack_text(&pack, &SpoilerPolicy::default());
    assert!(findings.is_empty(), "lint findings: {findings:?}");
}

#[test]
fn sam_superbreak_burn_precon_is_commander_legal() {
    assert_precon_direct_commander_legal(EFX_PRECON_SAM_ID);
}

#[test]
fn kafka_stellaron_control_precon_is_commander_legal() {
    assert_precon_direct_commander_legal(EFX_PRECON_KAFKA_ID);
}

#[test]
fn both_precons_export_valid_100_card_mtga_decklists() {
    let exports = export_precons_mtga();
    assert_eq!(exports.len(), 2);
    for id in [EFX_PRECON_SAM_ID, EFX_PRECON_KAFKA_ID] {
        let text = exports.get(id).expect("missing MTGA export");
        let parsed = parse_decklist(text).expect("valid exported decklist");
        assert_eq!(parsed.commander_count(), 1, "MTGA commander count for {id}");
        assert_eq!(
            parsed.mainboard_count(),
            99,
            "MTGA mainboard count for {id}"
        );
    }
}

#[test]
fn both_precons_export_valid_100_card_moxfield_decklists() {
    let exports = export_precons_moxfield();
    assert_eq!(exports.len(), 2);
    for id in [EFX_PRECON_SAM_ID, EFX_PRECON_KAFKA_ID] {
        let text = exports.get(id).expect("missing Moxfield export");
        assert!(text.starts_with("COMMANDER:\n"), "missing COMMANDER header");
        assert!(text.contains("\n\nDECK:\n"), "missing DECK header");
        let parsed = parse_decklist(text).expect("valid exported decklist");
        assert_eq!(
            parsed.commander_count(),
            1,
            "Moxfield commander count for {id}"
        );
        assert_eq!(
            parsed.mainboard_count(),
            99,
            "Moxfield mainboard count for {id}"
        );
    }
}

#[test]
fn efx_has_two_valid_three_phase_boss_encounters() {
    let pack = efx_dfc_sagas_pack();
    assert_eq!(pack.encounters.len(), 2);
    let ids: BTreeSet<&str> = pack
        .encounters
        .iter()
        .map(|e| e.encounter_id.as_str())
        .collect();
    assert!(ids.contains(EFX_ENCOUNTER_SAM_ID));
    assert!(ids.contains(EFX_ENCOUNTER_HUNTERS_ID));

    for enc in &pack.encounters {
        assert_eq!(enc.phases.len(), 3);
        assert_eq!(enc.phases[0].phase_number, 1);
        assert_eq!(enc.phases[1].phase_number, 2);
        assert_eq!(enc.phases[2].phase_number, 3);
        assert!(enc.phases[0].trigger_hp_bps > enc.phases[1].trigger_hp_bps);
        assert!(enc.phases[1].trigger_hp_bps > enc.phases[2].trigger_hp_bps);
        assert!(enc.arena_cue_id.is_some());
        assert!(enc.deck_ref.is_some());
    }
}

#[test]
fn efx_has_six_distinct_relics_and_equations() {
    let pack = efx_dfc_sagas_pack();
    assert_eq!(pack.relics.len(), 6);
    let ids: BTreeSet<&str> = pack.relics.iter().map(|r| r.relic_id.as_str()).collect();
    assert_eq!(ids.len(), 6);
    let equations = pack
        .relics
        .iter()
        .filter(|r| r.kind == RelicKind::Equation)
        .count();
    assert_eq!(equations, 2);
}

#[test]
fn efx_pack_json_round_trips_losslessly() {
    let pack = efx_dfc_sagas_pack();
    let json = pack.to_json_pretty().expect("serialize EFX pack");
    let decoded = DesignPack::from_json(&json).expect("deserialize EFX pack");
    assert_eq!(decoded, pack);
}

#[test]
fn seven_pack_merged_validation_has_zero_collisions_and_zero_issues() {
    let packs = all_seven_packs();
    assert_eq!(packs.len(), 7);
    let report = validate_merged_packs(
        &packs,
        &default_extended_catalog(),
        &SpoilerPolicy::default(),
    );
    assert!(report.is_valid, "7-pack merge invalid: {:?}", report.issues);
    assert!(
        report.issues.is_empty(),
        "expected zero issues across 7 packs, got {:?}",
        report.issues
    );
    assert_eq!(report.precon_reports.len(), 8);
    assert!(
        report.precon_reports.iter().all(|p| p.is_legal),
        "illegal precon in 7-pack merge: {:?}",
        report.precon_reports
    );
    assert!(report.balance.total_cards >= 212);
    assert!(report.balance.power_budget_anomalies.is_empty());
    assert!(report.balance.color_pie.imbalance_warnings.is_empty());
}

#[test]
fn seven_pack_merge_design_packs_has_unique_ids_and_slots() {
    let packs = all_seven_packs();
    let merged = merge_design_packs(&packs, &SpoilerPolicy::default())
        .expect("all 7 packs must merge without collisions");
    assert_eq!(merged.pack_ids.len(), 7);
    assert!(merged.cards.len() >= 212);
    assert_eq!(merged.precons.len(), 8);
    assert_eq!(merged.encounters.len(), 8);

    let card_ids: BTreeSet<&str> = merged
        .cards
        .iter()
        .map(|(_, c)| c.card_id.as_str())
        .collect();
    let slots: BTreeSet<(&str, &str)> = merged
        .cards
        .iter()
        .map(|(sc, c)| (sc.as_str(), c.collector_number.as_str()))
        .collect();
    assert_eq!(card_ids.len(), merged.cards.len());
    assert_eq!(slots.len(), merged.cards.len());
}

#[test]
fn seven_pack_balance_hash_is_deterministic_across_runs() {
    let packs = all_seven_packs();
    let first = analyze_balance(&packs);
    let second = analyze_balance(&packs);
    assert_eq!(first.determinism_hash, second.determinism_hash);
    assert!(first.to_markdown().contains("Design Balance Report"));
}

#[test]
fn showcase_hsr_dfc_sagas_reports_accurate_counts() {
    let showcase = showcase_hsr_dfc_sagas();
    assert_eq!(showcase.set_code, EFX_SET_CODE);
    assert_eq!(showcase.pack_id, EFX_PACK_ID);
    assert_eq!(showcase.card_count, 48);
    assert_eq!(showcase.dfc_face_count, 8);
    assert_eq!(showcase.planeswalker_count, 3);
    assert_eq!(showcase.saga_count, 4);
    assert_eq!(showcase.precon_count, 2);
    assert_eq!(showcase.encounter_count, 2);
    assert_eq!(showcase.relic_count, 6);
    assert!(showcase.pack_valid);
    assert_eq!(showcase.issue_count, 0);
    assert_eq!(showcase.mtga_line_counts.len(), 2);
    assert_eq!(showcase.moxfield_line_counts.len(), 2);
    assert!(showcase.markdown_summary.contains("48 cards"));
}

#[test]
fn showcase_json_round_trips_deterministically() {
    let a = showcase_hsr_dfc_sagas_json();
    let b = showcase_hsr_dfc_sagas_json();
    assert_eq!(a, b);
    let decoded: serde_json::Value = serde_json::from_str(&a).expect("valid showcase JSON");
    assert_eq!(decoded["set_code"], "EFX");
    assert_eq!(decoded["card_count"], 48);
    assert_eq!(decoded["pack_valid"], true);
}

#[test]
fn seven_pack_merged_cards_have_zero_duplicate_names() {
    let packs = all_seven_packs();
    let mut names = BTreeSet::new();
    for pack in &packs {
        for card in &pack.cards {
            assert!(
                names.insert(card.name.as_str()),
                "duplicate card name across 7 packs: `{}` (pack `{}`)",
                card.name,
                pack.header.pack_id
            );
        }
    }
    assert!(names.len() >= 212);
}
