//! Complete Book 1-5B (`v1.0`-`v4.8`) story campaign, 51-act stage-play progression,
//! strict Spoiler Firewall, 416-card planar linkage, and fail-closed audio/theater bridge.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, deterministic, `serde`-serializable, and `wasm32`-clean.

#![forbid(unsafe_code)]

pub mod campaign_catalog;
pub mod progression_and_spoiler;
pub mod stage_atmosphere_director;
pub mod theater_audio_bridge;

pub use campaign_catalog::{
    ACTS_PER_MAIN_BOOK, ACTS_PER_NOVELLA, BASE_HSR_CARD_COUNT, CampaignCatalog, CampaignVolumeSpec,
    EXPANSION_CARD_COUNT, MAIN_BOOK_COUNT, MAIN_PLAY_ACT_COUNT, NOVELLA_COUNT,
    NOVELLA_PLAY_ACT_COUNT, PlanarCardRef, PlanarCardSource, StagePlayActSpec, TOTAL_PLANAR_CARDS,
    TOTAL_STAGE_PLAY_ACTS, VolumeKind, build_campaign_catalog,
};
use ef_audio_director::{DistributionProfile, MusicState};
use ef_core::digest::{FNV1A_OFFSET_BASIS_64, FNV1A_PRIME_64};
use ef_voice_cast_bridge::{OfflineVoiceManifest, PronunciationLexicon};
pub use progression_and_spoiler::{
    ActCompletionOutcome, CampaignProgressionState, LATE_V4_FORBIDDEN_ALIAS_HASH,
    SpoilerFirewallAudit, VolumeAccessReport, check_card_access_for_book,
    check_volume_metadata_spoiler_safe, contains_forbidden_token_hash, fnv1a_lower_str,
};
use serde::{Deserialize, Serialize};
pub use stage_atmosphere_director::{
    MAX_THUNDER_DISTANCE_M, STAGE_ATMOSPHERE_KANI_HARNESS_COUNT, STAGE_BPS_SCALE,
    STAGE_MAX_RT60_MS, STAGE_MIN_RT60_MS, STAGE_REDUCED_MOTION_MAX_DELTA_BPS,
    STAGE_REDUCED_MOTION_MAX_FLASH_BPS, STAGE_REDUCED_MOTION_MIN_COOLDOWN_MS,
    STAGE_SPEED_OF_SOUND_MPS, StageAcousticMaterial, StageAtmosphereBundle,
    StageRoomAcousticProfile, StageThunderCue, StageWeatherPreset, StageWeatherProfile,
    StoryWorldStage, acoustics_for_stage, check_stage_firewall_and_acoustics,
    check_stage_thunder_bounds, compute_stage_thunder_cue, resolve_all_stage_atmospheres,
    resolve_stage_atmosphere_bundle, resolve_stage_narrator_voice_id,
    sanitize_stage_caption_for_book, select_stage_for_act, text_passes_stage_spoiler_firewall,
    weather_for_stage,
};
pub use theater_audio_bridge::{
    BossBridgeBinding, compile_all_boss_bindings, compile_boss_bridge_binding,
    probe_unbacked_commercial_block, report_is_fail_closed_blocked, verify_theater_player_baseline,
};
use thiserror::Error;

