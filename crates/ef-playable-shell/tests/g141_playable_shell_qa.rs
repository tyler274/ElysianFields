//! QA tests covering `ef-playable-shell` save profile integrity, atomic backup
//! preservation, 0ms instant skip parity across all four device families,
//! streaming budget oversized-tile rejection, and launch history bounds.

#![forbid(unsafe_code)]

use ef_playable_shell::{
    AssistAction, AudioDistributionMode, CAMPAIGN_VOLUME_COUNT, CommanderPodConfig,
    InputDeviceKind, InputRouter, LaunchModeId, MAX_SAVE_PAYLOAD_BYTES, ModeLaunchResult,
    NavDirection, PlayableShell, RawGamepadButton, RawInputEvent, RawKey, RenderBudgetTier,
    SaveProfileV1, SaveRecoveryStatus, SaveSlotStore, ShellCommand, ShellError,
    TheaterReplayRequest, TouchGesture,
};

#[test]
fn save_profile_control_chars_length_limit_and_malformed_json_guards() {
    // Exact 128-byte player_id is accepted; 129 bytes fails closed.
    let id_128 = "a".repeat(128);
    assert!(SaveProfileV1::new_default(id_128).is_ok());
    let id_129 = "a".repeat(129);
    assert!(matches!(
        SaveProfileV1::new_default(id_129),
        Err(ShellError::InvalidSaveField {
            field: "player_id",
            ..
        })
    ));

    // Control characters inside player_id fail closed.
    for bad in ["st\0elle", "st\nelle", "st\relle", "st\telle"] {
        assert!(matches!(
            SaveProfileV1::new_default(bad),
            Err(ShellError::InvalidSaveField {
                field: "player_id",
                ..
            })
        ));
    }

    // Malformed, empty, non-object, and invalid UTF-8 payloads fail closed.
    let malformed_inputs: [&[u8]; 5] = [b"", b"{", b"null", b"[]", b"\xff\xfe"];
    for raw in malformed_inputs {
        assert!(matches!(
            SaveProfileV1::decode_and_verify(raw),
            Err(ShellError::SaveSerialization(_))
        ));
    }

    // Exact MAX_SAVE_PAYLOAD_BYTES + 1 fails with SavePayloadTooLarge.
    let oversized = vec![b'{'; MAX_SAVE_PAYLOAD_BYTES + 1];
    assert_eq!(
        SaveProfileV1::decode_and_verify(&oversized),
        Err(ShellError::SavePayloadTooLarge {
            actual_bytes: MAX_SAVE_PAYLOAD_BYTES + 1,
            max_bytes: MAX_SAVE_PAYLOAD_BYTES,
        })
    );
}

#[test]
fn save_slot_store_preserves_good_backup_across_corrupt_primary_commit() {
    let mut store = SaveSlotStore::new();
    let mut profile = SaveProfileV1::new_default("stelle").expect("profile");
    profile.mark_volume_cleared(0).expect("clear v0");
    let _ = store.save_atomic(&mut profile).expect("commit v1");
    let v1_snapshot = profile.clone();

    // Commit v2 so v1 is promoted to backup (backup = v1, primary = v2).
    profile.mark_volume_cleared(1).expect("clear v1");
    let _ = store.save_atomic(&mut profile).expect("commit v2");

    // Corrupt primary externally, then commit v3; backup MUST remain v1 (never corrupt bytes).
    store.replace_primary_raw(b"{corrupt".to_vec());
    profile.mark_volume_cleared(2).expect("clear v2");
    let _ = store.save_atomic(&mut profile).expect("commit v3");
    assert_eq!(store.commit_count(), 3);

    let backup_decoded =
        SaveProfileV1::decode_and_verify(store.backup_bytes().expect("backup present"))
            .expect("backup must stay valid v1");
    assert_eq!(backup_decoded, v1_snapshot);

    // Corrupt primary again; recovery restores v1 and repairs primary atomically.
    store.replace_primary_raw(b"bad-primary".to_vec());
    let recovered = store.load_with_recovery().expect("recover v1");
    assert!(matches!(
        recovered.status,
        SaveRecoveryStatus::RecoveredFromBackup { .. }
    ));
    assert!(recovered.primary_repaired);
    assert_eq!(recovered.profile, v1_snapshot);

    // Empty primary with valid backup also recovers cleanly.
    let mut empty_primary = SaveSlotStore::new();
    let mut p = SaveProfileV1::new_default("march-7th").expect("p");
    let _ = empty_primary.save_atomic(&mut p).expect("save 1");
    let backup_bytes = empty_primary.primary_bytes().expect("primary").to_vec();
    empty_primary = SaveSlotStore::new();
    empty_primary.replace_backup_raw(backup_bytes);
    let rec = empty_primary.load_with_recovery().expect("recover backup");
    assert!(matches!(
        rec.status,
        SaveRecoveryStatus::RecoveredFromBackup { .. }
    ));
    assert!(rec.primary_repaired);
}

