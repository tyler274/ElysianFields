//! Browser WASM tactical draw-odds, stack-posture persona hint, and GemCAD/Ante
//! permanence summary helpers.
//!
//! Pure, deterministic, `#![forbid(unsafe_code)]`, `wasm32`-clean, pure ASCII, zero network
//! I/O, and strictly zero-peeking (uses aggregate remaining library counts only).

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// Basis-point scale denominator (`10_000` == `100.00%`).
pub const HUD_BPS_SCALE: u16 = 10_000;

/// Threshold below which draw odds count as a lucky topdeck (`< 10.00%`).
pub const HUD_LUCKY_TOPDECK_BPS: u16 = 1_000;

/// Exact lethal single-commander damage threshold (CR 903.10a).
pub const HUD_COMMANDER_LETHAL: u32 = 21;

/// Compact stack-response posture surfaced in the Browser Tabletop HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TacticalStackBadge {
    /// Threat active on stack with affordable instant interaction.
    RespondNow,
    /// Leave mana open for instant-speed interaction.
    HoldInteraction,
    /// Commit mana proactively on the main phase.
    TapOutMainPhase,
}

impl TacticalStackBadge {
    /// Pure-ASCII machine label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RespondNow => "respond_now",
            Self::HoldInteraction => "hold_interaction",
            Self::TapOutMainPhase => "tap_out_main_phase",
        }
    }

    /// Compact pure-ASCII pill label for the Tabletop banter strip.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::RespondNow => "Respond",
            Self::HoldInteraction => "Hold",
            Self::TapOutMainPhase => "Tap Out",
        }
    }
}

/// Strictly redacted input snapshot for [`build_tactical_odds_hud`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TacticalOddsHudInput {
    /// Active HSR persona display name (pure ASCII).
    pub persona: String,
    /// Aggregate cards remaining in own hidden library.
    pub remaining_library: u32,
    /// Aggregate live outs remaining in own hidden library.
    pub outs_remaining: u32,
    /// Number of upcoming draws in the horizon.
    pub draws_horizon: u32,
    /// Visible untapped mana available to the acting player.
    pub open_mana: u32,
    /// Whether the acting player holds affordable instant-speed interaction.
    pub has_instant_in_hand: bool,
    /// Current number of items on the LIFO stack.
    pub stack_item_count: usize,
    /// Highest cumulative commander damage dealt toward primary target.
    pub commander_damage_max: u32,
    /// Primary opponent's current life total.
    pub opp_life: i32,
    /// Projected combat/spell damage against primary opponent.
    pub projected_damage: i32,
}

/// Compact Browser Tabletop HUD view combining draw odds, stack posture, and persona hint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TacticalOddsHudView {
    /// Pure-ASCII persona label.
    pub persona: String,
    /// Draw-at-least-one-out probability in basis points (`0..=10_000`).
    pub draw_out_bps: u16,
    /// Pure-ASCII percentage text (e.g. `"28.6%"`).
    pub draw_out_percent: String,
    /// Whether odds qualify as a lucky topdeck (`0 < bps < 1_000`).
    pub is_lucky_topdeck: bool,
    /// Recommended instant-speed stack posture badge.
    pub stack_posture: TacticalStackBadge,
    /// Whether projected damage is lethal to opponent life.
    pub lethal_flag: bool,
    /// Whether cumulative commander damage reaches `21+`.
    pub commander_lethal_flag: bool,
    /// Deterministic pure-ASCII banter hint grounded in current odds and posture.
    pub banter_hint: String,
    /// Single-line compact pill text suitable for the `1440x900` Tabletop HUD.
    pub summary_pill: String,
}

/// Overflow-safe exact multiplicative `P(X >= 1)` for drawing without replacement.
///
/// Always finite and clamped to `0..=HUD_BPS_SCALE`. Never panics on `N = 0`, `K > N`,
/// or `n > N`.
#[must_use]
pub fn compute_hud_draw_out_bps(
    remaining_library: u32,
    outs_remaining: u32,
    draws_horizon: u32,
) -> u16 {
    if remaining_library == 0 || outs_remaining == 0 || draws_horizon == 0 {
        return 0;
    }
    let k = outs_remaining.min(remaining_library);
    let n = draws_horizon.min(remaining_library);
    if k >= remaining_library || n > remaining_library.saturating_sub(k) {
        return HUD_BPS_SCALE;
    }

    let mut p_miss = 1.0_f64;
    let total = f64::from(remaining_library);
    let misses = f64::from(remaining_library - k);
    for i in 0..n {
        let step = f64::from(i);
        p_miss *= (misses - step) / (total - step);
        if p_miss <= 0.0 || !p_miss.is_finite() {
            return HUD_BPS_SCALE;
        }
    }
    let p_hit = (1.0 - p_miss).clamp(0.0, 1.0);
    (p_hit * f64::from(HUD_BPS_SCALE))
        .round()
        .clamp(0.0, f64::from(HUD_BPS_SCALE)) as u16
}

