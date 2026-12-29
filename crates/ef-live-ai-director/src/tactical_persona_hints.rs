//! Tactical lookahead and hypergeometric draw-odds hints for HSR AI persona prompts
//! and deterministic offline fallback banter.
//!
//! Strictly zero-peeking (uses aggregate remaining library counts only), zero network I/O,
//! zero `NaN`/`Inf`, pure ASCII, and fail-closed against gated Book 1-4B spoilers.

use ef_core::spoiler_norm::{SPOILER_BOOK_5A_INDEX, contains_gated_spoiler, scrub_gated_spoiler};
use ef_mtg_bot_ai::draw_odds::{hypergeom_expected_value, hypergeom_survival};
use ef_mtg_bot_ai::mulligan_mana_and_combat_eval_bounds::LETHAL_COMMANDER_THRESHOLD;
use serde::{Deserialize, Serialize};

use crate::llm_persona::{
    HsrPersonaId, LUCKY_TOPDECK_THRESHOLD_BPS, PERSONA_BPS_SCALE, PersonaDirective,
    contains_spoiler_leak,
};
use crate::search::fnv1a_64;

/// Maximum magnitude allowed when clamping incoming combat EV basis points.
pub const MAX_TACTICAL_EV_BPS: i64 = 1_000_000;

/// Instant-speed stack posture surfaced to persona prompts and fallback lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TacticalStackPosture {
    /// Respond immediately against a threatening item on the stack.
    RespondNow,
    /// Hold mana open for instant-speed interaction.
    HoldInteraction,
    /// Commit mana proactively during the main phase.
    TapOutMainPhase,
}

impl TacticalStackPosture {
    /// Pure-ASCII label used inside structured persona prompt context.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RespondNow => "respond_now",
            Self::HoldInteraction => "hold_interaction",
            Self::TapOutMainPhase => "tap_out_main_phase",
        }
    }
}

/// Strictly redacted tactical snapshot fed into [`build_tactical_persona_hints`].
///
/// Only aggregate hidden-library counts (`remaining_library`, `outs_remaining`) are accepted;
/// opponent hands and library ordering are never represented.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TacticalSnapshotInput {
    /// Active HSR character persona voicing the line.
    pub persona: HsrPersonaId,
    /// Current adaptation book index (`0..=4` = Books 1-4B, `>= 5` = Book 5A+).
    pub book_index: u8,
    /// Projected multi-ply combat expected value in basis points.
    pub combat_ev_bps: i64,
    /// Projected unblocked/trample damage against the primary opponent.
    pub projected_damage: i32,
    /// Primary opponent's current life total.
    pub opp_life: i32,
    /// Cumulative commander combat damage already dealt to the primary opponent.
    pub prior_commander_damage: u32,
    /// Projected additional commander combat damage from this combat.
    pub projected_commander_damage: u32,
    /// Recommended instant-speed stack response posture.
    pub stack_posture: TacticalStackPosture,
    /// Aggregate count of cards remaining in own hidden library.
    pub remaining_library: u32,
    /// Aggregate count of live outs remaining in own hidden library.
    pub outs_remaining: u32,
    /// Number of upcoming draws in the horizon.
    pub draws_horizon: u32,
    /// Optional public-zone context note (strictly scrubbed for ASCII and spoilers).
    pub public_note: Option<String>,
    /// Deterministic seed controlling fallback line variation.
    pub seed: u64,
}

/// Exact hypergeometric draw-odds and lethal-threat summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TacticalOddsSummary {
    /// `P(X >= 1)` clamped finite to `[0.0, 1.0]`.
    pub draw_out_prob: f64,
    /// Basis-point representation in `0..=10_000`.
    pub draw_out_bps: u16,
    /// Expected number of matching outs drawn (finite, `>= 0.0`).
    pub expected_hits: f64,
    /// `true` when `0 < draw_out_bps < LUCKY_TOPDECK_THRESHOLD_BPS`.
    pub is_lucky_topdeck: bool,
    /// `true` when projected damage reaches lethal life.
    pub life_lethal_threat: bool,
    /// `true` when cumulative commander damage reaches `21+`.
    pub commander_lethal_threat: bool,
    /// Pure-ASCII formatted percentage (e.g., `"42.5%"`).
    pub formatted_percent: String,
}

/// Prompt enrichment block and validated deterministic fallback directive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TacticalPersonaHintPackage {
    /// Echoed HSR persona identifier.
    pub persona: HsrPersonaId,
    /// Computed hypergeometric odds and lethal-threat summary.
    pub odds: TacticalOddsSummary,
    /// Echoed stack response posture.
    pub stack_posture: TacticalStackPosture,
    /// Clamped combat EV in basis points.
    pub combat_ev_bps: i64,
    /// Structured pure-ASCII grounding prompt for an injected local LLM backend.
    pub prompt_context: String,
    /// Validated deterministic offline fallback directive.
    pub fallback_directive: PersonaDirective,
    /// Deterministic FNV-1a 64-bit digest over all tactical fields.
    pub receipt_digest: u64,
}

