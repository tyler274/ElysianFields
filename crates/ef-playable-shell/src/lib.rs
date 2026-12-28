#![forbid(unsafe_code)]
//! Cross-platform 6-mode interactive launcher shell, versioned checksummed
//! [`SaveProfileV1`] with atomic backup recovery, and unified input/accessibility routing.

pub mod input_routing;
pub mod launcher;
pub mod live_settings_and_a11y_routing;
pub mod save_profile;

use ef_meta_progression::MetaProgressionError;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use input_routing::{
    AssistAction, InputDeviceKind, InputRouter, InstantSkipAudit, KeyboardParityAudit,
    LaunchModeId, NavDirection, RawGamepadButton, RawInputEvent, RawKey, RemapBindings,
    ShellCommand, TouchGesture,
};
pub use launcher::{
    CommanderPodConfig, LauncherState, MAX_COMMANDER_POD_SEATS, MIN_COMMANDER_POD_SEATS,
    ModeLaunchResult, PlayableShell, RenderBudgetTier, StreamingBudgetCheck, TheaterReplayRequest,
};
pub use live_settings_and_a11y_routing::{
    A11yInputMode, CANONICAL_VRAM_TIER_SPECS, LiveSettingsHotSwapReceipt, LiveShellSettings,
    ShellQualityTier, ShellVramBandSummary, ShellVramHudSnapshot, VramBudgetStatus,
    apply_hotswap_zero_restart, apply_live_settings_hotswap, build_shell_vram_hud_snapshot,
    classify_vram_budget, effective_transition_ms, summarize_live_settings_vram_bands,
    summarize_preset_vram_bands,
};
pub use save_profile::{
    AudioDistributionMode, AudioSubtitlePreferences, CAMPAIGN_CLEAR_VALID_MASK,
    CAMPAIGN_VOLUME_COUNT, ColorVisionPreference, FNV1A_64_OFFSET_BASIS, FNV1A_64_PRIME,
    MAX_SAVE_PAYLOAD_BYTES, SAVE_PROFILE_SCHEMA_V1, SaveLoadOutcome, SaveProfileV1,
    SaveRecoveryStatus, SaveSlotStore, TutorialCompletionState, fnv1a_64_digest,
};

/// Typed errors emitted by save validation, input routing, launcher guards, and mode bridges.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ShellError {
    /// Save payload exceeded [`MAX_SAVE_PAYLOAD_BYTES`].
    #[error("save payload size {actual_bytes} bytes exceeds maximum {max_bytes} bytes")]
    SavePayloadTooLarge {
        /// Observed serialized byte length.
        actual_bytes: usize,
        /// Configured hard byte limit.
        max_bytes: usize,
    },
    /// Save schema version did not match [`SAVE_PROFILE_SCHEMA_V1`].
    #[error("save schema version mismatch: expected {expected}, found {found}")]
    SaveSchemaMismatch {
        /// Required schema version.
        expected: u32,
        /// Observed schema version.
        found: u32,
    },
    /// Save integrity checksum failed verification.
    #[error("save checksum mismatch: expected {expected:#018x}, actual {actual:#018x}")]
    SaveChecksumMismatch {
        /// Recomputed FNV-1a 64-bit checksum.
        expected: u64,
        /// Checksum stored in the save payload.
        actual: u64,
    },
    /// A save profile field violated domain validation invariants.
    #[error("invalid save field `{field}`: {reason}")]
    InvalidSaveField {
        /// Offending field name.
        field: &'static str,
        /// Human-readable validation failure detail.
        reason: String,
    },
    /// JSON serialization or deserialization failed.
    #[error("save serialization error: {0}")]
    SaveSerialization(String),
    /// Neither primary nor backup slot passed validation.
    #[error("unrecoverable save state (primary: {primary_error}; backup: {backup_error})")]
    SaveUnrecoverable {
        /// Primary slot error detail.
        primary_error: String,
        /// Backup slot error detail.
        backup_error: String,
    },
    /// Embedded or active `ef-meta-progression` error.
    #[error("meta-progression error: {0}")]
    MetaProgression(String),
    /// Instant skip contract violated (`latency_ms != 0`).
    #[error("instant skip violated 0ms contract (latency_ms={latency_ms})")]
    SkipLatencyViolation {
        /// Illegal non-zero blocking latency.
        latency_ms: u64,
    },
    /// Commander pod seat count fell outside `4..=6`.
    #[error("invalid commander pod seat count {seats}: expected {min}..={max}")]
    InvalidCommanderPodSeats {
        /// Requested seat count.
        seats: u8,
        /// Minimum allowed seats (`4`).
        min: u8,
        /// Maximum allowed seats (`6`).
        max: u8,
    },
    /// Commander pod Rule 0 power bracket fell outside `1..=5`.
    #[error("invalid commander pod power bracket {bracket}: expected 1..=5")]
    InvalidPodBracket {
        /// Requested bracket value.
        bracket: u8,
    },
    /// Theater Archive blocked replay behind the Spoiler Firewall.
    #[error(
        "spoiler firewall blocked archive volume `{volume_id}` (requires book {required_book}, unlocked {unlocked_book})"
    )]
    SpoilerFirewallBlocked {
        /// Blocked volume ID.
        volume_id: String,
        /// Required book ordinal.
        required_book: u32,
        /// Player's unlocked book ordinal.
        unlocked_book: u32,
    },
    /// Commercial voice licensing check failed closed.
    #[error("commercial voice gate failed: {0}")]
    CommercialVoiceGateFailed(String),
    /// Asset streaming budget check failed.
    #[error("asset streaming budget error: {0}")]
    StreamingBudget(String),
    /// Arena playable slice launch failed.
    #[error("arena playable slice launch failed: {0}")]
    ArenaLaunch(String),
    /// Theater Archive catalog/metadata failure.
    #[error("theater archive error: {0}")]
    TheaterArchive(String),
}