/// Builds a compact, spoiler-safe, pure-ASCII [`TacticalOddsHudView`].
#[must_use]
pub fn build_tactical_odds_hud(input: &TacticalOddsHudInput) -> TacticalOddsHudView {
    let persona = sanitize_hud_ascii(&input.persona, "Herta");
    let draw_out_bps = compute_hud_draw_out_bps(
        input.remaining_library,
        input.outs_remaining,
        input.draws_horizon,
    );
    let whole = draw_out_bps / 100;
    let tenths = (draw_out_bps % 100) / 10;
    let draw_out_percent = format!("{whole}.{tenths}%");
    let is_lucky_topdeck = draw_out_bps > 0 && draw_out_bps < HUD_LUCKY_TOPDECK_BPS;
    let lethal_flag = input.opp_life > 0 && input.projected_damage.max(0) >= input.opp_life;
    let commander_lethal_flag = input.commander_damage_max >= HUD_COMMANDER_LETHAL;

    let stack_posture = if input.stack_item_count > 0 && input.has_instant_in_hand {
        TacticalStackBadge::RespondNow
    } else if input.has_instant_in_hand && input.open_mana >= 2 {
        TacticalStackBadge::HoldInteraction
    } else {
        TacticalStackBadge::TapOutMainPhase
    };

    let banter_hint = if commander_lethal_flag {
        format!("{persona}: 21 commander damage online. Close cleanly.")
    } else if lethal_flag {
        format!("{persona}: Lethal line detected. Odds ({draw_out_percent}) sealed.")
    } else {
        match stack_posture {
            TacticalStackBadge::RespondNow => {
                format!("{persona}: Answer stack now; backup outs {draw_out_percent}.")
            }
            TacticalStackBadge::HoldInteraction => {
                format!("{persona}: Hold interaction open; redraw odds {draw_out_percent}.")
            }
            TacticalStackBadge::TapOutMainPhase => {
                if is_lucky_topdeck {
                    format!("{persona}: Chasing {draw_out_percent} miracle topdeck.")
                } else {
                    format!("{persona}: Commit on main phase ({draw_out_percent} outs).")
                }
            }
        }
    };

    let summary_pill = if commander_lethal_flag || lethal_flag {
        format!("Outs: {draw_out_percent} | LETHAL")
    } else {
        format!("Outs: {draw_out_percent} | {}", stack_posture.label())
    };

    TacticalOddsHudView {
        persona,
        draw_out_bps,
        draw_out_percent,
        is_lucky_topdeck,
        stack_posture,
        lethal_flag,
        commander_lethal_flag,
        banter_hint,
        summary_pill,
    }
}

/// Concise GemCAD/Intaglio extraction permanence and Starter-Deck Ante immunity summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteGemCadSummaryView {
    /// Count of soulbound starter decks permanently immune to Ante wager loss.
    pub starter_decks_protected: u32,
    /// Whether an optional Ante wager escrow is currently enabled.
    pub ante_wager_active: bool,
    /// Always `true`: carved GemCAD/Intaglio designs remain permanently owned.
    pub extraction_designs_permanent: bool,
    /// Surface relief depth in micrometers (`0` for non-intaglio cuts).
    pub intaglio_relief_um: u32,
    /// Compact pure-ASCII status badge text.
    pub status_badge: String,
    /// Single-line pure-ASCII ledger summary for the Lapidary Forge modal.
    pub ledger_line: String,
}

/// Builds a deterministic [`AnteGemCadSummaryView`] honoring permanent GemCAD/Intaglio
/// ownership and unconditional Starter-Deck Ante immunity.
#[must_use]
pub fn build_ante_gemcad_summary(
    starter_decks_protected: u32,
    ante_wager_active: bool,
    is_intaglio_cut: bool,
    cut_grade_pct: u32,
) -> AnteGemCadSummaryView {
    let grade = cut_grade_pct.clamp(1, 100);
    let intaglio_relief_um = if is_intaglio_cut {
        120u32.saturating_add((grade.saturating_mul(18)) / 10)
    } else {
        0
    };
    let ante_state = if ante_wager_active { "ON" } else { "OFF" };
    let relief_text = if intaglio_relief_um > 0 {
        format!("{intaglio_relief_um}um Intaglio")
    } else {
        "Brilliant Cut".to_owned()
    };
    let status_badge = "Designs Permanent | Starters: IMMUNE".to_owned();
    let ledger_line = format!(
        "GemCAD: {relief_text} (Permanent) | Ante Escrow: {ante_state} | Starters Immune: {starter_decks_protected}"
    );

    AnteGemCadSummaryView {
        starter_decks_protected,
        ante_wager_active,
        extraction_designs_permanent: true,
        intaglio_relief_um,
        status_badge,
        ledger_line,
    }
}

fn sanitize_hud_ascii(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|ch| ch.is_ascii() && !ch.is_ascii_control())
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed.to_owned()
    }
}
