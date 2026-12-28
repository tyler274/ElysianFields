//! G146 E2E coverage for `ef-arena-deckbuilder-ui`: control/invisible/BiDi
//! sanitization across card lookup keys, search queries, and saved deck names.

#![forbid(unsafe_code)]

use ef_arena_deckbuilder_ui::{
    DeckbuilderInput, DeckbuilderState, DeckbuilderUiError, FormatId, LobbyRole, SavedDeckStore,
    normalize_card_key, sample_deckbuilder_catalog,
};
use ef_mtg_deckbuilder::DeckList;

#[test]
fn deckbuilder_strips_control_and_bidi_from_keys_search_and_saved_names() {
    assert_eq!(
        normalize_card_key("  Sol\u{200B} Ring\u{202E}\u{0007}\u{FEFF}  "),
        "sol ring"
    );

    let mut state = DeckbuilderState::new(
        sample_deckbuilder_catalog(),
        FormatId::Commander,
        "g146-pod",
        LobbyRole::Admin,
    );
    state.apply(DeckbuilderInput::Rule0AddHouseBanned {
        card_name: "Sol\u{200B} Ring\u{202E}".to_owned(),
    });
    assert!(state.rule0_editor.overrides.is_house_banned("Sol Ring"));

    state.apply(DeckbuilderInput::SetSearchText {
        text: "Sol\u{200B}\u{00AD}\u{202E} Ring\x1b".to_owned(),
    });
    assert_eq!(state.filter.search_text, "Sol Ring");

    let mut store = SavedDeckStore::new();
    let err = store
        .upsert(
            None,
            "\u{200B}\u{202E}\u{FEFF}\x07  ",
            FormatId::Commander,
            DeckList::new(),
            None,
        )
        .expect_err("invisible-only deck name must fail closed");
    assert!(matches!(err, DeckbuilderUiError::EmptyDeckName));

    let saved = store
        .upsert(
            None,
            "March\u{200B} Control\u{202E}\n",
            FormatId::Commander,
            DeckList::new(),
            None,
        )
        .expect("sanitized name should save");
    assert_eq!(saved.name, "March Control");

    let renamed = store
        .rename(&saved.id, "March\u{00AD} Tempo\u{2066}")
        .expect("sanitized rename should succeed");
    assert_eq!(renamed.name, "March Tempo");

    let dup = store
        .duplicate(&saved.id, "Copy\u{200F}\x00 Deck")
        .expect("sanitized duplicate should succeed");
    assert_eq!(dup.name, "Copy Deck");
}
