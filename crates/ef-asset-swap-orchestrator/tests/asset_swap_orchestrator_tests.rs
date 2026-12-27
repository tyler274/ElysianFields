#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::path::Path;

use ef_asset_swap_orchestrator::{
    AssetDomain, AssetOriginState, AssetSlotDomain, BuildDistributionMode,
    COMMERCIAL_FALLBACK_NARRATOR_UUID, COMMERCIAL_NARRATOR_FALLBACK_UUID, CatalogIndexOptions,
    CharacterAssetLinkStatus, CompanionAssetSlot, DEFAULT_MIRROR_ROOT, GameId,
    LOCKED_NARRATOR_FALLBACK_UUID, LinkedVoiceProfile, MirrorModelLink, OrchestratorError,
    PromptBriefLink, UnifiedAssetSwapRegistry, UnifiedCharacterAssetRecord, VoiceCastEntry,
    VoiceSourceKind, WikiFranchise, format_mirror_link_text, format_swap_plan_text,
    lint_text_clean_room, starter_replacement_briefs, starter_unified_registry,
};

fn valid_sha(tag: &str) -> String {
    ef_wiki_voice_catalog::sha256_hex(tag.as_bytes())
}

fn clean_room_record(character_id: &str) -> UnifiedCharacterAssetRecord {
    let sha = valid_sha(character_id);
    UnifiedCharacterAssetRecord {
        character_id: character_id.to_owned(),
        clean_room_name: "Aurelia Threadweaver".to_owned(),
        archetype_tag: "golden-thread oracle".to_owned(),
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
            prompt_pack_id: Some("pp-test-model-v1".to_owned()),
            temporary_source_ref: None,
            final_artifact_ref: Some(format!("final://models/{character_id}.glb")),
            final_sha256: Some(sha.clone()),
        },
        voice: LinkedVoiceProfile {
            cast_entry: VoiceCastEntry {
                speaker_id: character_id.to_owned(),
                display_name: "Aurelia Threadweaver".to_owned(),
                franchise: WikiFranchise::HonkaiStarRail,
                source_kind: VoiceSourceKind::DesignedFallback,
                non_commercial_only: false,
                voice_id: Some(LOCKED_NARRATOR_FALLBACK_UUID.to_owned()),
                design_prompt: "Serene warm alto voice with crisp studio articulation.".to_owned(),
                commercial_fallback_uuid: LOCKED_NARRATOR_FALLBACK_UUID.to_owned(),
                clips: Vec::new(),
            },
            lifecycle_state: AssetOriginState::CleanRoomFinal,
            prompt_pack_id: Some("pp-test-voice-v1".to_owned()),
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
            archetype_tag: "golden-thread oracle".to_owned(),
            clean_room_title: "Aurelia Threadweaver".to_owned(),
        }],
    }
}

#[test]
fn locked_narrator_uuid_matches_all_crates() {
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
}

#[test]
fn starter_seed_covers_all_prompt_forge_briefs_and_gates_properly() {
    let registry = starter_unified_registry().expect("starter unified registry");
    assert_eq!(registry.len(), 12);

    let starter_ids: BTreeSet<String> = starter_replacement_briefs()
        .into_iter()
        .map(|b| b.asset_id)
        .collect();
    let linked_ids: BTreeSet<String> = registry
        .records()
        .flat_map(|r| r.prompt_briefs.iter().map(|b| b.asset_id.clone()))
        .collect();
    assert_eq!(linked_ids, starter_ids);

    // Dev mode permits mirrored PMX models + non-commercial cloned voices with advisories.
    let dev_report = registry.evaluate(BuildDistributionMode::Dev);
    assert!(dev_report.allowed);
    assert_eq!(dev_report.total_characters, 12);
    assert_eq!(dev_report.cloned_voice_count, 12);
    assert_eq!(dev_report.mirrored_pmx_count, 12);
    assert_eq!(dev_report.missing_narrator_fallback_count, 0);
    assert_eq!(dev_report.missing_design_prompt_count, 0);
    assert!(!dev_report.advisories.is_empty());

    // Commercial mode fails closed on starter mirrored state.
    let comm_err = registry
        .enforce(BuildDistributionMode::Commercial)
        .expect_err("commercial mode must reject starter mirror state");
    assert!(matches!(
        comm_err,
        OrchestratorError::CommercialGateBlocked { .. }
    ));

    let comm_report = registry.evaluate(BuildDistributionMode::Commercial);
    assert!(!comm_report.allowed);
    assert_eq!(comm_report.commercial_ready_characters, 0);
    assert!(!comm_report.blocking_items.is_empty());

    let dev_text = format_swap_plan_text(&dev_report);
    let comm_text = format_swap_plan_text(&comm_report);
    assert!(dev_text.is_ascii());
    assert!(comm_text.is_ascii());
    assert!(dev_text.contains(LOCKED_NARRATOR_FALLBACK_UUID));
    assert!(comm_text.contains("allowed=false"));
}

