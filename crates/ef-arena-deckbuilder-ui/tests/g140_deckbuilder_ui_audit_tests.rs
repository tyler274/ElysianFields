//! Regression tests for the `ef-arena-deckbuilder-ui` hardening audit.

#![forbid(unsafe_code)]

use ef_arena_deckbuilder_ui::state::MAX_DECKBUILDER_DIAG_BYTES;
use ef_arena_deckbuilder_ui::{
    CardLegalityBadge, DeckPaneSection, DeckbuilderAction, DeckbuilderInput, DeckbuilderState,
    FormatId, LobbyRole, SavedDeckRecord, sample_deckbuilder_catalog,
};
use ef_mtg_deckbuilder::{DeckEntry, DeckList};

fn make_admin_state(format: FormatId) -> DeckbuilderState {
    DeckbuilderState::new(
        sample_deckbuilder_catalog(),
        format,
        "audit-pod",
        LobbyRole::Admin,
    )
}

#[test]
fn count_all_copies_saturates_without_overflow_panic() {
    let mut state = make_admin_state(FormatId::Sandbox);
    state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Sol Ring".to_owned(),
        quantity: u32::MAX,
    });
    state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Sideboard,
        card_name: "Sol Ring".to_owned(),
        quantity: 4,
    });

    let row = state
        .collection_rows()
        .into_iter()
        .find(|r| r.name == "Sol Ring")
        .expect("Sol Ring must be present in catalog");
    assert_eq!(row.copies_in_deck, u32::MAX);
}

#[test]
fn load_saved_deck_without_rule0_snapshot_resets_stale_overrides_and_errors() {
    let mut state = make_admin_state(FormatId::Commander);
    state.apply(DeckbuilderInput::Rule0AddHouseBanned {
        card_name: "Sol Ring".to_owned(),
    });
    state.apply(DeckbuilderInput::ImportMtgaText {
        text: "bad\u{2014}line".to_owned(),
    });
    assert!(state.rule0_editor.overrides.is_house_banned("Sol Ring"));
    assert!(state.last_error.is_some());

    // Insert a saved deck with rule0_snapshot = None directly into the store.
    let mut deck = DeckList::new();
    deck.name = Some("Clean Standard".to_owned());
    deck.deck.push(DeckEntry::new(4, "Lightning Bolt"));
    let rec = SavedDeckRecord::new(
        "clean-standard".to_owned(),
        "Clean Standard".to_owned(),
        FormatId::Standard,
        deck,
        None,
    );
    state.saved_decks.decks.insert(rec.id.clone(), rec);
    state.import_warnings.push("stale warning".to_owned());

    state.apply(DeckbuilderInput::LoadSavedDeck {
        deck_id: "clean-standard".to_owned(),
    });

    assert_eq!(state.format, FormatId::Standard);
    assert!(!state.rule0_editor.overrides.is_house_banned("Sol Ring"));
    assert_eq!(state.rule0_editor.overrides.copy_limit, Some(4));
    assert!(state.last_error.is_none());
    assert!(state.import_warnings.is_empty());
    assert!(state.detected_import_format.is_none());
    assert!(!state.rule0_editor.has_uncommitted_changes);
}

#[test]
fn diagnostics_are_pure_ascii_bounded_and_cleared_on_format_switch() {
    let mut state = make_admin_state(FormatId::Commander);
    let oversized_bad = format!("0\n\u{2014}{}", "X".repeat(500));
    let actions = state.apply(DeckbuilderInput::ImportMtgaText {
        text: oversized_bad,
    });
    let msg = match &actions[0] {
        DeckbuilderAction::ImportFailed { message, .. } => message,
        other => panic!("expected ImportFailed, got {other:?}"),
    };
    assert!(msg.is_ascii());
    assert!(msg.len() <= MAX_DECKBUILDER_DIAG_BYTES);
    assert!(!msg.contains('\n'));
    assert!(state.last_error.is_some());

    // Operation failure with non-ASCII deck ID is scrubbed and bounded.
    let op_actions = state.apply(DeckbuilderInput::LoadSavedDeck {
        deck_id: format!("missing\u{2014}\n{}", "Y".repeat(400)),
    });
    let op_msg = match &op_actions[0] {
        DeckbuilderAction::OperationFailed { message } => message,
        other => panic!("expected OperationFailed, got {other:?}"),
    };
    assert!(op_msg.is_ascii());
    assert!(op_msg.len() <= MAX_DECKBUILDER_DIAG_BYTES);
    assert!(!op_msg.contains('\n'));

    // Switching format clears stale error banner.
    state.apply(DeckbuilderInput::SelectFormat {
        format: FormatId::Modern,
    });
    assert!(state.last_error.is_none());
}

#[test]
fn rule0_unban_does_not_mask_copy_limit_violation_badge() {
    let mut state = make_admin_state(FormatId::Commander);
    state.apply(DeckbuilderInput::SetCommander {
        card_name: "Sunday, Harmonious Choir".to_owned(),
    });
    state.apply(DeckbuilderInput::Rule0AddUnbanned {
        card_name: "Mana Crypt".to_owned(),
    });
    state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Mana Crypt".to_owned(),
        quantity: 2,
    });

    assert!(!state.legality.is_legal);
    assert_eq!(
        state.legality.badge_for("Mana Crypt"),
        CardLegalityBadge::Restricted
    );
}
