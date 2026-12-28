#![forbid(unsafe_code)]
//! G146.39 end-to-end QA suite for `m1-accessibility`:
//! - Verifies WCAG AA palette conformance, contrast zero-div safety, and reduced-motion skip
//! - Verifies screen-reader live-region queue strips control, C1, invisible, and bidi chars

use m1_accessibility::{
    AnnouncementPriority, LiveAnnouncementQueue, MotionPolicy, PaletteTheme, ReducedMotion,
    SrgbColor, TextScale, TextScaleError, contrast_ratio, elysian_palette, verify_palette_wcag_aa,
};

#[test]
fn a11y_wcag_reduced_motion_and_live_region_sanitization_hold() {
    let black = SrgbColor::rgb(0, 0, 0);
    let white = SrgbColor::rgb(255, 255, 255);
    assert!((contrast_ratio(black, white) - 21.0).abs() < 1e-6);
    assert!(verify_palette_wcag_aa(elysian_palette(PaletteTheme::Dark)).is_ok());
    assert!(verify_palette_wcag_aa(elysian_palette(PaletteTheme::Light)).is_ok());
    assert_eq!(TextScale::new(f32::NAN), Err(TextScaleError::NonFinite));

    let reduced = MotionPolicy::for_preference(ReducedMotion::Reduce);
    assert!(!reduced.allows_non_essential_motion());
    assert!((reduced.modal_progress(0) - 1.0).abs() < 1e-6);

    let mut q = LiveAnnouncementQueue::default();
    let msg = q.announce_assertive("Turn\x00\x07\u{0085}\u{200B}\u{202E}\u{FEFF} 2\nReady", 100);
    assert_eq!(msg.text, "Turn 2\nReady");
    assert_eq!(msg.priority, AnnouncementPriority::Assertive);

    let ev = q.announce_polite_event("Card\u{00AD}\u{2060} Drawn", 200);
    assert_eq!(ev.text, "Card Drawn");
}