#[test]
fn commercial_gate_cross_domain_matrix() {
    // 1. All CleanRoomFinal + commercial designed voice + valid narrator fallback -> PASS.
    let mut all_clean = UnifiedAssetSwapRegistry::new();
    all_clean
        .register(clean_room_record("clean-hero"))
        .expect("register clean-hero");
    let ok_report = all_clean
        .enforce(BuildDistributionMode::Commercial)
        .expect("fully finalized clean-room registry must pass commercial gate");
    assert!(ok_report.allowed);
    assert_eq!(ok_report.commercial_ready_characters, 1);
    assert!(ok_report.blocking_items.is_empty());

    // 2. Model swapped to CleanRoomFinal, voice still WikiCloned -> BLOCKED.
    let mut voice_cloned = UnifiedAssetSwapRegistry::new();
    let mut rec = clean_room_record("voice-cloned");
    rec.voice.cast_entry.source_kind = VoiceSourceKind::WikiCloned;
    rec.voice.cast_entry.non_commercial_only = true;
    voice_cloned.register(rec).expect("register voice-cloned");
    let report = voice_cloned.evaluate(BuildDistributionMode::Commercial);
    assert!(!report.allowed);
    assert!(report.blocking_items.iter().any(|b| {
        b.domain == AssetSlotDomain::Voice && b.code == "commercial_cloned_voice_blocked"
    }));
    // Dev mode still allows it.
    assert!(voice_cloned.evaluate(BuildDistributionMode::Dev).allowed);

    // 3. Voice commercial, model still TemporaryMirror -> BLOCKED.
    let mut model_mirror = UnifiedAssetSwapRegistry::new();
    let mut rec = clean_room_record("model-mirror");
    rec.model.lifecycle_state = AssetOriginState::TemporaryMirror;
    rec.model.temporary_source_ref = Some("mirror://hsr/aglaea".to_owned());
    rec.model.final_artifact_ref = None;
    rec.model.final_sha256 = None;
    model_mirror.register(rec).expect("register model-mirror");
    let report = model_mirror.evaluate(BuildDistributionMode::Commercial);
    assert!(!report.allowed);
    assert!(report.blocking_items.iter().any(|b| {
        b.domain == AssetSlotDomain::Model3D && b.code == "temporary_mirror_unswapped"
    }));

    // 4. Model & voice clean, art slot still GeneratedCandidate -> BLOCKED.
    let mut art_pending = UnifiedAssetSwapRegistry::new();
    let mut rec = clean_room_record("art-pending");
    rec.art_slots[0].lifecycle_state = AssetOriginState::GeneratedCandidate;
    rec.art_slots[0].final_artifact_ref = None;
    rec.art_slots[0].final_sha256 = None;
    art_pending.register(rec).expect("register art-pending");
    let report = art_pending.evaluate(BuildDistributionMode::Commercial);
    assert!(!report.allowed);
    assert!(
        report
            .blocking_items
            .iter()
            .any(|b| b.domain == AssetSlotDomain::Art && b.code == "candidate_unfinalized")
    );

    // 5. Model, voice, art clean, music slot still TemporaryMirror -> BLOCKED.
    let mut music_pending = UnifiedAssetSwapRegistry::new();
    let mut rec = clean_room_record("music-pending");
    rec.music_slots[0].lifecycle_state = AssetOriginState::TemporaryMirror;
    rec.music_slots[0].final_artifact_ref = None;
    rec.music_slots[0].final_sha256 = None;
    music_pending.register(rec).expect("register music-pending");
    let report = music_pending.evaluate(BuildDistributionMode::Commercial);
    assert!(!report.allowed);
    assert!(
        report
            .blocking_items
            .iter()
            .any(|b| b.domain == AssetSlotDomain::Music && b.code == "temporary_mirror_unswapped")
    );

    // 6. CleanRoomFinal slot with lingering temporary_source_ref -> BLOCKED.
    let mut lingering = UnifiedAssetSwapRegistry::new();
    let mut rec = clean_room_record("lingering-ref");
    rec.model.temporary_source_ref = Some("mirror://hsr/stale".to_owned());
    lingering.register(rec).expect("register lingering-ref");
    let report = lingering.evaluate(BuildDistributionMode::Commercial);
    assert!(!report.allowed);
    assert_eq!(report.lingering_mirror_ref_count, 1);
    assert!(
        report
            .blocking_items
            .iter()
            .any(|b| b.code == "lingering_temporary_source_ref")
    );
}

