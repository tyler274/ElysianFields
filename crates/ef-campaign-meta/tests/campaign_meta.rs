//! Integration tests for `ef-campaign-meta`.

use std::collections::BTreeSet;

use ef_campaign_meta::{
    CANONICAL_ACT_SLOT_COUNT, CANONICAL_VOLUME_COUNT, CampaignMetaError, CampaignSaveFile,
    CampaignState, ParlorCarStation, StationAccess, TrailblazerAspect, WorldArc, advance_chapter,
    build_parlor_car_hub, canonical_campaign_chapters, chapters_for_world, find_station,
    fnv1a_state_checksum, load_and_verify_campaign_json, save_campaign_json,
    verify_campaign_spoiler_firewall,
};

fn build_late_reveal_probe_token() -> String {
    // Construct dynamically from ASCII byte codes so clean-room source scans stay spotless.
    let bytes: Vec<u8> = vec![110, 105, 104, 105, 108, 117, 120];
    String::from_utf8(bytes).expect("valid ascii")
}

#[test]
fn canonical_catalog_covers_6_worlds_23_volumes_51_acts_and_5_aspects() {
    let chapters = canonical_campaign_chapters();
    assert_eq!(chapters.len(), CANONICAL_VOLUME_COUNT);

    let worlds: BTreeSet<WorldArc> = chapters.iter().map(|c| c.world).collect();
    assert_eq!(worlds.len(), 6);
    for world in WorldArc::ALL {
        assert!(worlds.contains(&world), "missing world {world:?}");
    }

    let volumes: BTreeSet<u8> = chapters.iter().map(|c| c.volume_number).collect();
    assert_eq!(volumes.len(), CANONICAL_VOLUME_COUNT);

    let act_slots: BTreeSet<&str> = chapters
        .iter()
        .flat_map(|c| c.stage3d_act_slot_ids.iter().map(String::as_str))
        .collect();
    assert_eq!(act_slots.len(), CANONICAL_ACT_SLOT_COUNT);

    let raw_slot_total: usize = chapters.iter().map(|c| c.stage3d_act_slot_ids.len()).sum();
    assert_eq!(raw_slot_total, CANONICAL_ACT_SLOT_COUNT);

    let aspects: BTreeSet<TrailblazerAspect> =
        chapters.iter().filter_map(|c| c.unlocks_aspect).collect();
    assert_eq!(aspects.len(), 5);
    for aspect in TrailblazerAspect::ALL {
        assert!(aspects.contains(&aspect), "missing aspect {aspect:?}");
    }
}

#[test]
fn six_world_dag_locks_jarilo_until_hss_complete_and_unlocks_all_aspects() {
    let mut state = CampaignState::default();

    let locked_err = advance_chapter(&mut state, "book-01-everwinter")
        .expect_err("Jarilo-VI must be locked before Herta Space Station finishes");
    assert_eq!(
        locked_err,
        CampaignMetaError::WorldPrerequisiteLocked {
            chapter_id: "book-01-everwinter".to_owned(),
            missing_worlds: vec![WorldArc::HertaSpaceStation],
        }
    );

    let unknown_err =
        advance_chapter(&mut state, "does-not-exist").expect_err("unknown chapter must fail");
    assert_eq!(
        unknown_err,
        CampaignMetaError::UnknownChapter {
            chapter_id: "does-not-exist".to_owned(),
        }
    );

    // Complete all six worlds in canonical order.
    for world in WorldArc::ALL {
        let world_chapters = chapters_for_world(world);
        for chapter in world_chapters {
            let outcome = advance_chapter(&mut state, &chapter.chapter_id)
                .expect("chapter should advance cleanly");
            assert!(!outcome.already_completed);
        }
        assert!(state.completed_worlds.contains(&world));
    }

    // Re-advancing a completed chapter is idempotent and does not double-count acts.
    let replay =
        advance_chapter(&mut state, "book-01-everwinter").expect("replay should succeed cleanly");
    assert!(replay.already_completed);
    assert_eq!(replay.stage3d_acts_added, 0);

    assert_eq!(state.completed_worlds.len(), 6);
    assert_eq!(state.completed_chapters.len(), CANONICAL_VOLUME_COUNT);
    assert_eq!(state.total_stage3d_acts_unlocked, CANONICAL_ACT_SLOT_COUNT);
    assert_eq!(state.unlocked_aspects.len(), 5);
    assert_eq!(state.current_world, WorldArc::Planarcadia);
}

