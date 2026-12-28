#![forbid(unsafe_code)]

use ef_commander_live_session::{
    DeckId, SHOWCASE_SEED, all_starter_decks, run_commander_live_session_showcase,
    run_commander_live_session_showcase_json,
};

fn assert_ascii(label: &str, value: &str) {
    assert!(
        value.is_ascii(),
        "{label} must be strictly ASCII to avoid Bevy default-font tofu glyphs: {value:?}"
    );
}

#[test]
fn deck_metadata_and_card_text_are_ascii_safe() {
    let expected_names = [
        (
            DeckId::AstralExpress,
            "Astral Express - Trailblaze Skyfleet",
        ),
        (
            DeckId::BelobogCitadel,
            "Belobog Citadel - Silvermane Bastion",
        ),
        (
            DeckId::XianzhouLuofu,
            "Xianzhou Luofu - Cloud Knight Vanguard",
        ),
        (
            DeckId::PenaconyReverie,
            "Penacony Reverie - Memoryscape Nocturne",
        ),
    ];
    for (id, expected) in expected_names {
        let actual = id.display_name();
        assert_eq!(actual, expected);
        assert_ascii("DeckId::display_name", actual);
    }

    let decks = all_starter_decks();
    assert_eq!(decks.len(), 4);
    for deck in decks {
        assert_ascii("deck.name", &deck.name);
        assert_ascii("deck.plane", &deck.plane);
        assert_ascii("deck.commander_name", &deck.commander_name);
        assert_ascii("commander.name", &deck.commander.name);
        for card in &deck.main_deck {
            assert_ascii("card.name", &card.name);
            for tag in &card.types {
                assert_ascii("card.type_tag", tag);
            }
        }
    }

    assert_eq!(all_starter_decks()[1].plane, "Jarilo-VI - Belobog");
    assert_eq!(all_starter_decks()[3].plane, "Penacony - The Reverie");
}

#[test]
fn commander_showcase_snapshot_is_ascii_safe_and_deterministic() {
    let report_a = run_commander_live_session_showcase();
    let report_b = run_commander_live_session_showcase();
    assert_eq!(report_a, report_b, "showcase report must be deterministic");
    assert_eq!(report_a.seed, SHOWCASE_SEED);
    assert_eq!(report_a.decks_validated, 4);
    assert!(report_a.redaction_verified);

    let json_a = run_commander_live_session_showcase_json();
    let json_b = run_commander_live_session_showcase_json();
    assert_eq!(json_a, json_b, "showcase JSON must be byte-deterministic");
    assert_ascii("commander showcase JSON", &json_a);
}
