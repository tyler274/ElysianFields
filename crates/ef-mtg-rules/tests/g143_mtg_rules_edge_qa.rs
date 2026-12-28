//! Targeted QA regression tests for CR 903 Commander tax accounting, partner and
//! multi-slot color-identity union, 21-damage lethality, mana cost/pool edge cases,
//! overflow saturation guards, and deterministic serialization round-trips.
#![forbid(unsafe_code)]

use ef_mtg_rules::{
    COMMANDER_DECK_SIZE, COMMANDER_TAX_PER_CAST, CardDef, CardDefId, Color, ColorIdentity,
    CommanderDeckSpec, CommanderLegality, CommanderTracker, DeckValidationError,
    LETHAL_COMMANDER_DAMAGE, ManaCost, ManaError, ManaPool, ManaSymbol, ManaUnit, ObjectId,
    PlayerId, TokenStackLedger, validate_commander_deck,
};

fn identity(colors: &[Color]) -> ColorIdentity {
    colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    })
}

fn card(
    id: &str,
    name: &str,
    colors: &[Color],
    is_legendary: bool,
    is_basic_land: bool,
    commander_legality: CommanderLegality,
) -> CardDef {
    CardDef {
        id: CardDefId::new(id),
        name: name.to_owned(),
        color_identity: identity(colors),
        is_legendary,
        is_basic_land,
        can_be_commander: commander_legality != CommanderLegality::NotEligible,
        commander_legality,
        power_toughness: if is_legendary { Some((3, 3)) } else { None },
    }
}

#[test]
fn commander_tax_saturation_and_21_damage_lethality_hold() {
    let mut tracker = CommanderTracker::new();
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let c1 = ObjectId(10);
    let c2 = ObjectId(20);

    assert_eq!(tracker.commander_tax(c1), 0);
    assert_eq!(
        tracker.record_cast_from_command_zone(c1),
        COMMANDER_TAX_PER_CAST
    );
    assert_eq!(
        tracker.record_cast_from_command_zone(c1),
        COMMANDER_TAX_PER_CAST * 2
    );
    assert_eq!(tracker.casts_from_command_zone(c1), 2);

    // Saturation guard when casts are near u32::MAX.
    tracker.command_zone_casts.insert(c2, u32::MAX);
    assert_eq!(tracker.commander_tax(c2), u32::MAX);
    assert_eq!(tracker.record_cast_from_command_zone(c2), u32::MAX);

    // Commander damage is tracked strictly per (target_player, commander_object).
    assert_eq!(tracker.record_commander_combat_damage(p1, c1, 20), 20);
    assert_eq!(tracker.record_commander_combat_damage(p1, c2, 20), 20);
    assert_eq!(tracker.lethal_commander_damage(p1), None);
    assert_eq!(tracker.record_commander_combat_damage(p1, c1, 1), 21);
    assert_eq!(
        tracker.lethal_commander_damage(p1),
        Some((c1, LETHAL_COMMANDER_DAMAGE))
    );
    assert_eq!(tracker.lethal_commander_damage(p2), None);

    // Overflow saturation guard on extreme combat damage.
    assert_eq!(
        tracker.record_commander_combat_damage(p2, c2, u32::MAX),
        u32::MAX
    );
    assert_eq!(tracker.record_commander_combat_damage(p2, c2, 10), u32::MAX);

    // Deterministic JSON round-trip preserves composite-key damage and cast counts.
    let json = serde_json::to_string(&tracker).expect("serialize tracker");
    let decoded: CommanderTracker = serde_json::from_str(&json).expect("deserialize tracker");
    assert_eq!(decoded, tracker);
    let json_again = serde_json::to_string(&decoded).expect("re-serialize tracker");
    assert_eq!(json, json_again);
}

