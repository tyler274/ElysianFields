//! Integration tests for the full 246-card (247-face) Penacony (`PEN`) draft set
//! and deterministic 4-player Commander Draft pod simulator.

use std::collections::BTreeSet;

use ef_hsr_sets::penacony_full::penacony_designated_commanders as penacony_full_commanders;
use ef_hsr_sets::{
    CardFrameTheme, CardRarity, DraftPodReport, PENACONY_DRAFT_DECK_SIZE,
    PENACONY_DRAFT_LEFTOVER_CARDS, PENACONY_FACE_COUNT, PENACONY_SET_SIZE, PenaconyCardRecord,
    Summon3dArchetype, penacony_full_set, penacony_set_stats, simulate_penacony_draft,
};
use ef_mtg_rules::{Color, ColorIdentity, CommanderLegality};

fn pair(first: Color, second: Color) -> ColorIdentity {
    ColorIdentity::from_color(first).union(ColorIdentity::from_color(second))
}

#[test]
fn penacony_full_set_has_exact_card_face_rarity_and_color_counts() {
    let cards = penacony_full_set();
    assert_eq!(cards.len(), PENACONY_SET_SIZE);
    assert_eq!(cards.len(), 246);

    let total_faces: usize = cards.iter().map(PenaconyCardRecord::face_count).sum();
    assert_eq!(total_faces, PENACONY_FACE_COUNT);
    assert_eq!(total_faces, 247);

    let stats = penacony_set_stats();
    assert_eq!(stats.total_cards, 246);
    assert_eq!(stats.total_faces, 247);
    assert_eq!(stats.designated_commanders, 5);
    assert_eq!(stats.double_faced_cards, 1);

    assert_eq!(stats.common.total(), 100);
    assert_eq!(stats.common.white, 18);
    assert_eq!(stats.common.blue, 18);
    assert_eq!(stats.common.black, 18);
    assert_eq!(stats.common.red, 18);
    assert_eq!(stats.common.green, 18);
    assert_eq!(stats.common.colorless, 10);
    assert_eq!(stats.common.bicolor, 0);

    assert_eq!(stats.uncommon.total(), 80);
    assert_eq!(stats.uncommon.white, 11);
    assert_eq!(stats.uncommon.blue, 11);
    assert_eq!(stats.uncommon.black, 11);
    assert_eq!(stats.uncommon.red, 11);
    assert_eq!(stats.uncommon.green, 11);
    assert_eq!(stats.uncommon.colorless, 15);
    assert_eq!(stats.uncommon.bicolor, 10);

    assert_eq!(stats.rare.total(), 50);
    assert_eq!(stats.rare.white, 6);
    assert_eq!(stats.rare.blue, 6);
    assert_eq!(stats.rare.black, 6);
    assert_eq!(stats.rare.red, 6);
    assert_eq!(stats.rare.green, 6);
    assert_eq!(stats.rare.colorless, 10);
    assert_eq!(stats.rare.bicolor, 10);

    assert_eq!(stats.mythic.total(), 16);
}

#[test]
fn penacony_commanders_and_firefly_dfc_are_configured_correctly() {
    let commanders = penacony_full_commanders();
    assert_eq!(commanders.len(), 5);

    let expected = [
        ("Sunday of the Oak Family", pair(Color::White, Color::Blue)),
        ("Aventurine of Stratagems", pair(Color::Blue, Color::Black)),
        ("Stellaron Hunter Firefly", pair(Color::Black, Color::Red)),
        ("Duke Ifrit Inferno", pair(Color::Red, Color::Green)),
        ("Robin, Voice of Harmony", pair(Color::Green, Color::White)),
    ];

    for (name, identity) in expected {
        let card = commanders
            .iter()
            .find(|rec| rec.spec.name == name)
            .unwrap_or_else(|| panic!("missing designated commander `{name}`"));
        assert_eq!(card.spec.rarity, CardRarity::Mythic);
        assert_eq!(card.spec.color_identity, identity);
        assert!(card.spec.is_legendary);
        assert!(card.spec.can_be_commander);
        assert!(card.assets.is_designated_commander);
        assert!(card.assets.ost_stem_id.is_some());
        assert!(card.assets.voice_actor_cue_id.is_some());
    }

    let firefly = commanders
        .iter()
        .find(|rec| rec.spec.name == "Stellaron Hunter Firefly")
        .expect("Firefly DFC must exist");
    assert_eq!(
        firefly.assets.back_face_name.as_deref(),
        Some("Stellaron Hunter SAM")
    );
    assert_eq!(firefly.face_count(), 2);
    assert_eq!(firefly.assets.frame_theme, CardFrameTheme::DreamscapeDfc);
    assert_eq!(
        firefly.assets.summon_3d_archetype,
        Summon3dArchetype::BossAvatar
    );

    let cards = penacony_full_set();
    let hosiery_tagged = cards
        .iter()
        .filter(|rec| rec.assets.hosiery_preset_key.is_some())
        .count();
    assert!(
        hosiery_tagged >= 10,
        "expected relevant Penacony character cards to carry hosiery preset keys, got {hosiery_tagged}"
    );
}

