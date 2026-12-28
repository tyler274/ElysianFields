#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_design_workbench::{
    CardType, DesignPack, LintSeverity, SpoilerPolicy, analyze_balance, lint_design_pack_text,
    merge_design_packs,
};
use ef_hsr_set_amphoreus_cosmos::{amphoreus_flamechase_pack, cosmic_paths_pack};
use ef_hsr_set_dfc_sagas::{
    efx_dfc_sagas_pack, efx_metadata_index, efx_synergy_counts, showcase_hsr_dfc_sagas_json,
};
use ef_hsr_set_herta_belobog::{belobog_jarilo_pack, herta_space_station_pack};
use ef_hsr_set_luofu_penacony::{penacony_reverie_pack, xianzhou_luofu_pack};
use ef_mtg_rules::{Color, CommanderLegality};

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

fn spoiler_needle() -> String {
    ["ni", "hi", "lux"].concat()
}

fn assert_ascii(label: &str, text: &str) {
    assert!(
        text.is_ascii(),
        "non-ASCII character detected in {label}: {text:?}"
    );
}

#[test]
fn efx_all_display_oracle_flavor_and_metadata_fields_are_pure_ascii() {
    let pack = efx_dfc_sagas_pack();
    assert_ascii("header.pack_id", &pack.header.pack_id);
    assert_ascii("header.set_code", &pack.header.set_code);
    assert_ascii("header.title", &pack.header.title);
    assert_ascii("header.planet_arc", &pack.header.planet_arc);
    assert_ascii("header.version", &pack.header.version);
    assert_ascii("header.author_lane", &pack.header.author_lane);

    for card in &pack.cards {
        let id = card.card_id.as_str();
        assert_ascii(&format!("{id}.collector_number"), &card.collector_number);
        assert_ascii(&format!("{id}.name"), &card.name);
        assert_ascii(&format!("{id}.rules_text"), &card.rules_text);
        assert_ascii(&format!("{id}.flavor_text"), &card.flavor_text);
        assert_ascii(&format!("{id}.art_prompt"), &card.art_prompt);
        if let Some(cue) = &card.summon_vfx_cue_id {
            assert_ascii(&format!("{id}.summon_vfx_cue_id"), cue);
        }
        for kw in &card.keywords {
            assert_ascii(&format!("{id}.keyword"), kw);
        }
        for st in &card.subtypes {
            assert_ascii(&format!("{id}.subtype"), st);
        }
    }

    for precon in &pack.precons {
        let id = &precon.precon_id;
        assert_ascii(&format!("{id}.title"), &precon.title);
        assert_ascii(&format!("{id}.archetype_tag"), &precon.archetype_tag);
        assert_ascii(&format!("{id}.strategy_guide"), &precon.strategy_guide);
    }

    for enc in &pack.encounters {
        let id = &enc.encounter_id;
        assert_ascii(&format!("{id}.title"), &enc.title);
        assert_ascii(&format!("{id}.boss_name"), &enc.boss_name);
        for phase in &enc.phases {
            assert_ascii(&format!("{id}.p{}.title", phase.phase_number), &phase.title);
            assert_ascii(
                &format!("{id}.p{}.modifier", phase.phase_number),
                &phase.modifier_summary,
            );
            assert_ascii(
                &format!("{id}.p{}.music", phase.phase_number),
                &phase.music_stem_cue,
            );
        }
    }

    for relic in &pack.relics {
        let id = &relic.relic_id;
        assert_ascii(&format!("{id}.title"), &relic.title);
        assert_ascii(&format!("{id}.effect"), &relic.effect_summary);
        assert_ascii(&format!("{id}.flavor"), &relic.flavor_text);
        assert_ascii(&format!("{id}.hook"), &relic.hook_id);
    }

    let meta_json = serde_json::to_string(&efx_metadata_index()).expect("serialize meta index");
    assert_ascii("efx_metadata_index.json", &meta_json);
    let showcase_json = showcase_hsr_dfc_sagas_json();
    assert_ascii("showcase_hsr_dfc_sagas_json", &showcase_json);
}

