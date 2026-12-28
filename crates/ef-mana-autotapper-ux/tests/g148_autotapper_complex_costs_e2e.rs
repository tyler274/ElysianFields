//! E2E tests for complex Commander mana cost previews: dual/hybrid/Phyrexian,
//! CR 903.8 Commander tax, CR 702.51 Convoke, CR 702.66 Delve, utility preservation,
//! and exact `UndoSnapshot` rollback safety.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_mana_autotapper_ux::{
    CommanderAutotapRequest, CommanderAutotapStatus, CommanderManaCost, ComplexCostModifiers,
    ManaColor, ManaPool, ManaSource, ManaSymbol, SourceFlags, plan_complex_commander_cost,
};

fn basic(id: &str, name: &str, color: ManaColor) -> ManaSource {
    ManaSource::new(id, name, vec![color])
}

fn dual(id: &str, name: &str, a: ManaColor, b: ManaColor) -> ManaSource {
    ManaSource::new(id, name, vec![a, b])
}

fn utility_land(id: &str, name: &str) -> ManaSource {
    let mut src = ManaSource::new(id, name, vec![ManaColor::C]);
    src.flags = src.flags.with(SourceFlags::UTILITY);
    src
}

#[test]
fn complex_cost_convoke_delve_tax_and_delve_never_pays_colored_or_explicit_c() {
    let cost = CommanderManaCost::from_symbols([
        ManaSymbol::Generic(3),
        ManaSymbol::Colored(ManaColor::G),
        ManaSymbol::Colored(ManaColor::U),
        ManaSymbol::Colorless(1),
        ManaSymbol::Hybrid(ManaColor::W, ManaColor::U),
        ManaSymbol::Phyrexian(ManaColor::B),
    ]);

    let sources = vec![
        basic("forest_1", "Forest", ManaColor::G),
        basic("island_1", "Island", ManaColor::U),
        basic("island_2", "Island", ManaColor::U),
        dual("tundra_1", "Hallowed Fountain", ManaColor::W, ManaColor::U),
        basic("swamp_1", "Swamp", ManaColor::B),
        basic("wastes_1", "Wastes", ManaColor::C),
        utility_land("utility_1", "Reliquary Tower"),
    ];

    let mut req = CommanderAutotapRequest::new(cost, sources);
    req.available_life = 40;
    req.allow_phyrexian_life = true;

    let mut convoke_colored = BTreeMap::new();
    let _ = convoke_colored.insert(ManaColor::G, 2); // 1 pays {G}, 1 spills to generic

    let mods = ComplexCostModifiers {
        prior_commander_casts: 1, // +2 generic tax => total generic 5
        delve_cards_exiled: 10,   // caps at remaining generic (3)
        convoke_colorless_taps: 1,
        convoke_colored_taps: convoke_colored,
    };

    let breakdown = plan_complex_commander_cost(&req, &mods);
    assert_eq!(breakdown.commander_tax_added, 2);
    assert_eq!(breakdown.convoke_colored_applied, 1);
    // 1 surplus G + 1 colorless = 2 generic paid by Convoke; 3 remaining generic paid by Delve.
    assert_eq!(breakdown.convoke_generic_applied, 2);
    assert_eq!(breakdown.delve_applied, 3);
    assert_eq!(
        breakdown.payment_plan.status,
        CommanderAutotapStatus::OptimalWithHoldUps
    );

    // Delve MUST NOT eliminate explicit {C} or {U}, so wastes_1 is tapped while utility_1 stays untapped.
    let tapped = &breakdown.undo_snapshot.tapped_source_ids;
    assert!(tapped.iter().any(|id| id == "wastes_1"));
    assert!(!tapped.iter().any(|id| id == "utility_1"));

    // UndoSnapshot restores exact pre-payment floating pool, untouched sources, and life total.
    let (restored_pool, restored_untapped, restored_life) = breakdown.undo_snapshot.restore();
    assert_eq!(restored_pool, ManaPool::default());
    assert_eq!(restored_life, 40);
    assert_eq!(restored_untapped.len(), 7);
}

#[test]
fn complex_cost_preserves_dual_and_utility_lands_and_is_deterministic() {
    let cost = CommanderManaCost::from_symbols([
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(ManaColor::U),
    ]);
    let sources = vec![
        basic("island_1", "Island", ManaColor::U),
        basic("mountain_1", "Mountain", ManaColor::R),
        dual("steam_1", "Steam Vents", ManaColor::U, ManaColor::R),
        utility_land("utility_1", "Strip Mine"),
    ];
    let mut req = CommanderAutotapRequest::new(cost, sources);
    req.available_life = 40;
    let mods = ComplexCostModifiers::default();

    let a = plan_complex_commander_cost(&req, &mods);
    let b = plan_complex_commander_cost(&req, &mods);
    assert_eq!(a.payment_plan.digest_fnv1a64, b.payment_plan.digest_fnv1a64);
    assert_eq!(
        a.payment_plan.status,
        CommanderAutotapStatus::OptimalWithHoldUps
    );

    let tapped = &a.undo_snapshot.tapped_source_ids;
    assert!(tapped.iter().any(|id| id == "island_1"));
    assert!(tapped.iter().any(|id| id == "mountain_1"));
    assert!(!tapped.iter().any(|id| id == "steam_1"));
    assert!(!tapped.iter().any(|id| id == "utility_1"));
}

#[test]
fn complex_cost_commander_tax_saturates_safely_at_u8_max() {
    let cost = CommanderManaCost::from_symbols([ManaSymbol::Colored(ManaColor::W)]);
    let mut req = CommanderAutotapRequest::new(cost, vec![basic("plains", "Plains", ManaColor::W)]);
    req.available_life = 40;
    let mods = ComplexCostModifiers {
        prior_commander_casts: u8::MAX,
        ..ComplexCostModifiers::default()
    };
    let breakdown = plan_complex_commander_cost(&req, &mods);
    assert_eq!(breakdown.commander_tax_added, 64);
    assert_eq!(
        breakdown.payment_plan.status,
        CommanderAutotapStatus::Unpayable
    );
}