impl From<MetaProgressionError> for ShellError {
    fn from(err: MetaProgressionError) -> Self {
        Self::MetaProgression(err.to_string())
    }
}

/// Consolidated deterministic verification report emitted by [`run_playable_shell_showcase`].
#[expect(
    clippy::struct_excessive_bools,
    reason = "showcase report exposes independent readiness booleans for verification checks"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayableShellReport {
    /// Active save schema version (`1`).
    pub save_schema_version: u32,
    /// FNV-1a 64-bit checksum of the committed `SaveProfileV1`.
    pub save_checksum_fnv1a64: u64,
    /// Whether primary corruption recovered cleanly from backup.
    pub save_corruption_recovered: bool,
    /// Whether oversized payloads failed closed.
    pub oversized_payload_rejected: bool,
    /// Whether schema version mismatches failed closed.
    pub schema_mismatch_rejected: bool,
    /// Keyboard-only reachability audit.
    pub keyboard_parity: KeyboardParityAudit,
    /// Cross-device `0 ms` instant skip audit.
    pub instant_skip: InstantSkipAudit,
    /// Desktop `<= 4 MiB/frame` streaming budget audit.
    pub desktop_budget: StreamingBudgetCheck,
    /// Mobile/WebGPU `<= 1.5 MiB/frame` streaming budget audit.
    pub mobile_webgpu_budget: StreamingBudgetCheck,
    /// Deterministic launch receipts for all 6 shell modes.
    pub launched_modes: Vec<ModeLaunchResult>,
    /// Whether the embedded `ef-meta-progression` v2 envelope verified cleanly.
    pub meta_save_verified: bool,
    /// Whether the Theater Archive Spoiler Firewall blocked future-book replay.
    pub theater_spoiler_block_verified: bool,
    /// `true` iff every check and mode launch passed.
    pub all_checks_passed: bool,
    /// Deterministic FNV-1a 64-bit digest covering the full report.
    pub report_digest: u64,
}

