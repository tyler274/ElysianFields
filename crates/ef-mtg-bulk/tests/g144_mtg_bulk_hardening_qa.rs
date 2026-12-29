#![forbid(unsafe_code)]

use ef_mtg_bulk::campaign::MAX_BULK_SWARM_LANES;
use ef_mtg_bulk::{
    BulkImportConfig, CoverageRatchetBaseline, archetype_100_atomic_json,
    clamp_bulk_chunk_size_pure, run_bulk_atomic_campaign,
};
use ef_mtg_importer::{ImportFormat, parse_set_import};

#[test]
fn g144_bulk_lane_cap_clamping_and_deterministic_campaign() {
    assert!(clamp_bulk_chunk_size_pure(0) >= 1);
    assert_eq!(MAX_BULK_SWARM_LANES, 256);

    let raw = archetype_100_atomic_json();
    let import = parse_set_import(ImportFormat::MtgJsonAtomic, &raw).expect("parse archetype 100");
    let baseline = CoverageRatchetBaseline::default();
    let oversized_lanes = BulkImportConfig {
        batch_size: 0,
        lane_count: usize::MAX,
        cr_rules_enabled: false,
    };
    let max_lanes = BulkImportConfig {
        batch_size: 1,
        lane_count: MAX_BULK_SWARM_LANES,
        cr_rules_enabled: false,
    };

    let r1 = run_bulk_atomic_campaign(&import, &oversized_lanes, &baseline, None);
    let r2 = run_bulk_atomic_campaign(&import, &max_lanes, &baseline, None);
    assert_eq!(r1.campaign_hash, r2.campaign_hash);
    assert_eq!(r1.total_cards, r2.total_cards);
    assert!(r1.ratchet_passed);
}