#[test]
fn narrator_fallback_uuid_and_design_prompt_are_enforced() {
    let mut reg = UnifiedAssetSwapRegistry::new();
    let mut rec = clean_room_record("bad-fallback");
    rec.voice.cast_entry.commercial_fallback_uuid =
        "deadbeef-0000-0000-0000-000000000000".to_owned();
    reg.register(rec).expect("register bad-fallback");

    let comm = reg.evaluate(BuildDistributionMode::Commercial);
    assert!(!comm.allowed);
    assert_eq!(comm.missing_narrator_fallback_count, 1);
    assert!(
        comm.blocking_items
            .iter()
            .any(|b| b.code == "invalid_narrator_fallback_uuid")
    );

    let dev = reg.evaluate(BuildDistributionMode::Dev);
    assert!(dev.allowed);
    assert!(
        dev.advisories
            .iter()
            .any(|a| a.contains(LOCKED_NARRATOR_FALLBACK_UUID))
    );

    let mut no_prompt = UnifiedAssetSwapRegistry::new();
    let mut rec2 = clean_room_record("no-prompt");
    rec2.voice.cast_entry.design_prompt = "   ".to_owned();
    no_prompt.register(rec2).expect("register no-prompt");
    let comm2 = no_prompt.evaluate(BuildDistributionMode::Commercial);
    assert!(!comm2.allowed);
    assert_eq!(comm2.missing_design_prompt_count, 1);
    assert!(
        comm2
            .blocking_items
            .iter()
            .any(|b| b.code == "missing_voice_design_prompt")
    );
}

#[test]
fn spoiler_firewall_and_pure_ascii_output() {
    // Construct blocked token dynamically so no literal appears in source.
    let blocked_token = ["Ni", "hi", "lux"].concat();
    let blocked_lower = blocked_token.to_ascii_lowercase();

    let registry = starter_unified_registry().expect("starter unified registry");
    for record in registry.records() {
        assert!(record.clean_room_name.is_ascii());
        assert!(record.archetype_tag.is_ascii());
        assert!(lint_text_clean_room("clean_room_name", &record.clean_room_name).is_empty());
        assert!(lint_text_clean_room("archetype_tag", &record.archetype_tag).is_empty());
        assert!(
            !record
                .clean_room_name
                .to_ascii_lowercase()
                .contains(&blocked_lower)
        );
        assert!(
            !record
                .archetype_tag
                .to_ascii_lowercase()
                .contains(&blocked_lower)
        );
    }

    let dev_json = serde_json::to_string(&registry.evaluate(BuildDistributionMode::Dev))
        .expect("serialize dev report");
    let comm_json = serde_json::to_string(&registry.evaluate(BuildDistributionMode::Commercial))
        .expect("serialize commercial report");
    assert!(dev_json.is_ascii());
    assert!(comm_json.is_ascii());
    assert!(!dev_json.to_ascii_lowercase().contains(&blocked_lower));
    assert!(!comm_json.to_ascii_lowercase().contains(&blocked_lower));

    // Verify commercial gate actively catches injected blocked token.
    let mut poisoned = UnifiedAssetSwapRegistry::new();
    let mut rec = clean_room_record("poisoned");
    rec.clean_room_name = blocked_token;
    poisoned.register(rec).expect("register poisoned");
    let report = poisoned.evaluate(BuildDistributionMode::Commercial);
    assert!(!report.allowed);
    assert!(
        report
            .blocking_items
            .iter()
            .any(|b| b.code == "clean_room_name_violation")
    );
}

#[test]
fn opportunistic_live_offline_mirror_linking() {
    let mirror_root = Path::new(DEFAULT_MIRROR_ROOT);
    if !mirror_root.is_dir() {
        eprintln!(
            "skipping live offline mirror test: {} not present",
            mirror_root.display()
        );
        return;
    }

    let mut registry = starter_unified_registry().expect("starter unified registry");
    let stats = registry
        .link_against_mirror(
            mirror_root,
            CatalogIndexOptions {
                compute_hashes: false,
                include_skins: true,
            },
        )
        .expect("offline mirror linking should succeed");

    assert!(stats.indexed_entries > 0);
    assert_eq!(stats.linked_count + stats.missing_count, registry.len());
    assert!(stats.linked_count > 0);

    let report = registry.evaluate(BuildDistributionMode::Dev);
    assert!(report.allowed);
    assert_eq!(report.linked_mirror_pmx_present_count, stats.linked_count);

    let rendered = format_mirror_link_text(&stats, &report);
    assert!(rendered.is_ascii());
    assert!(rendered.contains("Offline Mirror Link"));
}
