//! Deterministic showcase helper for CLI, GUI, and MCP inspection.

use serde::{Deserialize, Serialize};

use crate::engine::BoardPresetsEngine;
use crate::layout::CameraPreset;
use crate::tokens::{
    CounterBadge, CounterEntry, CounterKind, TapState, TokenCard, format_counter_badges,
};
use crate::zones::{BrowsableZone, CardColor, ZoneCardEntry};

/// Summary payload emitted by [`showcase_arena_board_presets`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardPresetsShowcase {
    pub preset_count: usize,
    pub active_preset: CameraPreset,
    pub raw_token_count: usize,
    pub grouped_stack_count: usize,
    pub exile_face_up_visible: usize,
    pub exile_face_down_redacted: usize,
    pub sample_counter_badges: Vec<CounterBadge>,
    pub snapshot_digest: String,
    pub snapshot_json_bytes: usize,
}

/// Builds a representative Commander 2x2 showcase featuring non-overlapping presets,
/// redacted face-down Exile browsing, a 500-token board collapsed cleanly into stacks,
/// and formatted badges for all 12 supported counter kinds.
#[must_use]
pub fn showcase_arena_board_presets() -> BoardPresetsShowcase {
    let mut engine = BoardPresetsEngine::new(CameraPreset::Commander2x2, 4, 0)
        .expect("Commander2x2 4-seat layout must always validate");

    // Populate Graveyard, Exile (face-up & face-down), and Command Zone.
    engine.zone_browser_mut().add_card(ZoneCardEntry::face_up(
        "cmd-0",
        "Atraxa, Grand Unifier",
        0,
        BrowsableZone::CommandZone,
        7,
        "Legendary Creature",
    ));
    engine.zone_browser_mut().add_card(ZoneCardEntry::face_up(
        "gy-0",
        "Swords to Plowshares",
        0,
        BrowsableZone::Graveyard,
        1,
        "Instant",
    ));
    engine.zone_browser_mut().add_card(ZoneCardEntry::face_up(
        "ex-up-1",
        "Farewell",
        1,
        BrowsableZone::Exile,
        6,
        "Sorcery",
    ));
    engine
        .zone_browser_mut()
        .add_card(ZoneCardEntry::exile_face_down(
            "ex-dn-1",
            "Cyclonic Rift",
            1,
            2,
            "Instant",
        ));
    engine.zone_browser_mut().open(BrowsableZone::Exile);

    // Populate 500 tokens across untapped, tapped, and +1/+1 boosted variants.
    for i in 0..300u32 {
        let mut t = TokenCard::simple(
            format!("soldier-{i}"),
            0,
            "Soldier",
            1,
            1,
            vec![CardColor::White],
        );
        if i >= 200 {
            t.tap_state = TapState::Tapped;
        }
        engine.add_token(t);
    }
    for i in 0..200u32 {
        let mut t = TokenCard::simple(
            format!("saproling-{i}"),
            0,
            "Saproling",
            1,
            1,
            vec![CardColor::Green],
        );
        t.counters = vec![CounterEntry::new(CounterKind::PlusOnePlusOne, 2)];
        engine.add_token(t);
    }

    let exile_view = engine.zone_view();
    let stacks = engine.grouped_tokens();
    let sample_entries: Vec<CounterEntry> = CounterKind::ALL
        .into_iter()
        .enumerate()
        .map(|(idx, kind)| CounterEntry::new(kind, (idx as u32) + 1))
        .collect();
    let sample_counter_badges = format_counter_badges(&sample_entries);
    let snapshot_json = engine.to_json().expect("showcase snapshot must serialize");

    BoardPresetsShowcase {
        preset_count: CameraPreset::ALL.len(),
        active_preset: engine.preset(),
        raw_token_count: engine.tokens().len(),
        grouped_stack_count: stacks.len(),
        exile_face_up_visible: exile_view.face_up_items.len(),
        exile_face_down_redacted: exile_view.redacted_count,
        sample_counter_badges,
        snapshot_digest: engine.digest(),
        snapshot_json_bytes: snapshot_json.len(),
    }
}

/// Returns the deterministic pretty-printed JSON of [`showcase_arena_board_presets`].
#[must_use]
pub fn showcase_arena_board_presets_json() -> String {
    serde_json::to_string_pretty(&showcase_arena_board_presets()).unwrap_or_default()
}
