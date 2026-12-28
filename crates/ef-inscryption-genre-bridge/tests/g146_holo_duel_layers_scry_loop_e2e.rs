//! G146.62 E2E QA suite for `ef-inscryption-genre-bridge`:
//! - Rejects control/C1/invisible/bidi `player_id` values in `GenreRouter::new`
//! - Preserves starter decks, learned designs, and closed privacy across handoffs

#![forbid(unsafe_code)]

use ef_inscryption_genre_bridge::{
    CrossGenreCarryoverState, DEFAULT_BRIDGE_SEED, GenreBridgeError, GenreNode, GenreRouter,
    HandoffMode, HandoffPrivacySetting, HandoffRequest,
};

#[test]
fn genre_router_rejects_control_bidi_player_ids_and_preserves_starters() {
    for bad in [
        "",
        "   ",
        "\u{200b}\u{202e}",
        "alice\u{0085}",
        "bob\u{200b}",
    ] {
        assert!(matches!(
            GenreRouter::new(bad, DEFAULT_BRIDGE_SEED, GenreNode::TabletopMtgDuel),
            Err(GenreBridgeError::InvalidContextField {
                field: "player_id",
                ..
            })
        ));
    }

    let mut state = CrossGenreCarryoverState::new(HandoffMode::CommanderPod, 3, 0b101, 200);
    let receipt = state.transition(HandoffRequest {
        target_mode: HandoffMode::RoguelikeExtraction,
        newly_learned_design_mask: 0b1000,
        raid_loot_delta: 40,
        extraction_failed: true,
        explicit_admin_privacy_change: None,
    });
    assert_eq!(receipt.starter_decks_intact, 3);
    assert_eq!(receipt.privacy, HandoffPrivacySetting::HostValidationOnly);
    assert_eq!(state.banked_gem_shards, 200);
}
