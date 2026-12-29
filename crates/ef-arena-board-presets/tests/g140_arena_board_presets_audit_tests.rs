#![forbid(unsafe_code)]

//! Targeted audit regression tests for `ef-arena-board-presets`.
//!
//! Covers:
//! - `normalize_counters` saturation at `u32::MAX` without overflow panic.
//! - `group_tokens` wide `i64` counter delta calculation (no `u32 as i32` wrap).
//! - `ZoneBrowserState::view_for_seat` face-down Exile redaction and summary counts.
//! - `NormalizedRect::center` saturation on extreme coordinates.
//! - `solve_token_swarm_batches` saturating `u64` aggregation and draw-call caps.
//! - `rect_to_world_pos` non-finite table dimension sanitization (under `bevy-plugin`).

use std::collections::BTreeSet;

use ef_arena_board_presets::tokens::normalize_counters;
use ef_arena_board_presets::{
    BrowsableZone, CardColor, CounterEntry, CounterKind, ExileSubFilter, GroupedTokenStack,
    HARD_MAX_TOKEN_DRAW_CALLS, NormalizedRect, SummoningState, TapState, TokenBatchConfig,
    TokenCard, ZoneBrowserState, ZoneCardEntry, group_tokens, solve_token_swarm_batches,
};

#[test]
fn normalize_counters_saturates_at_u32_max() {
    let entries = [
        CounterEntry::new(CounterKind::PlusOnePlusOne, u32::MAX - 3),
        CounterEntry::new(CounterKind::PlusOnePlusOne, 10),
        CounterEntry::new(CounterKind::Shield, 0),
        CounterEntry::new(CounterKind::Loyalty, 2),
        CounterEntry::new(CounterKind::Loyalty, u32::MAX),
    ];

    let normalized = normalize_counters(&entries);
    assert_eq!(normalized.len(), 2);
    assert_eq!(normalized[0].kind, CounterKind::PlusOnePlusOne);
    assert_eq!(normalized[0].count, u32::MAX);
    assert_eq!(normalized[1].kind, CounterKind::Loyalty);
    assert_eq!(normalized[1].count, u32::MAX);
}

#[test]
fn group_tokens_large_counters_never_wrap_negative() {
    let mut boosted = TokenCard::simple("tok-1", 0, "Elemental", 2, 2, vec![CardColor::Green]);
    boosted
        .counters
        .push(CounterEntry::new(CounterKind::PlusOnePlusOne, u32::MAX));
    boosted
        .counters
        .push(CounterEntry::new(CounterKind::MinusOneMinusOne, 10));

    let mut shrunk = TokenCard::simple("tok-2", 0, "Elemental", 2, 2, vec![CardColor::Green]);
    shrunk
        .counters
        .push(CounterEntry::new(CounterKind::MinusOneMinusOne, u32::MAX));

    let mut cancelled = TokenCard::simple("tok-3", 0, "Elemental", 2, 2, vec![CardColor::Green]);
    cancelled
        .counters
        .push(CounterEntry::new(CounterKind::PlusOnePlusOne, u32::MAX));
    cancelled
        .counters
        .push(CounterEntry::new(CounterKind::MinusOneMinusOne, u32::MAX));

    let stacks = group_tokens(&[boosted, shrunk, cancelled], &BTreeSet::new());
    assert_eq!(stacks.len(), 3);

    let find = |id: &str| {
        stacks
            .iter()
            .find(|s| s.representative_id == id)
            .expect("stack exists")
    };
    let s1 = find("tok-1");
    assert_eq!(s1.effective_power, i32::MAX);
    assert_eq!(s1.effective_toughness, i32::MAX);

    let s2 = find("tok-2");
    assert_eq!(s2.effective_power, i32::MIN);
    assert_eq!(s2.effective_toughness, i32::MIN);

    let s3 = find("tok-3");
    assert_eq!(s3.effective_power, 2);
    assert_eq!(s3.effective_toughness, 2);
}