/// Run the full deterministic showcase verifying `SaveProfileV1` corruption recovery,
/// unified input routing + `0 ms` skip, Desktop & Mobile/WebGPU streaming budgets,
/// meta-progression persistence, Spoiler Firewall gating, and all 6 launcher modes.
pub fn run_playable_shell_showcase() -> Result<PlayableShellReport, ShellError> {
    let mut shell = PlayableShell::new("stelle-shell", RenderBudgetTier::Desktop)?;
    shell.profile.mark_volume_cleared(0)?;
    shell.profile.tutorial.onboarding_complete = true;
    shell.profile.tutorial.hand_held_completed = true;
    let _ = shell
        .profile
        .tutorial
        .completed_lesson_ids
        .insert("mana-and-casting".to_owned());
    let _ = shell
        .profile
        .unlocked_cosmetics
        .insert("sleeve-express-ticket".to_owned());

    // Commit v1 (becomes backup) then v2 (primary) with synced meta-progression save.
    let _ = shell.save_store.save_atomic(&mut shell.profile)?;
    let _ = shell
        .profile
        .unlocked_decks
        .insert("penacony-control".to_owned());
    let save_checksum_fnv1a64 = shell.sync_meta_save_into_profile()?;

    // Verify oversized payload fails closed.
    let oversized = vec![b'x'; MAX_SAVE_PAYLOAD_BYTES + 1];
    let oversized_payload_rejected = matches!(
        SaveProfileV1::decode_and_verify(&oversized),
        Err(ShellError::SavePayloadTooLarge { .. })
    );

    // Verify schema mismatch fails closed.
    let mut wrong_schema = shell.profile.clone();
    wrong_schema.schema_version = 99;
    let wrong_schema_bytes = serde_json::to_vec(&wrong_schema)
        .map_err(|err| ShellError::SaveSerialization(err.to_string()))?;
    let schema_mismatch_rejected = matches!(
        SaveProfileV1::decode_and_verify(&wrong_schema_bytes),
        Err(ShellError::SaveSchemaMismatch {
            expected: SAVE_PROFILE_SCHEMA_V1,
            found: 99,
        })
    );

    // Verify corruption recovery from backup slot.
    let mut recovery_store = shell.save_store.clone();
    recovery_store.replace_primary_raw(b"{\"corrupted\":true}".to_vec());
    let recovery = recovery_store.load_with_recovery()?;
    let save_corruption_recovered = matches!(
        recovery.status,
        SaveRecoveryStatus::RecoveredFromBackup { .. }
    ) && recovery.primary_repaired;

    // Input routing audits & instant 0ms skip verification.
    let _ = shell
        .input_router
        .route_event(RawInputEvent::Keyboard(RawKey::KeyS))?;
    let _ = shell.apply_command(ShellCommand::skip_instant())?;
    let keyboard_parity = shell.input_router.audit_keyboard_only_parity();
    let instant_skip = shell.input_router.audit_instant_skip_guarantee();

    // Streaming budget checks (burst of 10 x 512 KiB tiles = 5 MiB total).
    let burst_tiles = [512 * 1024_u64; 10];
    let desktop_budget = shell.check_streaming_budget(&burst_tiles)?;
    shell.budget_tier = RenderBudgetTier::MobileWebGpu;
    let mobile_webgpu_budget = shell.check_streaming_budget(&burst_tiles)?;
    shell.budget_tier = RenderBudgetTier::Desktop;

    // Exercise all 6 launcher modes.
    let mut launched_modes = Vec::with_capacity(LaunchModeId::ALL.len());
    for mode in LaunchModeId::ALL {
        launched_modes.push(shell.launch_default_for_mode(mode)?);
    }

    // Confirm Spoiler Firewall blocks future-book replay at Book 1.
    let theater_spoiler_block_verified = matches!(
        shell.launch_theater_archive(TheaterReplayRequest {
            volume_id: "book-05b".to_owned(),
            act_id: "book-05b-act-01".to_owned(),
            max_unlocked_book: 1,
            audio_mode: AudioDistributionMode::Commercial,
        }),
        Err(ShellError::SpoilerFirewallBlocked { .. })
    );

    let meta_save_verified =
        shell.profile.meta_save_envelope.is_some() && shell.profile.validate_fields().is_ok();

    let all_checks_passed = save_corruption_recovered
        && oversized_payload_rejected
        && schema_mismatch_rejected
        && keyboard_parity.all_interactions_keyboard_reachable
        && instant_skip.zero_ms_skip_guaranteed
        && desktop_budget.conservation_ok
        && desktop_budget.uploaded_bytes <= RenderBudgetTier::Desktop.max_upload_bytes_per_frame()
        && mobile_webgpu_budget.conservation_ok
        && mobile_webgpu_budget.uploaded_bytes
            <= RenderBudgetTier::MobileWebGpu.max_upload_bytes_per_frame()
        && launched_modes.len() == 6
        && meta_save_verified
        && theater_spoiler_block_verified;

    let mut report_digest = FNV1A_64_OFFSET_BASIS;
    report_digest =
        ef_core::digest::fnv1a_64_update(report_digest, &SAVE_PROFILE_SCHEMA_V1.to_le_bytes());
    report_digest =
        ef_core::digest::fnv1a_64_update(report_digest, &save_checksum_fnv1a64.to_le_bytes());
    report_digest = ef_core::digest::fnv1a_64_update(
        report_digest,
        &desktop_budget.uploaded_bytes.to_le_bytes(),
    );
    report_digest = ef_core::digest::fnv1a_64_update(
        report_digest,
        &mobile_webgpu_budget.uploaded_bytes.to_le_bytes(),
    );
    report_digest = ef_core::digest::fnv1a_64_update(
        report_digest,
        &(launched_modes.len() as u64).to_le_bytes(),
    );
    report_digest = ef_core::digest::fnv1a_64_update(report_digest, &[u8::from(all_checks_passed)]);

    Ok(PlayableShellReport {
        save_schema_version: SAVE_PROFILE_SCHEMA_V1,
        save_checksum_fnv1a64,
        save_corruption_recovered,
        oversized_payload_rejected,
        schema_mismatch_rejected,
        keyboard_parity,
        instant_skip,
        desktop_budget,
        mobile_webgpu_budget,
        launched_modes,
        meta_save_verified,
        theater_spoiler_block_verified,
        all_checks_passed,
        report_digest,
    })
}

/// Serialize [`run_playable_shell_showcase`] as pretty-printed JSON.
pub fn run_playable_shell_showcase_json() -> Result<String, ShellError> {
    let report = run_playable_shell_showcase()?;
    serde_json::to_string_pretty(&report)
        .map_err(|err| ShellError::SaveSerialization(err.to_string()))
}