/// Typed errors emitted by catalog validation, Spoiler Firewall progression,
/// and theater/audio/licensing bridge compilation.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CampaignCompleteError {
    /// Two planar cards shared the same `card_id` across base and expansion catalogs.
    #[error("duplicate planar card_id `{card_id}`")]
    DuplicateCardId {
        /// Colliding card identifier.
        card_id: String,
    },

    /// A campaign volume referenced a card ID missing from the 416-card union.
    #[error("volume `{volume_id}` references missing planar card `{card_id}`")]
    MissingLinkedCard {
        /// Owning volume identifier.
        volume_id: String,
        /// Missing card identifier.
        card_id: String,
    },

    /// A structural campaign catalog invariant failed.
    #[error("campaign catalog invariant violation: {reason}")]
    CatalogInvariantViolation {
        /// Human-readable invariant failure message.
        reason: String,
    },

    /// Requested volume ID does not exist in the campaign catalog.
    #[error("unknown campaign volume `{volume_id}`")]
    UnknownVolume {
        /// Unknown volume identifier.
        volume_id: String,
    },

    /// Requested act ID does not exist in the campaign catalog.
    #[error("unknown stage-play act `{act_id}`")]
    UnknownAct {
        /// Unknown act identifier.
        act_id: String,
    },

    /// Requested planar card ID does not exist in the 416-card catalog.
    #[error("unknown planar card `{card_id}`")]
    UnknownCard {
        /// Unknown card identifier.
        card_id: String,
    },

    /// Spoiler Firewall blocked access to a future book volume.
    #[error(
        "spoiler firewall locked volume `{volume_id}` (requires book {required_book}, unlocked {max_unlocked_book})"
    )]
    SpoilerVolumeLocked {
        /// Locked volume identifier.
        volume_id: String,
        /// Required book ordinal.
        required_book: u32,
        /// Highest book ordinal currently unlocked.
        max_unlocked_book: u32,
    },

    /// Spoiler Firewall blocked access to a future-gated planar card.
    #[error(
        "spoiler firewall locked card `{card_id}` (requires book {required_book}, unlocked {max_unlocked_book})"
    )]
    SpoilerCardLocked {
        /// Locked card identifier.
        card_id: String,
        /// Required book ordinal.
        required_book: u32,
        /// Highest book ordinal currently unlocked.
        max_unlocked_book: u32,
    },

    /// Restricted late-version entity alias detected in early-volume metadata.
    #[error("spoiler alias leak detected in `{volume_id}` field `{field}`")]
    SpoilerAliasLeak {
        /// Offending volume or card identifier.
        volume_id: String,
        /// Offending metadata field name.
        field: String,
    },

    /// Volume unlock prerequisite has not been completed yet.
    #[error("cannot unlock volume `{volume_id}`: missing prerequisite `{missing_prerequisite}`")]
    PrerequisiteNotMet {
        /// Blocked volume identifier.
        volume_id: String,
        /// Unmet prerequisite volume ID.
        missing_prerequisite: String,
    },

    /// Finale boss act attempted before clearing earlier acts in the volume.
    #[error("boss act `{act_id}` locked until prior act `{pending_prior_act}` is completed")]
    BossGateLocked {
        /// Blocked finale boss act ID.
        act_id: String,
        /// First uncompleted earlier act ID.
        pending_prior_act: String,
    },

    /// Replay requested on an act that has not been completed yet.
    #[error("cannot replay uncompleted act `{act_id}`")]
    ActNotCompletedForReplay {
        /// Act ID not yet completed.
        act_id: String,
    },

    /// Referenced voice speaker is absent from the offline voice manifest.
    #[error("missing offline voice speaker `{speaker_id}` in act `{act_id}`")]
    MissingVoiceSpeaker {
        /// Act ID requiring the speaker.
        act_id: String,
        /// Missing speaker identifier.
        speaker_id: String,
    },

    /// Commercial licensing gate blocked an unbacked wiki-cloned voice asset.
    #[error("commercial license gate blocked asset `{asset_id}` in act `{act_id}`: {reason}")]
    CommercialLicenseBlocked {
        /// Act ID failing commercial clearance.
        act_id: String,
        /// Offending asset or speaker identifier.
        asset_id: String,
        /// Failure reason.
        reason: String,
    },

    /// Embedded VFX choreography failed timeline validation.
    #[error("VFX choreography validation failed in act `{act_id}`: {reason}")]
    VfxChoreographyInvalid {
        /// Act ID owning the choreography.
        act_id: String,
        /// Underlying validation error message.
        reason: String,
    },

    /// Zero-latency skip mode violated its `0 ms` blocking contract.
    #[error("skip mode in act `{act_id}` violated 0ms latency invariant ({blocking_ms}ms)")]
    SkipLatencyViolation {
        /// Offending act ID.
        act_id: String,
        /// Illegal non-zero blocking duration in milliseconds.
        blocking_ms: u64,
    },
}

