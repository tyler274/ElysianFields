#![forbid(unsafe_code)]
//! Security, NaN/Inf validation, bounded-history, and determinism audit tests
//! for `m1-accessibility`.

use m1_accessibility::domain::SemanticControlId;
use m1_accessibility::live_region::{LiveAnnouncementQueue, MAX_EMITTED_HISTORY};
use m1_accessibility::preferences::{
    ControlLayoutRect, TextScale, ViewportSize, ZoomLayoutError, verify_zoom_layout,
};

#[test]
fn verify_zoom_layout_rejects_nan_and_infinite_geometry() {
    let target = SemanticControlId::SubmitNoteButton;
    let bad_rects = [ControlLayoutRect {
        control: target,
        x: f32::NAN,
        y: 10.0,
        width: f32::INFINITY,
        height: f32::NAN,
    }];

    let errs = verify_zoom_layout(
        TextScale::STANDARD_100,
        ViewportSize::DESKTOP_1280X720,
        &bad_rects,
        &[target],
    )
    .expect_err("non-finite layout geometry must fail closed");

    assert!(
        errs.iter()
            .any(|e| matches!(e, ZoomLayoutError::NegativeOrigin { .. }))
    );
    assert!(
        errs.iter()
            .any(|e| matches!(e, ZoomLayoutError::HorizontalOverflow { .. }))
    );
    assert!(
        errs.iter()
            .any(|e| matches!(e, ZoomLayoutError::UndersizedTarget { .. }))
    );

    let valid_rects = [ControlLayoutRect {
        control: target,
        x: 12.0,
        y: 12.0,
        width: 120.0,
        height: 40.0,
    }];
    assert!(
        verify_zoom_layout(
            TextScale::STANDARD_100,
            ViewportSize {
                width_px: f32::NAN,
                height_px: 720.0,
            },
            &valid_rects,
            &[target],
        )
        .is_err()
    );
}

#[test]
fn live_announcement_queue_caps_emitted_history_and_evicts_oldest() {
    let mut queue = LiveAnnouncementQueue::default();
    let total = MAX_EMITTED_HISTORY + 15;
    for i in 0..total {
        let _ = queue.announce_assertive(format!("alert-{i}"), i as u64 * 10);
    }

    assert_eq!(queue.emitted().len(), MAX_EMITTED_HISTORY);
    assert_eq!(queue.emitted()[0].text, "alert-15");
    assert_eq!(
        queue.emitted().last().expect("non-empty").text,
        format!("alert-{}", total - 1)
    );
}