#[test]
fn seven_set_color_pie_balance_stays_within_commander_bounds() {
    let packs = all_seven_packs();
    let expected_codes = ["HSS", "BLB", "XLF", "PNC", "AMP", "COS", "EFX"];
    let actual_codes: Vec<&str> = packs.iter().map(|p| p.header.set_code.as_str()).collect();
    assert_eq!(actual_codes, expected_codes);

    for pack in &packs {
        let report = analyze_balance(std::slice::from_ref(pack));
        assert!(
            report.color_pie.imbalance_warnings.is_empty(),
            "set {} emitted color-pie warnings: {:?}",
            pack.header.set_code,
            report.color_pie.imbalance_warnings
        );
        for color in Color::ALL {
            let key = color.code().to_string();
            let count = report.color_pie.counts.get(&key).copied().unwrap_or(0);
            assert!(
                count > 0,
                "set {} is missing color {key}",
                pack.header.set_code,
            );
        }
    }

    let combined = analyze_balance(&packs);
    assert!(combined.color_pie.imbalance_warnings.is_empty());
    for color in Color::ALL {
        let key = color.code().to_string();
        let bps = combined
            .color_pie
            .shares_bps
            .get(&key)
            .copied()
            .unwrap_or(0);
        assert!(
            (1_200..=2_800).contains(&bps),
            "7-set color {key} share {bps} bps outside 12.00%..=28.00% band",
        );
    }
}

#[test]
fn seven_set_mana_curve_and_power_budget_bounds_hold() {
    let packs = all_seven_packs();
    let combined = analyze_balance(&packs);

    assert_eq!(combined.total_cards, 220);
    assert_eq!(combined.total_precons, 8);
    assert_eq!(combined.total_encounters, 8);
    assert_eq!(combined.total_relics, 32);

    let avg = combined.mana_curve.avg_mana_value_x100;
    assert!(
        (250..=400).contains(&avg),
        "7-set avg non-land MV {avg} (x100) outside target band 2.50..=4.00"
    );

    // Core Commander curve buckets MV 2..=5 must be heavily populated;
    // MV 1 currently has only 2 set-native cards (precons backfill Turn-1 plays via staples).
    let mv1_count = combined
        .mana_curve
        .curve_counts
        .get(&1)
        .copied()
        .unwrap_or(0);
    assert!(
        mv1_count >= 2,
        "7-set curve bucket MV 1 regressed: {mv1_count}"
    );
    for mv in 2..=5 {
        let count = combined
            .mana_curve
            .curve_counts
            .get(&mv)
            .copied()
            .unwrap_or(0);
        assert!(
            count >= 10,
            "7-set curve bucket MV {mv} underpopulated: {count}"
        );
    }

    for pack in &packs {
        for card in &pack.cards {
            if card.is_land() {
                assert_eq!(
                    card.mana_value(),
                    0,
                    "land {} ({}) must have MV 0",
                    card.name,
                    card.card_id.as_str()
                );
            } else {
                assert!(
                    card.mana_value() <= 10,
                    "non-land {} ({}) exceeds MV cap 10: {}",
                    card.name,
                    card.card_id.as_str(),
                    card.mana_value()
                );
            }
            assert!(
                card.mana_cost
                    .color_identity()
                    .is_subset_of(card.color_identity),
                "card {} ({}) has mana cost colors outside declared color_identity",
                card.name,
                card.card_id.as_str()
            );
        }
    }

    assert!(
        combined
            .power_budget_anomalies
            .iter()
            .all(|a| a.severity != LintSeverity::Error),
        "severe power-budget error detected: {:?}",
        combined.power_budget_anomalies
    );
    assert!(
        combined.power_budget_anomalies.is_empty(),
        "unexpected power-budget anomalies across 7 sets: {:?}",
        combined.power_budget_anomalies
    );
}

