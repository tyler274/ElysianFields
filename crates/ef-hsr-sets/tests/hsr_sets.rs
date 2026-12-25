//! Integration tests for HSR extended MTG mechanics and planetary card catalogs.

use std::collections::BTreeSet;

use ef_hsr_sets::{
    BreakOutcome, BreakState, ElementalType, HsrMechanicError, PathIdentity, ToughnessBar,
    UltimateGauge, full_catalog, hss_set, jarilo_set, penacony_designated_commanders,
};
use ef_mtg_rules::{Color, ColorIdentity, CommanderLegality};

fn pair(first: Color, second: Color) -> ColorIdentity {
    ColorIdentity::from_color(first).union(ColorIdentity::from_color(second))
}

#[test]
fn weakness_break_matching_non_matching_and_stun_recovery() {
    let mut bar = ToughnessBar::new(60, vec![ElementalType::Fire, ElementalType::Quantum]);

    assert_eq!(
        bar.apply_elemental_hit(ElementalType::Ice, 40),
        BreakOutcome::Resisted
    );
    assert_eq!(bar.current, 60);
    assert_eq!(bar.break_state, BreakState::Intact);
    assert!(!bar.recover_on_turn_start());

    assert_eq!(
        bar.apply_elemental_hit(ElementalType::Fire, 25),
        BreakOutcome::Damaged { remaining: 35 }
    );
    assert_eq!(bar.current, 35);
    assert_eq!(bar.break_state, BreakState::Intact);

    assert_eq!(
        bar.apply_elemental_hit(ElementalType::Quantum, 50),
        BreakOutcome::TriggeredBreak { stun_turns: 1 }
    );
    assert_eq!(bar.current, 0);
    assert!(bar.is_broken());

    assert_eq!(
        bar.apply_elemental_hit(ElementalType::Fire, 10),
        BreakOutcome::AlreadyBroken { stun_turns: 1 }
    );

    assert!(bar.recover_on_turn_start());
    assert_eq!(bar.break_state, BreakState::Intact);
    assert_eq!(bar.current, 60);
}

#[test]
fn ultimate_gauge_charge_ready_spend_and_error() {
    let mut gauge = UltimateGauge::new(120, "Stardust Ace");
    assert!(!gauge.is_ready());
    assert_eq!(
        gauge.spend_ultimate(),
        Err(HsrMechanicError::NotEnoughEnergy {
            current: 0,
            required: 120,
            signature_name: "Stardust Ace".to_owned(),
        })
    );

    gauge.add_energy(70);
    assert!(!gauge.is_ready());
    assert_eq!(gauge.current, 70);

    gauge.add_energy(80);
    assert_eq!(gauge.current, 120);
    assert!(gauge.is_ready());

    assert_eq!(gauge.spend_ultimate(), Ok(()));
    assert_eq!(gauge.current, 0);
    assert!(!gauge.is_ready());
}

#[test]
fn boss_phase_transitions_emit_music_and_stage3d_cues() {
    let hss = hss_set();
    let doomsday = hss
        .iter()
        .find(|card| card.name.contains("Doomsday Beast"))
        .expect("Doomsday Beast must exist in HSS");
    let mut doomsday_saga = doomsday
        .boss_saga
        .clone()
        .expect("Doomsday Beast must have a BossPhaseSaga");
    assert_eq!(doomsday_saga.current_phase, 1);
    assert!(doomsday_saga.evaluate_phase_transition(25).is_none());
    let phase2 = doomsday_saga
        .evaluate_phase_transition(20)
        .expect("Doomsday Beast should enter phase 2 at 20 HP");
    assert_eq!(phase2.phase_number, 2);
    assert_eq!(phase2.music_track_id, "hoyo-dawn-of-disaster");
    assert_eq!(phase2.stage3d_cue_id, "hss-00-boss-phase-2");
    assert!(doomsday_saga.evaluate_phase_transition(10).is_none());

    let jarilo = jarilo_set();
    let cocolia = jarilo
        .iter()
        .find(|card| card.name.contains("Cocolia"))
        .expect("Cocolia must exist in Jarilo-VI");
    let mut cocolia_saga = cocolia
        .boss_saga
        .clone()
        .expect("Cocolia must have a BossPhaseSaga");
    assert_eq!(cocolia_saga.current_phase, 1);
    let cocolia_p2 = cocolia_saga
        .evaluate_phase_transition(18)
        .expect("Cocolia should enter phase 2 at <= 20 HP");
    assert_eq!(cocolia_p2.phase_number, 2);
    assert_eq!(cocolia_p2.music_track_id, "hoyo-wildfire");
    assert_eq!(cocolia_p2.stage3d_cue_id, "jarilo-01-boss-phase-2");
    assert!(cocolia_saga.evaluate_phase_transition(5).is_none());
}

