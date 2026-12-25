//! Adaptive action tooltips tailored to the active [`GuidanceLevel`].

use ef_mtg_rules::{ActionLegality, IllegalityReason};
use ef_mtg_tutorial::GuidanceLevel;
use serde::{Deserialize, Serialize};

/// Visual and editorial tone of a tooltip card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TooltipTone {
    /// Warm, supportive guidance for onboarding and safe recovery.
    Encouraging,
    /// Concise, factual informational presentation.
    Neutral,
    /// Clear alert explaining why an action cannot currently be taken.
    Warning,
}

/// Whether the tooltip card should surface a safe-rewind affordance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RewindOffer {
    /// Do not display a rewind prompt on this tooltip.
    #[default]
    Hide,
    /// Surface a safe rewind button alongside the tooltip.
    Show,
}

/// Headless tooltip payload consumed by presentation shells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiTooltipCard {
    /// Short title summarizing the action verdict.
    pub headline: String,
    /// Tailored explanation matching the active [`GuidanceLevel`].
    pub body: String,
    /// Comprehensive Rules citation when applicable (empty for unconstrained legal actions).
    pub cr_citation: String,
    /// Editorial tone for visual styling and narration.
    pub tone: TooltipTone,
    /// Whether to display a safe-rewind affordance.
    pub offer_rewind: RewindOffer,
    /// Optional symbolic highlight target key for the UI shell.
    pub highlight_kind: Option<String>,
}

/// Builds a tailored [`UiTooltipCard`] for `action_label` using rule-backed legality explanations.
#[must_use]
pub fn build_action_tooltip(
    action_label: &str,
    legality: &ActionLegality,
    guidance: GuidanceLevel,
) -> UiTooltipCard {
    match legality {
        ActionLegality::Legal => build_legal_tooltip(action_label, guidance),
        ActionLegality::Illegal(reason) => build_illegal_tooltip(action_label, reason, guidance),
    }
}

fn build_legal_tooltip(action_label: &str, guidance: GuidanceLevel) -> UiTooltipCard {
    match guidance {
        GuidanceLevel::HandHeld => UiTooltipCard {
            headline: format!("Ready: {action_label}"),
            body: format!(
                "Great choice! \"{action_label}\" is legal right now. Select it to proceed."
            ),
            cr_citation: String::new(),
            tone: TooltipTone::Encouraging,
            offer_rewind: RewindOffer::Hide,
            highlight_kind: Some("action_ready".to_owned()),
        },
        GuidanceLevel::ContextualHints => UiTooltipCard {
            headline: format!("Available: {action_label}"),
            body: format!("\"{action_label}\" is legal right now."),
            cr_citation: String::new(),
            tone: TooltipTone::Neutral,
            offer_rewind: RewindOffer::Hide,
            highlight_kind: Some("action_ready".to_owned()),
        },
        GuidanceLevel::CoachOnDemand => UiTooltipCard {
            headline: action_label.to_owned(),
            body: "Legal action.".to_owned(),
            cr_citation: String::new(),
            tone: TooltipTone::Neutral,
            offer_rewind: RewindOffer::Hide,
            highlight_kind: None,
        },
        GuidanceLevel::Experienced => UiTooltipCard {
            headline: action_label.to_owned(),
            body: String::new(),
            cr_citation: String::new(),
            tone: TooltipTone::Neutral,
            offer_rewind: RewindOffer::Hide,
            highlight_kind: None,
        },
    }
}

fn build_illegal_tooltip(
    action_label: &str,
    reason: &IllegalityReason,
    guidance: GuidanceLevel,
) -> UiTooltipCard {
    let hint = reason.plain_language_hint();
    let cr_citation = reason.cr_rule_ref().to_owned();
    let offer_rewind = if guidance.allows_safe_rewind_by_default() {
        RewindOffer::Show
    } else {
        RewindOffer::Hide
    };
    let highlight = highlight_for_reason(reason);

    match guidance {
        GuidanceLevel::HandHeld => UiTooltipCard {
            headline: format!("Not yet — let's adjust {action_label}"),
            body: format!(
                "No worries! You tried \"{action_label}\": {hint} You can safely rewind to try another option."
            ),
            cr_citation,
            tone: TooltipTone::Encouraging,
            offer_rewind,
            highlight_kind: Some(highlight.to_owned()),
        },
        GuidanceLevel::ContextualHints => UiTooltipCard {
            headline: format!("Can't do \"{action_label}\" yet"),
            body: hint,
            cr_citation,
            tone: TooltipTone::Warning,
            offer_rewind,
            highlight_kind: Some(highlight.to_owned()),
        },
        GuidanceLevel::CoachOnDemand => UiTooltipCard {
            headline: format!("Unavailable: {action_label}"),
            body: hint,
            cr_citation,
            tone: TooltipTone::Warning,
            offer_rewind,
            highlight_kind: None,
        },
        GuidanceLevel::Experienced => UiTooltipCard {
            headline: format!("Illegal: {action_label}"),
            body: hint,
            cr_citation,
            tone: TooltipTone::Warning,
            offer_rewind,
            highlight_kind: None,
        },
    }
}

const fn highlight_for_reason(reason: &IllegalityReason) -> &'static str {
    match reason {
        IllegalityReason::InsufficientMana { .. }
        | IllegalityReason::CommanderTaxRequired { .. } => "mana_pool",
        IllegalityReason::NotYourPriority | IllegalityReason::WrongPhaseForSorcerySpeed => {
            "phase_badge"
        }
        IllegalityReason::EmptyStack => "stack_rail",
        IllegalityReason::InvalidTarget
        | IllegalityReason::InvalidBlockerFlying
        | IllegalityReason::MenaceRequiresTwoBlockers => "target_indicator",
        IllegalityReason::SummoningSickness
        | IllegalityReason::AlreadyTapped
        | IllegalityReason::HasDefender => "permanent",
        IllegalityReason::LandDropAlreadyUsed
        | IllegalityReason::ObjectNotInZone
        | IllegalityReason::NotController
        | IllegalityReason::GameOver => "action_banner",
    }
}