#[cfg(test)]
mod tests {
    use ef_meta_progression::decode_and_verify_meta_save;

    use super::*;

    #[test]
    fn save_profile_default_seals_and_roundtrips_cleanly() {
        let mut profile = SaveProfileV1::new_default("stelle").expect("default profile");
        assert_eq!(profile.schema_version, SAVE_PROFILE_SCHEMA_V1);
        assert_eq!(
            profile.audio_prefs.distribution_mode,
            AudioDistributionMode::Commercial
        );
        let bytes = profile.encode_bytes().expect("encode");
        let decoded = SaveProfileV1::decode_and_verify(&bytes).expect("decode");
        assert_eq!(decoded, profile);
    }

    #[test]
    fn save_profile_tracks_23_volume_clear_bitset_and_rejects_overflow_index() {
        let mut profile = SaveProfileV1::new_default("stelle").expect("profile");
        for i in 0..CAMPAIGN_VOLUME_COUNT {
            let idx = u8::try_from(i).expect("fits u8");
            profile.mark_volume_cleared(idx).expect("valid index");
            assert!(profile.is_volume_cleared(idx));
        }
        assert_eq!(profile.cleared_volume_count(), 23);
        assert!(!profile.is_volume_cleared(23));
        assert!(matches!(
            profile.mark_volume_cleared(23),
            Err(ShellError::InvalidSaveField {
                field: "campaign_clear_bitset",
                ..
            })
        ));
    }

    #[test]
    fn save_profile_rejects_schema_mismatch_and_corrupted_checksum() {
        let mut profile = SaveProfileV1::new_default("march-7th").expect("profile");
        let bytes = profile.encode_bytes().expect("encode");

        let mut tampered_checksum: SaveProfileV1 =
            serde_json::from_slice(&bytes).expect("json parse");
        tampered_checksum.checksum_fnv1a64 ^= 1;
        let bad_bytes = serde_json::to_vec(&tampered_checksum).expect("serialize");
        assert!(matches!(
            SaveProfileV1::decode_and_verify(&bad_bytes),
            Err(ShellError::SaveChecksumMismatch { .. })
        ));

        let mut bad_schema = profile.clone();
        bad_schema.schema_version = 2;
        let bad_schema_bytes = serde_json::to_vec(&bad_schema).expect("serialize");
        assert!(matches!(
            SaveProfileV1::decode_and_verify(&bad_schema_bytes),
            Err(ShellError::SaveSchemaMismatch {
                expected: 1,
                found: 2,
            })
        ));
    }

    #[test]
    fn save_profile_rejects_oversized_payload_and_invalid_volume_or_subtitle_scale() {
        let huge = vec![b'{'; MAX_SAVE_PAYLOAD_BYTES + 1];
        assert!(matches!(
            SaveProfileV1::decode_and_verify(&huge),
            Err(ShellError::SavePayloadTooLarge { .. })
        ));

        let mut bad_vol = SaveProfileV1::new_default("dan-heng").expect("profile");
        bad_vol.audio_prefs.music_volume_pct = 101;
        assert!(matches!(
            bad_vol.encode_bytes(),
            Err(ShellError::InvalidSaveField {
                field: "music_volume_pct",
                ..
            })
        ));

        let mut bad_scale = SaveProfileV1::new_default("welt").expect("profile");
        bad_scale.audio_prefs.subtitle_scale_pct = 50;
        assert!(matches!(
            bad_scale.encode_bytes(),
            Err(ShellError::InvalidSaveField {
                field: "subtitle_scale_pct",
                ..
            })
        ));
    }

    #[test]
    fn save_profile_rejects_tampered_embedded_meta_envelope() {
        let mut shell = PlayableShell::new("himeko", RenderBudgetTier::Desktop).expect("shell");
        let _ = shell.sync_meta_save_into_profile().expect("sync meta");
        let mut env = shell.profile.meta_save_envelope.clone().expect("envelope");
        env.payload_json = env
            .payload_json
            .replace("\"shards\":500", "\"shards\":99999");
        shell.profile.meta_save_envelope = Some(env);
        assert!(matches!(
            shell.profile.encode_bytes(),
            Err(ShellError::MetaProgression(_))
        ));
    }

