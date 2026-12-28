//! Integration QA for `ef-asset-swap-orchestrator`: atomic swap/rollback safety,
//! monotonic epoch progression, slot bounds, Dev vs Commercial license gating,
//! and deterministic swap-plan formatting.

#![forbid(unsafe_code)]

use ef_asset_swap_orchestrator::{
    AssetDomain, AssetOriginState, BoundedAssetSwapTable, BuildDistributionMode,
    COMMERCIAL_FALLBACK_NARRATOR_UUID, COMMERCIAL_NARRATOR_FALLBACK_UUID, CharacterAssetLinkStatus,
    CompanionAssetSlot, GameId, LOCKED_NARRATOR_FALLBACK_UUID, LinkedVoiceProfile,
    MAX_SWAP_SLOTS_CAP, MirrorModelLink, PromptBriefLink, SwapBoundsError, SwapSlotCommitOutcome,
    UnifiedAssetSwapRegistry, UnifiedCharacterAssetRecord, VoiceCastEntry, VoiceSourceKind,
    WikiFranchise, clamp_swap_slot_cap_pure, count_reserved_slots_pure, execute_atomic_swap_pure,
    format_swap_plan_text, release_swap_slot_pure, reserve_swap_slot_pure,
    starter_unified_registry,
};

fn test_sha(tag: &str) -> String {
    ef_wiki_voice_catalog::sha256_hex(tag.as_bytes())
}

fn clean_room_char(character_id: &str) -> UnifiedCharacterAssetRecord {
    let sha = test_sha(character_id);
    UnifiedCharacterAssetRecord {
        character_id: character_id.to_owned(),
        clean_room_name: "Solstice Lantern".to_owned(),
        archetype_tag: "prism archivist".to_owned(),
        franchise: GameId::Hsr,
        wiki_franchise: WikiFranchise::HonkaiStarRail,
        model: MirrorModelLink {
            game: GameId::Hsr,
            mirror_slug: "solstice_lantern".to_owned(),
            entry_name: None,
            pmx_path: None,
            pmx_exists: false,
            pmx_byte_len: None,
            pmx_sha256: None,
            portrait_exists: false,
            link_status: CharacterAssetLinkStatus::CleanRoomReplaced,
            lifecycle_state: AssetOriginState::CleanRoomFinal,
            prompt_pack_id: Some("pp-solstice-model-v1".to_owned()),
            temporary_source_ref: None,
            final_artifact_ref: Some(format!("final://models/{character_id}.glb")),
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
                design_prompt: "Warm alto narrator voice with steady articulation.".to_owned(),
                commercial_fallback_uuid: LOCKED_NARRATOR_FALLBACK_UUID.to_owned(),
                clips: Vec::new(),
            },
            lifecycle_state: AssetOriginState::CleanRoomFinal,
            prompt_pack_id: Some("pp-solstice-voice-v1".to_owned()),
            temporary_source_ref: None,
            final_artifact_ref: Some(format!("final://voices/{character_id}.wav")),
            final_sha256: Some(sha.clone()),
        },
        art_slots: vec![CompanionAssetSlot {
            asset_id: format!("{character_id}-art"),
            title: "Original Key Art".to_owned(),
            domain: AssetDomain::CardArt2D,
            prompt_pack_id: format!("pp-{character_id}-art-v1"),
            lifecycle_state: AssetOriginState::CleanRoomFinal,
            temporary_source_ref: None,
            final_artifact_ref: Some(format!("final://art/{character_id}.png")),
            final_sha256: Some(sha.clone()),
        }],
        music_slots: vec![CompanionAssetSlot {
            asset_id: format!("{character_id}-theme"),
            title: "Original Stem Track".to_owned(),
            domain: AssetDomain::MusicStemTrack,
            prompt_pack_id: format!("pp-{character_id}-theme-v1"),
            lifecycle_state: AssetOriginState::CleanRoomFinal,
            temporary_source_ref: None,
            final_artifact_ref: Some(format!("final://audio/{character_id}.wav")),
            final_sha256: Some(sha),
        }],
        prompt_briefs: vec![PromptBriefLink {
            asset_id: format!("{character_id}-art"),
            prompt_pack_id: format!("pp-{character_id}-art-v1"),
            domain: AssetDomain::CardArt2D,
            archetype_tag: "prism archivist".to_owned(),
            clean_room_title: "Solstice Lantern".to_owned(),
        }],
    }
}

