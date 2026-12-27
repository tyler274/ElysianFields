#![forbid(unsafe_code)]

//! Additional QA coverage for `m1-text-i18n`:
//! BCP-47 parsing and fallback, neutral direction fallback, cluster navigation
//! bounds, bidi/wrap/UTF-8 extreme bounds, composer no-op/clamping/undo-eviction
//! invariants, and deterministic command replay.

use std::collections::BTreeSet;

use m1_text_i18n::{
    BidiRunHeader, ByteOffset, CommandOutcome, ComposerDocument, DictationSegment,
    DictationSpacing, FocusState, FontFamily, ImeComposition, LineColumn, Locale, LogicalDirection,
    MoveDirection, NoOpReason, SelectionBehavior, SoftKeyboardState, TextDirection,
    TextInputCommand, ViewportMetrics, VisualDirection, admit_bidi_runs_bounded_pure,
    cluster_boundaries, cluster_count, detect_paragraph_direction, is_utf8_char_boundary_pure,
    line_column_at, next_cluster_boundary, offset_for_line_column, prev_cluster_boundary,
    snap_to_cluster_boundary, truncate_utf8_safe, validate_bidi_run_cap, validate_wrap_width,
    visual_to_logical,
};

#[test]
fn locale_parsing_normalization_partition_and_font_budget_conservation() {
    // Whitespace, case, and underscore normalization.
    assert_eq!(Locale::parse_bcp47("  ZH_cn  "), Ok(Locale::ZhHans));
    assert_eq!(Locale::parse_bcp47("PT_br"), Ok(Locale::Pt));
    assert_eq!(Locale::parse_bcp47("AR_EG"), Ok(Locale::Ar));
    assert_eq!(Locale::parse_bcp47("en_US"), Ok(Locale::En));

    // Empty and unknown tags fail closed preserving original input.
    for bad in ["", "   ", "zz-99"] {
        let err = Locale::parse_bcp47(bad).expect_err("invalid tag must fail");
        assert_eq!(err.invalid_tag(), bad);
        assert!(err.to_string().contains(bad));
    }

    // SHIPPED_UI and SHAPING_PROBES partition Locale::ALL without duplicates or overlap.
    let mut all_set = BTreeSet::new();
    for loc in Locale::ALL {
        assert!(all_set.insert(loc.metadata().bcp47));
    }
    let mut shipped_set = BTreeSet::new();
    for loc in Locale::SHIPPED_UI {
        assert!(shipped_set.insert(loc.metadata().bcp47));
    }
    let mut probe_set = BTreeSet::new();
    for loc in Locale::SHAPING_PROBES {
        assert!(probe_set.insert(loc.metadata().bcp47));
    }
    assert!(shipped_set.is_disjoint(&probe_set));
    let union: BTreeSet<&str> = shipped_set.union(&probe_set).copied().collect();
    assert_eq!(union, all_set);

    // Font KiB totals conserve exact sum across FontFamily::ALL.
    let total_sum: u32 = FontFamily::ALL
        .iter()
        .map(|f| f.bundle_spec().compressed_kib)
        .sum();
    assert_eq!(FontFamily::total_all_scripts_kib(), total_sum);
    assert!(FontFamily::core_eager_bundle_kib() <= total_sum);
}

