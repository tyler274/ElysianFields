//! Offline Browser WASM QA tests for kinetic key-art banners, SVGs, reduced-motion settle,
//! and preservation of all existing QA IDs/selectors.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::path::Path;

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

fn extract_asset_refs(text: &str, prefix: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut cursor = 0;
    while let Some(rel) = text[cursor..].find(prefix) {
        let start = cursor + rel;
        let rest = &text[start..];
        let end = rest
            .find(['"', '\'', ')', ' ', '\n', '\r', '\t', '<', '>'])
            .unwrap_or(rest.len());
        out.insert(rest[..end].to_owned());
        cursor = start + end.max(1);
    }
    out
}

#[test]
fn all_referenced_art_and_kinetic_assets_exist_on_disk() {
    let web_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("web");
    let mut refs = BTreeSet::new();
    for doc in [INDEX_HTML, APP_JS, STYLES_CSS] {
        refs.extend(extract_asset_refs(doc, "assets/art/"));
        refs.extend(extract_asset_refs(doc, "assets/kinetic/"));
    }

    let required = [
        "assets/art/p5_main_menu_hero_keyart.jpg",
        "assets/art/p5_commander_mode_banner.jpg",
        "assets/art/lapidary_intaglio_gem_showcase.jpg",
        "assets/art/hud_tabletop_frame_and_emblems.jpg",
        "assets/kinetic/p5_starburst_backdrop.svg",
        "assets/kinetic/metaphor_filigree_frame.svg",
        "assets/kinetic/p5_commander_crest.svg",
        "assets/kinetic/p5_deckbuilder_emblem.svg",
        "assets/kinetic/p5_lapidary_gem_crest.svg",
        "assets/kinetic/p5_mana_wheel_pentagon.svg",
        "assets/kinetic/p5_slash_divider.svg",
        "assets/kinetic/p5_callout_badge.svg",
        "assets/kinetic/zzz_sticker_burst_tag.svg",
        "assets/kinetic/p5_autopass_bolt.svg",
        "assets/kinetic/p5_roguelike_skull_crown.svg",
        "assets/kinetic/p5_settings_gear_shard.svg",
    ];
    for req in required {
        assert!(refs.contains(req), "expected web asset ref {req}");
    }
    for rel in &refs {
        let path = web_root.join(rel);
        assert!(path.is_file(), "missing referenced web asset: {rel}");
        let meta = std::fs::metadata(&path).expect("stat asset");
        assert!(meta.len() > 0, "empty web asset: {rel}");
    }
}

#[test]
fn preserves_existing_qa_ids_balanced_css_and_reduced_motion_settle() {
    let required_ids = [
        "db-format-deck-pill",
        "lobby-banlist-overrides-caption",
        "settings-motion-badge",
        "tabletop-stack-combat-pill",
        "act-arrows-toggle",
        "lobby-privacy-caption",
        "lobby-readiness-strip",
        "settings-toggle-reduced-motion",
        "lapidary-keyart-banner",
    ];
    for id in required_ids {
        let needle = format!("id=\"{id}\"");
        assert!(
            INDEX_HTML.contains(&needle) || APP_JS.contains(&needle),
            "missing required QA id: {id}"
        );
    }

    assert_eq!(
        STYLES_CSS.matches('{').count(),
        STYLES_CSS.matches('}').count(),
        "unbalanced braces in styles.css"
    );
    assert!(STYLES_CSS.contains("html[data-reduced-motion=\"true\"] .hero-keyart-img"));
    assert!(STYLES_CSS.contains("transition: none !important;"));
}

#[test]
fn web_assets_are_pure_ascii_offline_and_free_of_external_urls() {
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
    for url_prefix in ["http://", "https://"] {
        let mut idx = 0;
        while let Some(pos) = INDEX_HTML[idx..].find(url_prefix) {
            let abs = idx + pos;
            let tail = &INDEX_HTML[abs..];
            assert!(
                tail.starts_with("http://www.w3.org/2000/svg"),
                "unexpected external URL in index.html"
            );
            idx = abs + url_prefix.len();
        }
    }
}
