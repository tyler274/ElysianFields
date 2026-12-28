//! G147.3 E2E tests for `ef-commander-deck-compiler` expanded staple pool
//! and 6 distinct legal 100-card Commander archetype precon decks.
//!
//! Covers:
//! - Unique IDs/names and pure-ASCII metadata across all expanded staples
//! - Category coverage (ramp rocks, removal, counterspells, wipes, enchantments,
//!   utility lands, combat keywords)
//! - Strict 100-card compilation for all 6 archetype precon decks
//! - Deterministic 4-player `CommanderLiveSession` loading and multi-turn execution
//!   across distinct precon pod rotations

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_commander_deck_compiler::{
    CardCatalogResolver, CardEffectTag, CompilerOptions, commander_archetype_precons,
    compile_commander_deck, expanded_commander_staples, load_payload_into_session,
};
use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig, SessionPhase,
};
use ef_mtg_rules::{CardKind, KeywordAbility, PlayerId};

#[test]
fn expanded_staples_are_unique_ascii_and_cover_full_commander_categories() {
    let staples = expanded_commander_staples();
    assert!(
        staples.len() >= 285,
        "expected >= 285 expanded staples, got {}",
        staples.len()
    );

    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut keywords = BTreeSet::new();
    let mut tags = BTreeSet::new();
    let mut utility_lands = 0usize;

    for rec in &staples {
        assert!(
            ids.insert(rec.catalog_entry.id.0.as_str()),
            "duplicate staple id: {}",
            rec.catalog_entry.id.0
        );
        assert!(
            names.insert(rec.catalog_entry.name.as_str()),
            "duplicate staple name: {}",
            rec.catalog_entry.name
        );
        assert!(rec.catalog_entry.type_line.is_ascii());
        assert!(rec.catalog_entry.oracle_text.is_ascii());

        for kw in &rec.keywords {
            keywords.insert(*kw);
        }
        for tag in &rec.effect_tags {
            tags.insert(*tag);
        }
        if rec.kind == CardKind::Land
            && rec.catalog_entry.land_kind != ef_mtg_deckbuilder::LandKind::BasicLand
        {
            utility_lands += 1;
        }
    }

    assert!(
        utility_lands >= 40,
        "expected >= 40 nonbasic/utility lands, got {utility_lands}"
    );

    for required_tag in [
        CardEffectTag::ManaRock,
        CardEffectTag::Ramp,
        CardEffectTag::Removal,
        CardEffectTag::Counterspell,
        CardEffectTag::BoardWipe,
        CardEffectTag::Draw,
        CardEffectTag::Protection,
        CardEffectTag::Fixing,
    ] {
        assert!(tags.contains(&required_tag), "missing tag {required_tag:?}");
    }

    for required_kw in [
        KeywordAbility::Flying,
        KeywordAbility::FirstStrike,
        KeywordAbility::Trample,
        KeywordAbility::Deathtouch,
        KeywordAbility::Lifelink,
        KeywordAbility::Vigilance,
        KeywordAbility::Menace,
        KeywordAbility::Haste,
        KeywordAbility::Reach,
    ] {
        assert!(
            keywords.contains(&required_kw),
            "missing keyword {required_kw:?}"
        );
    }

    // Verify Double Strike, Hexproof, and Ward are represented in oracle text as well.
    let all_oracle: String = staples
        .iter()
        .map(|r| r.catalog_entry.oracle_text.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all_oracle.contains("double strike"));
    assert!(all_oracle.contains("hexproof"));
    assert!(all_oracle.contains("ward {"));
}

#[test]
fn all_six_archetype_precons_compile_strictly_to_legal_100_card_decks() {
    let resolver = CardCatalogResolver::default_offline();
    let precons = commander_archetype_precons();
    assert_eq!(precons.len(), 6);

    let mut digests = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut color_identities = BTreeSet::new();

    for precon in &precons {
        assert!(ids.insert(precon.archetype_id));
        assert!(color_identities.insert(precon.color_identity));

        let compiled =
            compile_commander_deck(&precon.input, &resolver, &CompilerOptions::default())
                .unwrap_or_else(|err| {
                    panic!("precon `{}` failed to compile: {err}", precon.archetype_id)
                });
        let recomputed =
            compile_commander_deck(&precon.input, &resolver, &CompilerOptions::default())
                .expect("deterministic recompile");

        assert_eq!(compiled.digest, recomputed.digest);
        assert!(digests.insert(compiled.digest));
        assert_eq!(
            compiled.total_cards(),
            100,
            "precon `{}` must have 100 cards",
            precon.archetype_id
        );
        assert_eq!(compiled.commanders.len(), 1);
        assert!(compiled.legality.is_legal);
        assert!(compiled.analytics.land_count >= 30);
        assert!(compiled.analytics.nonland_count >= 50);
    }
}

#[test]
fn distinct_four_precon_pods_load_and_advance_turns_deterministically() {
    let resolver = CardCatalogResolver::default_offline();
    let precons = commander_archetype_precons();
    let compiled: Vec<_> = precons
        .iter()
        .map(|p| {
            compile_commander_deck(&p.input, &resolver, &CompilerOptions::default())
                .expect("precon compiles")
        })
        .collect();

    // Run 3 distinct 4-deck pod rotations covering every precon across multiple seats.
    let rotations: [[usize; 4]; 3] = [[0, 1, 2, 3], [2, 3, 4, 5], [5, 4, 1, 0]];
    for (pod_idx, rot) in rotations.iter().enumerate() {
        let seed = 0x1470_0000_u64 + pod_idx as u64;
        let seat_cfgs = vec![
            SeatConfig {
                seat: PlayerId(1),
                display_name: precons[rot[0]].display_name.to_owned(),
                role: SeatRole::Human,
                deck: DeckId::AstralExpress,
            },
            SeatConfig {
                seat: PlayerId(2),
                display_name: precons[rot[1]].display_name.to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::BelobogCitadel,
            },
            SeatConfig {
                seat: PlayerId(3),
                display_name: precons[rot[2]].display_name.to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::AstralExpress,
            },
            SeatConfig {
                seat: PlayerId(4),
                display_name: precons[rot[3]].display_name.to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::BelobogCitadel,
            },
        ];

        let cfg = SessionConfig::new(seed, seat_cfgs);
        let mut session = CommanderLiveSession::new(cfg).expect("create 4p session");

        for (slot, &precon_idx) in rot.iter().enumerate() {
            let payload = compiled[precon_idx].to_deck_payload();
            let seat = PlayerId(u32::try_from(slot + 1).expect("seat 1..=4"));
            let cmd_ids = load_payload_into_session(
                &payload,
                &mut session,
                seat,
                seed + u64::from(seat.0) * 100,
            )
            .expect("load compiled precon into seat");
            assert_eq!(cmd_ids.len(), 1);
        }

        for seat in 1..=4_u32 {
            session
                .submit_command(
                    PlayerId(seat),
                    ClientCommand::KeepHand {
                        bottom_card_ids: Vec::new(),
                    },
                )
                .expect("keep opening hand");
        }
        assert_eq!(session.session_phase(), SessionPhase::ActiveGame);

        let start_turn = session.turn_number();
        for _ in 0..160 {
            if session.turn_number() >= start_turn + 2 {
                break;
            }
            if let Some(holder) = session.priority_player() {
                session
                    .submit_command(holder, ClientCommand::PassPriority)
                    .expect("pass priority succeeds");
            } else {
                break;
            }
        }
        assert!(
            session.turn_number() > start_turn,
            "pod {pod_idx} should advance cleanly past turn {start_turn}"
        );
    }
}
