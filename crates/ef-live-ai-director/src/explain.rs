//! Human-readable explainable decision traces: top-k lines, score deltas,
//! counterplay tips, and threat attribution.

use ef_mtg_bot_ai::BotActionChoice;
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::profiles::DifficultyTier;
use crate::search::{BoardSnapshot, SearchResult, fnv1a_64};

/// Ranked candidate line summary emitted inside a [`DecisionTrace`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CandidateTrace {
    /// 1-based rank in the pruned beam ordering.
    pub rank: usize,
    /// Stable action identifier.
    pub action_id: String,
    /// Short display label.
    pub label: String,
    /// High-level bot action classification.
    pub choice: BotActionChoice,
    /// Optional target opponent.
    pub target_player: Option<PlayerId>,
    /// Final backed-up mean search value.
    pub score: f64,
    /// Difference relative to the rank-1 score (`0.0` for rank 1, typically `<= 0.0` otherwise).
    pub delta_from_best: f64,
    /// Number of visits accumulated during bounded search.
    pub visits: u32,
    /// Final UCB1 priority score.
    pub ucb1_score: f64,
    /// Whether this candidate achieves immediate lethal.
    pub is_lethal: bool,
    /// Concise human-readable explanation for this line.
    pub summary: String,
}

/// Attribution of multiplayer threat pressure to a specific opponent seat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreatAttribution {
    /// Opponent seat identifier.
    pub player: PlayerId,
    /// Raw threat magnitude from `ef-mtg-bot-ai`.
    pub threat_score: f32,
    /// Dominant reason code driving this seat's threat ranking.
    pub primary_reason: String,
    /// Share of total opponent threat in `[0.0, 100.0]`.
    pub share_percent: f64,
    /// Current CR 903.8 commander tax facing this seat.
    pub commander_tax: u32,
    /// Whether CR 701.15 Goad currently permits attacking this seat.
    pub is_goad_forced_target: bool,
}

/// Complete explainable trace describing why the AI selected its action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionTrace {
    /// Difficulty tier that produced this decision.
    pub tier: DifficultyTier,
    /// Evaluating seat identifier.
    pub evaluator: PlayerId,
    /// Turn number when the decision was made.
    pub turn_number: u32,
    /// Selected action identifier.
    pub selected_action_id: String,
    /// Selected action display label.
    pub selected_label: String,
    /// 1-based rank of the selected line (`> 1` only when a blunder roll triggered).
    pub selected_rank: usize,
    /// Search value of the selected line.
    pub selected_score: f64,
    /// Margin between the #1 line and #2 line (`0.0` when only one candidate existed).
    pub score_gap_to_second: f64,
    /// Whether immediate lethal was detected in the candidate beam.
    pub lethal_detected: bool,
    /// Whether a lower-tier blunder override fired.
    pub blunder_applied: bool,
    /// Top-`k` evaluated candidate lines with score deltas.
    pub top_k_lines: Vec<CandidateTrace>,
    /// Opponent threat breakdown ordered by descending threat.
    pub threat_attributions: Vec<ThreatAttribution>,
    /// Actionable human-readable counterplay advice for the opposing player(s).
    pub counterplay_tips: Vec<String>,
    /// Concise narrative summary of the AI's decision.
    pub narrative: String,
    /// Portable FNV-1a 64-bit digest covering the trace payload.
    pub trace_digest: u64,
}