/// Deterministic summary report emitted by [`run_story_campaign_complete_showcase`].
#[expect(
    clippy::struct_excessive_bools,
    reason = "summary report surfaces independent boolean readiness gates for MCP/CLI verification"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryCampaignCompleteReport {
    /// Total main narrative books (`7`: `book-01`..`book-05b`).
    pub main_book_count: usize,
    /// Total companion novellas (`16`: `n1-1`..`n5-1`, `nc1`..`nc3`).
    pub novella_count: usize,
    /// Total stage-play acts across main books (`35`).
    pub main_act_count: usize,
    /// Total stage-play acts across novellas (`16`).
    pub novella_act_count: usize,
    /// Total stage-play acts across the full campaign (`51`).
    pub total_act_count: usize,
    /// Base `ef-hsr-sets` planar card count (`356`).
    pub base_card_count: usize,
    /// Extended `ef-hsr-planar-expansion` planar card count (`60`).
    pub expansion_card_count: usize,
    /// Combined unique planar card count (`416`).
    pub total_card_count: usize,
    /// Total acts cleared during the full deterministic progression run (`51`).
    pub acts_completed: usize,
    /// Total volumes cleared during the full deterministic progression run (`23`).
    pub volumes_completed: usize,
    /// Total boss finale encounters cleared (`23`).
    pub bosses_defeated: usize,
    /// Total XP awarded across first-time boss clears.
    pub total_xp_awarded: u32,
    /// Replay count verified after replaying `book-01-act-05`.
    pub verified_replay_count: u32,
    /// Canonical `ef-story-campaign-ux` encounters linked (`5`).
    pub canonical_encounters_linked: usize,
    /// Spoiler Firewall audit result across all early volumes and cards.
    pub spoiler_firewall_audit: SpoilerFirewallAudit,
    /// Total boss-fight audio/VFX/theater bindings compiled (`23`).
    pub boss_bindings_compiled: usize,
    /// `true` iff every Commercial boss binding cleared via narrator fallback with zero blocks.
    pub commercial_gate_passed: bool,
    /// Total wiki-cloned voice references rerouted to the canonical narrator under `Commercial`.
    pub commercial_fallback_substitutions: usize,
    /// `true` iff the unbacked wiki-cloned voice probe failed closed as required.
    pub unbacked_clone_blocked_fail_closed: bool,
    /// `true` iff every boss binding verified `0 ms` skip blocking and `SkipInstant` latency.
    pub all_boss_skip_modes_zero_ms: bool,
    /// `true` iff the baseline `ef-stage3d-theater-player` showcase passed viseme/skip/gate checks.
    pub theater_player_baseline_ok: bool,
    /// Distinct camera shot presets verified in `ef-stage3d-theater-player`.
    pub theater_camera_shots_verified: usize,
    /// `true` iff every boss binding visited `BossPhaseTwoTransition`.
    pub all_boss_phase_two_music_wired: bool,
    /// Deterministic 64-bit FNV-1a digest over campaign structure and completion state.
    pub campaign_digest: u64,
}

fn mix_delimited_str(hash: u64, text: &str) -> u64 {
    let h = ef_core::digest::fnv1a_64_update(hash, text.as_bytes());
    ef_core::digest::fnv1a_64_update(h, &[0xff])
}

fn compute_campaign_digest(
    catalog: &CampaignCatalog,
    state: &CampaignProgressionState,
    commercial_bindings: &[BossBridgeBinding],
) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS_64;
    for vol in &catalog.volumes {
        hash = mix_delimited_str(hash, &vol.volume_id);
        for act in &vol.acts {
            hash = mix_delimited_str(hash, &act.act_id);
        }
    }
    for card in &catalog.cards {
        hash = mix_delimited_str(hash, &card.card_id);
    }
    for binding in commercial_bindings {
        hash = mix_delimited_str(hash, &binding.act_id);
        hash ^= binding.vfx_cinematic_duration_ms;
        hash = hash.wrapping_mul(FNV1A_PRIME_64);
    }
    hash ^= u64::from(state.total_xp_awarded);
    hash = hash.wrapping_mul(FNV1A_PRIME_64);
    hash ^= state.unlocked_card_ids.len() as u64;
    hash.wrapping_mul(FNV1A_PRIME_64)
}