    #[test]
    fn save_slot_store_recovers_atomically_from_backup_and_fails_closed_on_double_corruption() {
        let mut store = SaveSlotStore::new();
        let mut profile = SaveProfileV1::new_default("stelle").expect("profile");
        profile.mark_volume_cleared(0).expect("clear v0");
        let _ = store.save_atomic(&mut profile).expect("commit 1");
        let first_snapshot = profile.clone();

        profile.mark_volume_cleared(1).expect("clear v1");
        let _ = store.save_atomic(&mut profile).expect("commit 2");
        assert_eq!(store.commit_count(), 2);

        // Corrupt primary; recovery should restore first_snapshot (last-good backup).
        store.replace_primary_raw(b"corrupt-primary".to_vec());
        let recovered = store.load_with_recovery().expect("recover from backup");
        assert!(matches!(
            recovered.status,
            SaveRecoveryStatus::RecoveredFromBackup { .. }
        ));
        assert!(recovered.primary_repaired);
        assert_eq!(recovered.profile, first_snapshot);

        // Subsequent load now reads the repaired primary cleanly.
        let reloaded = store.load_with_recovery().expect("load repaired primary");
        assert_eq!(reloaded.status, SaveRecoveryStatus::LoadedPrimary);
        assert!(!reloaded.primary_repaired);

        // Double corruption must fail closed.
        store.replace_primary_raw(b"bad-primary".to_vec());
        store.replace_backup_raw(b"bad-backup".to_vec());
        assert!(matches!(
            store.load_with_recovery(),
            Err(ShellError::SaveUnrecoverable { .. })
        ));
    }

    #[test]
    fn input_router_normalizes_all_four_device_families_to_canonical_commands() {
        let mut router = InputRouter::default();
        assert_eq!(
            router
                .route_event(RawInputEvent::Keyboard(RawKey::Enter))
                .expect("kb"),
            Some(ShellCommand::Confirm)
        );
        assert_eq!(
            router
                .route_event(RawInputEvent::Gamepad(RawGamepadButton::East))
                .expect("pad"),
            Some(ShellCommand::Back)
        );
        assert_eq!(
            router
                .route_event(RawInputEvent::Touch(TouchGesture::TwoFingerTapClarity))
                .expect("touch"),
            Some(ShellCommand::ToggleClarity)
        );
        assert_eq!(
            router
                .route_event(RawInputEvent::Assist(AssistAction::HighContrastCycle))
                .expect("assist"),
            Some(ShellCommand::CycleColorVision)
        );
        assert_eq!(router.routed_count, 4);
    }

    #[test]
    fn input_router_audits_keyboard_only_parity_and_zero_ms_skip_across_all_devices() {
        let router = InputRouter::default();
        let kb = router.audit_keyboard_only_parity();
        assert!(kb.all_interactions_keyboard_reachable);
        assert!(kb.missing_commands.is_empty());
        assert!(kb.keyboard_bound_commands >= 16);

        let skip = router.audit_instant_skip_guarantee();
        assert!(skip.zero_ms_skip_guaranteed);
        assert_eq!(skip.verified_devices.len(), 4);
        assert_eq!(skip.max_skip_latency_ms, 0);
    }

    #[test]
    fn input_router_rejects_non_zero_skip_latency_on_remap_and_clears_cutscene_at_zero_ms() {
        let mut router = InputRouter::default();
        assert!(matches!(
            router
                .bindings
                .remap_key(RawKey::KeyS, ShellCommand::SkipInstant { latency_ms: 150 }),
            Err(ShellError::SkipLatencyViolation { latency_ms: 150 })
        ));
        assert!(matches!(
            router.bindings.remap_gamepad(
                RawGamepadButton::West,
                ShellCommand::SkipInstant { latency_ms: 1 }
            ),
            Err(ShellError::SkipLatencyViolation { latency_ms: 1 })
        ));
        assert!(matches!(
            router.bindings.remap_assist(
                AssistAction::InstantSkipNow,
                ShellCommand::SkipInstant { latency_ms: 5 }
            ),
            Err(ShellError::SkipLatencyViolation { latency_ms: 5 })
        ));

        router.cutscene_active = true;
        let cmd = router
            .route_event(RawInputEvent::Touch(TouchGesture::DoubleTapSkip))
            .expect("skip ok");
        assert_eq!(cmd, Some(ShellCommand::SkipInstant { latency_ms: 0 }));
        assert!(!router.cutscene_active);
        assert_eq!(router.last_skip_latency_ms, Some(0));
        assert_eq!(router.instant_skip_count, 1);
    }

    #[test]
    fn input_router_supports_deterministic_custom_key_remapping() {
        let mut router = InputRouter::default();
        router
            .bindings
            .remap_key(RawKey::KeyC, ShellCommand::ToggleClarity)
            .expect("remap ok");
        assert_eq!(
            router
                .route_event(RawInputEvent::Keyboard(RawKey::KeyC))
                .expect("routed"),
            Some(ShellCommand::ToggleClarity)
        );
        // Removing CycleColorVision from keyboard should be caught by parity audit.
        let kb = router.audit_keyboard_only_parity();
        assert!(!kb.all_interactions_keyboard_reachable);
        assert!(!kb.missing_commands.is_empty());
    }

    #[test]
    fn color_vision_preference_cycles_through_all_five_profiles() {
        let mut current = ColorVisionPreference::Standard;
        let mut visited = Vec::new();
        for _ in 0..5 {
            visited.push(current);
            current = current.cycle_next();
        }
        assert_eq!(visited.as_slice(), &ColorVisionPreference::ALL);
        assert_eq!(current, ColorVisionPreference::Standard);
    }