/// Builds a human-readable [`DecisionTrace`] from a [`BoardSnapshot`] and [`SearchResult`].
#[must_use]
pub fn build_decision_trace(
    snapshot: &BoardSnapshot,
    result: &SearchResult,
    tier: DifficultyTier,
    top_k: usize,
) -> DecisionTrace {
    let limit = top_k.max(1).min(result.ranked_lines.len());
    let best_score = result.ranked_lines.first().map_or(0.0, |n| n.mean_value);
    let second_score = result
        .ranked_lines
        .get(1)
        .map_or(best_score, |n| n.mean_value);
    let score_gap_to_second = (best_score - second_score).max(0.0);

    let top_k_lines: Vec<CandidateTrace> = result
        .ranked_lines
        .iter()
        .take(limit)
        .enumerate()
        .map(|(idx, node)| {
            let delta = node.mean_value - best_score;
            let summary = if node.is_lethal_line {
                format!(
                    "Lethal line on {:?} (+{:.1} lethality)",
                    node.action.target_player, node.heuristic_breakdown.lethality
                )
            } else if idx == 0 {
                format!(
                    "Top line (mana={:.1}, cards={:.1}, pressure={:.1}, pol={:.1})",
                    node.heuristic_breakdown.mana_efficiency,
                    node.heuristic_breakdown.card_advantage,
                    node.heuristic_breakdown.life_pressure,
                    node.heuristic_breakdown.political_term,
                )
            } else {
                format!(
                    "Delta {delta:.2} vs best (visits={}, mana={:.1}, cards={:.1})",
                    node.visits,
                    node.heuristic_breakdown.mana_efficiency,
                    node.heuristic_breakdown.card_advantage,
                )
            };
            CandidateTrace {
                rank: idx + 1,
                action_id: node.action.action_id.clone(),
                label: node.action.label.clone(),
                choice: node.action.choice,
                target_player: node.action.target_player,
                score: node.mean_value,
                delta_from_best: delta,
                visits: node.visits,
                ucb1_score: node.ucb1_score,
                is_lethal: node.is_lethal_line,
                summary,
            }
        })
        .collect();

    let selected_rank = result
        .ranked_lines
        .iter()
        .position(|n| n.action.action_id == result.chosen_action.action_id)
        .map_or(1, |idx| idx + 1);
    let selected_score = result
        .ranked_lines
        .get(selected_rank.saturating_sub(1))
        .map_or(best_score, |n| n.mean_value);

    let total_threat: f64 = result
        .threat_report
        .ranked_targets
        .iter()
        .map(|entry| f64::from(entry.score.max(0.0)))
        .sum();
    let threat_attributions: Vec<ThreatAttribution> = result
        .threat_report
        .ranked_targets
        .iter()
        .map(|entry| {
            let share_percent = if total_threat > 0.0 {
                (f64::from(entry.score.max(0.0)) / total_threat) * 100.0
            } else {
                0.0
            };
            ThreatAttribution {
                player: entry.target,
                threat_score: entry.score,
                primary_reason: entry.primary_reason.clone(),
                share_percent,
                commander_tax: snapshot.commander_tax_for(entry.target),
                is_goad_forced_target: result
                    .threat_report
                    .goad_forced_non_source_targets
                    .contains(&entry.target),
            }
        })
        .collect();

    let counterplay_tips = build_counterplay_tips(snapshot, result, &threat_attributions);
    let narrative = format!(
        "[{}] Player {} chose `{}` (rank #{}/{}, score {:.2}, margin {:.2}, {} nodes expanded): {}",
        tier.label(),
        snapshot.evaluator.0,
        result.chosen_action.label,
        selected_rank,
        result.ranked_lines.len(),
        selected_score,
        score_gap_to_second,
        result.nodes_expanded,
        result.chosen_reason
    );

    let mut digest_buf = Vec::with_capacity(256);
    digest_buf.extend_from_slice(tier.slug().as_bytes());
    digest_buf.extend_from_slice(&result.search_digest.to_le_bytes());
    digest_buf.extend_from_slice(&(selected_rank as u64).to_le_bytes());
    digest_buf.extend_from_slice(result.chosen_action.action_id.as_bytes());
    for line in &top_k_lines {
        digest_buf.extend_from_slice(line.action_id.as_bytes());
        let quantized = (line.score * 1_000.0).round() as i64;
        digest_buf.extend_from_slice(&quantized.to_le_bytes());
    }
    for attr in &threat_attributions {
        digest_buf.extend_from_slice(&attr.player.0.to_le_bytes());
        digest_buf.extend_from_slice(attr.primary_reason.as_bytes());
    }
    let trace_digest = fnv1a_64(&digest_buf);

    DecisionTrace {
        tier,
        evaluator: snapshot.evaluator,
        turn_number: snapshot.turn_number,
        selected_action_id: result.chosen_action.action_id.clone(),
        selected_label: result.chosen_action.label.clone(),
        selected_rank,
        selected_score,
        score_gap_to_second,
        lethal_detected: result.lethal_found,
        blunder_applied: result.blunder_triggered,
        top_k_lines,
        threat_attributions,
        counterplay_tips,
        narrative,
        trace_digest,
    }
}