#[test]
fn all_penacony_ids_collector_numbers_names_and_card_defs_are_unique_and_valid() {
    let cards = penacony_full_set();
    let mut seen_ids = BTreeSet::new();
    let mut seen_collectors = BTreeSet::new();
    let mut seen_faces = BTreeSet::new();

    for (idx, card) in cards.iter().enumerate() {
        let expected_num = idx + 1;
        let expected_id = format!("pen-{expected_num:03}");
        let expected_collector = format!("PEN-{expected_num:03}");

        assert_eq!(card.spec.id.as_str(), expected_id);
        assert_eq!(card.assets.collector_number, expected_collector);
        assert!(
            seen_ids.insert(card.spec.id.clone()),
            "duplicate id {}",
            card.spec.id
        );
        assert!(
            seen_collectors.insert(card.assets.collector_number.clone()),
            "duplicate collector {}",
            card.assets.collector_number
        );
        assert!(
            seen_faces.insert(card.spec.name.clone()),
            "duplicate face name {}",
            card.spec.name
        );
        if let Some(back) = &card.assets.back_face_name {
            assert!(
                seen_faces.insert(back.clone()),
                "duplicate back face {back}"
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

    assert_eq!(seen_faces.len(), 247);
}

#[test]
fn draft_simulator_is_deterministic_and_builds_legal_60_card_decks() {
    let seed = 0x5045_4e41_434f_4e59_u64;
    let first = simulate_penacony_draft(seed).expect("draft run 1 should succeed");
    let second = simulate_penacony_draft(seed).expect("draft run 2 should succeed");
    let alternate = simulate_penacony_draft(seed ^ 0x1234_5678).expect("alt draft should succeed");

    assert_eq!(first, second);
    assert_eq!(first.draft_hash, second.draft_hash);
    assert_ne!(first.draft_hash, alternate.draft_hash);

    assert_eq!(first.total_pool_size, 241);
    assert_eq!(first.total_drafted_cards, 240);
    assert_eq!(first.leftover_card_ids.len(), PENACONY_DRAFT_LEFTOVER_CARDS);
    assert_eq!(first.seats.len(), 4);

    let mut all_seen_non_commanders = BTreeSet::new();
    let mut all_commanders = BTreeSet::new();

    for seat in &first.seats {
        assert_eq!(seat.drafted_pool_size, 60);
        assert_eq!(seat.drafted_pool_ids.len(), 60);
        assert_eq!(
            seat.on_color_drafted_count + seat.off_color_drafted_count,
            60
        );
        assert_eq!(seat.deck_total_size, PENACONY_DRAFT_DECK_SIZE);
        assert_eq!(seat.deck_main_cards.len(), 59);
        assert!(seat.is_legal_commander_deck);
        assert!(all_commanders.insert(seat.commander_id.clone()));

        let mut seen_non_basics = BTreeSet::new();
        let _ = seen_non_basics.insert(seat.deck_commander.id.clone());
        for card in &seat.deck_main_cards {
            assert!(
                card.color_identity
                    .is_subset_of(seat.commander_color_identity)
            );
            if !card.is_basic_land {
                assert!(seen_non_basics.insert(card.id.clone()));
            }
        }

        for id in &seat.drafted_pool_ids {
            assert!(
                all_seen_non_commanders.insert(id.clone()),
                "drafted card {id} appeared in multiple seats"
            );
        }
    }

    for leftover in &first.leftover_card_ids {
        assert!(all_seen_non_commanders.insert(leftover.clone()));
    }
    assert_eq!(all_seen_non_commanders.len(), 241);
}

#[test]
fn penacony_set_and_draft_report_round_trip_serde_and_spoiler_firewall() {
    let cards = penacony_full_set();
    let cards_json = serde_json::to_string(&cards).expect("serialize full set");
    let decoded_cards: Vec<PenaconyCardRecord> =
        serde_json::from_str(&cards_json).expect("deserialize full set");
    assert_eq!(decoded_cards, cards);

    let report = simulate_penacony_draft(42).expect("simulate draft");
    let report_json = serde_json::to_string(&report).expect("serialize draft report");
    let decoded_report: DraftPodReport =
        serde_json::from_str(&report_json).expect("deserialize draft report");
    assert_eq!(decoded_report, report);

    const FORBIDDEN_TOKEN: &str = concat!("nihi", "lux");
    assert!(
        !cards_json.to_ascii_lowercase().contains(FORBIDDEN_TOKEN),
        "spoiler firewall violation detected in PEN full set"
    );
}