#[test]
fn seven_set_commander_legality_and_collector_uniqueness_hold() {
    let packs = all_seven_packs();
    let mut ids = BTreeSet::new();
    let mut slots = BTreeSet::new();
    let mut names = BTreeSet::new();

    for pack in &packs {
        let set_code = pack.header.set_code.as_str();
        for card in &pack.cards {
            assert!(
                ids.insert(card.card_id.as_str().to_owned()),
                "duplicate card_id across 7 sets: {}",
                card.card_id.as_str()
            );
            assert!(
                slots.insert((set_code.to_owned(), card.collector_number.clone())),
                "duplicate collector slot ({set_code}, {})",
                card.collector_number
            );
            assert!(
                names.insert(card.name.clone()),
                "duplicate card name across 7 sets: {}",
                card.name
            );

            let is_back_face = card.collector_number.ends_with('b');
            if is_back_face {
                assert_eq!(
                    card.commander_legality,
                    CommanderLegality::NotEligible,
                    "DFC back face {} must not be Commander-eligible",
                    card.name
                );
            }

            if card.commander_legality == CommanderLegality::Single {
                assert!(
                    card.is_legendary(),
                    "commander-eligible card {} must be Legendary",
                    card.name
                );
                let pw_allowed = card.is_planeswalker()
                    && card
                        .rules_text
                        .to_ascii_lowercase()
                        .contains("can be your commander");
                assert!(
                    card.is_creature() || pw_allowed,
                    "commander-eligible card {} must be Creature or explicit PW commander",
                    card.name
                );
            }

            if card.is_land() || card.card_types.contains(&CardType::Saga) {
                assert_eq!(
                    card.commander_legality,
                    CommanderLegality::NotEligible,
                    "land/saga {} must not be Commander-eligible",
                    card.name
                );
            }
        }
    }

    assert_eq!(ids.len(), 220);
    assert_eq!(slots.len(), 220);
    assert_eq!(names.len(), 220);
}

#[test]
fn seven_set_spoiler_firewall_has_zero_leaks_and_blocks_injected_leak() {
    let packs = all_seven_packs();
    let needle = spoiler_needle();
    let policy = SpoilerPolicy {
        max_allowed_book: 4,
        custom_blocked_terms: Vec::new(),
        enforce_clean_room: true,
    };

    for pack in &packs {
        let findings = lint_design_pack_text(pack, &policy);
        assert!(
            findings.is_empty(),
            "set {} failed spoiler/clean-room lint: {findings:?}",
            pack.header.set_code
        );

        let serialized = pack.to_json_pretty().expect("serialize pack");
        assert!(
            !serialized.to_ascii_lowercase().contains(&needle),
            "forbidden late-arc spoiler token leaked in set {}",
            pack.header.set_code
        );
    }

    // Negative test: verify SpoilerPolicy catches an injected late-arc spoiler token.
    let mut poisoned = efx_dfc_sagas_pack();
    poisoned.cards[0].flavor_text = format!("Echo of {needle} lingers here.");
    let findings = lint_design_pack_text(&poisoned, &policy);
    assert!(
        findings.iter().any(|f| f.severity == LintSeverity::Error),
        "SpoilerPolicy must reject injected late-arc spoiler token"
    );
}

#[test]
fn efx_metadata_index_and_seven_set_digest_are_complete_and_deterministic() {
    let index_a = efx_metadata_index();
    let index_b = efx_metadata_index();
    assert_eq!(index_a, index_b);
    assert_eq!(index_a.len(), 48);

    let counts_a = efx_synergy_counts();
    let counts_b = efx_synergy_counts();
    assert_eq!(counts_a, counts_b);

    for meta in &index_a {
        assert!(
            !meta.synergy_tags.is_empty(),
            "empty tags for {}",
            meta.card_id
        );
        let mut sorted = meta.synergy_tags.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(
            meta.synergy_tags, sorted,
            "unsorted/dup tags for {}",
            meta.card_id
        );
        assert!(
            (1..=4).contains(&meta.min_spoiler_book),
            "spoiler book out of range for {}",
            meta.card_id
        );
    }

    for required_tag in [
        "dfc",
        "planeswalker",
        "saga",
        "modal",
        "equipment",
        "superbreak",
        "removal",
        "draw",
        "ramp",
        "treasure",
        "shield",
        "stun",
        "surveil",
    ] {
        assert!(
            counts_a.get(required_tag).copied().unwrap_or(0) > 0,
            "missing expected EFX synergy tag: {required_tag}"
        );
    }

    let packs = all_seven_packs();
    let bal_a = analyze_balance(&packs);
    let bal_b = analyze_balance(&packs);
    assert_eq!(bal_a, bal_b);
    assert_eq!(bal_a.determinism_hash, bal_b.determinism_hash);
    assert_ne!(bal_a.determinism_hash, 0);

    let merged_a = merge_design_packs(&packs, &SpoilerPolicy::default()).expect("7-pack merge A");
    let merged_b = merge_design_packs(&packs, &SpoilerPolicy::default()).expect("7-pack merge B");
    assert_eq!(
        merged_a.report.balance.determinism_hash,
        merged_b.report.balance.determinism_hash
    );
    assert_eq!(merged_a.cards.len(), 220);
}
