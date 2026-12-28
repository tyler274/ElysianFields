//! G145 E2E QA suite for `ef-gemology-catalog` verifying MCP control/bidi
//! rejection, pure-ASCII error escaping, bounded intaglio scoring, and
//! extraction-loss learned-design permanence.

#![forbid(unsafe_code)]

use ef_gemology_catalog::{
    ExtractionDesignState, ExtractionOutcomeKind, IntaglioUpgradeInput,
    MAX_CARD_UPGRADE_POWER_BONUS, MAX_COMBINED_SCORE_BPS, MAX_REVERSE_INTAGLIO_RELIEF_UM,
    QualityTier, ReliefCarvingFace, build_reference_catalog, handle_request_line,
    score_intaglio_upgrade, settle_extraction_preserving_designs_pure,
    verify_learned_design_permanence_pure,
};

#[test]
fn mcp_rejects_control_bidi_inputs_and_escapes_errors_to_ascii() {
    let cases = [
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "gemology_inspect",
                "arguments": { "target": "round\u{202E}brilliant" }
            }
        }),
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "gemology_list",
                "arguments": { "catalog_path": "bad\x1Bpath.json" }
            }
        }),
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "gemology_project_intaglio",
                "arguments": { "pmx_path": "model.pmx", "axis": "bad\u{202E}axis" }
            }
        }),
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "bad\u{200B}method"
        }),
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "unknown\x07tool",
                "arguments": {}
            }
        }),
    ];

    for payload in cases {
        let resp = handle_request_line(&payload.to_string()).expect("response expected");
        assert!(resp.is_ascii(), "MCP response must stay ASCII: {resp}");
        let parsed: serde_json::Value = serde_json::from_str(&resp).expect("valid json");
        assert!(parsed.get("error").is_some(), "error expected: {resp}");
    }
}

#[test]
fn reference_catalog_scoring_and_extraction_permanence_hold() {
    let manifest = build_reference_catalog().expect("reference catalog builds");
    assert!(!manifest.records.is_empty());

    let rev = score_intaglio_upgrade(IntaglioUpgradeInput {
        light_return_bps: 9_200,
        reverse_intaglio_depth_um: MAX_REVERSE_INTAGLIO_RELIEF_UM,
        face: ReliefCarvingFace::PavilionReverse,
        tier: QualityTier::Masterwork,
    })
    .expect("valid reverse intaglio score");
    assert!(rev.combined_score_bps <= MAX_COMBINED_SCORE_BPS);
    assert!(rev.card_power_bonus <= MAX_CARD_UPGRADE_POWER_BONUS);

    let start = ExtractionDesignState {
        learned_design_mask: 0x00FF_00AA_5500_0001,
        banked_shards: 1_200,
        pending_extraction_shards: 350,
        forfeited_shards: 40,
    };
    for outcome in [
        ExtractionOutcomeKind::ExtractedSafe,
        ExtractionOutcomeKind::EliminatedInRaid,
        ExtractionOutcomeKind::BetrayedInRaid,
        ExtractionOutcomeKind::AbortedDisconnect,
    ] {
        let after = settle_extraction_preserving_designs_pure(start, outcome);
        assert!(
            verify_learned_design_permanence_pure(
                start.learned_design_mask,
                after.learned_design_mask
            )
            .is_ok()
        );
        assert!(after.banked_shards >= start.banked_shards);
        assert_eq!(after.pending_extraction_shards, 0);
    }
}