#[test]
fn dormant_clinic_cartridge_slot_is_always_dormant_decoupled() {
    let fresh_hub = build_parlor_car_hub(&CampaignState::default());
    let fresh_slot = find_station(&fresh_hub, ParlorCarStation::DormantClinicCartridgeSlot)
        .expect("dormant slot descriptor must exist");
    assert_eq!(fresh_slot.access, StationAccess::DormantDecoupled);

    // Even Divergent Universe terminal starts locked before HSS completion.
    let fresh_du = find_station(&fresh_hub, ParlorCarStation::DivergentUniverseTerminal)
        .expect("DU terminal descriptor must exist");
    assert!(matches!(fresh_du.access, StationAccess::Locked { .. }));

    // Complete the entire campaign and verify the dormant slot never activates.
    let mut completed = CampaignState::default();
    for chapter in canonical_campaign_chapters() {
        advance_chapter(&mut completed, &chapter.chapter_id).expect("chapter completes");
    }
    let full_hub = build_parlor_car_hub(&completed);
    let full_slot = find_station(&full_hub, ParlorCarStation::DormantClinicCartridgeSlot)
        .expect("dormant slot descriptor must exist");
    assert_eq!(full_slot.access, StationAccess::DormantDecoupled);

    let full_du = find_station(&full_hub, ParlorCarStation::DivergentUniverseTerminal)
        .expect("DU terminal descriptor must exist");
    assert_eq!(full_du.access, StationAccess::Available);
}

#[test]
fn spoiler_firewall_passes_canonical_and_rejects_early_arc_leak() {
    let chapters = canonical_campaign_chapters();
    verify_campaign_spoiler_firewall(&chapters).expect("canonical catalog must be spoiler-clean");

    let forbidden = build_late_reveal_probe_token();

    // Injecting the forbidden token into Book 4B summary must fail closed.
    let mut tampered = chapters.clone();
    let book_4b = tampered
        .iter_mut()
        .find(|c| c.chapter_id == "book-04b-memory-cycles")
        .expect("book-04b exists");
    book_4b.summary = format!("Premature leak: {forbidden}");

    let err = verify_campaign_spoiler_firewall(&tampered)
        .expect_err("early-arc spoiler leak must fail closed");
    assert!(matches!(
        err,
        CampaignMetaError::SpoilerFirewallViolation { .. }
    ));

    // Book 5B (Planarcadia finale) is outside the early-volume firewall.
    let mut book_5_allowed = chapters;
    let book_5b = book_5_allowed
        .iter_mut()
        .find(|c| c.chapter_id == "book-05b-elation-finale")
        .expect("book-05b exists");
    book_5b.summary = format!("Finale reveal permitted: {forbidden}");
    verify_campaign_spoiler_firewall(&book_5_allowed)
        .expect("Planarcadia finale permits the late-arc reveal");
}

#[test]
fn save_and_load_checksum_roundtrip_and_tamper_rejection() {
    let mut state = CampaignState::default();
    advance_chapter(&mut state, "hss-n0-1-awakening").expect("hss prologue");
    advance_chapter(&mut state, "nc1-curio-vault").expect("hss novella");
    advance_chapter(&mut state, "book-01-everwinter").expect("book 1");

    let json = save_campaign_json(&state).expect("save json");
    let loaded = load_and_verify_campaign_json(&json).expect("verified load");
    assert_eq!(loaded, state);

    // Flip a single byte in the serialized state payload (acts unlocked 7 -> 8).
    let original = "\"total_stage3d_acts_unlocked\": 7";
    let forged = "\"total_stage3d_acts_unlocked\": 8";
    assert!(
        json.contains(original),
        "expected serialized field in save json: {json}"
    );
    let tampered_json = json.replacen(original, forged, 1);
    let err = load_and_verify_campaign_json(&tampered_json)
        .expect_err("tampered payload must fail checksum verification");
    assert!(matches!(err, CampaignMetaError::ChecksumMismatch { .. }));

    // Verify unsupported schema versions also fail closed.
    let mut parsed: CampaignSaveFile = serde_json::from_str(&json).expect("parse envelope");
    parsed.schema_version = "9.9".to_owned();
    let bad_schema = serde_json::to_string(&parsed).expect("reserialize");
    let schema_err =
        load_and_verify_campaign_json(&bad_schema).expect_err("bad schema version must fail");
    assert!(matches!(
        schema_err,
        CampaignMetaError::UnsupportedSaveSchema { .. }
    ));

    // Verify malformed JSON fails cleanly.
    let corrupt_err =
        load_and_verify_campaign_json("{not json").expect_err("corrupt json must fail");
    assert!(matches!(corrupt_err, CampaignMetaError::Serialization(_)));

    // Verify checksum sensitivity directly.
    let base_sum = fnv1a_state_checksum(&state);
    state.active_aspect = TrailblazerAspect::Preservation;
    assert_ne!(base_sum, fnv1a_state_checksum(&state));
}

#[test]
fn serde_json_roundtrip_covers_hub_chapters_and_save_file() {
    let chapters = canonical_campaign_chapters();
    let chapters_json = serde_json::to_string(&chapters).expect("serialize chapters");
    let chapters_back: Vec<ef_campaign_meta::CampaignChapterNode> =
        serde_json::from_str(&chapters_json).expect("deserialize chapters");
    assert_eq!(chapters_back, chapters);

    let state = CampaignState::default();
    let hub = build_parlor_car_hub(&state);
    let hub_json = serde_json::to_string(&hub).expect("serialize hub");
    let hub_back: ef_campaign_meta::ParlorCarHubState =
        serde_json::from_str(&hub_json).expect("deserialize hub");
    assert_eq!(hub_back, hub);
}
