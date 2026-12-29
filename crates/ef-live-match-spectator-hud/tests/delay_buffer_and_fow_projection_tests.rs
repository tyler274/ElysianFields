//! Integration tests for anti-ghosting spectator delay ring buffer and
//! fail-closed Fog-of-War hidden-info stripping.

use ef_live_match_spectator_hud::{
    AntiGhostDelayRing, AntiGhostError, AntiGhostFrame, BroadcastAccessMode, DecklistRedactionMode,
    MAX_ANTI_GHOST_CAPACITY, MAX_DELAY_TICKS, SPECTATOR_DELAY_FOW_KANI_HARNESS_COUNT,
    SpectatorSeatRaw, is_tick_visible_anti_ghost,
};

fn sample_frame(tick: u64) -> AntiGhostFrame {
    AntiGhostFrame {
        tick,
        turn: 3,
        seats: vec![SpectatorSeatRaw {
            seat_id: 0,
            life: 38,
            public_board: vec!["Sol Ring".to_owned()],
            hand_cards: vec!["Force of Will".to_owned()],
            face_down_cards: vec!["Morph Secret".to_owned()],
            library_order: vec!["Top Deck Tutor".to_owned()],
            decklist_cards: vec!["Sol Ring".to_owned(), "Force of Will".to_owned()],
        }],
    }
}

#[test]
fn anti_ghost_ring_enforces_bounds_monotonicity_and_delay_cutoff() {
    assert_eq!(SPECTATOR_DELAY_FOW_KANI_HARNESS_COUNT, 2);

    assert!(matches!(
        AntiGhostDelayRing::new(MAX_DELAY_TICKS + 1, 4),
        Err(AntiGhostError::InvalidDelayTicks { .. })
    ));
    assert!(matches!(
        AntiGhostDelayRing::new(30, 0),
        Err(AntiGhostError::InvalidCapacity { capacity: 0 })
    ));
    assert!(matches!(
        AntiGhostDelayRing::new(30, MAX_ANTI_GHOST_CAPACITY + 1),
        Err(AntiGhostError::InvalidCapacity { .. })
    ));

    let mut ring = AntiGhostDelayRing::new(30, 2).expect("valid ring");
    ring.push(sample_frame(10)).expect("push 10");
    assert!(matches!(
        ring.push(sample_frame(10)),
        Err(AntiGhostError::NonMonotonicTick {
            frame_tick: 10,
            last_tick: 10
        })
    ));

    assert!(!is_tick_visible_anti_ghost(10, 39, 30));
    assert!(is_tick_visible_anti_ghost(10, 40, 30));

    assert!(
        ring.project_latest(39, BroadcastAccessMode::PublicDelayed, false)
            .is_none()
    );
    assert!(matches!(
        ring.project_tick(10, 39, BroadcastAccessMode::PublicDelayed, false),
        Err(AntiGhostError::WithheldByDelay { .. })
    ));

    let cleared = ring
        .project_tick(10, 40, BroadcastAccessMode::PublicDelayed, false)
        .expect("cleared at 40");
    assert_eq!(cleared.frame_tick, 10);
    assert_ne!(cleared.digest, 0);

    // Bounded eviction check.
    ring.push(sample_frame(20)).expect("push 20");
    ring.push(sample_frame(30)).expect("push 30 evicts 10");
    assert_eq!(ring.len(), 2);
    assert_eq!(ring.evicted_count(), 1);
    assert!(matches!(
        ring.project_tick(10, 100, BroadcastAccessMode::PublicDelayed, false),
        Err(AntiGhostError::FrameMissing { frame_tick: 10 })
    ));
}

#[test]
fn fow_strip_hides_private_zones_and_honors_decklist_visibility_fail_closed() {
    let mut ring = AntiGhostDelayRing::new(20, 4).expect("valid ring");
    ring.push(sample_frame(50)).expect("push 50");

    // Public spectator with closed decklists: hands, face-down, library, decklist ALL stripped.
    let pub_closed = ring
        .project_latest(80, BroadcastAccessMode::PublicDelayed, false)
        .expect("visible");
    assert_eq!(
        pub_closed.redaction_mode,
        DecklistRedactionMode::RedactedPublic
    );
    let s0 = &pub_closed.seats[0];
    assert!(s0.visible_hand_cards.is_empty());
    assert!(s0.visible_face_down_cards.is_empty());
    assert!(s0.visible_library_order.is_empty());
    assert!(s0.visible_decklist_cards.is_empty());
    assert_eq!(s0.hand_count, 1);
    assert_eq!(s0.face_down_count, 1);
    assert_eq!(s0.library_count, 1);
    assert_eq!(s0.decklist_count, 2);

    // Public spectator with open decklists: decklists visible, private hand/face-down/library still stripped.
    let pub_open = ring
        .project_latest(80, BroadcastAccessMode::PublicDelayed, true)
        .expect("visible");
    assert!(pub_open.seats[0].visible_hand_cards.is_empty());
    assert!(pub_open.seats[0].visible_face_down_cards.is_empty());
    assert!(pub_open.seats[0].visible_library_order.is_empty());
    assert_eq!(pub_open.seats[0].visible_decklist_cards.len(), 2);

    // Authorized caster with closed decklists: still hides closed decklists, never exposes library order.
    let caster_closed = ring
        .project_latest(50, BroadcastAccessMode::CasterLive, false)
        .expect("caster live");
    assert_eq!(caster_closed.seats[0].visible_hand_cards.len(), 1);
    assert_eq!(caster_closed.seats[0].visible_face_down_cards.len(), 1);
    assert!(caster_closed.seats[0].visible_library_order.is_empty());
    assert!(caster_closed.seats[0].visible_decklist_cards.is_empty());
}
