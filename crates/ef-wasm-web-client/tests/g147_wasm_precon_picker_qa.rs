//! Offline Browser WASM QA tests for loading all six strictly legal 100-card Commander
//! precons into the Deckbuilder via `load_precon` controller dispatch.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_commander_deck_compiler::commander_archetype_precons;
use ef_wasm_web_client::{ToastLevel, WasmArenaController, WasmScreen, WasmSnapshot};

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn all_six_precons_load_strictly_legal_100_card_decks_deterministically() {
    let precons = commander_archetype_precons();
    assert_eq!(precons.len(), 6);

    let mut seen_ids = BTreeSet::new();
    let mut seen_import_texts = BTreeSet::new();

    for (idx, spec) in precons.iter().enumerate() {
        let mut ctrl_by_id = WasmArenaController::new();
        let raw_id = format!(
            "{{\"cmd\":\"load_precon\",\"precon_id\":\"{}\"}}",
            spec.archetype_id
        );
        let json_a = ctrl_by_id.handle_command_json(&raw_id);
        let snap_a: WasmSnapshot = serde_json::from_str(&json_a).expect("parse snap_a");

        assert_eq!(snap_a.screen, WasmScreen::Deckbuilder);
        assert_eq!(snap_a.deckbuilder.total_cards, 100, "{}", spec.archetype_id);
        assert!(snap_a.deckbuilder.is_legal, "{}", spec.archetype_id);
        assert_eq!(snap_a.deckbuilder.issue_count, 0, "{}", spec.archetype_id);
        assert_eq!(snap_a.deckbuilder.commanders.len(), 1);
        assert!(
            snap_a
                .deckbuilder
                .analytics
                .as_ref()
                .expect("analytics")
                .mana_curve
                .iter()
                .sum::<u32>()
                > 0
        );
        assert_eq!(
            snap_a.last_status,
            format!("precon_loaded:{}", spec.archetype_id)
        );
        assert!(seen_ids.insert(spec.archetype_id.to_owned()));
        assert!(
            seen_import_texts.insert(
                snap_a
                    .deckbuilder
                    .last_import_text
                    .clone()
                    .expect("last_import_text")
            )
        );

        let mut ctrl_by_idx = WasmArenaController::new();
        let raw_idx = format!("{{\"cmd\":\"load_precon\",\"index\":{idx}}}");
        let json_b = ctrl_by_idx.handle_command_json(&raw_idx);
        let snap_b: WasmSnapshot = serde_json::from_str(&json_b).expect("parse snap_b");
        assert_eq!(snap_a.deckbuilder, snap_b.deckbuilder);
    }

    // Invalid precon selectors fail closed.
    let mut ctrl_err = WasmArenaController::new();
    let bad_json = ctrl_err.handle_command_json("{\"cmd\":\"load_precon\",\"precon_id\":\"nope\"}");
    let bad_snap: WasmSnapshot = serde_json::from_str(&bad_json).expect("parse bad_snap");
    assert_eq!(bad_snap.deckbuilder.total_cards, 0);
    assert_eq!(
        bad_snap.toasts.last().expect("error toast").level,
        ToastLevel::Error
    );

    let oob_json = ctrl_err.handle_command_json("{\"cmd\":\"load_precon\",\"index\":99}");
    let oob_snap: WasmSnapshot = serde_json::from_str(&oob_json).expect("parse oob_snap");
    assert_eq!(oob_snap.deckbuilder.total_cards, 0);
    assert_eq!(
        oob_snap.toasts.last().expect("oob toast").level,
        ToastLevel::Error
    );
}

#[test]
fn web_precon_picker_ui_wires_all_six_ids_and_preserves_hygiene() {
    assert!(APP_JS.contains("id=\"db-precon-picker-strip\""));
    assert!(APP_JS.contains("cmd: \"load_precon\", precon_id: id"));
    // QA-W42-01: ActionTarget serializes snake_case (permanent/player/stack_item).
    assert!(APP_JS.contains("\"permanent\" in target"));
    assert!(APP_JS.contains("\"player\" in target"));
    assert!(APP_JS.contains("\"stack_item\" in target"));
    assert!(APP_JS.contains("srcSelector: `.stack-tower-item[data-stack-top-idx=\"${topIdx}\"]`"));
    assert!(APP_JS.contains("data-stack-idx=\"${Number(target.stack_item) + 1}\""));
    for id in [
        "wubrg_ur_dragon_tempo",
        "wubg_atraxa_midrange_control",
        "wub_raffine_combat_tempo",
        "bgu_muldrotha_graveyard_value",
        "rwb_isshin_combat_aggro",
        "brg_korvold_sacrifice_removal",
    ] {
        assert!(APP_JS.contains(id), "missing precon id {id}");
    }
    assert!(STYLES_CSS.contains(".db-precon-picker-strip {"));
    assert!(STYLES_CSS.contains(".db-precon-chip {"));
    assert!(STYLES_CSS.contains("html[data-reduced-motion=\"true\"] .db-precon-chip"));
    assert_eq!(
        STYLES_CSS.matches('{').count(),
        STYLES_CSS.matches('}').count(),
        "unbalanced braces in styles.css"
    );
    for (name, doc) in [
        ("index.html", INDEX_HTML),
        ("app.js", APP_JS),
        ("styles.css", STYLES_CSS),
    ] {
        assert!(doc.is_ascii(), "{name} contains non-ASCII byte");
        assert!(
            !doc.contains(concat!("console.", "error(")),
            "{name} calls console error"
        );
        assert!(
            !doc.contains(concat!("console.", "warn(")),
            "{name} calls console warn"
        );
        assert!(
            !doc.contains("https://cdn.") && !doc.contains("http://cdn."),
            "{name} references external CDN"
        );
        assert!(
            !doc.contains(concat!("/", "home/")),
            "{name} leaks local home path"
        );
    }
}