    #[test]
    fn commander_pod_accepts_4_to_6_seats_and_rejects_out_of_range_values() {
        let mut shell = PlayableShell::new("stelle", RenderBudgetTier::Desktop).expect("shell");
        for seats in [4_u8, 5, 6] {
            let res = shell
                .launch_commander_pod(CommanderPodConfig {
                    seat_count: seats,
                    power_bracket: 3,
                    allow_spectators: true,
                    spectator_delay_turns: 1,
                })
                .expect("valid pod");
            assert!(matches!(
                res,
                ModeLaunchResult::CommanderPod {
                    pod_config,
                    pod_digest,
                } if pod_config.seat_count == seats && pod_digest != 0
            ));
        }

        for bad_seats in [0_u8, 3, 7] {
            assert!(matches!(
                shell.launch_commander_pod(CommanderPodConfig {
                    seat_count: bad_seats,
                    ..CommanderPodConfig::default()
                }),
                Err(ShellError::InvalidCommanderPodSeats { seats, .. }) if seats == bad_seats
            ));
        }

        assert!(matches!(
            shell.launch_commander_pod(CommanderPodConfig {
                power_bracket: 0,
                ..CommanderPodConfig::default()
            }),
            Err(ShellError::InvalidPodBracket { bracket: 0 })
        ));
    }

    #[test]
    fn launcher_navigates_pauses_resumes_toggles_clarity_and_cycles_color_vision() {
        let mut shell = PlayableShell::new("stelle", RenderBudgetTier::Desktop).expect("shell");
        assert_eq!(shell.state, LauncherState::Title);

        let _ = shell
            .apply_command(ShellCommand::Confirm)
            .expect("enter hub");
        assert_eq!(shell.state, LauncherState::ModeSelect);

        let _ = shell
            .apply_command(ShellCommand::Navigate(NavDirection::Left))
            .expect("wrap left");
        assert_eq!(shell.focused_mode(), LaunchModeId::TheaterArchive);

        let _ = shell
            .apply_command(ShellCommand::Navigate(NavDirection::Right))
            .expect("wrap right");
        assert_eq!(shell.focused_mode(), LaunchModeId::StoryCampaign);

        let _ = shell
            .apply_command(ShellCommand::ToggleClarity)
            .expect("clarity");
        assert!(shell.flat_tactical_clarity);

        let _ = shell
            .apply_command(ShellCommand::CycleColorVision)
            .expect("cv");
        assert_eq!(
            shell.profile.color_vision,
            ColorVisionPreference::Protanopia
        );

        let _ = shell.apply_command(ShellCommand::OpenPause).expect("pause");
        assert!(matches!(shell.state, LauncherState::Paused { .. }));

        let _ = shell.apply_command(ShellCommand::Confirm).expect("resume");
        assert!(matches!(shell.state, LauncherState::ActiveMode { .. }));

        let _ = shell
            .apply_command(ShellCommand::Back)
            .expect("back to hub");
        assert_eq!(shell.state, LauncherState::ModeSelect);
    }

    #[test]
    fn theater_archive_enforces_spoiler_firewall_and_commercial_voice_gate() {
        let mut shell = PlayableShell::new("stelle", RenderBudgetTier::Desktop).expect("shell");

        // Book 1 replay passes under Commercial narrator fallback.
        let ok = shell
            .launch_theater_archive(TheaterReplayRequest {
                volume_id: "book-01".to_owned(),
                act_id: "book-01-act-05".to_owned(),
                max_unlocked_book: 1,
                audio_mode: AudioDistributionMode::Commercial,
            })
            .expect("book 1 allowed");
        assert!(matches!(
            ok,
            ModeLaunchResult::TheaterArchive {
                total_acts_available: 51,
                spoiler_safe: true,
                skip_latency_ms: 0,
                unbacked_clone_blocked_fail_closed: true,
                commercial_fallback_count,
                ..
            } if commercial_fallback_count > 0
        ));

        // Future Book 5B blocked at Book 1.
        assert!(matches!(
            shell.launch_theater_archive(TheaterReplayRequest {
                volume_id: "book-05b".to_owned(),
                act_id: "book-05b-act-01".to_owned(),
                max_unlocked_book: 1,
                audio_mode: AudioDistributionMode::Commercial,
            }),
            Err(ShellError::SpoilerFirewallBlocked {
                required_book: 5,
                unlocked_book: 1,
                ..
            })
        ));

        // Mismatched act ID rejected cleanly.
        assert!(matches!(
            shell.launch_theater_archive(TheaterReplayRequest {
                volume_id: "book-01".to_owned(),
                act_id: "book-02-act-01".to_owned(),
                max_unlocked_book: 5,
                audio_mode: AudioDistributionMode::NonCommercial,
            }),
            Err(ShellError::TheaterArchive(_))
        ));
    }