#[test]
fn atomic_swap_rollback_and_monotonic_epoch_hold_under_faults() {
    let mut table = BoundedAssetSwapTable::new(4).expect("valid table");
    table = reserve_swap_slot_pure(table, 0, 10).expect("reserve 0");
    table = reserve_swap_slot_pure(table, 1, 20).expect("reserve 1");
    table = reserve_swap_slot_pure(table, 2, 30).expect("reserve 2");
    assert_eq!(count_reserved_slots_pure(&table), 3);

    // Failed swap rolls back atomically, increments epoch, and leaves zero orphan pending state.
    let (after_rb, rb_outcome) =
        execute_atomic_swap_pure(table, 1, 99, false).expect("rollback succeeds");
    assert_eq!(
        rb_outcome,
        SwapSlotCommitOutcome::RolledBack {
            slot: 1,
            restored_handle: 20,
            failed_handle: 99,
            epoch: 1,
        }
    );
    assert_eq!(after_rb.epoch, 1);
    assert_eq!(after_rb.rollbacks_total, 1);
    assert_eq!(after_rb.commits_total, 0);
    assert_eq!(after_rb.slots[1].active_handle, 20);
    assert!(after_rb.slots[1].backup_handle.is_none());
    assert!(!after_rb.slots[1].swap_pending);

    // Duplicate handle rejected without mutating epoch or handles.
    assert_eq!(
        execute_atomic_swap_pure(after_rb, 1, 30, true),
        Err(SwapBoundsError::DuplicateHandle { handle_id: 30 })
    );

    // Successful commit advances epoch strictly beyond rollback epoch.
    let (after_ok, ok_outcome) =
        execute_atomic_swap_pure(after_rb, 1, 200, true).expect("commit succeeds");
    assert_eq!(
        ok_outcome,
        SwapSlotCommitOutcome::Committed {
            slot: 1,
            previous_handle: 20,
            active_handle: 200,
            epoch: 2,
        }
    );
    assert_eq!(after_ok.epoch, 2);
    assert_eq!(after_ok.commits_total, 1);
    assert_eq!(after_ok.rollbacks_total, 1);
    assert_eq!(after_ok.slots[1].active_handle, 200);

    // Epoch overflow fails closed.
    let maxed = BoundedAssetSwapTable {
        epoch: u64::MAX,
        ..after_ok
    };
    assert_eq!(
        execute_atomic_swap_pure(maxed, 1, 201, true),
        Err(SwapBoundsError::SwapEpochOverflow)
    );
}

#[test]
fn slot_capacity_bounds_and_release_guards_fail_closed() {
    assert_eq!(clamp_swap_slot_cap_pure(0), 1);
    assert_eq!(clamp_swap_slot_cap_pure(usize::MAX), MAX_SWAP_SLOTS_CAP);
    assert_eq!(
        BoundedAssetSwapTable::new(0),
        Err(SwapBoundsError::InvalidSlotCap {
            cap: 0,
            max: MAX_SWAP_SLOTS_CAP,
        })
    );
    assert_eq!(
        BoundedAssetSwapTable::new(MAX_SWAP_SLOTS_CAP + 1),
        Err(SwapBoundsError::InvalidSlotCap {
            cap: MAX_SWAP_SLOTS_CAP + 1,
            max: MAX_SWAP_SLOTS_CAP,
        })
    );

    let t0 = BoundedAssetSwapTable::new(2).expect("valid 2-slot table");
    assert_eq!(
        reserve_swap_slot_pure(t0, 2, 1),
        Err(SwapBoundsError::SlotOutOfRange { slot: 2, cap: 2 })
    );
    let t1 = reserve_swap_slot_pure(t0, 0, 50).expect("reserve 0");
    assert_eq!(
        reserve_swap_slot_pure(t1, 1, 50),
        Err(SwapBoundsError::DuplicateHandle { handle_id: 50 })
    );
    let t2 = release_swap_slot_pure(t1, 0).expect("release 0");
    assert_eq!(t2.active_slots, 0);
    assert_eq!(
        release_swap_slot_pure(t2, 0),
        Err(SwapBoundsError::SlotNotReserved { slot: 0 })
    );
}

#[test]
fn commercial_license_gate_narrator_uuid_and_plan_formatting_hold() {
    // Locked narrator UUID agrees across all bridged crates.
    assert_eq!(
        LOCKED_NARRATOR_FALLBACK_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert_eq!(
        LOCKED_NARRATOR_FALLBACK_UUID,
        COMMERCIAL_FALLBACK_NARRATOR_UUID
    );
    assert_eq!(
        LOCKED_NARRATOR_FALLBACK_UUID,
        COMMERCIAL_NARRATOR_FALLBACK_UUID
    );

    // Starter registry passes Dev mode and fails closed in Commercial mode.
    let starter = starter_unified_registry().expect("starter registry");
    let dev_report = starter.evaluate(BuildDistributionMode::Dev);
    assert!(dev_report.allowed);
    let comm_report = starter.evaluate(BuildDistributionMode::Commercial);
    assert!(!comm_report.allowed);
    assert!(!comm_report.blocking_items.is_empty());

    // Formatting is deterministic and pure ASCII.
    let text_a = format_swap_plan_text(&dev_report);
    let text_b = format_swap_plan_text(&dev_report);
    assert_eq!(text_a, text_b);
    assert!(text_a.is_ascii());

    // Fully clean-room character passes Commercial gate cleanly.
    let mut clean_reg = UnifiedAssetSwapRegistry::new();
    clean_reg
        .register(clean_room_char("solstice-lantern"))
        .expect("register clean-room character");
    let clean_report = clean_reg.evaluate(BuildDistributionMode::Commercial);
    assert!(clean_report.allowed);
    assert!(clean_report.blocking_items.is_empty());

    // Tampering with narrator fallback UUID fails Commercial gate closed.
    let mut bad_uuid = clean_room_char("solstice-bad-uuid");
    bad_uuid.voice.cast_entry.commercial_fallback_uuid = "bad-uuid".to_owned();
    let mut bad_reg = UnifiedAssetSwapRegistry::new();
    bad_reg
        .register(bad_uuid)
        .expect("register bad-uuid character");
    let bad_report = bad_reg.evaluate(BuildDistributionMode::Commercial);
    assert!(!bad_report.allowed);
}
