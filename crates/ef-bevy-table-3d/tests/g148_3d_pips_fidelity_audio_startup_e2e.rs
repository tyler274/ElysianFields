#![forbid(unsafe_code)]

use ef_bevy_table_3d::{
    MAX_CARD_FACE_PIP_TOKENS, card_face_pixel_fnv1a64, compose_card_face_with_pips_and_bevel,
    composite_mana_pips_rgba8, parse_mana_cost_tokens,
};
use ef_procedural_card_art::{
    CardFaceRasterInput, CardLayoutMotif, render_card_face_with_layout_rgba8,
};

#[test]
fn mana_cost_token_parser_covers_all_symbols_and_rejects_malformed() {
    let parsed = parse_mana_cost_tokens("{2}{W}{U}{B}{R}{G}{C}{X}{T}{W/U}{W/P}");
    assert_eq!(
        parsed,
        vec!["2", "W", "U", "B", "R", "G", "C", "X", "T", "W/U", "W/P"]
    );

    // Unclosed braces, empty braces, and non-ASCII/control symbols are skipped safely.
    assert_eq!(
        parse_mana_cost_tokens("{}{  }{W\0}{unclosed"),
        Vec::<&str>::new()
    );
    assert_eq!(parse_mana_cost_tokens("{???}{1}{U/P}{R"), vec!["1", "U/P"]);

    // Strictly bounded to MAX_CARD_FACE_PIP_TOKENS.
    let spam = "{W}".repeat(40);
    assert_eq!(
        parse_mana_cost_tokens(&spam).len(),
        MAX_CARD_FACE_PIP_TOKENS
    );
}

#[test]
fn card_face_compose_adds_deterministic_mana_pips_and_arena_bevel() {
    let base = CardFaceRasterInput {
        name: "Astral Vanguard".to_owned(),
        typeline: "Creature - Pilot".to_owned(),
        color_identity: "WU".to_owned(),
        mana_cost: "{2}{W}{U}".to_owned(),
        hsr_path: Some("Erudition".to_owned()),
        power_toughness: Some((3, 3)),
        is_foil: false,
        is_commander: false,
        is_legendary: false,
    };
    let raw = render_card_face_with_layout_rgba8(&base, CardLayoutMotif::Standard);
    let composed_a = compose_card_face_with_pips_and_bevel(&base, CardLayoutMotif::Standard, 1);
    let composed_b = compose_card_face_with_pips_and_bevel(&base, CardLayoutMotif::Standard, 1);
    assert_eq!(composed_a.width, raw.width);
    assert_eq!(composed_a.height, raw.height);
    assert_eq!(
        card_face_pixel_fnv1a64(&composed_a),
        card_face_pixel_fnv1a64(&composed_b)
    );
    assert_ne!(
        card_face_pixel_fnv1a64(&composed_a),
        card_face_pixel_fnv1a64(&raw)
    );

    // Foil commander bevel differs distinctly from non-foil bevel.
    let mut foil = base.clone();
    foil.is_foil = true;
    foil.is_commander = true;
    foil.mana_cost = "{W/P}{B/G}{X}{C}{T}".to_owned();
    let foil_buf = compose_card_face_with_pips_and_bevel(&foil, CardLayoutMotif::Standard, 1);
    assert_ne!(
        card_face_pixel_fnv1a64(&foil_buf),
        card_face_pixel_fnv1a64(&composed_a)
    );

    // Bare non-WUBRGCX characters and unknown braced tokens never recurse or panic.
    let mut bare = base.clone();
    bare.mana_cost = "Tap".to_owned();
    let bare_buf = compose_card_face_with_pips_and_bevel(&bare, CardLayoutMotif::Standard, 1);
    assert_eq!(bare_buf.width, raw.width);

    // Token stack badge changes output cleanly without panicking on unknown symbols.
    let mut unknown = base;
    unknown.mana_cost = "{99}{UNKNOWN}".to_owned();
    let mut safe_unknown = unknown.clone();
    safe_unknown.mana_cost =
        ef_bevy_table_3d::sanitize_mana_cost_for_base_raster(&unknown.mana_cost);
    let mut test_buf = render_card_face_with_layout_rgba8(&safe_unknown, CardLayoutMotif::Standard);
    assert_eq!(
        composite_mana_pips_rgba8(&mut test_buf, &unknown.mana_cost),
        2
    );
    let stacked = compose_card_face_with_pips_and_bevel(&unknown, CardLayoutMotif::Standard, 12);
    let single = compose_card_face_with_pips_and_bevel(&unknown, CardLayoutMotif::Standard, 1);
    assert_ne!(
        card_face_pixel_fnv1a64(&stacked),
        card_face_pixel_fnv1a64(&single)
    );
}
