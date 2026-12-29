//! G146.46 offline Browser WASM parity QA tests:
//!
//! 1. Settings modal renders `#settings-thunder-strip` / `#settings-thunder-readout` backed by
//!    `computeMixerThunderState()` (`BINAURAL_SPEED_OF_SOUND_MPS` = `343 m/s`) and synced in
//!    `syncMixerThunderToDom()`.
//! 2. Deckbuilder renders `Lands` and `Nonlands` quick-toggle filter chips (`data-deck-kind-filter`)
//!    with toggle-back-to-`all` behavior and live `#db-kind-filter-status`.
//! 3. Mulligan section renders single-line `#mulligan-shortcut-hint` (`[K] Keep | [M] Mull | [Esc] Close`)
//!    with `white-space: nowrap` and `flex-shrink: 0`.

#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");
const INDEX_HTML: &str = include_str!("../web/index.html");

#[test]
fn settings_thunder_delay_readout_uses_canonical_343_mps_helper() {
    assert!(APP_JS.contains("id=\"settings-thunder-strip\""));
    assert!(APP_JS.contains("id=\"settings-thunder-readout\""));
    assert!(APP_JS.contains("BINAURAL_SPEED_OF_SOUND_MPS"));
    assert!(APP_JS.contains("getElementById(\"settings-thunder-readout\")"));
    assert!(STYLES_CSS.contains(".settings-thunder-strip {"));
    assert!(STYLES_CSS.contains(".settings-thunder-readout {"));
}

#[test]
fn deckbuilder_kind_filter_chips_and_mulligan_hint_are_wired() {
    assert!(APP_JS.contains("let localDeckKindFilter = \"all\";"));
    assert!(APP_JS.contains("data-deck-kind-filter=\"lands\""));
    assert!(APP_JS.contains("data-deck-kind-filter=\"nonlands\""));
    assert!(APP_JS.contains("id=\"db-kind-filter-status\""));
    assert!(APP_JS.contains("localDeckKindFilter === target ? \"all\" : target"));
    assert!(APP_JS.contains("id=\"mulligan-shortcut-hint\""));
    assert!(APP_JS.contains("[K] Keep | [M] Mull | [Esc] Close"));

    let hint_start = STYLES_CSS
        .find(".mulligan-shortcut-hint {")
        .expect("missing .mulligan-shortcut-hint");
    let block = &STYLES_CSS[hint_start..hint_start + STYLES_CSS[hint_start..].find('}').unwrap()];
    assert!(block.contains("flex-wrap: nowrap;"));
    assert!(block.contains("white-space: nowrap;"));
    assert!(block.contains("flex-shrink: 0;"));
}

#[test]
fn g146_46_web_assets_preserve_ascii_offline_and_no_console_errors() {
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
    }
}
