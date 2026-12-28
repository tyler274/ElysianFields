//! G147.4 QA suite for `ef-rich-card-text`: crisp offline vector MTG mana
//! symbols across WUBRG, C, X, 0..16, T, Q, S, E, all 10 hybrids, and all 5
//! Phyrexian pips with zero external URLs and WCAG AAA contrast metadata.

#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::ColorblindPalette;
use ef_rich_card_text::{InlineSymbol, render_symbol_svg};

const REQUIRED_TOKENS: &[&str] = &[
    "{W}", "{U}", "{B}", "{R}", "{G}", "{C}", "{X}", "{0}", "{1}", "{2}", "{3}", "{4}", "{5}",
    "{6}", "{7}", "{8}", "{9}", "{10}", "{11}", "{12}", "{13}", "{14}", "{15}", "{16}", "{T}",
    "{Q}", "{S}", "{E}", "{W/U}", "{U/B}", "{B/R}", "{R/G}", "{G/W}", "{W/B}", "{U/R}", "{B/G}",
    "{R/W}", "{G/U}", "{W/P}", "{U/P}", "{B/P}", "{R/P}", "{G/P}",
];

#[test]
fn all_required_mana_symbols_render_offline_vector_svg_with_zero_external_urls() {
    for palette in ColorblindPalette::ALL {
        for &tok in REQUIRED_TOKENS {
            let sym = InlineSymbol::parse(tok, palette);
            let svg = render_symbol_svg(&sym, 18);
            assert!(
                svg.starts_with(r#"<svg class="ef-mana-pip""#),
                "bad svg prefix for {tok}"
            );
            assert!(svg.ends_with("</svg>"), "bad svg suffix for {tok}");
            assert!(!svg.contains("NaN"), "NaN in svg for {tok}");
            assert!(!svg.contains("inf"), "inf in svg for {tok}");
            assert!(!svg.contains("cdn."), "cdn ref in svg for {tok}");
            let without_xmlns = svg.replace(r#"xmlns="http://www.w3.org/2000/svg""#, "");
            assert!(
                !without_xmlns.contains("http://") && !without_xmlns.contains("https://"),
                "external URL in svg for {tok}: {without_xmlns}"
            );
            assert!(
                svg.contains("role=\"img\"") && svg.contains("<title>"),
                "missing a11y metadata for {tok}"
            );
            // Iconic pips must use real vector primitives rather than bare text letters.
            if matches!(
                tok,
                "{W}"
                    | "{U}"
                    | "{B}"
                    | "{R}"
                    | "{G}"
                    | "{C}"
                    | "{T}"
                    | "{Q}"
                    | "{S}"
                    | "{E}"
                    | "{W/P}"
                    | "{U/P}"
                    | "{B/P}"
                    | "{R/P}"
                    | "{G/P}"
            ) {
                assert!(
                    !svg.contains("<text "),
                    "expected pure vector geometry for {tok}, got {svg}"
                );
                assert!(
                    svg.contains("<path ") || svg.contains("<polygon ") || svg.contains("<line "),
                    "missing vector primitive for {tok}: {svg}"
                );
            }
            if matches!(
                tok,
                "{W/U}"
                    | "{U/B}"
                    | "{B/R}"
                    | "{R/G}"
                    | "{G/W}"
                    | "{W/B}"
                    | "{U/R}"
                    | "{B/G}"
                    | "{R/W}"
                    | "{G/U}"
            ) {
                assert!(
                    svg.contains(r#"data-shape="split-circle""#)
                        && svg.contains("<path ")
                        && svg.contains("<line "),
                    "hybrid pip {tok} missing split geometry: {svg}"
                );
            }
        }
    }
}
