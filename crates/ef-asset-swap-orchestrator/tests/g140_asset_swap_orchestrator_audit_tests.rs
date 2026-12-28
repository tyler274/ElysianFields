#![forbid(unsafe_code)]
//! Regression tests for `ef-asset-swap-orchestrator` audit findings.

use ef_asset_swap_orchestrator::{
    AssetDomain, AssetOriginState, BuildDistributionMode, CharacterAssetLinkStatus,
    CompanionAssetSlot, GameId, HoyoverseCatalogIndex, LOCKED_NARRATOR_FALLBACK_UUID,
    LinkedVoiceProfile, MirrorModelLink, OrchestratorError, UnifiedAssetSwapRegistry,
    UnifiedCharacterAssetRecord, VoiceCastEntry, VoiceSourceKind, WikiFranchise,
};

fn valid_sha(tag: &str) -> String {
    ef_wiki_voice_catalog::sha256_hex(tag.as_bytes())
}

fn clean_record(character_id: &str) -> UnifiedCharacterAssetRecord {
    let sha = valid_sha(character_id);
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
                design_prompt: "Warm alto narrator voice.".to_owned(),
                commercial_fallback_uuid: LOCKED_NARRATOR_FALLBACK_UUID.to_owned(),
                clips: Vec::new(),
            },
            lifecycle_state: AssetOriginState::CleanRoomFinal,
            prompt_pack_id: Some("pp-voice-v1".to_owned()),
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
            final_sha256: Some(sha),
        }],
        music_slots: Vec::new(),
        prompt_briefs: Vec::new(),
    }
}

#[test]
fn register_rejects_path_traversal_character_ids() {
    for hostile in ["../escape", "a/b", "a\\b", "bad\0id"] {
        let mut reg = UnifiedAssetSwapRegistry::new();
        let err = reg
            .register(clean_record(hostile))
            .expect_err("path traversal character_id must be rejected");
        assert!(matches!(
            err,
            OrchestratorError::CleanRoomViolation {
                field: "character_id",
                ..
            }
        ));
    }
}

#[test]
fn evaluate_fails_closed_when_lifecycle_registry_errors_on_duplicate_asset_id() {
    let mut reg = UnifiedAssetSwapRegistry::new();
    let mut rec = clean_record("dup-hero");
    // Duplicate companion asset_id triggers LifecycleError in build_lifecycle_registry().
    let dup = rec.art_slots[0].clone();
    rec.art_slots.push(dup);
    reg.register(rec).expect("register dup-hero");

    let comm = reg.evaluate(BuildDistributionMode::Commercial);
    assert!(!comm.allowed);
    assert!(
        comm.blocking_items
            .iter()
            .any(|b| b.code == "lifecycle_registry_error"),
        "expected lifecycle_registry_error blocking item, got {:?}",
        comm.blocking_items
    );
}

#[test]
fn link_against_index_does_not_match_arbitrary_rig_on_empty_slug() {
    let mut reg = UnifiedAssetSwapRegistry::new();
    let mut rec = clean_record("empty-slug");
    rec.model.lifecycle_state = AssetOriginState::TemporaryMirror;
    rec.model.mirror_slug = "   ".to_owned();
    reg.register(rec).expect("register empty-slug");

    let index = HoyoverseCatalogIndex {
        mirror_root: "mirror".to_owned(),
        entries: vec![ef_hoyo_model_catalog::CatalogEntry {
            game: GameId::Hsr,
            is_skin: false,
            id: 1,
            name: "Some Rig".to_owned(),
            slug: String::new(),
            search_key: "somerig".to_owned(),
            weapon_type: String::new(),
            element: String::new(),
            gender: String::new(),
            rarity: 5,
            region: None,
            directory: "mirror/hsr/some_rig".to_owned(),
            pmx_file: "model.pmx".to_owned(),
            portrait_file: "portrait.png".to_owned(),
            exception: false,
            pmx: ef_hoyo_model_catalog::ResolvedAsset {
                path: Some("mirror/hsr/some_rig/model.pmx".to_owned()),
                exists: true,
                byte_len: Some(1024),
                sha256: None,
            },
            portrait: ef_hoyo_model_catalog::ResolvedAsset {
                path: None,
                exists: false,
                byte_len: None,
                sha256: None,
            },
        }],
        missing_catalogs: Vec::new(),
        summary: ef_hoyo_model_catalog::CatalogSummary {
            total_entries: 1,
            skin_entries: 0,
            present_pmx_count: 1,
            present_portrait_count: 0,
            by_game: std::collections::BTreeMap::new(),
        },
    };
    let stats = reg.link_against_index(&index);
    assert_eq!(stats.linked_count, 0);
    assert_eq!(stats.missing_count, 1);
    assert_eq!(
        reg.get("empty-slug").expect("record").model.link_status,
        CharacterAssetLinkStatus::MissingInMirror
    );
}
