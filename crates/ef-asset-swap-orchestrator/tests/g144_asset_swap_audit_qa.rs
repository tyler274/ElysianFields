#![forbid(unsafe_code)]
//! Audit QA tests for `ef-asset-swap-orchestrator` atomic rollback,
//! slot bounds, duplicate-handle guards, and character_id sanitization.

use ef_asset_swap_orchestrator::{
    AssetDomain, AssetOriginState, BoundedAssetSwapTable, CharacterAssetLinkStatus,
    CompanionAssetSlot, GameId, LOCKED_NARRATOR_FALLBACK_UUID, LinkedVoiceProfile,
    MAX_SWAP_SLOTS_CAP, MirrorModelLink, OrchestratorError, SwapBoundsError, SwapSlotCommitOutcome,
    UnifiedAssetSwapRegistry, UnifiedCharacterAssetRecord, VoiceCastEntry, VoiceSourceKind,
    WikiFranchise, clamp_swap_slot_cap_pure, execute_atomic_swap_pure, release_swap_slot_pure,
    reserve_swap_slot_pure,
};

fn clean_record(character_id: &str) -> UnifiedCharacterAssetRecord {
    let sha = "a".repeat(64);
    UnifiedCharacterAssetRecord {
        character_id: character_id.to_owned(),
        clean_room_name: "Solstice Lantern".to_owned(),
        archetype_tag: "prism archivist".to_owned(),
        franchise: GameId::Hsr,
        wiki_franchise: WikiFranchise::HonkaiStarRail,
        model: MirrorModelLink {
            game: GameId::Hsr,
            mirror_slug: "aglaea".to_owned(),
            entry_name: None,
            pmx_path: None,
            pmx_exists: false,
            pmx_byte_len: None,
            pmx_sha256: None,
            portrait_exists: false,
            link_status: CharacterAssetLinkStatus::CleanRoomReplaced,
            lifecycle_state: AssetOriginState::CleanRoomFinal,
            prompt_pack_id: Some("pp-model-v1".to_owned()),
            temporary_source_ref: None,
            final_artifact_ref: Some("final://models/test.glb".to_owned()),
            final_sha256: Some(sha.clone()),
        },
        voice: LinkedVoiceProfile {
            cast_entry: VoiceCastEntry {
                speaker_id: character_id.to_owned(),
                display_name: "Solstice Lantern".to_owned(),
                franchise: WikiFranchise::HonkaiStarRail,
                source_kind: VoiceSourceKind::DesignedFallback,
                non_commercial_only: false,
                voice_id: Some(LOCKED_NARRATOR_FALLBACK_UUID.to_owned()),
                design_prompt: "Warm alto narrator voice.".to_owned(),
                commercial_fallback_uuid: LOCKED_NARRATOR_FALLBACK_UUID.to_owned(),
                clips: Vec::new(),
            },
            lifecycle_state: AssetOriginState::CleanRoomFinal,
            prompt_pack_id: Some("pp-voice-v1".to_owned()),
            temporary_source_ref: None,
            final_artifact_ref: Some("final://voices/test.wav".to_owned()),
            final_sha256: Some(sha.clone()),
        },
        art_slots: vec![CompanionAssetSlot {
            asset_id: "test-art".to_owned(),
            title: "Original Key Art".to_owned(),
            domain: AssetDomain::CardArt2D,
            prompt_pack_id: "pp-test-art-v1".to_owned(),
            lifecycle_state: AssetOriginState::CleanRoomFinal,
            temporary_source_ref: None,
            final_artifact_ref: Some("final://art/test.png".to_owned()),
            final_sha256: Some(sha),
        }],
        music_slots: Vec::new(),
        prompt_briefs: Vec::new(),
    }
}

#[test]
fn atomic_swap_slot_table_enforces_caps_epochs_and_rollback() {
    assert_eq!(clamp_swap_slot_cap_pure(0), 1);
    assert_eq!(clamp_swap_slot_cap_pure(usize::MAX), MAX_SWAP_SLOTS_CAP);
    assert!(matches!(
        BoundedAssetSwapTable::new(0),
        Err(SwapBoundsError::InvalidSlotCap { .. })
    ));
    assert!(matches!(
        BoundedAssetSwapTable::new(MAX_SWAP_SLOTS_CAP + 1),
        Err(SwapBoundsError::InvalidSlotCap { .. })
    ));

    let t0 = BoundedAssetSwapTable::new(2).expect("table");
    let t1 = reserve_swap_slot_pure(t0, 0, 100).expect("reserve 0");
    assert!(matches!(
        reserve_swap_slot_pure(t1, 1, 100),
        Err(SwapBoundsError::DuplicateHandle { handle_id: 100 })
    ));
    let t2 = reserve_swap_slot_pure(t1, 1, 200).expect("reserve 1");

    // Failed swap rolls back cleanly without orphan backup/pending state.
    let (t3, rb) = execute_atomic_swap_pure(t2, 0, 999, false).expect("rollback");
    assert!(matches!(
        rb,
        SwapSlotCommitOutcome::RolledBack {
            slot: 0,
            restored_handle: 100,
            failed_handle: 999,
            epoch: 1,
        }
    ));
    assert_eq!(t3.slots[0].active_handle, 100);
    assert!(t3.slots[0].backup_handle.is_none());
    assert!(!t3.slots[0].swap_pending);

    // Commit rejects handle already owned by another slot.
    assert!(matches!(
        execute_atomic_swap_pure(t3, 0, 200, true),
        Err(SwapBoundsError::DuplicateHandle { handle_id: 200 })
    ));

    // Release rejects unreserved slot after freeing.
    let t4 = release_swap_slot_pure(t3, 0).expect("release 0");
    assert!(matches!(
        release_swap_slot_pure(t4, 0),
        Err(SwapBoundsError::SlotNotReserved { slot: 0 })
    ));
}

#[test]
fn registry_rejects_encoded_traversal_alt_separators_and_controls() {
    let mut reg = UnifiedAssetSwapRegistry::new();
    for bad_id in [
        "../evil",
        "bad/slash",
        "bad\\slash",
        "bad\u{0085}ctrl",
        "bad\u{2044}slash",
        "bad\u{FF0F}slash",
        "bad%2e%2eid",
        "bad%2fid",
        "bad%5cid",
        "bad%00id",
    ] {
        let rec = clean_record(bad_id);
        assert!(
            matches!(
                reg.register(rec),
                Err(OrchestratorError::CleanRoomViolation { .. })
            ),
            "expected CleanRoomViolation for {bad_id:?}"
        );
    }
}
