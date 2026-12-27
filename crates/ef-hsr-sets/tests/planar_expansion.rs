//! Integration tests for the 70-card Planar Expansion (`PE2`, `XLU`, `AMP`),
//! Herta Space Station (`HSS`), Jarilo-VI (`JVI`), and unified 356-card
//! full-descriptor HSR catalog.

use std::collections::BTreeSet;

use ef_hsr_sets::{
    ALL_HSR_RECORDS_SIZE, AMPHOREUS_SET_SIZE, CardFrameTheme, CardRarity,
    HERTA_SPACE_STATION_SET_SIZE, HsrSetCode, JARILO_VI_SET_SIZE, PENACONY_SET2_SIZE,
    PLANAR_EXPANSION_SIZE, PenaconyCardRecord, PlanarExpansionStats, PlanarSetId,
    Summon3dArchetype, XIANZHOU_LUOFU_SET_SIZE, all_hsr_card_records, all_planar_expansion_records,
    amphoreus_set, herta_space_station_set, jarilo_vi_set, penacony_set2,
    penacony_set2_designated_commanders, planar_expansion_stats, records_for_planar_set,
    xianzhou_luofu_set,
};
use ef_mtg_rules::{Color, ColorIdentity, CommanderLegality};

fn pair(first: Color, second: Color) -> ColorIdentity {
    ColorIdentity::from_color(first).union(ColorIdentity::from_color(second))
}

#[test]
fn planar_expansion_has_exact_counts_and_enemy_pair_commanders() {
    let pe2 = penacony_set2();
    let xlu = xianzhou_luofu_set();
    let amp = amphoreus_set();
    let hss = herta_space_station_set();
    let jvi = jarilo_vi_set();
    let expansion = all_planar_expansion_records();
    let all = all_hsr_card_records();
    let stats = planar_expansion_stats();

    assert_eq!(pe2.len(), PENACONY_SET2_SIZE);
    assert_eq!(pe2.len(), 30);
    assert_eq!(xlu.len(), XIANZHOU_LUOFU_SET_SIZE);
    assert_eq!(xlu.len(), 20);
    assert_eq!(amp.len(), AMPHOREUS_SET_SIZE);
    assert_eq!(amp.len(), 20);
    assert_eq!(hss.len(), HERTA_SPACE_STATION_SET_SIZE);
    assert_eq!(hss.len(), 20);
    assert_eq!(jvi.len(), JARILO_VI_SET_SIZE);
    assert_eq!(jvi.len(), 20);
    assert_eq!(expansion.len(), PLANAR_EXPANSION_SIZE);
    assert_eq!(expansion.len(), 70);
    assert_eq!(all.len(), ALL_HSR_RECORDS_SIZE);
    assert_eq!(all.len(), 356);

    assert_eq!(stats.penacony_set1_cards, 246);
    assert_eq!(stats.penacony_set2_cards, 30);
    assert_eq!(stats.penacony_set2_commanders, 5);
    assert_eq!(stats.xianzhou_luofu_cards, 20);
    assert_eq!(stats.amphoreus_cards, 20);
    assert_eq!(stats.herta_space_station_cards, 20);
    assert_eq!(stats.jarilo_vi_cards, 20);
    assert_eq!(stats.expansion_cards, 70);
    assert_eq!(stats.total_cards, 356);
    assert_eq!(stats.total_faces, 357);

    assert_eq!(records_for_planar_set(PlanarSetId::PenaconySet1).len(), 246);
    assert_eq!(records_for_planar_set(PlanarSetId::PenaconySet2), pe2);
    assert_eq!(records_for_planar_set(PlanarSetId::XianzhouLuofu), xlu);
    assert_eq!(records_for_planar_set(PlanarSetId::Amphoreus), amp);
    assert_eq!(records_for_planar_set(PlanarSetId::HertaSpaceStation), hss);
    assert_eq!(records_for_planar_set(PlanarSetId::JariloVi), jvi);

    let commanders = penacony_set2_designated_commanders();
    assert_eq!(commanders.len(), 5);

    let expected = [
        (
            "Jade, Ten Stonehearts Usurer",
            pair(Color::White, Color::Black),
        ),
        (
            "Gallagher, Hound of the Enigmata",
            pair(Color::Black, Color::Green),
        ),
        (
            "Black Swan, Memokeeper of Remembrance",
            pair(Color::Green, Color::Blue),
        ),
        (
            "Sparkle, Masked Fool of Elation",
            pair(Color::Blue, Color::Red),
        ),
        (
            "Boothill, Galaxy Ranger Outlaw",
            pair(Color::Red, Color::White),
        ),
    ];

    for (name, identity) in expected {
        let card = commanders
            .iter()
            .find(|rec| rec.spec.name == name)
            .unwrap_or_else(|| panic!("missing PE2 designated commander `{name}`"));
        assert_eq!(card.spec.rarity, CardRarity::Mythic);
        assert_eq!(card.spec.set, HsrSetCode::Pnc);
        assert_eq!(card.spec.color_identity, identity);
        assert!(card.spec.is_legendary);
        assert!(card.spec.can_be_commander);
        assert!(card.assets.is_designated_commander);
        assert!(card.assets.voice_actor_cue_id.is_some());
        assert!(card.assets.ost_stem_id.is_some());
        assert!(card.spec.ultimate.is_some());
    }
}

