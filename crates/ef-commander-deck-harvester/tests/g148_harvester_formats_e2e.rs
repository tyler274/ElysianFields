//! E2E tests for `ef-commander-deck-harvester`: Moxfield/Archidekt/EDHREC offline
//! parsing, duplicate key normalization, malformed JSON rejection, and quota guards.

#![forbid(unsafe_code)]

use ef_commander_deck_harvester::{
    ARCHIDEKT_DECK_FIXTURE, EDHREC_AVG_DECK_FIXTURE, HarvestSource, HarvesterBatchGuard,
    HarvesterDisposition, MOXFIELD_V2_FIXTURE, MOXFIELD_V3_PARTNER_FIXTURE, RateLimitBucket,
    canonical_deck_key, parse_archidekt_deck_json, parse_edhrec_average_deck_json,
    parse_moxfield_deck_json, run_deck_harvester_showcase,
};

#[test]
fn online_decklist_formats_parse_offline_and_reject_malformed_inputs() {
    let mox2 = parse_moxfield_deck_json(MOXFIELD_V2_FIXTURE).expect("moxfield v2");
    let mox3 = parse_moxfield_deck_json(MOXFIELD_V3_PARTNER_FIXTURE).expect("moxfield v3");
    let arch = parse_archidekt_deck_json(ARCHIDEKT_DECK_FIXTURE).expect("archidekt");
    let edhrec = parse_edhrec_average_deck_json(EDHREC_AVG_DECK_FIXTURE).expect("edhrec");

    assert!(!mox2.commander_names.is_empty());
    assert!(mox3.commander_names.len() + mox3.partner_names.len() >= 2);
    assert!(!arch.commander_names.is_empty());
    assert!(!edhrec.commander_names.is_empty());

    // Malformed / truncated / empty JSON payloads MUST fail closed.
    assert!(parse_moxfield_deck_json("{not valid json").is_err());
    assert!(parse_archidekt_deck_json("").is_err());
    assert!(parse_edhrec_average_deck_json("{}").is_err());

    let report = run_deck_harvester_showcase().expect("showcase");
    assert!(report.decks_harvested >= 4);
}

#[test]
fn harvester_dedup_key_quota_and_rate_limit_bounds_hold() {
    let k1 = canonical_deck_key(HarvestSource::Moxfield, "abc-123");
    let k2 = canonical_deck_key(HarvestSource::Moxfield, " ABC-123 ");
    assert_eq!(k1, k2);
    assert!(k1.is_some());

    let mut guard = HarvesterBatchGuard::new(2, RateLimitBucket::new(2, 2));
    assert_eq!(
        guard.ingest(HarvestSource::Moxfield, "abc-123"),
        Ok(HarvesterDisposition::Accepted)
    );
    assert_eq!(
        guard.ingest(HarvestSource::Moxfield, "ABC-123"),
        Ok(HarvesterDisposition::Duplicate)
    );

    let mut bucket = RateLimitBucket::new(2, 2);
    assert!(bucket.try_consume());
    assert!(bucket.try_consume());
    assert!(!bucket.try_consume());
}