    #[test]
    fn launcher_enforces_desktop_4mib_and_mobile_webgpu_1_5mib_streaming_budgets() {
        let mut shell = PlayableShell::new("stelle", RenderBudgetTier::Desktop).expect("shell");
        let burst = [512 * 1024_u64; 10]; // 5 MiB burst

        let desktop = shell
            .check_streaming_budget(&burst)
            .expect("desktop budget");
        assert_eq!(desktop.limit_bytes, 4 * 1024 * 1024);
        assert_eq!(desktop.uploaded_bytes, 4 * 1024 * 1024);
        assert_eq!(desktop.deferred_requests, 2);
        assert!(desktop.conservation_ok);

        shell.budget_tier = RenderBudgetTier::MobileWebGpu;
        let mobile = shell.check_streaming_budget(&burst).expect("mobile budget");
        assert_eq!(mobile.limit_bytes, 1536 * 1024);
        assert_eq!(mobile.uploaded_bytes, 1536 * 1024);
        assert_eq!(mobile.deferred_requests, 7);
        assert!(mobile.conservation_ok);
    }

    #[test]
    fn all_six_modes_launch_cleanly_through_unified_shell_api() {
        let mut shell = PlayableShell::new("stelle", RenderBudgetTier::Desktop).expect("shell");
        for mode in LaunchModeId::ALL {
            let res = shell
                .apply_command(ShellCommand::LaunchMode(mode))
                .expect("mode launches")
                .expect("receipt emitted");
            match (mode, res) {
                (
                    LaunchModeId::StoryCampaign,
                    ModeLaunchResult::StoryCampaign {
                        volumes_total: 23,
                        acts_total: 51,
                        cards_total: 416,
                        spoiler_audit_passed: true,
                        commercial_gate_passed: true,
                        ..
                    },
                )
                | (
                    LaunchModeId::ArenaMatch,
                    ModeLaunchResult::ArenaMatch {
                        wcag_profiles_passed: 5,
                        tokens_represented: 1_000,
                        schedule_conflict_free: true,
                        ..
                    },
                )
                | (LaunchModeId::CommanderPod, ModeLaunchResult::CommanderPod { .. })
                | (
                    LaunchModeId::RoguelikeEndgame,
                    ModeLaunchResult::RoguelikeEndgame {
                        boss_defeated: true,
                        ..
                    },
                )
                | (
                    LaunchModeId::PvpveBetrayal,
                    ModeLaunchResult::PvpveBetrayal {
                        player_count: 4,
                        economy_conserved: true,
                        ..
                    },
                )
                | (
                    LaunchModeId::TheaterArchive,
                    ModeLaunchResult::TheaterArchive {
                        total_acts_available: 51,
                        spoiler_safe: true,
                        skip_latency_ms: 0,
                        ..
                    },
                ) => {}
                (expected, actual) => {
                    panic!("unexpected launch result for {expected:?}: {actual:?}")
                }
            }
        }
        assert_eq!(shell.launched_history, LaunchModeId::ALL);
    }

    #[test]
    fn meta_progression_envelope_syncs_and_verifies_inside_save_profile() {
        let mut shell = PlayableShell::new("stelle", RenderBudgetTier::Desktop).expect("shell");
        let _ = shell.meta_profile.grant_ascension_clear_rewards(0);
        let _ = shell.sync_meta_save_into_profile().expect("sync ok");
        let env = shell
            .profile
            .meta_save_envelope
            .as_ref()
            .expect("envelope present");
        let decoded = decode_and_verify_meta_save(env).expect("meta envelope valid");
        assert_eq!(decoded.max_ascension, 1);
        assert_eq!(decoded.player_id, "stelle");
    }

    #[test]
    fn showcase_passes_all_checks_is_deterministic_and_roundtrips_json() {
        let first = run_playable_shell_showcase().expect("first showcase");
        let second = run_playable_shell_showcase().expect("second showcase");
        assert!(first.all_checks_passed);
        assert_eq!(first, second);
        assert_eq!(first.report_digest, second.report_digest);
        assert_eq!(first.launched_modes.len(), 6);

        let json = run_playable_shell_showcase_json().expect("json");
        let decoded: PlayableShellReport = serde_json::from_str(&json).expect("decode json");
        assert_eq!(first, decoded);
    }