/// Formats a [`DecisionTrace`] as concise multi-line markdown for inspection UIs or logs.
#[must_use]
pub fn format_trace_markdown(trace: &DecisionTrace) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "### AI Decision Trace ({} · Turn {})\n",
        trace.tier.label(),
        trace.turn_number
    ));
    out.push_str(&format!("{}\n\n", trace.narrative));
    out.push_str("**Top Candidate Lines**\n");
    for line in &trace.top_k_lines {
        out.push_str(&format!(
            "- #{}: `{}` ({:.2}, delta {:.2}, visits {}) — {}\n",
            line.rank, line.label, line.score, line.delta_from_best, line.visits, line.summary
        ));
    }
    if !trace.threat_attributions.is_empty() {
        out.push_str("\n**Threat Attribution**\n");
        for attr in &trace.threat_attributions {
            out.push_str(&format!(
                "- Player {}: {:.1} ({:.1}% — {}, tax +{}){}\n",
                attr.player.0,
                attr.threat_score,
                attr.share_percent,
                attr.primary_reason,
                attr.commander_tax,
                if attr.is_goad_forced_target {
                    " [goad-valid]"
                } else {
                    ""
                }
            ));
        }
    }
    out.push_str("\n**Counterplay Tips**\n");
    for tip in &trace.counterplay_tips {
        out.push_str(&format!("- {tip}\n"));
    }
    out
}

fn build_counterplay_tips(
    snapshot: &BoardSnapshot,
    result: &SearchResult,
    threats: &[ThreatAttribution],
) -> Vec<String> {
    let mut tips = Vec::new();
    if result.lethal_found {
        tips.push(
            "Immediate lethal is on board: hold instant-speed removal, fog, or countermagic before combat damage resolves."
                .to_owned(),
        );
    }
    if let Some(top) = threats.first() {
        tips.push(format!(
            "Player {} leads threat share at {:.1}% ({}): coordinate table pressure before their engine snowballs.",
            top.player.0, top.share_percent, top.primary_reason
        ));
    }
    if !result
        .threat_report
        .goad_forced_non_source_targets
        .is_empty()
    {
        tips.push(
            "CR 701.15 Goad is active: force attackers away from the goader or protect key blockers on non-goader seats."
                .to_owned(),
        );
    }
    if snapshot.commander_tax_for(snapshot.evaluator) > 0 {
        tips.push(format!(
            "Commander tax is +{} generic mana (CR 903.8): bouncing or removing the commander steeply taxes tempo.",
            snapshot.commander_tax_for(snapshot.evaluator)
        ));
    }
    if result.chosen_action.choice == BotActionChoice::HoldInteraction {
        tips.push(
            "The AI is holding open interaction: bait with a lower-value spell before committing your primary win condition."
                .to_owned(),
        );
    }
    if result.blunder_triggered {
        tips.push(
            "Lower-tier blunder variance fired on this line: punish the suboptimal commit with tempo or card advantage."
                .to_owned(),
        );
    }
    if tips.is_empty() {
        tips.push("Contest mana efficiency and card advantage to stay ahead on tempo.".to_owned());
    }
    tips
}
