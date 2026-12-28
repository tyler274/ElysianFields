#![forbid(unsafe_code)]

use ef_mtg_deckbuilder::Rarity;
use ef_scryfall_bulk_ingest::{
    BulkIngestError, CardDbIndex, MAX_BULK_JSON_BYTES, ascii_display_text, fold_card_name,
    ingest_scryfall_json, parse_mana_pips, parse_mana_value_x2, parse_rarity,
    showcase_scryfall_bulk_ingest, showcase_scryfall_bulk_ingest_json, slugify_card_id,
};

#[test]
fn unicode_folding_ascii_display_and_slug_normalization_stay_ascii_clean() {
    let raw = "  \u{00C6}ther Vial \u{2014} \u{201C}S\u{00E9}ance\u{201D} & K\u{00F6}nig\u{00DF}  ";
    let display = ascii_display_text(raw);
    assert!(display.is_ascii());
    assert!(display.contains("Aether"));
    assert!(display.contains("Seance"));
    assert!(display.contains("Konigss"));

    let folded = fold_card_name("  \u{00C6}ther\u{2019}s   \u{0153}uvre \u{2013} caf\u{00E9}  ");
    assert!(folded.is_ascii());
    assert_eq!(folded, "aether's oeuvre - cafe");

    assert_eq!(
        slugify_card_id("Jace, the Mind Sculptor"),
        "card-jace-the-mind-sculptor"
    );
    assert_eq!(slugify_card_id("Fire // Ice"), "card-fire-ice");
    assert_eq!(slugify_card_id("  !!!  "), "card-");
}

#[test]
fn index_handles_split_dfc_aliases_duplicate_ids_prefix_dedup_and_fuzzy_limits() {
    let sample_json = r#"[
        {
            "id": "dup-id-1",
            "name": "Fire // Ice",
            "layout": "split",
            "mana_cost": "{1}{R} // {1}{U}",
            "cmc": 4.0,
            "type_line": "Instant // Instant",
            "color_identity": ["R", "U"],
            "rarity": "uncommon",
            "card_faces": [
                { "name": "Fire", "type_line": "Instant", "mana_cost": "{1}{R}", "oracle_text": "Deals 2 damage." },
                { "name": "Ice", "type_line": "Instant", "mana_cost": "{1}{U}", "oracle_text": "Tap target permanent. Draw a card." }
            ]
        },
        {
            "id": "dup-id-1",
            "name": "Duplicate Shadow",
            "layout": "normal",
            "mana_cost": "{1}{B}",
            "cmc": 2.0,
            "type_line": "Creature - Shade",
            "color_identity": ["B"],
            "rarity": "common"
        },
        {
            "id": "accent-id-2",
            "name": "S\u00E9ance",
            "layout": "normal",
            "mana_cost": "{2}{W}{W}",
            "cmc": 4.0,
            "type_line": "Enchantment",
            "color_identity": ["W"],
            "rarity": "rare"
        }
    ]"#;

    let index = CardDbIndex::from_scryfall_json(sample_json).expect("sample json indexes");
    assert_eq!(index.len(), 3);

    // Split/DFC aliases resolve directly to the canonical record.
    assert_eq!(
        index.lookup("Fire").map(|r| r.name.as_str()),
        Some("Fire // Ice")
    );
    assert_eq!(
        index.lookup("ice").map(|r| r.name.as_str()),
        Some("Fire // Ice")
    );
    assert_eq!(
        index.lookup("seance").map(|r| r.name.as_str()),
        Some("S\u{00E9}ance")
    );

    // Duplicate card ID lookup retains the first indexed entry deterministically.
    assert_eq!(
        index.get_by_id("dup-id-1").map(|r| r.name.as_str()),
        Some("Fire // Ice")
    );

    // Prefix search honors limit == 0 and deduplicates split aliases pointing to one card.
    assert!(index.search_prefix("fi", 0).is_empty());
    let hits = index.search_prefix("f", 10);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].name, "Fire // Ice");

    // Fuzzy lookup guards against oversized queries (> 256 chars) and finds typos cleanly.
    assert!(index.did_you_mean(&"a".repeat(300), 2, 5).is_empty());
    assert!(index.did_you_mean("saence", 2, 0).is_empty());
    let typos = index.did_you_mean("saence", 2, 3);
    assert!(!typos.is_empty());
    assert_eq!(typos[0].0.name, "S\u{00E9}ance");

    // JSONL round-trip preserves record count and exact lookup behavior.
    let jsonl = index.to_jsonl().expect("serialize jsonl");
    let reloaded = CardDbIndex::from_jsonl(&jsonl).expect("reload jsonl");
    assert_eq!(reloaded.len(), index.len());
    assert_eq!(
        reloaded.lookup("Ice").map(|r| r.id.as_str()),
        Some("dup-id-1")
    );
}

#[test]
fn malformed_inputs_mana_parsing_rarity_fallback_and_showcase_determinism() {
    // Non-finite, negative, half-mana, and overflowing mana values.
    assert_eq!(parse_mana_value_x2(Some(&serde_json::json!(-2.0))), 0);
    assert_eq!(parse_mana_value_x2(Some(&serde_json::json!(0.5))), 1);
    assert_eq!(parse_mana_value_x2(Some(&serde_json::json!(3.5))), 7);
    assert_eq!(
        parse_mana_value_x2(Some(&serde_json::json!(1.0e20))),
        u32::MAX
    );
    assert_eq!(parse_mana_value_x2(None), 0);

    // Unknown rarity fails closed to Rare.
    assert_eq!(parse_rarity(None), Rarity::Rare);
    assert_eq!(parse_rarity(Some("mystery_promo")), Rarity::Rare);
    assert_eq!(parse_rarity(Some("mythic rare")), Rarity::Mythic);

    // Unclosed brace in mana cost terminates cleanly without panic.
    let pips = parse_mana_pips("{2}{W/U}{R");
    assert_eq!(pips.len(), 2);

    // Invalid Scryfall root and invalid JSONL line numbering fail closed.
    assert!(matches!(
        ingest_scryfall_json("{}"),
        Err(BulkIngestError::InvalidRoot { .. })
    ));
    let bad_jsonl = format!("{}\n{{broken", serde_json::json!({"id": "x"}));
    assert!(matches!(
        CardDbIndex::from_jsonl(&bad_jsonl),
        Err(BulkIngestError::JsonlLine { .. })
    ));
    let huge_jsonl = " ".repeat(MAX_BULK_JSON_BYTES + 1);
    assert!(matches!(
        CardDbIndex::from_jsonl(&huge_jsonl),
        Err(BulkIngestError::InvalidRoot { .. })
    ));

    // Showcase struct and JSON are deterministic and pure ASCII.
    let s1 = showcase_scryfall_bulk_ingest();
    let s2 = showcase_scryfall_bulk_ingest();
    assert_eq!(s1, s2);
    let j1 = showcase_scryfall_bulk_ingest_json();
    let j2 = showcase_scryfall_bulk_ingest_json();
    assert_eq!(j1, j2);
    assert!(j1.is_ascii());
}
