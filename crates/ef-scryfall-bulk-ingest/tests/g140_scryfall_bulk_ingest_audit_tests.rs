#![forbid(unsafe_code)]

use ef_scryfall_bulk_ingest::{
    BulkIngestError, CardDbIndex, MAX_BULK_JSON_BYTES, fold_card_name,
    showcase_scryfall_bulk_ingest,
};

#[test]
fn fold_card_name_matches_unicode_ligatures_and_diacritics_after_ascii_escape() {
    assert_eq!(fold_card_name("\u{00C6}ther Vial"), "aether vial");
    assert_eq!(
        fold_card_name("Lim-D\u{00FB}l\u{2019}s Vault"),
        "lim-dul's vault"
    );
    assert_eq!(fold_card_name("S\u{00E9}ance"), "seance");
    assert_eq!(
        fold_card_name("J\u{00F6}tun \u{0152}vre \u{00DF}"),
        "jotun oevre ss"
    );
    assert_eq!(
        fold_card_name("Fire \u{2014} Ice \u{201C}Test\u{201D}"),
        "fire - ice \"test\""
    );
}

#[test]
fn did_you_mean_rejects_oversized_fuzzy_queries_safely() {
    let showcase = showcase_scryfall_bulk_ingest();
    assert_eq!(showcase.indexed_cards, 4);
    assert_eq!(MAX_BULK_JSON_BYTES, 256 * 1024 * 1024);

    let index = CardDbIndex::from_scryfall_json(
        r#"[{"name":"Lightning Bolt","oracle_id":"bolt-1","layout":"normal","mana_cost":"{R}","cmc":1,"type_line":"Instant","oracle_text":"Deal 3 damage.","colors":["R"],"color_identity":["R"],"rarity":"common","set":"lea"}]"#,
    )
    .expect("valid sample card");

    let huge_query = "a".repeat(512);
    assert!(index.did_you_mean(&huge_query, 3, 5).is_empty());
    assert_eq!(index.did_you_mean("Lightening Blt", 3, 1).len(), 1);
}

#[test]
fn jsonl_loader_reports_exact_failing_line_number_and_ignores_blank_lines() {
    let err = CardDbIndex::from_jsonl("\n\n{not valid json}\n")
        .expect_err("malformed line must fail closed");
    assert!(matches!(
        err,
        BulkIngestError::JsonlLine { line_number: 3, .. }
    ));
}
