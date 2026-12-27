//! Regression tests from the G140 audit of `ef-match-controller`.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_arena_table_ux::Board3dBudget;
use ef_match_controller::{
    MatchCommand, MatchController, MatchError, MatchFormatConfig, MatchPhase, MatchTranscript,
    PriorityClockError, PriorityClockRing, evaluate_arena_parity_matrix, replay_transcript,
};
use ef_mtg_deckbuilder::{
    CardCatalogSnapshot, CatalogCardEntry, DeckEntry, DeckFormat, DeckList, LandKind, Rarity,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality, PlayerId};

fn clock_json(remaining: u32, eliminated: bool) -> String {
    format!(
        r#"{{"remaining_secs":{remaining},"elapsed_secs":0,"initial_bank_secs":{remaining},"extension_granted_secs":0,"timeout_strikes":0,"timed_out":false,"eliminated":{eliminated}}}"#
    )
}

#[test]
fn tampered_priority_ring_guards_shift_overflow_on_deserialized_clocks_and_active_seat() {
    let clocks: Vec<String> = (0..10)
        .map(|idx| clock_json(60, idx == 1 || idx == 9))
        .collect();
    let json = format!(
        r#"{{"seat_count":4,"active_seat":12,"priority_holder":0,"turn_number":1,"step":"Untap","stack_depth":0,"consecutive_passes":0,"clocks":[{}]}}"#,
        clocks.join(",")
    );

    let mut ring: PriorityClockRing = serde_json::from_str(&json).expect("deserialize tampered");
    // Bit 9 is ignored without shift overflow; only bit 1 (within 0..MAX_MATCH_SEATS) is set.
    assert_eq!(ring.eliminated_mask(), 1u8 << 1);
    assert_eq!(ring.alive_count(), 3);

    // active_seat 12 falls back cleanly through next_active_seat_in_ring(12, 4, mask):
    // start = 12 % 4 = 0, offset = 1 -> candidate = 1 (eliminated), offset = 2 -> 2.
    assert_eq!(ring.reset_priority_to_active(), Ok(2));

    // When seat_count itself exceeds MAX_MATCH_SEATS, reset_priority_to_active fails closed.
    let bad_seats_json = format!(
        r#"{{"seat_count":10,"active_seat":12,"priority_holder":0,"turn_number":1,"step":"Untap","stack_depth":0,"consecutive_passes":0,"clocks":[{}]}}"#,
        clocks.join(",")
    );
    let mut bad_ring: PriorityClockRing =
        serde_json::from_str(&bad_seats_json).expect("deserialize invalid seat count");
    assert_eq!(
        bad_ring.reset_priority_to_active(),
        Err(PriorityClockError::NoAliveSeats)
    );
}

#[test]
fn tampered_huge_color_pips_do_not_oom_or_hang_during_engine_init() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let catalog = CardCatalogSnapshot::new(vec![
        CatalogCardEntry {
            id: CardDefId::new("mountain"),
            name: "Mountain".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("1".to_owned()),
            color_identity: ColorIdentity::EMPTY,
            colors: ColorIdentity::EMPTY,
            mana_value: 0,
            color_pips: BTreeMap::new(),
            rarity: Rarity::Common,
            type_line: "Basic Land \u{2014} Mountain".to_owned(),
            oracle_text: "Add R.".to_owned(),
            path_tag: None,
            land_kind: LandKind::BasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        },
        CatalogCardEntry {
            id: CardDefId::new("overflow-pip"),
            name: "Runaway Pip".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("2".to_owned()),
            color_identity: ColorIdentity::from_color(Color::Red),
            colors: ColorIdentity::from_color(Color::Red),
            mana_value: u32::MAX,
            color_pips: BTreeMap::from([(Color::Red, u32::MAX)]),
            rarity: Rarity::Rare,
            type_line: "Creature \u{2014} Construct".to_owned(),
            oracle_text: "Test bounded mana synthesis.".to_owned(),
            path_tag: None,
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        },
    ]);

    let mut deck = DeckList::new();
    deck.deck.push(DeckEntry::new(4, "Runaway Pip"));
    deck.deck.push(DeckEntry::new(56, "Mountain"));

    let mut decks = BTreeMap::new();
    let _ = decks.insert(p1, deck.clone());
    let _ = decks.insert(p2, deck);

    let cfg = MatchFormatConfig {
        format: DeckFormat::Standard60,
        best_of: 1,
        free_first_mulligan: false,
        seat_order: vec![p1, p2],
        human_seats: vec![p1],
        budget_3d: Board3dBudget::default(),
    };
    let mut ctrl = MatchController::new(7, cfg, decks, catalog).expect("controller");

    // Pre-active tooltip text must be pure ASCII.
    let lobby_snap = ctrl.snapshot_frame(p1);
    assert!(
        lobby_snap
            .tooltips
            .iter()
            .all(|t| t.headline.is_ascii() && t.body.is_ascii())
    );

    ctrl.submit_player_command(MatchCommand::ValidateDecks)
        .expect("validate");
    let winner = ctrl.coin_flip_winner().expect("winner");
    ctrl.submit_player_command(MatchCommand::ChoosePlayOrDraw {
        player: winner,
        go_first: true,
    })
    .expect("choose play");

    let mut last_summary = String::new();
    for seat in [p1, p2] {
        ctrl.submit_player_command(MatchCommand::MulliganDraw { player: seat })
            .expect("draw");
        let outcome = ctrl
            .submit_player_command(MatchCommand::KeepHand {
                player: seat,
                bottom_indices: Vec::new(),
            })
            .expect("keep");
        last_summary = outcome.summary;
    }

    assert_eq!(ctrl.phase(), MatchPhase::ActiveGame);
    assert!(
        last_summary.is_ascii(),
        "expected ASCII summary: {last_summary}"
    );

    // Ensure synthesized mana symbols were capped at 64 colored pips plus 1 generic symbol.
    let eng = ctrl.engine().expect("engine");
    let runaway = eng
        .state
        .objects
        .values()
        .find(|obj| obj.name == "Runaway Pip")
        .expect("runaway card registered");
    assert!(runaway.mana_cost.symbols.len() <= 65);
    assert!(runaway.types.iter().any(|t| t == "Creature"));
}

#[test]
fn replay_transcript_rejects_empty_seat_order_without_panic() {
    let transcript = MatchTranscript {
        seed: 1,
        config: MatchFormatConfig {
            format: DeckFormat::Standard60,
            best_of: 1,
            free_first_mulligan: false,
            seat_order: Vec::new(),
            human_seats: Vec::new(),
            budget_3d: Board3dBudget::default(),
        },
        initial_decks: BTreeMap::new(),
        catalog: CardCatalogSnapshot::new(Vec::new()),
        coin_flip_winner: None,
        seat_archetypes: BTreeMap::new(),
        display_names: BTreeMap::new(),
        commands: Vec::new(),
    };
    let err = replay_transcript(&transcript).expect_err("empty seats rejected");
    assert!(matches!(err, MatchError::InvalidConfig { .. }));
}

#[test]
fn parity_matrix_passes_with_ascii_catalog_type_lines() {
    let matrix = evaluate_arena_parity_matrix();
    assert!(matrix.passed);
    assert_eq!(matrix.axes.len(), 6);
}