#[test]
fn direction_fallback_cluster_bounds_and_bidi_admission_extremes() {
    // Neutral-only text falls back to caller default direction.
    for neutral in ["", "12345", "[] () !?"] {
        assert_eq!(
            detect_paragraph_direction(neutral, TextDirection::Ltr),
            TextDirection::Ltr
        );
        assert_eq!(
            detect_paragraph_direction(neutral, TextDirection::Rtl),
            TextDirection::Rtl
        );
    }

    // Complete visual_to_logical truth table.
    assert_eq!(
        visual_to_logical(VisualDirection::Left, TextDirection::Ltr),
        LogicalDirection::Backward
    );
    assert_eq!(
        visual_to_logical(VisualDirection::Right, TextDirection::Ltr),
        LogicalDirection::Forward
    );
    assert_eq!(
        visual_to_logical(VisualDirection::Left, TextDirection::Rtl),
        LogicalDirection::Forward
    );
    assert_eq!(
        visual_to_logical(VisualDirection::Right, TextDirection::Rtl),
        LogicalDirection::Backward
    );

    // Empty string, CRLF single cluster, and boundary clamping.
    assert_eq!(cluster_boundaries(""), vec![0]);
    assert_eq!(cluster_count(""), 0);
    assert_eq!(cluster_boundaries("a\r\nb"), vec![0, 1, 3, 4]);
    assert_eq!(prev_cluster_boundary("abc", ByteOffset(0)), ByteOffset(0));
    assert_eq!(next_cluster_boundary("abc", ByteOffset(3)), ByteOffset(3));
    assert_eq!(snap_to_cluster_boundary("abc", usize::MAX), ByteOffset(3));

    // Line/column lookup clamps out-of-range lines and columns.
    let multi = "ab\ncd";
    assert_eq!(
        line_column_at(multi, ByteOffset(4)),
        LineColumn { line: 1, column: 1 }
    );
    assert_eq!(
        offset_for_line_column(
            multi,
            LineColumn {
                line: 99,
                column: 0
            }
        ),
        ByteOffset(multi.len())
    );
    assert_eq!(
        offset_for_line_column(
            multi,
            LineColumn {
                line: 0,
                column: 99
            }
        ),
        ByteOffset(2)
    );

    // Wrap width, bidi cap, UTF-8 char boundary, and u32::MAX admission conservation.
    assert!(validate_wrap_width(1).is_ok());
    assert!(validate_wrap_width(4_096).is_ok());
    let w_err = validate_wrap_width(4_097).expect_err("above max wrap width");
    assert!(w_err.to_string().contains("4097"));
    assert!(validate_bidi_run_cap(1).is_ok());
    assert!(validate_bidi_run_cap(256).is_ok());
    let b_err = validate_bidi_run_cap(0).expect_err("zero bidi cap");
    assert!(b_err.to_string().contains("0"));

    let adm = admit_bidi_runs_bounded_pure(u32::MAX, 0);
    assert_eq!(adm.effective_cap, 1);
    assert_eq!(adm.accepted, 1);
    assert_eq!(adm.truncated, u32::MAX - 1);
    assert_eq!(
        u64::from(adm.accepted) + u64::from(adm.truncated),
        u64::from(u32::MAX)
    );

    let header = BidiRunHeader::new_clamped(TextDirection::Ltr, u32::MAX, 0);
    assert!(header.is_valid());
    assert_eq!(header.wrap_width, 4_096);
    assert_eq!(header.max_runs, 1);

    // UTF-8 boundary check rejects continuation bytes and out-of-range indices.
    let multibyte = "a\u{4E2D}";
    assert!(is_utf8_char_boundary_pure(multibyte.as_bytes(), 0));
    assert!(is_utf8_char_boundary_pure(multibyte.as_bytes(), 1));
    assert!(!is_utf8_char_boundary_pure(multibyte.as_bytes(), 2));
    assert!(!is_utf8_char_boundary_pure(multibyte.as_bytes(), 3));
    assert!(is_utf8_char_boundary_pure(multibyte.as_bytes(), 4));
    assert!(!is_utf8_char_boundary_pure(multibyte.as_bytes(), 5));
    assert_eq!(truncate_utf8_safe(multibyte, 3), "a");
}