#[test]
fn tampered_save_fields_fail_checksum_and_volume_bitset_is_idempotent() {
    let mut profile = SaveProfileV1::new_default("himeko").expect("profile");
    profile.mark_volume_cleared(2).expect("clear 2");
    profile.mark_volume_cleared(2).expect("idempotent clear 2");
    assert_eq!(profile.cleared_volume_count(), 1);
    assert!(!profile.is_volume_cleared(CAMPAIGN_VOLUME_COUNT as u8));
    assert!(!profile.is_volume_cleared(u8::MAX));

    let bytes = profile.encode_bytes().expect("encode");

    // Mutate unlocked_decks, campaign_clear_bitset, revision, and distribution_mode without resealing.
    for mutate in [
        (|p: &mut SaveProfileV1| {
            let _ = p.unlocked_decks.insert("injected-deck".to_owned());
        }) as fn(&mut SaveProfileV1),
        |p| p.campaign_clear_bitset |= 1_u32 << 5,
        |p| p.revision = p.revision.saturating_add(10),
        |p| p.audio_prefs.distribution_mode = AudioDistributionMode::NonCommercial,
    ] {
        let mut tampered: SaveProfileV1 = serde_json::from_slice(&bytes).expect("parse");
        mutate(&mut tampered);
        let raw = serde_json::to_vec(&tampered).expect("serialize tampered");
        assert!(matches!(
            SaveProfileV1::decode_and_verify(&raw),
            Err(ShellError::SaveChecksumMismatch { .. })
        ));
    }
}

#[test]
fn zero_ms_skip_parity_all_four_device_families_and_touch_gestures() {
    let mut router = InputRouter::default();
    let audit = router.audit_instant_skip_guarantee();
    assert!(audit.zero_ms_skip_guaranteed);
    assert_eq!(audit.max_skip_latency_ms, 0);
    assert_eq!(
        audit.verified_devices,
        vec![
            InputDeviceKind::Keyboard,
            InputDeviceKind::Gamepad,
            InputDeviceKind::Touch,
            InputDeviceKind::AssistWcag,
        ]
    );

    let skip_events = [
        RawInputEvent::Keyboard(RawKey::KeyS),
        RawInputEvent::Gamepad(RawGamepadButton::West),
        RawInputEvent::Touch(TouchGesture::DoubleTapSkip),
        RawInputEvent::Assist(AssistAction::InstantSkipNow),
    ];
    for (idx, event) in skip_events.into_iter().enumerate() {
        router.cutscene_active = true;
        let cmd = router.route_event(event).expect("skip succeeds");
        assert_eq!(cmd, Some(ShellCommand::SkipInstant { latency_ms: 0 }));
        assert!(!router.cutscene_active);
        assert_eq!(router.last_skip_latency_ms, Some(0));
        assert_eq!(router.instant_skip_count, (idx + 1) as u64);
    }

    // Removing the only keyboard skip binding fails the instant skip audit.
    let _ = router.bindings.keyboard.remove(&RawKey::KeyS);
    let broken_audit = router.audit_instant_skip_guarantee();
    assert!(!broken_audit.zero_ms_skip_guaranteed);
    assert!(
        !broken_audit
            .verified_devices
            .contains(&InputDeviceKind::Keyboard)
    );

    // Remapping any non-zero skip latency fails closed on all binding tables.
    for bad_latency in [1_u64, u64::MAX] {
        let bad_cmd = ShellCommand::SkipInstant {
            latency_ms: bad_latency,
        };
        assert_eq!(
            router.bindings.remap_key(RawKey::KeyS, bad_cmd),
            Err(ShellError::SkipLatencyViolation {
                latency_ms: bad_latency,
            })
        );
        assert_eq!(
            router
                .bindings
                .remap_gamepad(RawGamepadButton::West, bad_cmd),
            Err(ShellError::SkipLatencyViolation {
                latency_ms: bad_latency,
            })
        );
        assert_eq!(
            router
                .bindings
                .remap_assist(AssistAction::InstantSkipNow, bad_cmd),
            Err(ShellError::SkipLatencyViolation {
                latency_ms: bad_latency,
            })
        );
    }

    // All touch gesture variants map deterministically.
    let fresh = InputRouter::default();
    assert_eq!(
        fresh
            .bindings
            .resolve(RawInputEvent::Touch(TouchGesture::TapConfirm)),
        Some(ShellCommand::Confirm)
    );
    assert_eq!(
        fresh
            .bindings
            .resolve(RawInputEvent::Touch(TouchGesture::EdgeSwipeBack)),
        Some(ShellCommand::Back)
    );
    assert_eq!(
        fresh
            .bindings
            .resolve(RawInputEvent::Touch(TouchGesture::TwoFingerTapClarity)),
        Some(ShellCommand::ToggleClarity)
    );
    assert_eq!(
        fresh
            .bindings
            .resolve(RawInputEvent::Touch(TouchGesture::PinchColorVision)),
        Some(ShellCommand::CycleColorVision)
    );
    assert_eq!(
        fresh
            .bindings
            .resolve(RawInputEvent::Touch(TouchGesture::LongPressPause)),
        Some(ShellCommand::OpenPause)
    );
    assert_eq!(
        fresh
            .bindings
            .resolve(RawInputEvent::Touch(TouchGesture::Swipe(
                NavDirection::Right
            ))),
        Some(ShellCommand::Navigate(NavDirection::Right))
    );
    assert_eq!(
        fresh
            .bindings
            .resolve(RawInputEvent::Touch(TouchGesture::SelectModeCard(
                LaunchModeId::TheaterArchive
            ))),
        Some(ShellCommand::LaunchMode(LaunchModeId::TheaterArchive))
    );

    // Shell command stamps profile.tutorial.instant_skip_verified.
    let mut shell = PlayableShell::new("stelle", RenderBudgetTier::Desktop).expect("shell");
    assert!(!shell.profile.tutorial.instant_skip_verified);
    assert_eq!(shell.apply_command(ShellCommand::skip_instant()), Ok(None));
    assert!(shell.profile.tutorial.instant_skip_verified);
}