#[test]
fn catalog_counts_unique_ids_and_card_def_conversion() {
    let hss = hss_set();
    let jarilo = jarilo_set();
    let penacony = penacony_designated_commanders();
    assert_eq!(hss.len(), 16);
    assert_eq!(jarilo.len(), 16);
    assert_eq!(penacony.len(), 5);

    let all = full_catalog();
    assert_eq!(all.len(), 37);

    let mut seen_ids = BTreeSet::new();
    for card in &all {
        assert!(
            seen_ids.insert(card.id.clone()),
            "duplicate card id detected: {}",
            card.id
        );
        let def = card.to_card_def();
        assert_eq!(def.id, card.id);
        assert_eq!(def.name, card.name);
        assert_eq!(def.color_identity, card.color_identity);
        assert_eq!(def.is_legendary, card.is_legendary);
        assert_eq!(def.can_be_commander, card.can_be_commander);
        assert_eq!(def.power_toughness, card.power_toughness);
        assert!(!def.is_basic_land);
        if card.can_be_commander {
            assert_eq!(def.commander_legality, CommanderLegality::Single);
        }
    }
}

#[test]
fn penacony_commanders_cover_all_five_allied_pairs() {
    let commanders = penacony_designated_commanders();
    let expected = [
        ("Sunday, Choir of Order", pair(Color::White, Color::Blue)),
        ("Aventurine of Stratagems", pair(Color::Blue, Color::Black)),
        ("Firefly, the Stowaway", pair(Color::Black, Color::Red)),
        ("Duke Ifrit Inferno", pair(Color::Red, Color::Green)),
        ("Robin, Voice of Harmony", pair(Color::Green, Color::White)),
    ];

    assert_eq!(commanders.len(), expected.len());
    for (name, identity) in expected {
        let found = commanders
            .iter()
            .find(|card| card.name == name)
            .unwrap_or_else(|| panic!("missing Penacony commander `{name}`"));
        assert_eq!(found.color_identity, identity);
        assert!(found.is_legendary);
        assert!(found.can_be_commander);
    }
}

#[test]
fn all_ten_paths_have_non_empty_unique_canonical_identities() {
    let mut identities = BTreeSet::new();
    for path in PathIdentity::ALL {
        let identity = path.canonical_color_identity();
        assert!(!identity.is_empty(), "{path} must have a color identity");
        assert!(
            identities.insert(identity),
            "expected unique canonical color identity for {path}"
        );
    }
    assert_eq!(identities.len(), 10);
}

#[test]
fn full_catalog_round_trips_through_serde_json() {
    let original = full_catalog();
    let json = serde_json::to_string(&original).expect("catalog serialization must succeed");
    let decoded: Vec<ef_hsr_sets::HsrCardSpec> =
        serde_json::from_str(&json).expect("catalog deserialization must succeed");
    assert_eq!(decoded, original);
}

#[test]
fn strict_books_1_to_4b_spoiler_firewall() {
    const FORBIDDEN_TOKEN: &str = concat!("nihi", "lux");
    let serialized =
        serde_json::to_string(&full_catalog()).expect("catalog serialization must succeed");
    assert!(
        !serialized.to_ascii_lowercase().contains(FORBIDDEN_TOKEN),
        "spoiler firewall violation detected in catalog"
    );
}