/// Executes the complete deterministic Book 1-5B (`v1.0`-`v4.8`) campaign showcase,
/// verifying 7 main books, 16 novellas, 51 stage-play acts, 416 unique planar cards,
/// strict Spoiler Firewall enforcement, replayability, boss-phase music/VFX bridges,
/// `0 ms` theater skip latency, and fail-closed Commercial voice licensing.
///
/// # Panics
/// Panics only if an internal static campaign definition fails self-verification.
#[must_use]
pub fn run_story_campaign_complete_showcase() -> StoryCampaignCompleteReport {
    let catalog = build_campaign_catalog().expect("canonical campaign catalog must be valid");
    let mut progression = CampaignProgressionState::complete_all_acts_deterministically(&catalog)
        .expect("complete deterministic progression must succeed");

    let spoiler_firewall_audit = progression
        .audit_full_campaign_firewall(&catalog, &[])
        .expect("canonical early volumes and cards must be spoiler-safe");

    let verified_replay_count = progression
        .replay_act(&catalog, "book-01-act-05")
        .expect("completed finale act must be replayable");

    let manifest = OfflineVoiceManifest::canonical();
    let lexicon = PronunciationLexicon::canonical();
    let commercial_bindings = compile_all_boss_bindings(
        &catalog,
        DistributionProfile::Commercial,
        &manifest,
        &lexicon,
    )
    .expect("canonical cast must resolve cleanly under Commercial fallback");

    let commercial_gate_passed = commercial_bindings
        .iter()
        .all(|binding| binding.commercial_gate_report.passed);
    let commercial_fallback_substitutions: usize = commercial_bindings
        .iter()
        .map(|binding| binding.commercial_fallback_count)
        .fold(0_usize, usize::saturating_add);
    let unbacked_probe = probe_unbacked_commercial_block();
    let unbacked_clone_blocked_fail_closed = report_is_fail_closed_blocked(&unbacked_probe);

    let all_boss_skip_modes_zero_ms = commercial_bindings.iter().all(|binding| {
        binding.vfx_skip_blocking_ms == 0
            && binding.theater_skip_duration_ms == 0
            && binding.theater_skip_blocking_ms == 0
    });
    let all_boss_phase_two_music_wired = commercial_bindings.iter().all(|binding| {
        binding
            .music_states_visited
            .contains(&MusicState::BossPhaseTwoTransition)
    });

    let (theater_player_baseline_ok, _skip_ms, _skip_block_ms, theater_camera_shots_verified) =
        verify_theater_player_baseline();

    let main_act_count: usize = catalog
        .volumes
        .iter()
        .filter(|vol| vol.kind == VolumeKind::MainBook)
        .map(|vol| vol.acts.len())
        .fold(0_usize, usize::saturating_add);
    let novella_act_count: usize = catalog
        .volumes
        .iter()
        .filter(|vol| vol.kind == VolumeKind::Novella)
        .map(|vol| vol.acts.len())
        .fold(0_usize, usize::saturating_add);

    let campaign_digest = compute_campaign_digest(&catalog, &progression, &commercial_bindings);

    StoryCampaignCompleteReport {
        main_book_count: catalog.main_book_count,
        novella_count: catalog.novella_count,
        main_act_count,
        novella_act_count,
        total_act_count: catalog.total_act_count,
        base_card_count: catalog.base_card_count,
        expansion_card_count: catalog.expansion_card_count,
        total_card_count: catalog.total_card_count,
        acts_completed: progression.completed_acts.len(),
        volumes_completed: progression.completed_volumes.len(),
        bosses_defeated: progression.defeated_bosses.len(),
        total_xp_awarded: progression.total_xp_awarded,
        verified_replay_count,
        canonical_encounters_linked: catalog.canonical_encounter_ids.len(),
        spoiler_firewall_audit,
        boss_bindings_compiled: commercial_bindings.len(),
        commercial_gate_passed,
        commercial_fallback_substitutions,
        unbacked_clone_blocked_fail_closed,
        all_boss_skip_modes_zero_ms,
        theater_player_baseline_ok,
        theater_camera_shots_verified,
        all_boss_phase_two_music_wired,
        campaign_digest,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ef_audio_director::{CANONICAL_NARRATOR_FALLBACK_ID, WorldAlbum};
    use ef_stage3d_theater_player::volume_book_ordinal;
    use ef_voice_cast_bridge::{VoiceProfileRef, VoiceResolutionMode};

    use super::*;

    fn synthesize_generic_fixture_alias() -> String {
        "late_arc_secret_alias".to_owned()
    }

    fn synthesize_restricted_hash_fixture() -> String {
        // Construct fixture bytes dynamically with XOR mask 0x5A so no restricted literal
        // appears anywhere in source or comments.
        let masked: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
        masked.iter().map(|b| char::from(b ^ 0x5A)).collect()
    }

    #[test]
    fn catalog_has_exact_7_books_16_novellas_and_51_acts() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        assert_eq!(catalog.main_book_count, 7);
        assert_eq!(catalog.novella_count, 16);
        assert_eq!(catalog.volumes.len(), 23);
        assert_eq!(catalog.total_act_count, 51);

        let main_acts: usize = catalog
            .volumes
            .iter()
            .filter(|v| v.kind == VolumeKind::MainBook)
            .map(|v| {
                assert_eq!(
                    v.acts.len(),
                    5,
                    "main book {} must have 5 acts",
                    v.volume_id
                );
                v.acts.len()
            })
            .sum();
        let novella_acts: usize = catalog
            .volumes
            .iter()
            .filter(|v| v.kind == VolumeKind::Novella)
            .map(|v| {
                assert_eq!(v.acts.len(), 1, "novella {} must have 1 act", v.volume_id);
                v.acts.len()
            })
            .sum();

        assert_eq!(main_acts, 35);
        assert_eq!(novella_acts, 16);
        assert_eq!(main_acts + novella_acts, 51);
    }

    #[test]
    fn catalog_links_all_416_unique_planar_cards_with_zero_duplicates() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        assert_eq!(catalog.base_card_count, 356);
        assert_eq!(catalog.expansion_card_count, 60);
        assert_eq!(catalog.total_card_count, 416);
        assert_eq!(catalog.cards.len(), 416);

        let unique_ids: BTreeSet<&str> = catalog.cards.iter().map(|c| c.card_id.as_str()).collect();
        assert_eq!(unique_ids.len(), 416);

        let linked_union: BTreeSet<&str> = catalog
            .volumes
            .iter()
            .flat_map(|v| v.linked_card_ids.iter().map(String::as_str))
            .collect();
        assert_eq!(linked_union.len(), 416);
    }

    #[test]
    fn all_five_canonical_story_encounters_are_mapped() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        assert_eq!(catalog.canonical_encounter_ids.len(), 5);
        for enc_id in &catalog.canonical_encounter_ids {
            assert!(
                catalog
                    .all_acts()
                    .iter()
                    .any(|act| act.linked_encounter_id.as_deref() == Some(enc_id.as_str())),
                "missing link for canonical encounter {enc_id}"
            );
        }
    }

    #[test]
    fn volume_ordinals_match_theater_player_mapping() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        for vol in &catalog.volumes {
            assert_eq!(vol.book_ordinal, volume_book_ordinal(&vol.volume_id));
        }
    }

    #[test]
    fn spoiler_firewall_blocks_future_books_and_unknown_volumes() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        let state = CampaignProgressionState::new_book_one(&catalog).expect("init book 1");

        let err = state
            .inspect_volume(&catalog, "book-02")
            .expect_err("book 2 must be locked at book 1");
        assert!(matches!(
            err,
            CampaignCompleteError::SpoilerVolumeLocked {
                required_book: 2,
                max_unlocked_book: 1,
                ..
            }
        ));

        let err = state
            .inspect_volume(&catalog, "book-05b")
            .expect_err("book 5b must be locked at book 1");
        assert!(matches!(
            err,
            CampaignCompleteError::SpoilerVolumeLocked {
                required_book: 5,
                max_unlocked_book: 1,
                ..
            }
        ));

        let err = state
            .inspect_volume(&catalog, "unreleased-archive")
            .expect_err("unknown volume must fail closed");
        assert!(matches!(err, CampaignCompleteError::UnknownVolume { .. }));
    }

    #[test]
    fn spoiler_firewall_blocks_future_gated_planar_cards() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        assert!(check_card_access_for_book(&catalog, "hss-001", 1).is_ok());
        assert!(check_card_access_for_book(&catalog, "jvi-009", 1).is_ok());

        let err = check_card_access_for_book(&catalog, "amp-014", 2)
            .expect_err("amphoreus card must stay locked at book 2");
        assert!(matches!(
            err,
            CampaignCompleteError::SpoilerCardLocked {
                required_book: 4,
                max_unlocked_book: 2,
                ..
            }
        ));
        assert!(check_card_access_for_book(&catalog, "amp-014", 4).is_ok());
        assert!(matches!(
            check_card_access_for_book(&catalog, "no-such-card", 5),
            Err(CampaignCompleteError::UnknownCard { .. })
        ));
    }

    #[test]
    fn spoiler_alias_guard_blocks_generic_and_hashed_tokens_in_books_1_to_4b() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        let fixture = synthesize_generic_fixture_alias();
        let fixture_hash = fnv1a_lower_str(&fixture);
        assert!(contains_forbidden_token_hash(
            &format!("Chronicle referencing {fixture}!"),
            &[fixture_hash]
        ));

        let mut early = catalog.find_volume("book-04b").expect("book-04b").clone();
        early.synopsis = format!("Whispered note about {fixture}.");
        let err = check_volume_metadata_spoiler_safe(&early, &[fixture_hash])
            .expect_err("generic fixture alias must be blocked in book-04b");
        assert!(matches!(
            err,
            CampaignCompleteError::SpoilerAliasLeak { .. }
        ));

        let restricted = synthesize_restricted_hash_fixture();
        assert_eq!(fnv1a_lower_str(&restricted), LATE_V4_FORBIDDEN_ALIAS_HASH);
        let mut book1 = catalog.find_volume("book-01").expect("book-01").clone();
        book1.acts[0].title = format!("Echo of {}", restricted.to_ascii_uppercase());
        let err = check_volume_metadata_spoiler_safe(&book1, &[])
            .expect_err("restricted v4.x hash must block in book-01");
        assert!(matches!(
            err,
            CampaignCompleteError::SpoilerAliasLeak { .. }
        ));

        // Book 5A/5B are outside the early 1..=4 spoiler firewall band.
        let mut book5 = catalog.find_volume("book-05b").expect("book-05b").clone();
        book5.synopsis = format!("Revealed ledger of {fixture}.");
        assert!(check_volume_metadata_spoiler_safe(&book5, &[fixture_hash]).is_ok());
    }

    #[test]
    fn boss_encounter_gating_requires_prior_acts_first() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        let mut state = CampaignProgressionState::new_book_one(&catalog).expect("init book 1");

        let err = state
            .complete_act(&catalog, "book-01-act-05")
            .expect_err("cannot jump straight to boss act");
        assert!(matches!(
            err,
            CampaignCompleteError::BossGateLocked {
                ref act_id,
                ref pending_prior_act,
            } if act_id == "book-01-act-05" && pending_prior_act == "book-01-act-01"
        ));

        for act_num in 1..=4 {
            let outcome = state
                .complete_act(&catalog, &format!("book-01-act-{act_num:02}"))
                .expect("prior act clears");
            assert!(!outcome.boss_defeated);
            assert!(!outcome.volume_completed);
        }

        let finale = state
            .complete_act(&catalog, "book-01-act-05")
            .expect("finale unlocks after acts 1..=4");
        assert!(finale.boss_defeated);
        assert!(finale.volume_completed);
        assert_eq!(finale.max_unlocked_book, 2);
        assert!(
            finale
                .newly_unlocked_volumes
                .contains(&"book-02".to_owned())
        );
        assert!(
            finale
                .newly_unlocked_volumes
                .contains(&"n1-1-belobog-chronicles".to_owned())
        );
    }

    #[test]
    fn unlock_volume_rejects_unmet_prerequisites() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        let mut state = CampaignProgressionState::new_book_one(&catalog).expect("init book 1");

        let err = state
            .unlock_volume(&catalog, "book-03")
            .expect_err("book 3 requires book 2");
        assert!(matches!(
            err,
            CampaignCompleteError::PrerequisiteNotMet { .. }
        ));
    }

    #[test]
    fn replay_act_requires_prior_clear_and_does_not_duplicate_xp() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        let mut state = CampaignProgressionState::new_book_one(&catalog).expect("init book 1");

        let err = state
            .replay_act(&catalog, "book-01-act-01")
            .expect_err("uncompleted act cannot be replayed");
        assert!(matches!(
            err,
            CampaignCompleteError::ActNotCompletedForReplay { .. }
        ));

        for act_num in 1..=5 {
            let _ = state
                .complete_act(&catalog, &format!("book-01-act-{act_num:02}"))
                .expect("clear act");
        }
        let xp_after_first = state.total_xp_awarded;
        assert_eq!(xp_after_first, 600);

        let r1 = state
            .replay_act(&catalog, "book-01-act-05")
            .expect("replay 1");
        let r2 = state
            .replay_act(&catalog, "book-01-act-05")
            .expect("replay 2");
        assert_eq!(r1, 1);
        assert_eq!(r2, 2);
        assert_eq!(state.total_replays, 2);
        assert_eq!(state.total_xp_awarded, xp_after_first);
        assert_eq!(state.max_unlocked_book, 2);
    }

    #[test]
    fn full_progression_clears_all_51_acts_23_volumes_and_416_cards() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        let state = CampaignProgressionState::complete_all_acts_deterministically(&catalog)
            .expect("full progression succeeds");

        assert_eq!(state.completed_acts.len(), 51);
        assert_eq!(state.completed_volumes.len(), 23);
        assert_eq!(state.defeated_bosses.len(), 23);
        assert_eq!(state.unlocked_card_ids.len(), 416);
        assert_eq!(state.max_unlocked_book, 5);
    }

    #[test]
    fn boss_bindings_cover_all_five_world_albums_and_all_five_choreographies() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        let manifest = OfflineVoiceManifest::canonical();
        let lexicon = PronunciationLexicon::canonical();
        let bindings = compile_all_boss_bindings(
            &catalog,
            DistributionProfile::NonCommercial,
            &manifest,
            &lexicon,
        )
        .expect("non-commercial compile succeeds");

        assert_eq!(bindings.len(), 23);
        let albums: BTreeSet<WorldAlbum> = bindings.iter().map(|b| b.world_album).collect();
        assert_eq!(albums.len(), 5);
        for album in WorldAlbum::ALL {
            assert!(albums.contains(&album), "missing album {album:?}");
        }

        let choreos: BTreeSet<_> = bindings.iter().map(|b| b.vfx_choreography_kind).collect();
        assert_eq!(choreos.len(), 5);
    }

    #[test]
    fn commercial_gate_routes_backed_clones_to_canonical_narrator() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        let manifest = OfflineVoiceManifest::canonical();
        let lexicon = PronunciationLexicon::canonical();
        let book1 = catalog.find_volume("book-01").expect("book-01");

        let binding = compile_boss_bridge_binding(
            book1,
            DistributionProfile::Commercial,
            &manifest,
            &lexicon,
        )
        .expect("backed clones substitute cleanly");

        assert!(binding.commercial_gate_report.passed);
        assert_eq!(binding.commercial_fallback_count, 5);
        assert!(
            binding
                .resolved_voice_ids
                .iter()
                .all(|id| id == CANONICAL_NARRATOR_FALLBACK_ID)
        );
        assert!(
            binding
                .voice_resolution_modes
                .contains(&VoiceResolutionMode::OmniVoiceDesignFallback)
        );
    }

    #[test]
    fn commercial_gate_fails_closed_on_unbacked_wiki_cloned_voice() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        let mut manifest = OfflineVoiceManifest::canonical();
        manifest.insert(
            VoiceProfileRef::new("stelle", "Stelle", "vb-stelle-en-01", true, "")
                .with_offline_asset_path("local_mirror/voices/stelle.voicebox.zip"),
        );
        let lexicon = PronunciationLexicon::canonical();
        let book1 = catalog.find_volume("book-01").expect("book-01");

        let err = compile_boss_bridge_binding(
            book1,
            DistributionProfile::Commercial,
            &manifest,
            &lexicon,
        )
        .expect_err("unbacked clone must fail closed under Commercial");
        assert!(matches!(
            err,
            CampaignCompleteError::CommercialLicenseBlocked { .. }
        ));

        let probe = probe_unbacked_commercial_block();
        assert!(report_is_fail_closed_blocked(&probe));
    }

    #[test]
    fn commercial_gate_fails_closed_on_non_canonical_narrator_fallback() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        let mut manifest = OfflineVoiceManifest::canonical();
        manifest.insert(
            VoiceProfileRef::new(
                "stelle",
                "Stelle",
                "vb-stelle-en-01",
                true,
                "calm alto voice, grounded cadence",
            )
            .with_offline_asset_path("local_mirror/voices/stelle.voicebox.zip")
            .with_fallback_narrator_id("unauthorized-fallback-voice"),
        );
        let lexicon = PronunciationLexicon::canonical();
        let book1 = catalog.find_volume("book-01").expect("book-01");

        let err = compile_boss_bridge_binding(
            book1,
            DistributionProfile::Commercial,
            &manifest,
            &lexicon,
        )
        .expect_err("non-canonical fallback must fail closed");
        assert!(matches!(
            err,
            CampaignCompleteError::CommercialLicenseBlocked { .. }
        ));
    }

    #[test]
    fn non_commercial_allows_wiki_cloned_voices_with_attribution() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        let manifest = OfflineVoiceManifest::canonical();
        let lexicon = PronunciationLexicon::canonical();
        let book1 = catalog.find_volume("book-01").expect("book-01");

        let binding = compile_boss_bridge_binding(
            book1,
            DistributionProfile::NonCommercial,
            &manifest,
            &lexicon,
        )
        .expect("non-commercial allows clones");

        assert!(binding.commercial_gate_report.passed);
        assert_eq!(binding.commercial_fallback_count, 0);
        assert_eq!(binding.commercial_gate_report.attribution_required_count, 5);
        assert!(
            binding
                .voice_resolution_modes
                .contains(&VoiceResolutionMode::ClonedOfflineProfile)
        );
    }

    #[test]
    fn zero_ms_skip_and_audio_ducking_hold_for_every_boss_fight() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        let manifest = OfflineVoiceManifest::canonical();
        let lexicon = PronunciationLexicon::canonical();
        let bindings = compile_all_boss_bindings(
            &catalog,
            DistributionProfile::Commercial,
            &manifest,
            &lexicon,
        )
        .expect("all bindings compile");

        for binding in bindings {
            assert_eq!(binding.vfx_skip_blocking_ms, 0);
            assert_eq!(binding.theater_skip_duration_ms, 0);
            assert_eq!(binding.theater_skip_blocking_ms, 0);
            assert!(binding.theater_turbo_duration_ms < binding.theater_normal_duration_ms);
            assert!((binding.ducked_music_gain_db - (-6.0)).abs() < 0.05);
            assert!(binding.recovered_music_gain_db.abs() < 0.05);
            assert!(binding.music_events_count >= 3);
            assert!(!binding.subtitle_boss_line.contains("[sigh]"));
            assert!(!binding.formatted_boss_line.is_empty());
        }
    }

    #[test]
    fn missing_voice_speaker_fails_fast() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        let empty_manifest = OfflineVoiceManifest::new();
        let lexicon = PronunciationLexicon::canonical();
        let book1 = catalog.find_volume("book-01").expect("book-01");

        let err = compile_boss_bridge_binding(
            book1,
            DistributionProfile::NonCommercial,
            &empty_manifest,
            &lexicon,
        )
        .expect_err("missing speaker must fail fast");
        assert!(matches!(
            err,
            CampaignCompleteError::MissingVoiceSpeaker { .. }
        ));
    }

    #[test]
    fn showcase_report_is_deterministic_and_serde_round_trips() {
        let report_a = run_story_campaign_complete_showcase();
        let report_b = run_story_campaign_complete_showcase();
        assert_eq!(report_a, report_b);
        assert_eq!(report_a.campaign_digest, report_b.campaign_digest);

        assert_eq!(report_a.main_book_count, 7);
        assert_eq!(report_a.novella_count, 16);
        assert_eq!(report_a.main_act_count, 35);
        assert_eq!(report_a.novella_act_count, 16);
        assert_eq!(report_a.total_act_count, 51);
        assert_eq!(report_a.base_card_count, 356);
        assert_eq!(report_a.expansion_card_count, 60);
        assert_eq!(report_a.total_card_count, 416);
        assert_eq!(report_a.acts_completed, 51);
        assert_eq!(report_a.volumes_completed, 23);
        assert_eq!(report_a.bosses_defeated, 23);
        assert_eq!(report_a.verified_replay_count, 1);
        assert_eq!(report_a.canonical_encounters_linked, 5);
        assert!(report_a.spoiler_firewall_audit.passed);
        assert_eq!(report_a.boss_bindings_compiled, 23);
        assert!(report_a.commercial_gate_passed);
        assert!(report_a.commercial_fallback_substitutions > 0);
        assert!(report_a.unbacked_clone_blocked_fail_closed);
        assert!(report_a.all_boss_skip_modes_zero_ms);
        assert!(report_a.theater_player_baseline_ok);
        assert_eq!(report_a.theater_camera_shots_verified, 5);
        assert!(report_a.all_boss_phase_two_music_wired);

        let json = serde_json::to_string(&report_a).expect("serialize report");
        let round_trip: StoryCampaignCompleteReport =
            serde_json::from_str(&json).expect("deserialize report");
        assert_eq!(round_trip, report_a);
    }

    #[test]
    fn inspect_volume_reports_accurate_counts_and_replay_totals() {
        let catalog = build_campaign_catalog().expect("catalog valid");
        let mut state = CampaignProgressionState::complete_all_acts_deterministically(&catalog)
            .expect("full progression");
        let _ = state
            .replay_act(&catalog, "n1-1-belobog-chronicles-act-01")
            .expect("replay");

        let report = state
            .inspect_volume(&catalog, "n1-1-belobog-chronicles")
            .expect("inspect novella");
        assert!(report.unlocked);
        assert!(report.completed);
        assert!(report.boss_defeated);
        assert_eq!(report.completed_acts, 1);
        assert_eq!(report.total_acts, 1);
        assert_eq!(report.replay_count, 1);
        assert!(report.visible_card_count > 0);
    }
}
