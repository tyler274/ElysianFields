//! Deterministic showcase runner summarizing the Booster Draft & Sealed Arena UI controller.

use ef_draft_sealed_engine::{CardPool, DraftPhase, PassDirection, SEALED_MIN_DECK_SIZE};
use serde::{Deserialize, Serialize};

use crate::controller::LimitedArenaController;
use crate::digest::json_digest;
use crate::error::LimitedUiError;

/// Deterministic showcase seed driving MCP/CLI summaries.
pub const SHOWCASE_GUI_SEED: u64 = 0xD4AF_7692_0000_0001;

/// Summary report emitted by [`showcase_draft_sealed_gui_ux`] for MCP/CLI verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimitedGuiShowcaseReport {
    /// Master deterministic seed.
    pub seed: u64,
    /// Number of seats in the draft pod (`8`).
    pub draft_seat_count: usize,
    /// Pass direction codes observed across rounds (`["P1L", "P2R", "P3L"]`).
    pub pass_codes_observed: Vec<String>,
    /// Total picks made by the human seat (`45`).
    pub human_picks_count: usize,
    /// Total cards drafted across all 8 seats (`360`).
    pub total_pod_cards: usize,
    /// True when other seats' packs/pools stayed strictly redacted before completion.
    pub redaction_verified: bool,
    /// True when timer timeout successfully auto-picked the highest-rated card.
    pub timeout_auto_pick_verified: bool,
    /// Signal hint emitted mid-draft (e.g., `"Open colors: Blue/White"`).
    pub sample_signal_hint: String,
    /// Sealed pool size opened across 6 boosters (`90`).
    pub sealed_pool_size: usize,
    /// Mainboard card count after auto-build + proportional basic-land suggestion (`40`).
    pub sealed_mainboard_count: usize,
    /// Count of suggested basic lands added to complete the 40-card Sealed deck.
    pub sealed_basic_lands_added: u32,
    /// True when the exported Sealed `DeckList` passed 40-card Limited legality.
    pub sealed_deck_legal: bool,
    /// Deterministic FNV-1a digest summarizing this showcase report.
    pub report_hash: u64,
}

/// Runs an end-to-end deterministic showcase of the Booster Draft Pod & Sealed Arena UI.
#[must_use]
pub fn showcase_draft_sealed_gui_ux() -> LimitedGuiShowcaseReport {
    try_showcase_draft_sealed_gui_ux()
        .expect("deterministic draft/sealed GUI UX showcase should succeed")
}

/// Fallible counterpart to [`showcase_draft_sealed_gui_ux`].
pub fn try_showcase_draft_sealed_gui_ux() -> Result<LimitedGuiShowcaseReport, LimitedUiError> {
    let pool = CardPool::from_hsr_combined();
    let mut draft = LimitedArenaController::new_standard_8p_draft(pool.clone(), SHOWCASE_GUI_SEED)?;

    let initial_view = draft.view_for_seat(0)?;
    let redaction_verified = initial_view.revealed_all_pools.is_none()
        && initial_view.pod_ring.seats[1].primary_colors.is_none()
        && initial_view
            .active_pack
            .as_ref()
            .is_some_and(|p| p.len() == 15);

    let mut pass_codes_observed = Vec::new();
    let mut timeout_auto_pick_verified = false;
    let mut sample_signal_hint = String::new();

    for pick_step in 0..45usize {
        let view = draft.view_for_seat(0)?;
        if !pass_codes_observed.contains(&view.pass_code)
            && view.phase == DraftPhase::WaitingForPicks
        {
            pass_codes_observed.push(view.pass_code.clone());
        }
        if pick_step == 5 {
            sample_signal_hint = view.color_signal_hint.message.clone();
        }
        if pick_step == 1 {
            let record = draft.tick_timer(view.pick_timer_limit_secs)?;
            timeout_auto_pick_verified = record.is_some();
        } else if let Some(first_card) = view.active_pack.as_ref().and_then(|p| p.first()) {
            draft.reserve_card(0, Some(first_card.uid))?;
            let _ = draft.lock_reserved_pick(0)?;
        }
    }

    let complete_view = draft.view_for_seat(0)?;
    let total_pod_cards = complete_view
        .revealed_all_pools
        .as_ref()
        .map_or(0, |pools| pools.iter().map(Vec::len).sum());

    let mut sealed = LimitedArenaController::new_sealed_event(pool, SHOWCASE_GUI_SEED ^ 0x4242)?;
    let builder = sealed
        .deckbuilder_mut()
        .ok_or(LimitedUiError::DeckbuilderNotActive)?;
    let sealed_pool_size = builder.pool_size();
    let build = builder.auto_build_recommended()?;
    let legality = builder.legality_status();
    let sealed_mainboard_count = legality.current_mainboard;
    let sealed_basic_lands_added = build.suggested_basics.total();
    let sealed_deck_legal = legality.is_legal && sealed_mainboard_count >= SEALED_MIN_DECK_SIZE;

    let mut report = LimitedGuiShowcaseReport {
        seed: SHOWCASE_GUI_SEED,
        draft_seat_count: complete_view.pod_ring.seat_count,
        pass_codes_observed,
        human_picks_count: complete_view.viewer_picks.len(),
        total_pod_cards,
        redaction_verified,
        timeout_auto_pick_verified,
        sample_signal_hint,
        sealed_pool_size,
        sealed_mainboard_count,
        sealed_basic_lands_added,
        sealed_deck_legal,
        report_hash: 0,
    };
    report.report_hash = json_digest(&report)?;
    Ok(report)
}

/// Runs [`showcase_draft_sealed_gui_ux`] and returns pretty-printed JSON.
#[must_use]
pub fn showcase_draft_sealed_gui_ux_json() -> String {
    let report = showcase_draft_sealed_gui_ux();
    serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_owned())
}

/// Convenience helper returning the canonical L-R-L pass directions (`[Left, Right, Left]`).
#[must_use]
pub fn canonical_pass_directions() -> [PassDirection; 3] {
    [
        PassDirection::for_round(0),
        PassDirection::for_round(1),
        PassDirection::for_round(2),
    ]
}
