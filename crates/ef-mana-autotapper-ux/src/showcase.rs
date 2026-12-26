//! Ready-to-inspect showcase demonstrating smart mana auto-tapping and previews.

use serde::{Deserialize, Serialize};

use crate::error::AutoTapError;
use crate::planner::AutoTapPlanner;
use crate::types::{
    HandDemand, ManaColor, ManaCost, ManaPool, ManaSource, ManaSymbol, PlanningRequest, TapPreview,
};

/// Bundle of representative auto-tapper preview scenarios.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaAutoTapperShowcase {
    /// Basic vs dual vs utility preservation with hand demand.
    pub basic_vs_utility_preview: TapPreview,
    /// Hybrid + Phyrexian preview using floating mana and life fallback.
    pub hybrid_phyrexian_preview: TapPreview,
}

/// Builds deterministic showcase previews for UX demos and smoke checks.
#[must_use]
pub fn showcase_mana_autotapper() -> ManaAutoTapperShowcase {
    let sources = vec![
        ManaSource::new("island-1", "Island", vec![ManaColor::U]).with_basic(),
        ManaSource::new("plains-1", "Plains", vec![ManaColor::W]).with_basic(),
        ManaSource::new(
            "dual-wu",
            "Hallowed Fountain",
            vec![ManaColor::W, ManaColor::U],
        ),
        ManaSource::new("util-1", "Reliquary Tower", vec![ManaColor::C])
            .with_utility()
            .with_activated_ability(),
    ];

    let mut hand_demand = HandDemand::empty();
    hand_demand.add(ManaColor::U, 2);

    let mut req1 = PlanningRequest::new(
        ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(ManaColor::W),
        ]),
        sources.clone(),
    );
    req1.hand_color_demand = hand_demand;
    let basic_vs_utility_preview = AutoTapPlanner::plan_payment(&req1);

    let mut floating = ManaPool::empty();
    floating.add(ManaColor::U, 1);

    let mut req2 = PlanningRequest::new(
        ManaCost::new(vec![
            ManaSymbol::Hybrid(ManaColor::W, ManaColor::U),
            ManaSymbol::Phyrexian(ManaColor::B),
        ]),
        sources,
    );
    req2.floating = floating;
    req2.hand_color_demand = hand_demand;
    let hybrid_phyrexian_preview = AutoTapPlanner::plan_payment(&req2);

    ManaAutoTapperShowcase {
        basic_vs_utility_preview,
        hybrid_phyrexian_preview,
    }
}

/// Returns the showcase encoded as compact JSON.
pub fn showcase_mana_autotapper_json() -> Result<String, AutoTapError> {
    Ok(serde_json::to_string(&showcase_mana_autotapper())?)
}