#[test]
fn all_356_records_have_unique_ids_collectors_faces_and_valid_card_defs() {
    let all = all_hsr_card_records();
    assert_eq!(all.len(), 356);

    let mut seen_ids = BTreeSet::new();
    let mut seen_collectors = BTreeSet::new();
    let mut seen_faces = BTreeSet::new();

    for card in &all {
        assert!(
            seen_ids.insert(card.spec.id.clone()),
            "duplicate CardDefId `{}`",
            card.spec.id
        );
        assert!(
            seen_collectors.insert(card.assets.collector_number.clone()),
            "duplicate collector_number `{}`",
            card.assets.collector_number
        );
        assert!(
            seen_faces.insert(card.spec.name.clone()),
            "duplicate face name `{}`",
            card.spec.name
        );
        if let Some(back) = &card.assets.back_face_name {
            assert!(
                seen_faces.insert(back.clone()),
                "duplicate back face `{back}`"
            );
        }

        assert!(!card.assets.vfx_preset_key.is_empty());
        assert!(!card.assets.audio_sfx_profile.is_empty());

        let def = card.to_card_def();
        assert_eq!(def.id, card.spec.id);
        assert_eq!(def.name, card.spec.name);
        assert_eq!(def.color_identity, card.spec.color_identity);
        assert_eq!(def.is_legendary, card.spec.is_legendary);
        assert_eq!(def.can_be_commander, card.spec.can_be_commander);
        assert!(!def.is_basic_land);
        if card.spec.can_be_commander {
            assert_eq!(def.commander_legality, CommanderLegality::Single);
        }
    }

    assert_eq!(seen_ids.len(), 356);
    assert_eq!(seen_collectors.len(), 356);
    assert_eq!(seen_faces.len(), 357);

    for (idx, card) in penacony_set2().iter().enumerate() {
        let n = idx + 1;
        assert_eq!(card.spec.id.as_str(), format!("pe2-{n:03}"));
        assert_eq!(card.assets.collector_number, format!("PE2-{n:03}"));
        assert_eq!(card.spec.set, HsrSetCode::Pnc);
    }
    for (idx, card) in xianzhou_luofu_set().iter().enumerate() {
        let n = idx + 1;
        assert_eq!(card.spec.id.as_str(), format!("xlu-{n:03}"));
        assert_eq!(card.assets.collector_number, format!("XLU-{n:03}"));
        assert_eq!(card.spec.set, HsrSetCode::Xlu);
    }
    for (idx, card) in amphoreus_set().iter().enumerate() {
        let n = idx + 1;
        assert_eq!(card.spec.id.as_str(), format!("amp-{n:03}"));
        assert_eq!(card.assets.collector_number, format!("AMP-{n:03}"));
        assert_eq!(card.spec.set, HsrSetCode::Amp);
    }
    for (idx, card) in herta_space_station_set().iter().enumerate() {
        let n = idx + 1;
        assert_eq!(card.spec.id.as_str(), format!("hss-{n:03}"));
        assert_eq!(card.assets.collector_number, format!("HSS-{n:03}"));
        assert_eq!(card.spec.set, HsrSetCode::Hss);
    }
    for (idx, card) in jarilo_vi_set().iter().enumerate() {
        let n = idx + 1;
        assert_eq!(card.spec.id.as_str(), format!("jvi-{n:03}"));
        assert_eq!(card.assets.collector_number, format!("JVI-{n:03}"));
        assert_eq!(card.spec.set, HsrSetCode::Jrl);
    }
}

