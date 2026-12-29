//! Regression tests for the G134 browser Lapidary gem-cutting, Intaglio forge,
//! and extraction raid satchel UI.

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn lapidary_modal_minerals_and_gemcad_cuts_wired() {
    assert!(INDEX_HTML.contains("id=\"lapidary-open-btn\""));
    assert!(INDEX_HTML.contains("id=\"lapidary-modal\""));
    assert!(INDEX_HTML.contains("id=\"lapidary-modal-body\""));
    assert!(APP_JS.contains("\"lapidary-modal\","));
    assert!(APP_JS.contains("function computeLapidaryOptics()"));
    assert!(APP_JS.contains("function renderLapidaryModal()"));

    for mineral in [
        "Quartz",
        "Sapphire",
        "Emerald",
        "Ruby",
        "Diamond",
        "Essex Crystal",
    ] {
        assert!(APP_JS.contains(mineral), "missing mineral {mineral}");
    }
    for cut in [
        "Standard Round Brilliant",
        "Princess",
        "Starlight Cushion",
        "Front Intaglio",
        "Reverse Intaglio",
    ] {
        assert!(APP_JS.contains(cut), "missing cut {cut}");
    }
}

#[test]
fn lapidary_live_optics_readout_and_tier_badges_present() {
    assert!(APP_JS.contains("Snell Critical Angle"));
    assert!(APP_JS.contains("Dispersion Fire"));
    assert!(APP_JS.contains("Optical Ascendancy Grade"));
    for tier in ["Standard", "Refined", "Masterwork", "Intaglio Apex"] {
        assert!(APP_JS.contains(tier), "missing tier {tier}");
    }
    assert!(APP_JS.contains("Soulbound Starter Immunity"));
    assert!(STYLES_CSS.contains(".lapidary-optics-grid"));
    assert!(STYLES_CSS.contains(".lapidary-tier-badge"));
    assert!(STYLES_CSS.contains(".lapidary-starter-badge"));
}

#[test]
fn extraction_raid_satchel_preserves_designs_and_starters() {
    assert!(APP_JS.contains("id=\"lapidary-raid-satchel\""));
    assert!(APP_JS.contains("id=\"lapidary-extract-btn\""));
    assert!(APP_JS.contains("id=\"lapidary-wipe-btn\""));
    assert!(APP_JS.contains("Extract Safely"));
    assert!(APP_JS.contains("Simulate Raid Wipe"));
    assert!(APP_JS.contains("forfeited ${lost} backpack shards only"));
    assert!(APP_JS.contains(
        "learned designs and ${localLapidaryState.starterDecksProtected} Soulbound Starter Deck remain protected"
    ));
    for doc in [INDEX_HTML, APP_JS, STYLES_CSS] {
        assert!(!doc.contains("<script src=\"http"));
        assert!(!doc.contains("xlink:href=\"http"));
    }
}
