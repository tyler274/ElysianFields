#![forbid(unsafe_code)]

use ef_draft_sealed_gui_ux::{
    CardPool, ColorFilterMode, DEFAULT_PICK_WINDOW_MS, DRAFT_PICK_BOUNDS_KANI_HARNESS_COUNT,
    DraftBoundsError, DraftColor, DraftPackBalance, LimitedArenaController, LimitedCardFilter,
    LimitedGuiShowcaseReport, LimitedUiError, MAX_DRAFT_PACK_SIZE, MAX_PICK_WINDOW_MS,
    MIN_PICK_WINDOW_MS, PassDirection, SEALED_MIN_DECK_SIZE, SHOWCASE_GUI_SEED,
    canonical_pass_directions, clamp_pack_size_pure, clamp_pick_window_ms_pure,
    clamp_remaining_ms_pure, color_display_name, fnv1a_64, format_pass_code, json_digest,
    new_pack_balance_pure, next_pass_seat_bounded_pure, record_pick_pure,
    resolve_autopick_index_pure, showcase_draft_sealed_gui_ux_json, standard_pod_seat_count,
    standard_sealed_pack_count, tick_pick_countdown_pure, try_showcase_draft_sealed_gui_ux,
};

#[test]
fn pick_timer_clamping_monotonicity_and_pack_balance_edge_cases() {
    assert_eq!(DRAFT_PICK_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_pick_window_ms_pure(0), MIN_PICK_WINDOW_MS);
    assert_eq!(
        clamp_pick_window_ms_pure(MIN_PICK_WINDOW_MS - 1),
        MIN_PICK_WINDOW_MS
    );
    assert_eq!(
        clamp_pick_window_ms_pure(MIN_PICK_WINDOW_MS),
        MIN_PICK_WINDOW_MS
    );
    assert_eq!(
        clamp_pick_window_ms_pure(DEFAULT_PICK_WINDOW_MS),
        DEFAULT_PICK_WINDOW_MS
    );
    assert_eq!(
        clamp_pick_window_ms_pure(MAX_PICK_WINDOW_MS),
        MAX_PICK_WINDOW_MS
    );
    assert_eq!(
        clamp_pick_window_ms_pure(MAX_PICK_WINDOW_MS + 1),
        MAX_PICK_WINDOW_MS
    );
    assert_eq!(clamp_pick_window_ms_pure(u32::MAX), MAX_PICK_WINDOW_MS);

    // Remaining time clamps to the clamped window even if raw window is out of range.
    assert_eq!(clamp_remaining_ms_pure(0, 50_000), MIN_PICK_WINDOW_MS);
    assert_eq!(
        clamp_remaining_ms_pure(u32::MAX, u32::MAX),
        MAX_PICK_WINDOW_MS
    );
    assert_eq!(
        tick_pick_countdown_pure(0, 99_999, 0),
        (MIN_PICK_WINDOW_MS, false)
    );
    assert_eq!(
        tick_pick_countdown_pure(45_000, 10_000, u32::MAX),
        (0, true)
    );

    // Pack balance rejects zero, oversized, and overflowing sums.
    assert_eq!(clamp_pack_size_pure(0), 1);
    assert_eq!(clamp_pack_size_pure(u16::MAX), MAX_DRAFT_PACK_SIZE);
    let zero_size = DraftPackBalance {
        pack_size: 0,
        picked: 0,
        remaining: 0,
    };
    let over_size = DraftPackBalance {
        pack_size: MAX_DRAFT_PACK_SIZE + 1,
        picked: 0,
        remaining: MAX_DRAFT_PACK_SIZE + 1,
    };
    let overflow_sum = DraftPackBalance {
        pack_size: 10,
        picked: u16::MAX,
        remaining: 10,
    };
    for bad in [zero_size, over_size, overflow_sum] {
        assert!(!bad.is_conserved());
        assert_eq!(
            record_pick_pure(bad),
            Err(DraftBoundsError::InvalidPackBalance)
        );
    }

    let one = new_pack_balance_pure(1);
    let empty = record_pick_pure(one).unwrap();
    assert_eq!(empty.remaining, 0);
    assert_eq!(record_pick_pure(empty), Err(DraftBoundsError::PackEmpty));

    // Autopick fallback wraps usize::MAX cleanly; bounded pass wraps seat >= seat_count.
    assert_eq!(
        resolve_autopick_index_pure(7, None, usize::MAX),
        Ok(usize::MAX % 7)
    );
    assert_eq!(
        next_pass_seat_bounded_pure(11, 8, PassDirection::Left),
        next_pass_seat_bounded_pure(3, 8, PassDirection::Left)
    );
    assert_eq!(
        next_pass_seat_bounded_pure(10, 8, PassDirection::Right),
        next_pass_seat_bounded_pure(2, 8, PassDirection::Right)
    );
    assert_eq!(next_pass_seat_bounded_pure(5, 0, PassDirection::Right), 0);
}