#[test]
fn hss_and_jvi_boss_sagas_and_rarity_balance_are_valid() {
    let hss = herta_space_station_set();
    let jvi = jarilo_vi_set();

    let doomsday = hss
        .iter()
        .find(|rec| rec.spec.name == "Doomsday Beast, Star-Eater")
        .expect("missing Doomsday Beast boss card");
    let doomsday_saga = doomsday
        .spec
        .boss_saga
        .as_ref()
        .expect("Doomsday Beast must have BossPhaseSaga");
    assert_eq!(doomsday_saga.phases.len(), 2);
    assert_eq!(doomsday.assets.frame_theme, CardFrameTheme::BossSagaFrame);
    assert_eq!(
        doomsday.assets.summon_3d_archetype,
        Summon3dArchetype::BossAvatar
    );

    let cocolia = jvi
        .iter()
        .find(|rec| rec.spec.name == "Cocolia, Supreme Guardian")
        .expect("missing Cocolia boss card");
    let cocolia_saga = cocolia
        .spec
        .boss_saga
        .as_ref()
        .expect("Cocolia must have BossPhaseSaga");
    assert_eq!(cocolia_saga.phases.len(), 2);
    assert_eq!(cocolia.assets.frame_theme, CardFrameTheme::BossSagaFrame);
    assert_eq!(
        cocolia.assets.summon_3d_archetype,
        Summon3dArchetype::BossAvatar
    );

    for (label, set) in [("HSS", &hss), ("JVI", &jvi)] {
        assert_eq!(set.len(), 20, "{label} must have 20 cards");
        for rarity in [
            CardRarity::Common,
            CardRarity::Uncommon,
            CardRarity::Rare,
            CardRarity::Mythic,
        ] {
            let count = set.iter().filter(|card| card.spec.rarity == rarity).count();
            assert!(count >= 3, "{label} should have balanced {rarity:?} count");
        }
    }
}

#[test]
fn boss_sagas_and_hosiery_presets_are_properly_configured() {
    let expansion = all_planar_expansion_records();

    for boss_name in [
        "Dominicus, Choir of Balance",
        "Phantylia, the Undying",
        "Nikador, Strife Titan",
    ] {
        let boss = expansion
            .iter()
            .find(|rec| rec.spec.name == boss_name)
            .unwrap_or_else(|| panic!("missing boss `{boss_name}`"));
        let saga = boss
            .spec
            .boss_saga
            .as_ref()
            .unwrap_or_else(|| panic!("missing BossPhaseSaga on `{boss_name}`"));
        assert_eq!(saga.phases.len(), 3);
        assert_eq!(boss.assets.frame_theme, CardFrameTheme::BossSagaFrame);
        assert_eq!(
            boss.assets.summon_3d_archetype,
            Summon3dArchetype::BossAvatar
        );
    }

    for expected_hosiery_name in [
        "Jade, Ten Stonehearts Usurer",
        "Black Swan, Memokeeper of Remembrance",
        "Sparkle, Masked Fool of Elation",
        "Acheron, Emanator of Nihility",
        "Fugue, Nine-Tailed Rebirth",
        "Fu Xuan",
        "Jingliu",
        "Kafka",
        "Aglaea",
        "Castorice",
        "Cyrene",
    ] {
        let card = expansion
            .iter()
            .find(|rec| rec.spec.name == expected_hosiery_name)
            .unwrap_or_else(|| panic!("missing character `{expected_hosiery_name}`"));
        assert!(
            card.assets.hosiery_preset_key.is_some(),
            "expected hosiery preset key on `{expected_hosiery_name}`"
        );
    }

    let stats = planar_expansion_stats();
    assert!(stats.boss_saga_cards >= 5);
    assert!(stats.hosiery_tagged_expansion_cards >= 15);
}

#[test]
fn expansion_round_trips_serde_and_passes_spoiler_firewall() {
    let all = all_hsr_card_records();
    let all_json = serde_json::to_string(&all).expect("serialize all 356 records");
    let decoded_all: Vec<PenaconyCardRecord> =
        serde_json::from_str(&all_json).expect("deserialize all 356 records");
    assert_eq!(decoded_all, all);

    let stats = planar_expansion_stats();
    let stats_json = serde_json::to_string(&stats).expect("serialize expansion stats");
    let decoded_stats: PlanarExpansionStats =
        serde_json::from_str(&stats_json).expect("deserialize expansion stats");
    assert_eq!(decoded_stats, stats);

    const FORBIDDEN_TOKEN: &str = concat!("nihi", "lux");
    assert!(
        !all_json.to_ascii_lowercase().contains(FORBIDDEN_TOKEN),
        "spoiler firewall violation detected in combined HSR catalog"
    );
}

