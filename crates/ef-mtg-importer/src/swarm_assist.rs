//! Sharded Swarm worklist planner for incomplete synthesized MTG card rules.

use std::cmp::Reverse;

use serde::{Deserialize, Serialize};

use crate::hash::Fnv1a64;
use crate::synthesizer::{CrRuleExcerpt, SetImportReport, SynthesisTier, SynthesizedCardRule};

/// Maximum number of parallel swarm lanes allocated by [`build_swarm_worklist`].
pub const MAX_SWARM_LANES: usize = 256;

/// Scheduling priority assigned to a swarm rule-completion task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwarmTaskPriority {
    /// Partial card with a single remaining clause to finish.
    Standard,
    /// Fully manual card or card with multiple unresolved clauses.
    High,
    /// Card touching core engine primitives (subgames, CR 613.8 layers, CR 614/616 DAG, cost floors).
    EnginePrimitive,
}

impl SwarmTaskPriority {
    /// Canonical snake_case identifier for this priority.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::High => "high",
            Self::EnginePrimitive => "engine_primitive",
        }
    }
}

/// Self-contained work item handed to a single swarm worker lane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmRuleTask {
    /// Deterministic unique task identifier within the set.
    pub task_id: String,
    /// Card name requiring rule completion.
    pub card_name: String,
    /// Set code containing this card.
    pub set_code: String,
    /// Synthesis tier emitted prior to swarm assignment.
    pub tier: SynthesisTier,
    /// Scheduling priority derived from unresolved CR primitives.
    pub priority: SwarmTaskPriority,
    /// Verbatim unresolved oracle clauses.
    pub unresolved_clauses: Vec<String>,
    /// Deduplicated CR rule excerpts supporting this task.
    pub cr_citations: Vec<CrRuleExcerpt>,
    /// Deduplicated recommended crates to edit or consult.
    pub suggested_crates: Vec<String>,
    /// Starter Rust function stub for the card rule.
    pub rust_stub: String,
    /// Starter Rust unit test stub verifying the card rule.
    pub test_stub: String,
    /// Concise copy-ready worker brief naming exact clauses and CR references.
    pub worker_brief: String,
}

/// Disjoint shard of tasks assigned to one parallel swarm lane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmLaneAssignment {
    /// Zero-based lane index.
    pub lane_index: usize,
    /// Human-readable lane identifier (for example, `"lane-0"`).
    pub lane_name: String,
    /// Number of tasks assigned to this lane.
    pub task_count: usize,
    /// Ordered list of tasks owned by this lane.
    pub tasks: Vec<SwarmRuleTask>,
}

/// Deterministic multi-lane worklist covering every non-`AutoComplete` card in a set report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmWorklist {
    /// Set code corresponding to the source [`SetImportReport`].
    pub set_code: String,
    /// Total count of non-`AutoComplete` tasks scheduled.
    pub total_tasks: usize,
    /// Number of parallel disjoint lanes created (`>= 1`).
    pub lane_count: usize,
    /// Balanced round-robin lane assignments.
    pub lanes: Vec<SwarmLaneAssignment>,
    /// Deterministic FNV-1a 64-bit hash over the sharded worklist.
    pub worklist_hash: u64,
}

/// Builds a deterministic, priority-sorted, round-robin sharded [`SwarmWorklist`].
///
/// Cards classified as [`SynthesisTier::AutoComplete`] are skipped. `lane_count` is clamped
/// to `1..=MAX_SWARM_LANES`.
#[must_use]
pub fn build_swarm_worklist(report: &SetImportReport, lane_count: usize) -> SwarmWorklist {
    let actual_lanes = lane_count.clamp(1, MAX_SWARM_LANES);
    let mut tasks: Vec<SwarmRuleTask> = report
        .cards
        .iter()
        .filter(|card| card.tier != SynthesisTier::AutoComplete)
        .map(build_task_from_card)
        .collect();

    tasks.sort_by(|a, b| {
        (
            Reverse(a.priority),
            a.card_name.as_str(),
            a.task_id.as_str(),
        )
            .cmp(&(
                Reverse(b.priority),
                b.card_name.as_str(),
                b.task_id.as_str(),
            ))
    });

    let mut lanes: Vec<SwarmLaneAssignment> = (0..actual_lanes)
        .map(|idx| SwarmLaneAssignment {
            lane_index: idx,
            lane_name: format!("lane-{idx}"),
            task_count: 0,
            tasks: Vec::new(),
        })
        .collect();

    let total_tasks = tasks.len();
    for (idx, task) in tasks.into_iter().enumerate() {
        lanes[idx % actual_lanes].tasks.push(task);
    }
    for lane in &mut lanes {
        lane.task_count = lane.tasks.len();
    }

    let mut hasher = Fnv1a64::new();
    hasher.write_str(&report.set_code);
    hasher.write_usize(actual_lanes);
    hasher.write_usize(total_tasks);
    for lane in &lanes {
        hasher.write_usize(lane.lane_index);
        hasher.write_usize(lane.task_count);
        for task in &lane.tasks {
            hasher.write_str(&task.task_id);
            hasher.write_str(task.priority.as_str());
            hasher.write_str(&task.card_name);
            for cite in &task.cr_citations {
                hasher.write_str(&cite.rule_id);
            }
        }
    }

    SwarmWorklist {
        set_code: report.set_code.clone(),
        total_tasks,
        lane_count: actual_lanes,
        lanes,
        worklist_hash: hasher.finish(),
    }
}

