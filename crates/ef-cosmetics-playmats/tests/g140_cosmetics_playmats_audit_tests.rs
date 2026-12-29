#![forbid(unsafe_code)]

use ef_cosmetics_playmats::{
    COMMERCIAL_FALLBACK_NARRATOR_UUID, CardStyleTreatment, CosmeticsCatalog, MAX_SVG_DIM,
    contains_external_url, render_playmat_svg, render_sleeve_svg, render_style_overlay_svg,
};

#[test]
fn svg_renderers_clamp_extreme_dimensions_without_overflow() {
    let catalog = CosmeticsCatalog::canonical();
    let max_dim_attr = format!("width=\"{MAX_SVG_DIM}\"");

    let sleeve_svg = render_sleeve_svg(&catalog.sleeves[0], u32::MAX, u32::MAX);
    assert!(sleeve_svg.contains(&max_dim_attr));
    assert!(!contains_external_url(&sleeve_svg));

    let playmat_svg = render_playmat_svg(&catalog.playmats[0], u32::MAX, u32::MAX, false);
    assert!(playmat_svg.contains(&max_dim_attr));
    assert!(!contains_external_url(&playmat_svg));

    let style_svg = render_style_overlay_svg(
        CardStyleTreatment::HologramStellaron,
        "audit",
        u32::MAX,
        u32::MAX,
        true,
    );
    assert!(style_svg.contains(&max_dim_attr));
    assert!(!contains_external_url(&style_svg));
    assert!(!style_svg.contains("<animate"));
}

#[test]
fn contains_external_url_catches_single_quote_data_js_and_ws_schemes() {
    for bad in [
        "<svg><image href='//evil.invalid/a.png'/></svg>",
        "<svg><image xlink:href='//evil.invalid/a.png'/></svg>",
        "<svg><rect fill=\"url(//evil.invalid/p)\"/></svg>",
        "<svg><image href=\"data:image/svg+xml,<script/>\"/></svg>",
        "<svg><a href=\"javascript:alert(1)\"/></svg>",
        "<svg><script>ws://evil.invalid</script></svg>",
        "<svg><script>wss://evil.invalid</script></svg>",
    ] {
        assert!(contains_external_url(bad), "expected rejection for {bad}");
    }

    assert!(!contains_external_url(
        "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"
    ));
    assert_eq!(
        COMMERCIAL_FALLBACK_NARRATOR_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
}