/// Sanitizes an arbitrary floating-point probability into finite `[0.0, 1.0]`.
#[must_use]
pub fn sanitize_tactical_prob(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Computes exact overflow-safe hypergeometric draw odds and lethal threat flags.
#[must_use]
pub fn compute_tactical_odds_summary(
    remaining_library: u32,
    outs_remaining: u32,
    draws_horizon: u32,
    projected_damage: i32,
    opp_life: i32,
    prior_commander_damage: u32,
    projected_commander_damage: u32,
) -> TacticalOddsSummary {
    let eff_k = outs_remaining.min(remaining_library);
    let eff_n = draws_horizon.min(remaining_library);
    let draw_out_prob = if remaining_library == 0 || eff_k == 0 || eff_n == 0 {
        0.0
    } else {
        sanitize_tactical_prob(hypergeom_survival(remaining_library, eff_k, eff_n, 1))
    };
    let expected_hits = if remaining_library == 0 || eff_k == 0 || eff_n == 0 {
        0.0
    } else {
        let raw = hypergeom_expected_value(remaining_library, eff_k, eff_n);
        if raw.is_finite() { raw.max(0.0) } else { 0.0 }
    };

    let draw_out_bps = (draw_out_prob * f64::from(PERSONA_BPS_SCALE))
        .round()
        .clamp(0.0, f64::from(PERSONA_BPS_SCALE)) as u16;
    let is_lucky_topdeck = draw_out_bps > 0 && draw_out_bps < LUCKY_TOPDECK_THRESHOLD_BPS;
    let life_lethal_threat = projected_damage.max(0) >= opp_life && opp_life > 0;
    let commander_lethal_threat = prior_commander_damage.saturating_add(projected_commander_damage)
        >= LETHAL_COMMANDER_THRESHOLD;

    let whole = draw_out_bps / 100;
    let tenths = (draw_out_bps % 100) / 10;
    let formatted_percent = format!("{whole}.{tenths}%");

    TacticalOddsSummary {
        draw_out_prob,
        draw_out_bps,
        expected_hits,
        is_lucky_topdeck,
        life_lethal_threat,
        commander_lethal_threat,
        formatted_percent,
    }
}

/// Scrubs arbitrary untrusted text into printable pure ASCII and blocks gated v4.x spoilers.
#[must_use]
pub fn sanitize_public_tactical_note(raw: &str, book_index: u8) -> String {
    let ascii_only: String = raw
        .chars()
        .map(|ch| {
            if ch.is_ascii() && !ch.is_ascii_control() {
                ch
            } else {
                ' '
            }
        })
        .collect();
    let collapsed = ascii_only.split_whitespace().collect::<Vec<_>>().join(" ");
    let scrubbed = if book_index < SPOILER_BOOK_5A_INDEX
        || contains_gated_spoiler(&collapsed, book_index)
        || contains_spoiler_leak(&collapsed)
    {
        scrub_gated_spoiler(&collapsed, book_index).0
    } else {
        collapsed
    };
    let final_clean = if contains_spoiler_leak(&scrubbed) {
        scrub_gated_spoiler(&scrubbed, 0).0
    } else {
        scrubbed
    };
    if final_clean.len() > 140 {
        final_clean[..140].trim_end().to_owned()
    } else {
        final_clean
    }
}

/// Builds a pure-ASCII tactical grounding prompt and validated offline fallback directive
/// integrating combat EV, lethal/21-commander-damage threats, stack posture, and exact
/// hypergeometric draw-odds percentages.
#[must_use]
pub fn build_tactical_persona_hints(input: &TacticalSnapshotInput) -> TacticalPersonaHintPackage {
    let combat_ev_bps = input
        .combat_ev_bps
        .clamp(-MAX_TACTICAL_EV_BPS, MAX_TACTICAL_EV_BPS);
    let odds = compute_tactical_odds_summary(
        input.remaining_library,
        input.outs_remaining,
        input.draws_horizon,
        input.projected_damage,
        input.opp_life,
        input.prior_commander_damage,
        input.projected_commander_damage,
    );

    let clean_note = input
        .public_note
        .as_deref()
        .map(|n| sanitize_public_tactical_note(n, input.book_index))
        .filter(|n| !n.is_empty());

    let mut prompt_context = format!(
        "persona={} bias={} ev_bps={} dmg={} opp_life={} cmd_dmg={} stack={} out_odds={} lucky={} lethal_life={} lethal_cmd={} exp_hits={:.2}",
        input.persona.slug(),
        input.persona.default_tactical_bias().as_str(),
        combat_ev_bps,
        input.projected_damage.max(0),
        input.opp_life,
        input
            .prior_commander_damage
            .saturating_add(input.projected_commander_damage),
        input.stack_posture.as_str(),
        odds.formatted_percent,
        odds.is_lucky_topdeck,
        odds.life_lethal_threat,
        odds.commander_lethal_threat,
        odds.expected_hits,
    );
    if let Some(ref note) = clean_note {
        prompt_context.push_str(" note=\"");
        prompt_context.push_str(note);
        prompt_context.push('"');
    }

    let (banter_line, emotion_tag, omnivoice_cue, intensity_delta) = select_fallback_line(
        input.persona,
        &odds,
        input.stack_posture,
        combat_ev_bps,
        input.seed,
    );

    let stem_intensity_hint = u32::from(input.persona.base_stem_intensity_bps())
        .saturating_add(intensity_delta)
        .min(u32::from(PERSONA_BPS_SCALE)) as u16;

    let safe_banter = sanitize_public_tactical_note(&banter_line, input.book_index);
    let fallback_directive = PersonaDirective {
        banter_line: if safe_banter.is_empty() {
            format!(
                "{} evaluates the line at {} odds.",
                input.persona.display_name(),
                odds.formatted_percent
            )
        } else {
            safe_banter
        },
        emotion_tag: emotion_tag.to_owned(),
        omnivoice_cue: omnivoice_cue.to_owned(),
        qwen_tts_style: input.persona.default_qwen_tts_style().to_owned(),
        tactical_bias: input.persona.default_tactical_bias(),
        stem_intensity_hint,
        used_fallback: true,
    };

    let digest_payload = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        input.persona.slug(),
        input.book_index,
        combat_ev_bps,
        input.projected_damage,
        input.opp_life,
        input
            .prior_commander_damage
            .saturating_add(input.projected_commander_damage),
        input.stack_posture.as_str(),
        odds.draw_out_bps,
        prompt_context,
        fallback_directive.banter_line,
    );
    let receipt_digest = fnv1a_64(digest_payload.as_bytes());

    TacticalPersonaHintPackage {
        persona: input.persona,
        odds,
        stack_posture: input.stack_posture,
        combat_ev_bps,
        prompt_context,
        fallback_directive,
        receipt_digest,
    }
}