#[test]
fn zone_browser_redacts_face_down_exile_and_blocks_content_leaks() {
    let mut browser = ZoneBrowserState::new();
    let mut secret =
        ZoneCardEntry::exile_face_down("secret-id-42", "Forbidden Pact", 1, 4, "Instant");
    secret.colors.push(CardColor::Black);
    secret.subtypes.push("Lesson".to_owned());
    secret.rules_tags.push("combo".to_owned());
    secret.entered_seq = 7;

    let mut public_exile = ZoneCardEntry::face_up(
        "pub-id-1",
        "Lantern Bearer",
        1,
        BrowsableZone::Exile,
        2,
        "Creature",
    );
    public_exile.colors.push(CardColor::White);
    public_exile.entered_seq = 8;

    browser.add_card(secret);
    browser.add_card(public_exile);

    // Seat 0 cannot see seat 1's face-down Exile metadata.
    let mut filter = browser.active_filter.clone();
    filter.zone = BrowsableZone::Exile;
    filter.exile_sub_filter = ExileSubFilter::All;
    filter.search_query.clear();
    browser.set_filter(filter.clone());

    let view = browser.view_for_seat(0, 2);
    assert_eq!(view.total_in_zone_for_seat_filter, 2);
    assert_eq!(view.face_up_items.len(), 1);
    assert_eq!(view.face_down_items.len(), 1);
    assert_eq!(view.redacted_count, 1);

    let hidden = &view.face_down_items[0];
    assert!(hidden.is_redacted);
    assert!(hidden.display_id.starts_with("hidden-seat1-"));
    assert_ne!(hidden.display_id, "secret-id-42");
    assert!(hidden.name.is_none());
    assert!(hidden.card_type.is_none());
    assert!(hidden.subtypes.is_empty());
    assert!(hidden.colors.is_empty());
    assert!(hidden.rules_tags.is_empty());
    assert_eq!(hidden.mana_value, None);

    // Search/type/color predicates must never reveal face-down Exile cards.
    filter.search_query = "forbidden".to_owned();
    browser.set_filter(filter.clone());
    assert!(browser.view_for_seat(0, 2).face_down_items.is_empty());

    filter.search_query.clear();
    filter.card_type_filter = Some("instant".to_owned());
    browser.set_filter(filter.clone());
    assert!(browser.view_for_seat(0, 2).face_down_items.is_empty());

    filter.card_type_filter = None;
    filter.color_filter = Some(CardColor::Black);
    browser.set_filter(filter);
    assert!(browser.view_for_seat(0, 2).face_down_items.is_empty());

    // Owner seat 1 sees exact metadata.
    let mut owner_filter = browser.active_filter.clone();
    owner_filter.color_filter = None;
    browser.set_filter(owner_filter);
    let owner_view = browser.view_for_seat(1, 2);
    assert_eq!(owner_view.redacted_count, 0);
    assert_eq!(
        owner_view.face_down_items[0].name.as_deref(),
        Some("Forbidden Pact")
    );

    let summaries = browser.seat_summaries(2);
    assert_eq!(summaries[1].exile_face_up_count, 1);
    assert_eq!(summaries[1].exile_face_down_count, 1);
}

#[test]
fn normalized_rect_center_saturates_extreme_coords() {
    let rect = NormalizedRect::new(u32::MAX - 2, u32::MAX, 20, 40);
    assert_eq!(rect.center(), (u32::MAX, u32::MAX));
}

#[test]
fn solve_token_swarm_batches_saturates_huge_synthetic_counts() {
    let make_stack = |id: &str| GroupedTokenStack {
        group_id: id.to_owned(),
        owner_seat: 0,
        name: "Saproling".to_owned(),
        power: 1,
        toughness: 1,
        effective_power: 1,
        effective_toughness: 1,
        colors: vec![CardColor::Green],
        keywords: Vec::new(),
        tap_state: TapState::Untapped,
        sick_state: SummoningState::Ready,
        counters: Vec::new(),
        counter_badges: Vec::new(),
        count: usize::MAX,
        representative_id: id.to_owned(),
        member_ids: Vec::new(),
        expanded: false,
        display_label: "Saproling".to_owned(),
    };

    let stacks = vec![make_stack("g-1"), make_stack("g-2"), make_stack("g-3")];
    let cfg = TokenBatchConfig {
        max_draw_calls: 2,
        max_instances_per_batch: 64,
        compact_overflow_threshold: 32,
    };
    let plan = solve_token_swarm_batches(&stacks, cfg);
    assert!(plan.total_draw_calls <= HARD_MAX_TOKEN_DRAW_CALLS);
    assert_eq!(plan.total_draw_calls, 2);
    assert_eq!(plan.total_logical_tokens, u64::MAX);
    assert_eq!(plan.overflow_collapsed_groups, 2);
    assert_eq!(plan.batches[1].instance_count, u64::MAX);
}

#[cfg(feature = "bevy-plugin")]
#[test]
fn rect_to_world_pos_sanitizes_non_finite_table_dimensions() {
    let rect = NormalizedRect::new(2_500, 7_500, 1_000, 1_000);
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let pos = ef_arena_board_presets::rect_to_world_pos(&rect, bad, 10.0);
        assert!(pos.is_finite());
        assert_eq!(pos.x, 0.0);
        assert!((pos.z - 3.0).abs() < 1e-4);

        let pos_z = ef_arena_board_presets::rect_to_world_pos(&rect, 16.0, bad);
        assert!(pos_z.is_finite());
        assert_eq!(pos_z.z, 0.0);
    }
}
