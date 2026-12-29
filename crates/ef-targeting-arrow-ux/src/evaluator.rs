use crate::types::{
    BlockReason, TargetCandidate, TargetEvaluation, TargetHighlightState, TargetQuery,
};

/// Evaluates whether a single candidate is a legal target for `query`.
///
/// Returns exact player-friendly tooltips for every blocking reason as well as
/// Ward payment warnings and indestructible reminders when legal.
#[must_use]
pub fn evaluate_target(candidate: &TargetCandidate, query: &TargetQuery) -> TargetEvaluation {
    let mut block_reasons = Vec::new();

    if candidate.phase_out {
        block_reasons.push(BlockReason::PhasedOut);
    }

    if !query.allowed_zones.is_empty() && !query.allowed_zones.contains(&candidate.zone) {
        block_reasons.push(BlockReason::OutOfZone {
            zone: candidate.zone,
        });
    }

    if !query.allow_duplicate_targets && query.already_targeted_ids.contains(&candidate.object_id) {
        block_reasons.push(BlockReason::AlreadyTargeted);
    }

    if candidate.has_shroud {
        block_reasons.push(BlockReason::Shroud);
    }

    if candidate.has_hexproof
        && !query.ignore_hexproof
        && candidate.controller_seat != query.source_controller_seat
    {
        block_reasons.push(BlockReason::Hexproof);
    }

    for &color in &query.source_colors {
        if candidate.protection_colors.contains(&color) {
            block_reasons.push(BlockReason::Protection { color });
        }
    }

    if !candidate.is_matching_type {
        block_reasons.push(BlockReason::WrongType);
    }

    if !candidate.is_valid_controller_filter {
        block_reasons.push(BlockReason::WrongController);
    }

    let (state, primary_tooltip, ward_warning) = if let Some(first_reason) = block_reasons.first() {
        (TargetHighlightState::Illegal, first_reason.tooltip(), None)
    } else if let Some(ward) = &candidate.has_ward_cost {
        if query.ignore_ward {
            (
                TargetHighlightState::Legal,
                match &candidate.indestructible_note {
                    Some(note) => format!("Legal target ({note})"),
                    None => "Legal target".to_string(),
                },
                None,
            )
        } else {
            let warning = ward.warning_tooltip();
            (
                TargetHighlightState::LegalWithWard,
                warning.clone(),
                Some(warning),
            )
        }
    } else {
        let tooltip = match &candidate.indestructible_note {
            Some(note) => format!("Legal target \u{2014} {note}"),
            None => "Legal target".to_string(),
        };
        (TargetHighlightState::Legal, tooltip, None)
    };

    TargetEvaluation {
        object_id: candidate.object_id,
        label: candidate.label.clone(),
        state,
        block_reasons,
        primary_tooltip,
        ward_warning,
        indestructible_note: candidate.indestructible_note.clone(),
        glow_hex: state.glow_hex().to_string(),
    }
}

/// Evaluates all candidate targets in order against `query`.
#[must_use]
pub fn evaluate_targets(
    candidates: &[TargetCandidate],
    query: &TargetQuery,
) -> Vec<TargetEvaluation> {
    candidates
        .iter()
        .map(|candidate| evaluate_target(candidate, query))
        .collect()
}
