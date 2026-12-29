//! G147.4 QA suite for `ef-procedural-card-art`: offline vector SVG and
//! anti-aliased RGBA8 mana token rendering covering WUBRG, C, X, 0..16, T, Q,
//! S, E, all 10 hybrids, and all 5 Phyrexian pips.

#![forbid(unsafe_code)]

use ef_procedural_card_art::{render_mana_token_rgba8, render_mana_token_svg};

const ALL_MANA_TOKENS: &[&str] = &[
    "{W}", "{U}", "{B}", "{R}", "{G}", "{C}", "{X}", "{0}", "{1}", "{2}", "{3}", "{4}", "{5}",
    "{6}", "{7}", "{8}", "{9}", "{10}", "{11}", "{12}", "{13}", "{14}", "{15}", "{16}", "{T}",
    "{Q}", "{S}", "{E}", "{W/U}", "{U/B}", "{B/R}", "{R/G}", "{G/W}", "{W/B}", "{U/R}", "{B/G}",
    "{R/W}", "{G/U}", "{W/P}", "{U/P}", "{B/P}", "{R/P}", "{G/P}",
];

#[test]
fn all_mana_tokens_render_offline_svg_and_nonzero_rgba8_buffers() {
    for &tok in ALL_MANA_TOKENS {
        let svg = render_mana_token_svg(tok, 48);
        assert!(
            svg.starts_with("<svg ") && svg.ends_with("</svg>"),
            "invalid svg framing for {tok}"
        );
        assert!(!svg.contains("NaN") && !svg.contains("inf"));
        let without_xmlns = svg.replace("xmlns=\"http://www.w3.org/2000/svg\"", "");
        assert!(
            !without_xmlns.contains("http://") && !without_xmlns.contains("https://"),
            "external URL leaked in {tok}: {without_xmlns}"
        );
        assert!(svg.contains("data-digest="), "missing digest for {tok}");

        let buf = render_mana_token_rgba8(tok, 32);
        assert_eq!((buf.width, buf.height), (32, 32));
        let opaque_pixels = buf
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 200)
            .count();
        assert!(
            opaque_pixels > 400,
            "expected filled pip disc for {tok}, got {opaque_pixels} opaque pixels"
        );
    }

    assert!(render_mana_token_svg("{W/U}", 48).contains("mana_hybrid"));
    assert!(render_mana_token_svg("{B/P}", 48).contains("mana_phyrexian"));
    assert_ne!(
        render_mana_token_rgba8("{W/U}", 32).pixels,
        render_mana_token_rgba8("{B/R}", 32).pixels
    );
}