#[test]
fn composer_noops_clamping_undo_eviction_and_replay_determinism() {
    let mut doc = ComposerDocument::with_config(Locale::En, ViewportMetrics::default(), 0);
    assert_eq!(
        doc.apply(TextInputCommand::Blur),
        CommandOutcome::NoOp(NoOpReason::AlreadyInState)
    );
    assert_eq!(
        doc.apply(TextInputCommand::AppBackgrounded),
        CommandOutcome::NoOp(NoOpReason::AlreadyInState)
    );
    assert_eq!(
        doc.apply(TextInputCommand::AppForegrounded),
        CommandOutcome::NoOp(NoOpReason::AlreadyInState)
    );

    assert!(matches!(
        doc.apply(TextInputCommand::Focus),
        CommandOutcome::FocusChanged {
            state: FocusState::Focused,
            ..
        }
    ));
    assert_eq!(
        doc.apply(TextInputCommand::Focus),
        CommandOutcome::NoOp(NoOpReason::AlreadyInState)
    );
    assert_eq!(
        doc.apply(TextInputCommand::InsertText(String::new())),
        CommandOutcome::NoOp(NoOpReason::EmptyInput)
    );
    assert_eq!(
        doc.apply(TextInputCommand::Backspace),
        CommandOutcome::NoOp(NoOpReason::AtBoundary)
    );
    assert_eq!(
        doc.apply(TextInputCommand::DeleteForward),
        CommandOutcome::NoOp(NoOpReason::AtBoundary)
    );
    assert_eq!(
        doc.apply(TextInputCommand::SelectAll),
        CommandOutcome::NoOp(NoOpReason::NothingSelected)
    );
    assert_eq!(
        doc.apply(TextInputCommand::Copy),
        CommandOutcome::NoOp(NoOpReason::NothingSelected)
    );
    assert_eq!(
        doc.apply(TextInputCommand::Cut),
        CommandOutcome::NoOp(NoOpReason::NothingSelected)
    );
    assert_eq!(
        doc.apply(TextInputCommand::Undo),
        CommandOutcome::NoOp(NoOpReason::UndoStackEmpty)
    );
    assert_eq!(
        doc.apply(TextInputCommand::Redo),
        CommandOutcome::NoOp(NoOpReason::RedoStackEmpty)
    );
    assert_eq!(
        doc.apply(TextInputCommand::ImeCancel),
        CommandOutcome::NoOp(NoOpReason::AlreadyInState)
    );
    assert_eq!(
        doc.apply(TextInputCommand::DictationInsert(DictationSegment {
            text: String::new(),
            spacing: DictationSpacing::AutoSpace,
        })),
        CommandOutcome::NoOp(NoOpReason::EmptyInput)
    );

    // Undo depth 0 clamps to 1: only the latest snapshot survives.
    let _ = doc.apply(TextInputCommand::InsertText("one".to_owned()));
    let _ = doc.apply(TextInputCommand::InsertText(" two".to_owned()));
    assert_eq!(doc.undo_depth(), 1);
    let _ = doc.apply(TextInputCommand::Undo);
    assert_eq!(doc.text(), "one");
    assert_eq!(
        doc.apply(TextInputCommand::Undo),
        CommandOutcome::NoOp(NoOpReason::UndoStackEmpty)
    );

    // Dictation with closing punctuation or Exact spacing skips auto-space.
    let _ = doc.apply(TextInputCommand::DictationInsert(DictationSegment {
        text: ".".to_owned(),
        spacing: DictationSpacing::AutoSpace,
    }));
    let _ = doc.apply(TextInputCommand::DictationInsert(DictationSegment {
        text: "end".to_owned(),
        spacing: DictationSpacing::Exact,
    }));
    assert_eq!(doc.text(), "one.end");

    // Empty IME commit clears preedit without changing text or revision.
    let rev = doc.revision();
    let _ = doc.apply(TextInputCommand::ImeStart);
    let _ = doc.apply(TextInputCommand::ImeCommit(String::new()));
    assert_eq!(doc.ime(), &ImeComposition::Idle);
    assert_eq!(doc.revision(), rev);

    // Viewport and soft-keyboard clamping handles negative and NaN values safely.
    let _ = doc.apply(TextInputCommand::UpdateViewport {
        width_px: f32::NAN,
        height_px: 0.0,
    });
    assert!(doc.viewport().width_px >= 64.0);
    assert!(doc.viewport().height_px >= doc.viewport().line_height_px * 2.0);
    let _ = doc.apply(TextInputCommand::UpdateSoftKeyboard(
        SoftKeyboardState::Visible {
            inset_bottom_px: f32::NAN,
        },
    ));
    assert_eq!(
        doc.soft_keyboard(),
        SoftKeyboardState::Visible {
            inset_bottom_px: 0.0
        }
    );

    // Deterministic replay produces identical state across two independent composers.
    let script = vec![
        TextInputCommand::Focus,
        TextInputCommand::InsertText("Alpha".to_owned()),
        TextInputCommand::InsertNewline,
        TextInputCommand::SetLocale(Locale::Ar),
        TextInputCommand::InsertText("\u{0645}\u{0631}\u{062D}\u{0628}\u{0627}".to_owned()),
        TextInputCommand::MoveCaret {
            direction: MoveDirection::VisualLeft,
            selection: SelectionBehavior::Extend,
        },
    ];
    let mut a = ComposerDocument::new(Locale::En);
    let mut b = ComposerDocument::new(Locale::En);
    let outcomes_a: Vec<CommandOutcome> = script.iter().cloned().map(|c| a.apply(c)).collect();
    let outcomes_b: Vec<CommandOutcome> = script.into_iter().map(|c| b.apply(c)).collect();
    assert_eq!(outcomes_a, outcomes_b);
    assert_eq!(a.text(), b.text());
    assert_eq!(a.cursor(), b.cursor());
    assert_eq!(a.revision(), b.revision());
    assert_eq!(a.effective_direction(), b.effective_direction());
    assert_eq!(a.layout_snapshot(), b.layout_snapshot());
}