#[test]
fn partner_and_multislot_color_identity_unions_validate_cleanly() {
    let basic_plains = card(
        "plains",
        "Plains",
        &[Color::White],
        false,
        true,
        CommanderLegality::NotEligible,
    );

    let partner_a = card(
        "cmd-partner-a",
        "Partner Alpha",
        &[Color::White, Color::Blue],
        true,
        false,
        CommanderLegality::Partner,
    );
    let partner_b = card(
        "cmd-partner-b",
        "Partner Beta",
        &[Color::Red],
        true,
        false,
        CommanderLegality::Partner,
    );
    let mut main_deck: Vec<CardDef> = (0..(COMMANDER_DECK_SIZE - 3))
        .map(|_| basic_plains.clone())
        .collect();
    main_deck.push(card(
        "izzet-charm",
        "Arcane Bolt",
        &[Color::Blue, Color::Red],
        false,
        false,
        CommanderLegality::NotEligible,
    ));
    let valid_partner = CommanderDeckSpec {
        commanders: vec![partner_a.clone(), partner_b.clone()],
        main_deck: main_deck.clone(),
    };
    assert!(validate_commander_deck(&valid_partner).is_ok());

    // Off-color card outside combined WUR identity fails closed.
    let mut off_color_deck = main_deck;
    off_color_deck[0] = card(
        "green-growth",
        "Rampant Growth",
        &[Color::Green],
        false,
        false,
        CommanderLegality::NotEligible,
    );
    assert!(matches!(
        validate_commander_deck(&CommanderDeckSpec {
            commanders: vec![partner_a.clone(), partner_b],
            main_deck: off_color_deck,
        }),
        Err(DeckValidationError::ColorIdentityViolation { .. })
    ));

    // Incompatible pairing (Partner + MultiSlot) fails closed.
    let multi_slot = card(
        "cmd-background",
        "Chosen Background",
        &[Color::Green],
        true,
        false,
        CommanderLegality::MultiSlot,
    );
    assert!(matches!(
        validate_commander_deck(&CommanderDeckSpec {
            commanders: vec![partner_a, multi_slot.clone()],
            main_deck: vec![basic_plains.clone(); COMMANDER_DECK_SIZE - 2],
        }),
        Err(DeckValidationError::IncompatibleCommanders)
    ));

    // Compatible MultiSlot + MultiSlot pairing passes with combined identity.
    let multi_cmd = card(
        "cmd-hero",
        "Background Hero",
        &[Color::White],
        true,
        false,
        CommanderLegality::MultiSlot,
    );
    let mut bg_main = vec![basic_plains; COMMANDER_DECK_SIZE - 3];
    bg_main.push(card(
        "forest-card",
        "Green Spell",
        &[Color::Green],
        false,
        false,
        CommanderLegality::NotEligible,
    ));
    assert!(
        validate_commander_deck(&CommanderDeckSpec {
            commanders: vec![multi_cmd, multi_slot],
            main_deck: bg_main,
        })
        .is_ok()
    );
}

#[test]
fn mana_cost_hybrid_phyrexian_x_and_pool_overflow_guards_hold() {
    let cost = ManaCost::new(vec![
        ManaSymbol::VariableX,
        ManaSymbol::Hybrid(Color::White, Color::Blue),
        ManaSymbol::Phyrexian(Color::Black),
        ManaSymbol::Generic(2),
        ManaSymbol::Colorless,
    ]);
    // X contributes 0 mana value outside the stack (CR 202.3).
    assert_eq!(cost.mana_value(), 5);
    assert_eq!(
        cost.color_identity(),
        identity(&[Color::White, Color::Blue, Color::Black])
    );

    let inflated = cost.with_additional_generic(u32::MAX);
    assert_eq!(inflated.mana_value(), u32::MAX);

    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colorless, u32::MAX);
    pool.add(ManaUnit::Colorless, 5);
    assert_eq!(pool.colorless, u32::MAX);
    assert_eq!(pool.total(), u32::MAX);

    let mut small = ManaPool::new();
    small.add(ManaUnit::Colored(Color::White), 1);
    let hybrid_cost = ManaCost::new(vec![
        ManaSymbol::Hybrid(Color::White, Color::Blue),
        ManaSymbol::Phyrexian(Color::Black),
    ]);
    assert!(small.spend_cost(&hybrid_cost).is_err());

    let mut exact = ManaPool::new();
    exact.add(ManaUnit::Colored(Color::Blue), 1);
    exact.add(ManaUnit::Colored(Color::Black), 1);
    assert!(exact.spend_cost(&hybrid_cost).is_ok());
    assert!(exact.is_empty());

    // Spending too much generic fails atomically without draining pool.
    let mut untouched = ManaPool::new();
    untouched.add(ManaUnit::Colorless, 1);
    assert!(matches!(
        untouched.spend_cost(&ManaCost::new(vec![ManaSymbol::Generic(2)])),
        Err(ManaError::InsufficientGeneric {
            required: 2,
            available: 1,
        })
    ));
    assert_eq!(untouched.colorless, 1);

    // Token ledger overflow guard prevents panics or silent wraparound.
    let mut ledger = TokenStackLedger::new();
    assert!(ledger.spawn_tokens(1, u64::MAX).is_err());
}
