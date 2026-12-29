#![forbid(unsafe_code)]

use ef_wasm_web_client::WasmArenaController;

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn glossary_filter_strip_wires_canonical_categories_each_with_live_entries() {
    assert!(APP_JS.contains("const GLOSSARY_CATEGORIES = ["));
    let categories = [
        ("all", "All"),
        ("evergreen_combat", "Evergreen"),
        ("commander_core_rules", "Core Rules"),
        ("non_evergreen_commander", "Commander"),
        ("elysian_hsr", "HSR"),
    ];
    for (id, label) in categories {
        assert!(
            APP_JS.contains(&format!("id: \"{id}\", label: \"{label}\"")),
            "missing glossary category {id}/{label}"
        );
    }
    assert!(APP_JS.contains("function matchesGlossaryCategory(entry, categoryId)"));
    assert!(APP_JS.contains("return cat === categoryId;"));
    assert!(APP_JS.contains("function renderGlossaryFilterStrip(shownCount, totalCount)"));
    assert!(APP_JS.contains("id = \"glossary-filter-strip\""));
    assert!(APP_JS.contains("id=\"glossary-filter-readout\""));
    assert!(APP_JS.contains(
        "Showing ${shownCount} / ${totalCount} Mechanics | Category: ${activeEntry.label}"
    ));
    assert!(APP_JS.contains("data-glossary-category=\"${escapeHtml(c.id)}\""));

    // QA-W27-02: prove every category button matches >= 1 real offline glossary entry
    // and the 4 non-all categories partition the full 104-entry catalog cleanly.
    let ctrl = WasmArenaController::new();
    let snap = ctrl.snapshot();
    assert_eq!(snap.glossary_total_count, 104);
    assert_eq!(snap.glossary_results.len(), 104);
    let mut sum = 0usize;
    for (id, _label) in &categories[1..] {
        let count = snap
            .glossary_results
            .iter()
            .filter(|entry| serde_json::to_value(entry.category).unwrap().as_str() == Some(*id))
            .count();
        assert!(count >= 1, "glossary category {id} matched 0 entries");
        sum += count;
    }
    assert_eq!(sum, snap.glossary_results.len());
}

#[test]
fn glossary_filter_styles_and_modal_headers_prevent_collapse_and_stay_pure_ascii() {
    // QA-W27-01: global .modal-header, .g77-modal-header, and search inputs never collapse.
    for selector in [
        ".modal-header {",
        ".g77-modal-header {",
        ".glossary-search-row,",
        ".glossary-filter-strip {",
    ] {
        let start = STYLES_CSS
            .find(selector)
            .unwrap_or_else(|| panic!("missing selector {selector}"));
        let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
        assert!(
            block.contains("flex-shrink: 0;"),
            "{selector} missing flex-shrink: 0"
        );
    }
    assert!(STYLES_CSS.contains(".modal-search,"));
    assert!(STYLES_CSS.contains("#glossary-search-input {"));
    assert!(STYLES_CSS.contains("min-height: max-content;"));
    assert!(STYLES_CSS.contains("overflow: visible;"));
    assert!(STYLES_CSS.contains(".glossary-filter-btn:focus-visible,"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    let start = STYLES_CSS
        .find(".glossary-filter-readout {")
        .expect("missing .glossary-filter-readout");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("white-space: normal;"));
    assert!(block.contains("overflow-wrap: anywhere;"));
    assert!(!block.contains("text-overflow: ellipsis;"));
    for (name, doc) in [("app.js", APP_JS), ("styles.css", STYLES_CSS)] {
        assert!(doc.is_ascii(), "{name} contains non-ASCII byte");
        assert!(
            !doc.contains(concat!("console.", "error(")),
            "{name} calls console error"
        );
        assert!(
            !doc.contains(concat!("console.", "warn(")),
            "{name} calls console warn"
        );
    }
}