fn select_fallback_line(
    persona: HsrPersonaId,
    odds: &TacticalOddsSummary,
    posture: TacticalStackPosture,
    combat_ev_bps: i64,
    seed: u64,
) -> (String, &'static str, &'static str, u32) {
    let pct = &odds.formatted_percent;
    let alt = (seed & 1) == 1;

    if odds.commander_lethal_threat {
        let line = match persona {
            HsrPersonaId::Herta => {
                "Twenty-one commander damage. Honestly, how pedestrian. Odds were irrelevant."
                    .to_owned()
            }
            HsrPersonaId::Bronya => {
                "Hold the line no longer: commander damage hits twenty-one. End this cleanly."
                    .to_owned()
            }
            HsrPersonaId::JingYuan => {
                "The board is sealed. Twenty-one commander damage closes this match.".to_owned()
            }
            HsrPersonaId::Aventurine => {
                format!("Twenty-one on the nose! Even at {pct} odds, the house always collects.")
            }
            HsrPersonaId::Stelle => "Commander bonk hits twenty-one. Goodbye.".to_owned(),
            HsrPersonaId::Kafka => "Twenty-one already? You walked right into it.".to_owned(),
            HsrPersonaId::Firefly => {
                "Full burn! Twenty-one commander damage ends this right now!".to_owned()
            }
            HsrPersonaId::March7th => {
                "Smile for the camera! That is twenty-one commander damage!".to_owned()
            }
            HsrPersonaId::DanHeng => {
                "Twenty-one commander damage confirmed. Match concluded.".to_owned()
            }
            HsrPersonaId::Welt => {
                "Twenty-one commander damage. Time catches up to every board.".to_owned()
            }
        };
        return (line, "decisive", "[sharp_inhale]", 2_400);
    }

    if odds.life_lethal_threat {
        let line = if alt {
            format!(
                "{} sees lethal on board; closing it out now.",
                persona.display_name()
            )
        } else {
            format!("Lethal combat line confirmed. Backup draw odds were {pct}.")
        };
        return (line, "intense", "[sharp_inhale]", 2_200);
    }

    match posture {
        TacticalStackPosture::RespondNow => {
            let line = match persona {
                HsrPersonaId::Herta => {
                    format!("Stop that spell immediately. Backup answer odds are only {pct}.")
                }
                HsrPersonaId::DanHeng => {
                    format!("Counter window open. Next answer is {pct}; respond now.")
                }
                _ => format!(
                    "{} answers the stack immediately ({pct} backup odds).",
                    persona.display_name()
                ),
            };
            (line, "focused", "[sharp_inhale]", 1_800)
        }
        TacticalStackPosture::HoldInteraction => {
            let line = if alt {
                format!("Mana stays up. With {pct} redraw odds, patience wins.")
            } else {
                format!(
                    "{} holds interaction open; EV {combat_ev_bps} bps, outs at {pct}.",
                    persona.display_name()
                )
            };
            (line, "composed", "[calm]", 900)
        }
        TacticalStackPosture::TapOutMainPhase => {
            let line = if odds.is_lucky_topdeck {
                format!(
                    "{} plays for the {pct} miracle topdeck; commit on main phase.",
                    persona.display_name()
                )
            } else if combat_ev_bps >= 0 {
                format!("EV favors tempo ({combat_ev_bps} bps, {pct} outs). Tapping out.")
            } else {
                format!("Digging for answers at {pct} odds; EV sits at {combat_ev_bps} bps.")
            };
            (line, "steady", "[chuckle]", 500)
        }
    }
}