#[test]
fn draft_state_transitions_and_error_guards_fail_closed() {
    assert_eq!(standard_pod_seat_count(), 8);
    assert_eq!(standard_sealed_pack_count(), 6);

    let dirs = canonical_pass_directions();
    assert_eq!(
        dirs,
        [
            PassDirection::Left,
            PassDirection::Right,
            PassDirection::Left
        ]
    );
    assert_eq!(format_pass_code(0, dirs[0]), "P1L");
    assert_eq!(format_pass_code(1, dirs[1]), "P2R");
    assert_eq!(format_pass_code(2, dirs[2]), "P3L");

    for color in [
        DraftColor::White,
        DraftColor::Blue,
        DraftColor::Black,
        DraftColor::Red,
        DraftColor::Green,
    ] {
        assert!(color_display_name(color).is_ascii());
    }

    let pool = CardPool::from_hsr_combined();
    let mut draft = LimitedArenaController::new_standard_8p_draft(pool.clone(), SHOWCASE_GUI_SEED)
        .expect("create draft");

    // Out-of-bounds seat, unreserved lock, missing card UID, and incomplete draft transitions.
    assert!(matches!(
        draft.view_for_seat(8),
        Err(LimitedUiError::InvalidSeat {
            seat: 8,
            seat_count: 8
        })
    ));
    assert!(matches!(
        draft.lock_reserved_pick(0),
        Err(LimitedUiError::NoReservedCard { seat: 0 })
    ));
    assert!(matches!(
        draft.reserve_card(0, Some(u64::MAX)),
        Err(LimitedUiError::CardNotFound { .. })
    ));
    assert!(matches!(
        draft.open_draft_deckbuilder(0),
        Err(LimitedUiError::DraftNotComplete)
    ));

    // Draft-only calls fail cleanly on a Sealed session.
    let mut sealed =
        LimitedArenaController::new_sealed_event(pool, SHOWCASE_GUI_SEED ^ 0x1234).unwrap();
    assert!(matches!(
        sealed.view_for_seat(0),
        Err(LimitedUiError::DraftNotActive)
    ));
    assert!(matches!(
        sealed.tick_timer(10),
        Err(LimitedUiError::DraftNotActive)
    ));
    assert!(matches!(
        sealed.lock_reserved_pick(0),
        Err(LimitedUiError::NoReservedCard { seat: 0 })
    ));
    assert!(sealed.deckbuilder_mut().is_some());

    // Error Display strings are pure ASCII.
    for err in [
        LimitedUiError::DraftNotActive,
        LimitedUiError::DraftNotComplete,
        LimitedUiError::DeckbuilderNotActive,
        LimitedUiError::InvalidSeat {
            seat: 9,
            seat_count: 8,
        },
        LimitedUiError::NoReservedCard { seat: 0 },
        LimitedUiError::CardNotFound {
            card_uid: 7,
            zone: "pack",
        },
        LimitedUiError::DeckTooSmall {
            min: 40,
            actual: 12,
        },
    ] {
        assert!(err.to_string().is_ascii());
    }
}

#[test]
fn sealed_deckbuilder_filters_and_legality_indicators() {
    let pool = CardPool::from_hsr_combined();
    let mut sealed =
        LimitedArenaController::new_sealed_event(pool, SHOWCASE_GUI_SEED ^ 0x5555).unwrap();
    let builder = sealed
        .deckbuilder_mut()
        .expect("sealed deckbuilder must be active");

    // Empty mainboard fails 40-card Limited legality.
    let empty_legality = builder.legality_status();
    assert!(!empty_legality.is_legal);
    assert_eq!(empty_legality.current_mainboard, 0);
    assert_eq!(empty_legality.min_mainboard, SEALED_MIN_DECK_SIZE);

    // Multi-criteria filter matches only cards respecting color and CMC bounds.
    let colorless_low = LimitedCardFilter {
        colors: None,
        color_mode: ColorFilterMode::ColorlessOnly,
        min_cmc: Some(0),
        max_cmc: Some(3),
        ..LimitedCardFilter::default()
    };
    builder.set_filter(colorless_low);
    for card in builder.filtered_sideboard() {
        assert!(card.template.color_mask.is_empty());
        assert!(card.template.mana_value <= 3);
    }

    // Auto-build satisfies 40-card minimum legality.
    let build = builder.auto_build_recommended().unwrap();
    let legal_status = builder.legality_status();
    assert!(legal_status.is_legal);
    assert!(legal_status.current_mainboard >= SEALED_MIN_DECK_SIZE);
    assert!(build.suggested_basics.total() > 0);
}

#[test]
fn showcase_gui_report_determinism_and_digest_verification() {
    let r1 = try_showcase_draft_sealed_gui_ux().unwrap();
    let r2 = try_showcase_draft_sealed_gui_ux().unwrap();
    assert_eq!(r1, r2);
    assert_ne!(r1.report_hash, 0);
    assert_eq!(r1.draft_seat_count, 8);
    assert_eq!(r1.pass_codes_observed, vec!["P1L", "P2R", "P3L"]);
    assert_eq!(r1.human_picks_count, 45);
    assert_eq!(r1.total_pod_cards, 360);
    assert!(r1.redaction_verified);
    assert!(r1.timeout_auto_pick_verified);
    assert!(r1.sealed_deck_legal);
    assert!(r1.sample_signal_hint.is_ascii());

    let mut zeroed = r1.clone();
    zeroed.report_hash = 0;
    assert_eq!(json_digest(&zeroed).unwrap(), r1.report_hash);

    let json_a = showcase_draft_sealed_gui_ux_json();
    let json_b = showcase_draft_sealed_gui_ux_json();
    assert_eq!(json_a, json_b);
    assert!(json_a.is_ascii());
    assert_eq!(fnv1a_64(json_a.as_bytes()), fnv1a_64(json_b.as_bytes()));

    let decoded: LimitedGuiShowcaseReport = serde_json::from_str(&json_a).unwrap();
    assert_eq!(decoded, r1);
}
