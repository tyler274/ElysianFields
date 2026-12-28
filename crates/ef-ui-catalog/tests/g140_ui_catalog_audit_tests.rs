#![forbid(unsafe_code)]
//! Regression tests for the ef-ui-catalog security, bounds, and determinism audit.

use std::time::{SystemTime, UNIX_EPOCH};

use ef_ui_catalog::{
    CoalescingWindow, ColumnAlignment, ComposerAction, ComposerSurface, DesktopPrefsError,
    DesktopPrefsStore, ImeCompositionState, LivePoliteness, MAX_DESKTOP_PREFS_BYTES,
    PoliteLiveQueue, SoftKeyboardInsets, TableColumn, TextDirection, UiKey, VirtualizedListView,
    VirtualizedTableView, compute_visible_range, next_cluster_boundary,
};

#[test]
fn compute_visible_range_and_views_sanitize_non_finite_values() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -50.0] {
        let range = compute_visible_range(100, bad, bad, bad, 2);
        assert!(range.start_row <= range.end_row);
        assert!(range.end_row <= 100);
        assert!(range.top_spacer_px.is_finite());
        assert!(range.bottom_spacer_px.is_finite());
        assert!(range.total_content_height_px.is_finite());
    }

    let overflow_range = compute_visible_range(10_000, f32::MAX, 400.0, 1.0e35, 1);
    assert!(overflow_range.start_row <= overflow_range.end_row);
    assert!(overflow_range.end_row <= 10_000);
    assert!(overflow_range.top_spacer_px.is_finite());
    assert!(overflow_range.bottom_spacer_px.is_finite());
    assert!(overflow_range.total_content_height_px.is_finite());

    let mut list = VirtualizedListView::new(200, f32::NAN, f32::INFINITY, 2);
    list.scroll_to(f32::NAN);
    assert!(list.scroll_offset_px().is_finite());
    assert_eq!(list.scroll_offset_px(), 0.0);

    list.scroll_by(f32::INFINITY);
    assert!(list.scroll_offset_px().is_finite());
    list.set_viewport_height(f32::NEG_INFINITY);
    assert!(list.visible_range().total_content_height_px.is_finite());

    let cols = vec![
        TableColumn {
            id: "a".to_owned(),
            header_key: UiKey::ActionSave,
            width_px: f32::NAN,
            alignment: ColumnAlignment::Leading,
        },
        TableColumn {
            id: "b".to_owned(),
            header_key: UiKey::ActionClose,
            width_px: 300.0,
            alignment: ColumnAlignment::Trailing,
        },
    ];
    let mut table = VirtualizedTableView::new(cols, 50, 200.0, 24.0, 1);
    assert_eq!(table.total_width_px(), 300.0);
    table.scroll_horizontal_by(f32::NAN, f32::INFINITY);
    assert!(table.horizontal_scroll_px().is_finite());
    assert_eq!(table.horizontal_scroll_px(), 0.0);
}

#[test]
fn composer_cluster_boundary_and_insets_stay_safe_on_mid_utf8_and_non_finite_inputs() {
    // Two 4-byte emoji separated by an ASCII space.
    let sample = "\u{1F600} \u{1F680}";
    assert_eq!(next_cluster_boundary(sample, 1), 4);
    assert_eq!(next_cluster_boundary(sample, 2), 4);
    assert_eq!(next_cluster_boundary(sample, 7), sample.len());
    assert_eq!(next_cluster_boundary(sample, usize::MAX), sample.len());

    let mut composer = ComposerSurface::new(TextDirection::Ltr);
    let _ = composer.apply(ComposerAction::ImePreedit {
        preedit: "\u{1F600}a".to_owned(),
        cursor_offset: 3,
    });
    match composer.ime_state() {
        ImeCompositionState::Composing { cursor_offset, .. } => {
            assert_eq!(*cursor_offset, 0);
        }
        ImeCompositionState::Inactive => panic!("expected active IME composition"),
    }

    composer.set_soft_keyboard_insets(SoftKeyboardInsets {
        bottom_inset_px: f32::INFINITY,
    });
    assert_eq!(composer.visible_height_above_keyboard(800.0), 800.0);
    assert_eq!(composer.visible_height_above_keyboard(f32::NAN), 120.0);
    assert_eq!(composer.visible_height_above_keyboard(f32::INFINITY), 120.0);
}

#[test]
fn polite_live_queue_bounds_retained_history() {
    let mut queue = PoliteLiveQueue::new(CoalescingWindow::default());
    let total = PoliteLiveQueue::MAX_EMITTED_HISTORY + 50;
    for i in 0..total {
        let _ = queue.announce_status(format!("status-{i}"), i as u64 * 1000);
    }
    assert_eq!(
        queue.latest_text(LivePoliteness::Polite),
        Some(format!("status-{}", total - 1).as_str())
    );
    let retained = queue.count_in_window(0, total as u64 * 1000, LivePoliteness::Polite);
    assert_eq!(retained, PoliteLiveQueue::MAX_EMITTED_HISTORY);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn prefs_store_rejects_oversized_file_before_full_read() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "ef-ui-catalog-g140-prefs-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let path = dir.join("oversized.json");
    let oversized_len = usize::try_from(MAX_DESKTOP_PREFS_BYTES).expect("fits usize") + 1;
    std::fs::write(&path, vec![b' '; oversized_len]).expect("write oversized file");

    let store = DesktopPrefsStore::at_path(path);
    assert!(matches!(store.load(), Err(DesktopPrefsError::Io { .. })));

    let _ = std::fs::remove_dir_all(&dir);
}
