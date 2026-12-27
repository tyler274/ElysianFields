#![forbid(unsafe_code)]

use m1_streaming_perf::{
    ActiveCitation, CitationId, CitationPanelState, ClinicalLabRow, LabFlag, SessionSnapshot,
    StreamPhase, StreamingPerfError, StreamingPrototypeStore, SyntheticClinicalWorkload,
    VirtualizedWindow,
};

#[test]
fn virtualized_window_guards_non_finite_geometry_and_scroll_overflow() {
    let bad = VirtualizedWindow {
        scroll_offset_px: f32::NAN,
        viewport_height_px: f32::NAN,
        row_height_px: f32::INFINITY,
        overscan_rows: 2,
    };
    assert_eq!(bad.max_materialized_rows(), 0);
    assert_eq!(bad.visible_range(5_000), 0..0);
    assert_eq!(bad.max_scroll_offset_px(5_000), 0.0);

    let mut huge = VirtualizedWindow::new(0.0, 720.0, 28.0, 2).expect("valid window");
    let max_huge = huge.max_scroll_offset_px(usize::MAX);
    assert!(max_huge.is_finite() && max_huge >= 0.0);

    // Corrupted scroll_offset_px recovers cleanly on scroll_by and visible_range.
    huge.scroll_offset_px = f32::NAN;
    assert_eq!(huge.visible_range(5_000), 0..29);
    huge.scroll_by(100.0, 5_000);
    assert!(huge.scroll_offset_px.is_finite());
    assert!((huge.scroll_offset_px - 100.0).abs() < f32::EPSILON);

    huge.scroll_offset_px = f32::MAX;
    huge.scroll_by(f32::MAX, 5_000);
    assert_eq!(huge.scroll_offset_px, huge.max_scroll_offset_px(5_000));
}

#[test]
fn restore_snapshot_rejects_invalid_transcript_and_citation_windows() {
    let workload = SyntheticClinicalWorkload::generate();
    let window = VirtualizedWindow::new(0.0, 720.0, 36.0, 4).expect("valid window");
    let mut store = StreamingPrototypeStore::from_workload(workload, window);

    let bad_transcript = SessionSnapshot {
        transcript_window: VirtualizedWindow {
            scroll_offset_px: 0.0,
            viewport_height_px: f32::NAN,
            row_height_px: 36.0,
            overscan_rows: 2,
        },
        citation_panel: CitationPanelState::Closed,
        composer_text: String::new(),
        composer_cursor_chars: 0,
        stream_phase: StreamPhase::Idle,
    };
    assert!(matches!(
        store.restore_snapshot(bad_transcript),
        Err(StreamingPerfError::InvalidViewportGeometry { .. })
    ));

    let bad_citation_win = SessionSnapshot {
        transcript_window: window,
        citation_panel: CitationPanelState::Open(ActiveCitation::VirtualizedLabTable {
            citation: CitationId::lab_table(),
            window: VirtualizedWindow {
                scroll_offset_px: 0.0,
                viewport_height_px: 720.0,
                row_height_px: 0.0,
                overscan_rows: 2,
            },
        }),
        composer_text: String::new(),
        composer_cursor_chars: 0,
        stream_phase: StreamPhase::Idle,
    };
    assert!(matches!(
        store.restore_snapshot(bad_citation_win),
        Err(StreamingPerfError::InvalidViewportGeometry { .. })
    ));

    // Non-finite scroll_offset_px in an otherwise valid snapshot is clamped to 0.0.
    let nan_scroll = SessionSnapshot {
        transcript_window: VirtualizedWindow {
            scroll_offset_px: f32::INFINITY,
            viewport_height_px: 720.0,
            row_height_px: 36.0,
            overscan_rows: 2,
        },
        citation_panel: CitationPanelState::Closed,
        composer_text: "draft".to_owned(),
        composer_cursor_chars: 5,
        stream_phase: StreamPhase::Idle,
    };
    store
        .restore_snapshot(nan_scroll)
        .expect("nan scroll should sanitize to 0.0");
    assert_eq!(store.transcript_window().scroll_offset_px, 0.0);
    assert_eq!(store.composer().text(), "draft");
}

#[test]
fn lab_row_write_row_text_handles_usize_max_and_i32_min_without_overflow() {
    let row = ClinicalLabRow {
        row_index: usize::MAX,
        recorded_day: u16::MAX,
        analyte: "Synthetic",
        value_tenths: i32::MIN,
        unit: "u",
        reference_range: "0-1",
        flag: LabFlag::Critical,
        panel_code: "TEST",
    };
    let mut out = String::new();
    row.write_row_text(&mut out);
    assert!(out.starts_with('#'));
    assert!(out.contains("-214748364.8 u"));
    assert!(out.ends_with("[CRIT]"));
}
