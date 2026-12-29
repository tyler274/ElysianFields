//! Regression QA for `ef-procedural-card-art` SVG title truncation and
//! UTF-8 / XML-entity boundary safety.

#![forbid(unsafe_code)]

use ef_procedural_card_art::render::{MAX_SVG_TITLE_CHARS, MAX_SVG_TITLE_ESCAPED_BYTES};
use ef_procedural_card_art::{MAX_SVG_BYTES, art_spec_for_card, escape_xml, generate_card_art_svg};

fn extract_title(svg: &str) -> &str {
    let start = svg.find("<title>").expect("opening title tag") + "<title>".len();
    let end = svg[start..].find("</title>").expect("closing title tag") + start;
    &svg[start..end]
}

#[test]
fn oversized_ascii_title_truncates_within_svg_byte_budget() {
    let long_name = "B".repeat(MAX_SVG_BYTES + 256);
    let spec = art_spec_for_card(&long_name, "Creature", "W", None);
    let svg = generate_card_art_svg(&spec);
    assert!(svg.len() <= MAX_SVG_BYTES);
    let title = extract_title(&svg);
    assert_eq!(title.chars().count(), MAX_SVG_TITLE_CHARS);
    assert!(title.len() <= MAX_SVG_TITLE_ESCAPED_BYTES);
}

#[test]
fn multibyte_utf8_and_xml_entity_titles_never_split_codepoints_or_entities() {
    // Mix 4-byte Unicode scalar values and XML-escapable characters.
    let utf8_name = "\u{1F31F}".repeat(200);
    let utf8_spec = art_spec_for_card(&utf8_name, "Artifact", "U", None);
    let utf8_svg = generate_card_art_svg(&utf8_spec);
    assert!(utf8_svg.len() <= MAX_SVG_BYTES);
    let utf8_title = extract_title(&utf8_svg);
    assert!(utf8_title.len() <= MAX_SVG_TITLE_ESCAPED_BYTES);
    assert!(utf8_title.chars().all(|c| c == '\u{1F31F}'));
    assert_eq!(utf8_title.chars().count(), MAX_SVG_TITLE_ESCAPED_BYTES / 4);

    // Every character expands to 6 bytes (`&quot;`) so escaped-byte cap stops strictly
    // on an entity boundary before MAX_SVG_TITLE_CHARS.
    let quote_name = "\"".repeat(100);
    let quote_spec = art_spec_for_card(&quote_name, "Instant", "R", None);
    let quote_svg = generate_card_art_svg(&quote_spec);
    assert!(quote_svg.len() <= MAX_SVG_BYTES);
    let quote_title = extract_title(&quote_svg);
    assert!(quote_title.len() <= MAX_SVG_TITLE_ESCAPED_BYTES);
    assert_eq!(quote_title.len() % 6, 0);
    assert_eq!(
        quote_title,
        "&quot;".repeat(MAX_SVG_TITLE_ESCAPED_BYTES / 6)
    );

    // Normal short titles with XML specials remain intact.
    let normal = "Sword & Shield <V>";
    let normal_spec = art_spec_for_card(normal, "Artifact", "C", None);
    let normal_svg = generate_card_art_svg(&normal_spec);
    assert_eq!(extract_title(&normal_svg), escape_xml(normal));
}

#[test]
fn hostile_markup_with_overflow_title_stays_escaped_and_bounded() {
    let payload = "</title><script>alert(1)</script>&".repeat(120);
    let spec = art_spec_for_card(&payload, "Sorcery", "UB", None);
    let svg = generate_card_art_svg(&spec);
    assert!(svg.len() <= MAX_SVG_BYTES);
    assert!(!svg.contains("<script>"));
    assert!(!svg.contains("</script>"));
    assert_eq!(svg.matches("<title>").count(), 1);
    assert_eq!(svg.matches("</title>").count(), 1);
    assert!(extract_title(&svg).len() <= MAX_SVG_TITLE_ESCAPED_BYTES);
}