#[test]
fn all_hsr_display_labels_and_ascii_helper_are_ascii_safe() {
    let all = all_hsr_card_records();
    assert_eq!(all.len(), 356);

    for card in &all {
        let ascii_name = card.display_name_ascii();
        assert!(
            ascii_name.is_ascii(),
            "display_name_ascii for `{}` must be ASCII-only, got {:?}",
            card.spec.id,
            ascii_name
        );
        assert!(
            card.spec.rules_summary.is_ascii(),
            "rules_summary for `{}` must be ASCII-only",
            card.spec.id
        );
        if let Some(ult) = &card.spec.ultimate {
            assert!(
                ult.signature_name.is_ascii(),
                "ultimate name for `{}` must be ASCII-only",
                card.spec.id
            );
        }
        if let Some(saga) = &card.spec.boss_saga {
            for phase in &saga.phases {
                assert!(
                    phase.title.is_ascii(),
                    "boss phase title for `{}` must be ASCII-only",
                    card.spec.id
                );
            }
        }
        assert!(card.assets.collector_number.is_ascii());
        assert!(card.assets.vfx_preset_key.is_ascii());
        assert!(card.assets.audio_sfx_profile.is_ascii());
    }

    // Penacony Set 1 names have straight ASCII apostrophes (zero curly quotes).
    for card in ef_hsr_sets::penacony_full_set() {
        assert!(
            card.spec.name.is_ascii(),
            "PEN card name `{}` must be ASCII-only",
            card.spec.name
        );
    }

    // Cross-crate canonical lookup key preserved while ASCII helper normalizes middle dot.
    let dan_heng = all
        .iter()
        .find(|card| card.spec.id.as_str() == "xlu-002")
        .expect("missing xlu-002");
    assert_eq!(dan_heng.spec.name, "Dan Heng \u{00B7} Imbibitor Lunae");
    assert_eq!(
        dan_heng.display_name_ascii().as_ref(),
        "Dan Heng | Imbibitor Lunae"
    );

    assert_eq!(
        ef_hsr_sets::ascii_safe_display_text(
            "Aha\u{2019}s Blessing \u{2014} 2\u{00D7} \u{2192} win"
        ),
        "Aha's Blessing - 2x -> win"
    );
}

#[test]
fn hsr_catalog_stats_and_digest_snapshot_is_deterministic() {
    let first = all_hsr_card_records();
    let second = all_hsr_card_records();
    assert_eq!(first, second);

    let stats = planar_expansion_stats();
    let stats_json = serde_json::to_string(&stats).expect("serialize stats");
    assert!(stats_json.is_ascii());
    assert_eq!(stats.penacony_set1_cards, 246);
    assert_eq!(stats.penacony_set2_cards, 30);
    assert_eq!(stats.penacony_set2_commanders, 5);
    assert_eq!(stats.xianzhou_luofu_cards, 20);
    assert_eq!(stats.amphoreus_cards, 20);
    assert_eq!(stats.herta_space_station_cards, 20);
    assert_eq!(stats.jarilo_vi_cards, 20);
    assert_eq!(stats.expansion_cards, 70);
    assert_eq!(stats.total_cards, 356);
    assert_eq!(stats.total_faces, 357);

    // Verify deterministic ASCII display digest across all 356 records.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for card in &first {
        for b in card
            .spec
            .id
            .as_str()
            .bytes()
            .chain(std::iter::once(b':'))
            .chain(card.display_name_ascii().bytes())
            .chain(std::iter::once(b'\n'))
        {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    let mut hash_second: u64 = 0xcbf2_9ce4_8422_2325;
    for card in &second {
        for b in card
            .spec
            .id
            .as_str()
            .bytes()
            .chain(std::iter::once(b':'))
            .chain(card.display_name_ascii().bytes())
            .chain(std::iter::once(b'\n'))
        {
            hash_second ^= u64::from(b);
            hash_second = hash_second.wrapping_mul(0x0100_0000_01b3);
        }
    }
    assert_eq!(hash, hash_second);
}