fn build_task_from_card(card: &SynthesizedCardRule) -> SwarmRuleTask {
    let slug = slugify_ident(&card.card_name);
    let set_slug = slugify_ident(&card.set_code);
    let task_id = format!("{set_slug}-{slug}");

    let unresolved_clauses: Vec<String> = card
        .unresolved
        .iter()
        .map(|u| u.clause_text.clone())
        .collect();

    let mut cr_citations: Vec<CrRuleExcerpt> = Vec::new();
    let mut suggested_crates: Vec<String> = Vec::new();
    for clause in &card.unresolved {
        for cite in &clause.cr_citations {
            if !cr_citations
                .iter()
                .any(|existing| existing.rule_id == cite.rule_id)
            {
                cr_citations.push(cite.clone());
            }
        }
        for crate_name in &clause.suggested_crates {
            if !suggested_crates
                .iter()
                .any(|existing| existing == crate_name)
            {
                suggested_crates.push(crate_name.clone());
            }
        }
    }

    let priority = classify_priority(card, &cr_citations, &unresolved_clauses);

    let cite_list = cr_citations
        .iter()
        .map(|c| format!("CR {}", c.rule_id))
        .collect::<Vec<_>>()
        .join(", ");
    let crate_list = suggested_crates.join(", ");

    let safe_card_name = sanitize_stub_text(&card.card_name);
    let safe_set_code = sanitize_stub_text(&card.set_code);
    let safe_clauses = sanitize_stub_text(&unresolved_clauses.join(" | "));
    let rust_stub = format!(
        "/// Rule builder for `{safe_card_name}` ({cite_list}).\npub fn card_{slug}_effects() -> Vec<ef_mtg_cards::EffectNode> {{\n    // SWARM_TODO({}): {safe_clauses}\n    Vec::new()\n}}",
        card.tier.as_str(),
    );
    let test_stub = format!(
        "#[test]\n#[ignore = \"SWARM_TODO: complete {safe_card_name}\"]\nfn test_card_{slug}() {{\n    let _effects = card_{slug}_effects();\n}}",
    );
    let worker_brief = format!(
        "Implement rule semantics for `{safe_card_name}` (`{safe_set_code}`) [priority: {}]. Citations: {}. Crates: {}. Clauses: {safe_clauses}",
        priority.as_str(),
        if cite_list.is_empty() {
            "none"
        } else {
            &cite_list
        },
        if crate_list.is_empty() {
            "ef-mtg-cards"
        } else {
            &crate_list
        },
    );

    SwarmRuleTask {
        task_id,
        card_name: card.card_name.clone(),
        set_code: card.set_code.clone(),
        tier: card.tier,
        priority,
        unresolved_clauses,
        cr_citations,
        suggested_crates,
        rust_stub,
        test_stub,
        worker_brief,
    }
}

fn classify_priority(
    card: &SynthesizedCardRule,
    citations: &[CrRuleExcerpt],
    clauses: &[String],
) -> SwarmTaskPriority {
    let touches_engine_primitive = citations.iter().any(|c| {
        matches!(
            c.rule_id.as_str(),
            "727"
                | "730"
                | "613.8"
                | "613.1f"
                | "614"
                | "616"
                | "601.2f"
                | "701.19"
                | "702.26"
                | "708"
                | "731"
                | "732"
        )
    }) || clauses.iter().any(|clause| {
        let lower = clause.to_ascii_lowercase();
        lower.contains("subgame")
            || lower.contains("searching your library") && lower.contains("may cast")
            || lower.contains("lose all abilities")
            || lower.contains("costs three mana")
    });

    if touches_engine_primitive {
        return SwarmTaskPriority::EnginePrimitive;
    }
    if card.tier == SynthesisTier::ManualSwarmRequired || clauses.len() >= 2 {
        return SwarmTaskPriority::High;
    }
    SwarmTaskPriority::Standard
}

fn sanitize_stub_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(ch, '\r' | '\n' | '\t') {
            out.push(' ');
        } else if ch.is_control()
            || matches!(
                ch,
                '\u{200B}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2066}'..='\u{2069}'
                    | '\u{FEFF}'
            )
        {
            continue;
        } else if ch == '"' {
            out.push('\'');
        } else if ch == '\\' {
            out.push('/');
        } else {
            out.push(ch);
        }
    }
    out
}

pub(crate) fn slugify_ident(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_underscore = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    while out.ends_with('_') {
        let _ = out.pop();
    }
    if out.is_empty() {
        "card".to_owned()
    } else if out.as_bytes()[0].is_ascii_digit() {
        format!("c_{out}")
    } else {
        out
    }
}