#[test]
fn streaming_budget_oversized_tile_mode_determinism_and_history_cap() {
    let mut shell = PlayableShell::new("stelle", RenderBudgetTier::MobileWebGpu).expect("shell");
    let limit = RenderBudgetTier::MobileWebGpu.max_upload_bytes_per_frame();

    // One single tile larger than the entire per-frame budget is permanently rejected,
    // while smaller tiles still upload with exact byte conservation.
    let tiles = [limit + 1, 256 * 1024, 512 * 1024];
    let check = shell.check_streaming_budget(&tiles).expect("budget check");
    assert_eq!(check.oversized_rejected, 1);
    assert_eq!(check.uploaded_bytes, 768 * 1024);
    assert_eq!(check.deferred_requests, 0);
    assert!(check.conservation_ok);

    // Deterministic replay digests for Roguelike and PvPvE launches with identical seeds.
    let rl_a = shell.launch_roguelike_endgame(99_001).expect("rl a");
    let rl_b = shell.launch_roguelike_endgame(99_001).expect("rl b");
    assert_eq!(rl_a, rl_b);

    let pv_a = shell.launch_pvpve_betrayal(77_001).expect("pv a");
    let pv_b = shell.launch_pvpve_betrayal(77_001).expect("pv b");
    assert_eq!(pv_a, pv_b);
    assert!(matches!(
        pv_a,
        ModeLaunchResult::PvpveBetrayal {
            player_count: 4,
            economy_conserved: true,
            ..
        }
    ));

    // TheaterArchive rejects NonCommercial mismatched act and Commercial future book.
    assert!(matches!(
        shell.launch_theater_archive(TheaterReplayRequest {
            volume_id: "book-01".to_owned(),
            act_id: "nonexistent-act".to_owned(),
            max_unlocked_book: 5,
            audio_mode: AudioDistributionMode::NonCommercial,
        }),
        Err(ShellError::TheaterArchive(_))
    ));
    assert!(matches!(
        shell.launch_theater_archive(TheaterReplayRequest {
            volume_id: "book-05b".to_owned(),
            act_id: "book-05b-act-01".to_owned(),
            max_unlocked_book: 2,
            audio_mode: AudioDistributionMode::Commercial,
        }),
        Err(ShellError::SpoilerFirewallBlocked { .. })
    ));

    // launched_history is bounded at 256 entries.
    for _ in 0..260 {
        let _ = shell
            .launch_commander_pod(CommanderPodConfig::default())
            .expect("pod launch");
    }
    assert_eq!(shell.launched_history.len(), 256);
}