    #[test]
    fn snapshot_all_labels_errors_and_showcase_json_are_ascii_safe() {
        for mode in LaunchModeId::ALL {
            assert!(
                mode.label().is_ascii(),
                "non-ASCII mode label: {}",
                mode.label()
            );
        }
        let json = run_playable_shell_showcase_json().expect("showcase json");
        assert!(json.is_ascii(), "showcase JSON must be pure ASCII");

        let sample_errors = [
            ShellError::SavePayloadTooLarge {
                actual_bytes: 100,
                max_bytes: 64,
            },
            ShellError::SaveSchemaMismatch {
                expected: 1,
                found: 2,
            },
            ShellError::SaveChecksumMismatch {
                expected: 1,
                actual: 2,
            },
            ShellError::InvalidSaveField {
                field: "player_id",
                reason: "empty".to_owned(),
            },
            ShellError::SaveSerialization("bad json".to_owned()),
            ShellError::SaveUnrecoverable {
                primary_error: "corrupt".to_owned(),
                backup_error: "missing".to_owned(),
            },
            ShellError::MetaProgression("tampered".to_owned()),
            ShellError::SkipLatencyViolation { latency_ms: 16 },
            ShellError::InvalidCommanderPodSeats {
                seats: 3,
                min: 4,
                max: 6,
            },
            ShellError::InvalidPodBracket { bracket: 0 },
            ShellError::SpoilerFirewallBlocked {
                volume_id: "book-05b".to_owned(),
                required_book: 5,
                unlocked_book: 1,
            },
            ShellError::CommercialVoiceGateFailed("blocked".to_owned()),
            ShellError::StreamingBudget("exceeded".to_owned()),
            ShellError::ArenaLaunch("failed".to_owned()),
            ShellError::TheaterArchive("missing act".to_owned()),
        ];
        for err in sample_errors {
            let msg = err.to_string();
            assert!(msg.is_ascii(), "non-ASCII ShellError message: {msg}");
        }
    }

    #[test]
    fn keyboard_and_gamepad_focus_cycling_wrap_around_with_exact_parity() {
        let mut kb_shell = PlayableShell::new("stelle", RenderBudgetTier::Desktop).expect("kb");
        let mut pad_shell = PlayableShell::new("stelle", RenderBudgetTier::Desktop).expect("pad");

        // Forward full wrap-around (2 full revolutions of 6 modes).
        for step in 0..12 {
            let kb_cmd = kb_shell
                .input_router
                .route_event(RawInputEvent::Keyboard(RawKey::ArrowRight))
                .expect("kb right")
                .expect("cmd");
            let pad_cmd = pad_shell
                .input_router
                .route_event(RawInputEvent::Gamepad(RawGamepadButton::DpadRight))
                .expect("pad right")
                .expect("cmd");
            assert_eq!(kb_cmd, pad_cmd);
            let _ = kb_shell.apply_command(kb_cmd).expect("kb apply");
            let _ = pad_shell.apply_command(pad_cmd).expect("pad apply");
            assert_eq!(kb_shell.focused_mode(), pad_shell.focused_mode());
            assert_eq!(kb_shell.focused_index, (step + 1) % LaunchModeId::ALL.len());
        }

        // Backward full wrap-around from index 0 wraps to index 5 first.
        for expected_idx in [5, 4, 3, 2, 1, 0] {
            let kb_cmd = kb_shell
                .input_router
                .route_event(RawInputEvent::Keyboard(RawKey::ArrowLeft))
                .expect("kb left")
                .expect("cmd");
            let pad_cmd = pad_shell
                .input_router
                .route_event(RawInputEvent::Gamepad(RawGamepadButton::DpadLeft))
                .expect("pad left")
                .expect("cmd");
            assert_eq!(kb_cmd, pad_cmd);
            let _ = kb_shell.apply_command(kb_cmd).expect("kb apply");
            let _ = pad_shell.apply_command(pad_cmd).expect("pad apply");
            assert_eq!(kb_shell.focused_index, expected_idx);
            assert_eq!(pad_shell.focused_index, expected_idx);
        }
    }

    #[test]
    fn zero_ms_reduced_motion_skip_invariant_holds_across_all_four_devices() {
        let mut shell = PlayableShell::new("stelle", RenderBudgetTier::Desktop).expect("shell");
        let events = [
            RawInputEvent::Keyboard(RawKey::KeyS),
            RawInputEvent::Gamepad(RawGamepadButton::West),
            RawInputEvent::Touch(TouchGesture::DoubleTapSkip),
            RawInputEvent::Assist(AssistAction::InstantSkipNow),
        ];
        for event in events {
            shell.input_router.cutscene_active = true;
            let cmd = shell
                .input_router
                .route_event(event)
                .expect("route ok")
                .expect("command");
            assert_eq!(cmd, ShellCommand::SkipInstant { latency_ms: 0 });
            assert!(!shell.input_router.cutscene_active);
            assert_eq!(shell.input_router.last_skip_latency_ms, Some(0));
            let _ = shell.apply_command(cmd).expect("apply ok");
            assert!(shell.profile.tutorial.instant_skip_verified);
        }
        assert!(matches!(
            shell.apply_command(ShellCommand::SkipInstant { latency_ms: 1 }),
            Err(ShellError::SkipLatencyViolation { latency_ms: 1 })
        ));
    }
}
