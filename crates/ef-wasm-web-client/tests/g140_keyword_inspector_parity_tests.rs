#![forbid(unsafe_code)]

//! Integration tests verifying Browser WASM keyword inspector parity with
//! Desktop `keyword_inspector_strip` across all 20 core MTG/Commander keywords.

use ef_format_ruleset_engine::DecklistVisibility;
use ef_wasm_web_client::{
    BrowserAutoPassChip, BrowserCoreKeywordId, BrowserKeywordInspectorView, BrowserLiveHudSnapshot,
    BrowserLiveSettingsAdapter, BrowserPrivacyLockIndicator, CORE_KEYWORD_COUNT,
    WasmArenaController, WasmCommand, WasmGameAction, extract_browser_core_keywords,
};

#[test]
fn browser_extracts_all_twenty_core_keywords_with_word_boundary_precision() {
    assert_eq!(CORE_KEYWORD_COUNT, 20);

    let full_text = "Flying, trample, haste, vigilance, lifelink, deathtouch, flash, ward {2}, \
        hexproof, indestructible, menace, first strike, double strike, reach, defender. \
        Scry 2, surveil 1, mill 3, goad target creature, you become the monarch.";
    let found = extract_browser_core_keywords(full_text);
    assert_eq!(found.len(), 20);
    for entry in &found {
        assert!(entry.name.is_ascii());
        assert!(entry.summary.is_ascii());
        assert!(!entry.summary.is_empty());
    }

    // Substring traps must not match.
    let traps = "A flyingfish reaches into a millstone while defenders forward the monarchy.";
    assert!(extract_browser_core_keywords(traps).is_empty());

    // Mixed case punctuation matches in canonical order.
    let mixed = "WARD {1}; Menace! (Scry 1.)";
    let ids: Vec<BrowserCoreKeywordId> = extract_browser_core_keywords(mixed)
        .into_iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(
        ids,
        vec![
            BrowserCoreKeywordId::Ward,
            BrowserCoreKeywordId::Menace,
            BrowserCoreKeywordId::Scry,
        ]
    );
}

#[test]
fn keyword_inspector_view_scrubs_ascii_tracks_visibility_and_clears() {
    let view = BrowserKeywordInspectorView::from_card_text(
        "Astral \u{2014} Sentinel",
        "Flying, vigilance, ward {2}.\nWhen it enters, scry 2 \u{2014} then become the monarch.",
    );
    assert!(view.visible);
    assert_eq!(view.card_name.as_deref(), Some("Astral - Sentinel"));
    assert!(view.rules_text.is_ascii());
    assert!(!view.rules_text.contains('\u{2014}'));
    assert_eq!(view.matched_keywords.len(), 5);

    // Vanilla rules text hides keyword strip while preserving scrubbed rules text.
    let vanilla = BrowserKeywordInspectorView::from_card_text("Scout", "Draw a card.");
    assert!(!vanilla.visible);
    assert_eq!(vanilla.card_name, None);
    assert_eq!(vanilla.rules_text, "Draw a card.");
    assert!(vanilla.matched_keywords.is_empty());

    let mut cleared = view;
    cleared.clear();
    assert!(!cleared.visible);
    assert_eq!(cleared.card_name, None);
    assert!(cleared.rules_text.is_empty());
    assert!(cleared.matched_keywords.is_empty());
}

#[test]
fn live_controller_inspect_and_hover_bridge_into_browser_hud_snapshot() {
    let mut ctrl = WasmArenaController::new();
    let _ = ctrl.handle_command(WasmCommand::StartSoloCommander {
        player_name: "Trailblazer".to_owned(),
        deck_id: "astral_express".to_owned(),
        bot_count: 3,
        seed: 42,
    });
    let _ = ctrl.handle_command(WasmCommand::GameAction(
        serde_json::to_value(WasmGameAction::KeepHand {
            bottom_card_ids: Vec::new(),
        })
        .expect("serialize keep hand"),
    ));

    let snap = ctrl.snapshot();
    let tabletop = snap.tabletop.as_ref().expect("tabletop active");
    let target_card = tabletop
        .commander_cards
        .first()
        .or_else(|| tabletop.hand_cards.first())
        .expect("visible card available");
    let card_id = target_card.object_id;

    // InspectCard populates inspected_card.keyword_inspector.
    let after_inspect = ctrl.handle_command(WasmCommand::InspectCard {
        card_id,
        depth: None,
    });
    let inspected = after_inspect
        .inspected_card
        .as_ref()
        .expect("inspected card populated");
    assert!(inspected.keyword_inspector.rules_text.is_ascii());
    assert!(!inspected.keyword_inspector.rules_text.is_empty());

    // HoverHandCard populates tabletop.hover_preview.keyword_inspector.
    let after_hover = ctrl.handle_command(WasmCommand::HoverHandCard {
        card_id: Some(card_id),
    });
    let hover = after_hover
        .tabletop
        .as_ref()
        .and_then(|t| t.hover_preview.as_ref())
        .expect("hover preview populated");
    assert_eq!(hover.keyword_inspector, inspected.keyword_inspector);

    // Bridge into BrowserLiveHudSnapshot and verify digest determinism and update on clear.
    let mut hud_a = BrowserLiveHudSnapshot::build(
        BrowserLiveSettingsAdapter::default(),
        BrowserPrivacyLockIndicator::from_visibility(DecklistVisibility::Closed, false),
        BrowserAutoPassChip::default(),
    );
    let base_digest = hud_a.digest_fnv1a;
    let mut hud_b = hud_a.clone();

    hud_a.with_inspected_card(Some(inspected));
    hud_b.with_hover_preview(Some(hover));
    assert_eq!(hud_a, hud_b);
    assert_eq!(hud_a.digest_fnv1a, hud_b.digest_fnv1a);
    assert_ne!(hud_a.digest_fnv1a, base_digest);

    // JSON round-trip preserves keyword inspector payload.
    let json = serde_json::to_string(&hud_a).expect("serialize hud");
    let decoded: BrowserLiveHudSnapshot = serde_json::from_str(&json).expect("deserialize hud");
    assert_eq!(decoded, hud_a);

    // Legacy JSON without keyword_inspector deserializes cleanly to default hidden state.
    let mut value: serde_json::Value = serde_json::from_str(&json).expect("parse value");
    let obj = value.as_object_mut().expect("object");
    let _ = obj.remove("keyword_inspector");
    let legacy: BrowserLiveHudSnapshot =
        serde_json::from_value(value).expect("legacy hud deserializes");
    assert!(!legacy.keyword_inspector.visible);
    assert!(legacy.keyword_inspector.rules_text.is_empty());

    // Clearing restores base digest.
    hud_a.with_inspected_card(None);
    assert_eq!(hud_a.digest_fnv1a, base_digest);
}
