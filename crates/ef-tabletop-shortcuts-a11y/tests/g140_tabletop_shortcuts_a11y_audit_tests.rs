#![forbid(unsafe_code)]
//! Regression tests from the G140 audit of `ef-tabletop-shortcuts-a11y`.

use ef_tabletop_shortcuts_a11y::{
    AnnouncementPriority, EnqueueOutcome, MAX_A11Y_BUNDLE_JSON_BYTES, ScreenReaderQueue,
    ShortcutsA11yError, TabletopShortcutsA11yBundle, showcase_tabletop_shortcuts_a11y,
};

#[test]
fn tampered_zero_capacity_queue_drops_without_pushing() {
    let raw = r#"{
        "max_capacity": 0,
        "dedup_window_ms": 500,
        "next_id": 1,
        "evicted_count": 0,
        "deduplicated_count": 0,
        "assertive": [],
        "polite": [],
        "recent_fingerprints": []
    }"#;
    let mut queue: ScreenReaderQueue =
        serde_json::from_str(raw).expect("deserialize tampered zero-cap queue");
    assert_eq!(
        queue.enqueue(AnnouncementPriority::Assertive, "alert", "Urgent", 10),
        EnqueueOutcome::DroppedLowPriority
    );
    assert_eq!(
        queue.enqueue(AnnouncementPriority::Polite, "info", "Hello", 20),
        EnqueueOutcome::DroppedLowPriority
    );
    assert!(queue.is_empty());
    assert_eq!(queue.evicted_count(), 2);
}

#[test]
fn tampered_overfilled_queue_evicts_back_within_capacity() {
    let raw = r#"{
        "max_capacity": 1,
        "dedup_window_ms": 0,
        "next_id": 4,
        "evicted_count": 0,
        "deduplicated_count": 0,
        "assertive": [],
        "polite": [
            {"id":1,"priority":"Polite","category":"a","message":"m1","timestamp_ms":1,"skip_delay_ms":0},
            {"id":2,"priority":"Polite","category":"b","message":"m2","timestamp_ms":2,"skip_delay_ms":0},
            {"id":3,"priority":"Polite","category":"c","message":"m3","timestamp_ms":3,"skip_delay_ms":0}
        ],
        "recent_fingerprints": []
    }"#;
    let mut queue: ScreenReaderQueue =
        serde_json::from_str(raw).expect("deserialize tampered overfilled queue");
    let outcome = queue.enqueue(AnnouncementPriority::Assertive, "d", "m4", 10);
    assert!(matches!(outcome, EnqueueOutcome::EvictedOldest { .. }));
    assert_eq!(queue.len(), 1);
    assert_eq!(queue.evicted_count(), 3);
}

#[test]
fn bundle_from_json_rejects_oversized_and_invalid_queue_payloads() {
    let oversized = " ".repeat(MAX_A11Y_BUNDLE_JSON_BYTES + 1);
    assert!(matches!(
        TabletopShortcutsA11yBundle::from_json(&oversized),
        Err(ShortcutsA11yError::Json(_))
    ));

    let valid = showcase_tabletop_shortcuts_a11y()
        .to_json()
        .expect("serialize showcase bundle");
    let mut tampered: serde_json::Value = serde_json::from_str(&valid).expect("parse json");
    tampered["announcements"]["max_capacity"] = serde_json::json!(0);
    let tampered_json = serde_json::to_string(&tampered).expect("encode tampered");
    assert!(matches!(
        TabletopShortcutsA11yBundle::from_json(&tampered_json),
        Err(ShortcutsA11yError::InvalidQueueCapacity)
    ));
}
