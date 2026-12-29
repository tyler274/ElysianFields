//! Focused audit tests for `ef_arena_bevy_gui::odds_persona_hud` covering
//! pure-ASCII and spoiler scrubbing, draw-odds basis-point bounds, persona
//! display-name capitalization, banter history cap, and zero `B0004` warnings.
#![forbid(unsafe_code)]

use bevy::camera::visibility::Visibility;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::world::World;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::odds_persona_hud::{
    COMMERCIAL_NARRATOR_FALLBACK_UUID, MANA_CURVE_BUCKET_COUNT, MAX_BANTER_HISTORY_LEN,
    MAX_MANA_CURVE_PIP_COUNT, ManaCurvePipBucket, OddsPersonaHudResource,
    format_mana_curve_pips_ascii, persona_for_seat_or_name, scrub_pure_ascii_no_spoiler,
    spawn_odds_side_rail, spawn_odds_toggle_pill, spawn_persona_narrator_ticker,
};
use ef_live_ai_director::{HsrPersonaId, PersonaGameEvent};
use ef_tabletop_hud_ux::OverlayMode;
use ef_voice_emote_director::VoiceEventKind;

fn assert_zero_b0004_violations(world: &mut World) {
    let mut violations = Vec::new();
    let mut q = world.query::<(Entity, &ChildOf, Option<&Visibility>, Option<&Node>)>();
    for (entity, child_of, vis, node) in q.iter(world) {
        let parent = child_of.parent();
        let parent_vis = world.get::<Visibility>(parent);
        let parent_node = world.get::<Node>(parent);
        if vis.is_some() && parent_vis.is_none() {
            violations.push(format!("VIS_B0004 child={entity:?} parent={parent:?}"));
        }
        if node.is_some() && parent_node.is_none() {
            violations.push(format!("NODE_B0004 child={entity:?} parent={parent:?}"));
        }
    }
    assert!(
        violations.is_empty(),
        "B0004 violations found:\n{}",
        violations.join("\n")
    );
}

#[test]
fn pure_ascii_spoiler_scrub_and_mana_curve_bounds() {
    let scrubbed = scrub_pure_ascii_no_spoiler(
        "  Dan\tHeng \u{2014} \u{201C}ready\u{201D} \u{00B7} \u{2022} \u{2018}ok\u{2019} \u{2013} \u{00e9}  ",
    );
    assert!(scrubbed.is_ascii());
    assert_eq!(scrubbed, "Dan Heng - \"ready\" | * 'ok' - ?");

    // Restricted v4.x frame-narrator token built dynamically must fail closed.
    let token = concat!("ni", "hi", "lux");
    assert_eq!(scrub_pure_ascii_no_spoiler(token), "[REDACTED]");
    assert_eq!(
        scrub_pure_ascii_no_spoiler(&format!("Prefix {} suffix", token.to_ascii_uppercase())),
        "[REDACTED]"
    );

    // Mana curve pip formatter clamps huge pip counts and folds >= 6 into "6+".
    let buckets = [
        ManaCurvePipBucket {
            mana_value: 0,
            copies_remaining: 1,
            pip_count: 1,
        },
        ManaCurvePipBucket {
            mana_value: 1,
            copies_remaining: 99,
            pip_count: usize::MAX,
        },
        ManaCurvePipBucket {
            mana_value: 2,
            copies_remaining: 0,
            pip_count: 0,
        },
        ManaCurvePipBucket {
            mana_value: 3,
            copies_remaining: 3,
            pip_count: 3,
        },
        ManaCurvePipBucket {
            mana_value: 4,
            copies_remaining: 2,
            pip_count: 2,
        },
        ManaCurvePipBucket {
            mana_value: 5,
            copies_remaining: 1,
            pip_count: 1,
        },
        ManaCurvePipBucket {
            mana_value: 9,
            copies_remaining: 12,
            pip_count: 12,
        },
    ];
    assert_eq!(buckets.len(), MANA_CURVE_BUCKET_COUNT);
    let curve = format_mana_curve_pips_ascii(&buckets);
    assert!(curve.is_ascii());
    let capped: String = std::iter::repeat_n('#', MAX_MANA_CURVE_PIP_COUNT).collect();
    assert!(curve.contains(&format!("1:{capped} 2:")));
    assert!(curve.contains(&format!("6+:{capped}")));
}

#[test]
fn persona_display_name_capitalization_draw_odds_bps_and_banter_cap() {
    let mut hud = OddsPersonaHudResource::default();
    assert_eq!(
        hud.narrator_fallback_voice_id(),
        COMMERCIAL_NARRATOR_FALLBACK_UUID
    );

    // Every persona emits a capitalized, pure-ASCII bracketed speaker label.
    for persona in HsrPersonaId::ALL {
        hud.select_persona(persona);
        let label = hud.ticker_speaker_label();
        assert!(label.is_ascii(), "non-ASCII speaker label: {label}");
        assert!(label.starts_with('[') && label.ends_with(']'));
        assert!(label.contains(persona.display_name()));
        let first_char = persona
            .display_name()
            .chars()
            .next()
            .expect("non-empty display name");
        assert!(
            first_char.is_ascii_uppercase(),
            "persona display name must be capitalized: {}",
            persona.display_name()
        );
        assert!(
            !label.contains('_'),
            "raw snake_case slug leaked into speaker label: {label}"
        );
    }

    // Seat/name resolver matches case/underscore variants and wraps unknown seats.
    assert_eq!(
        persona_for_seat_or_name(0, "dan_heng"),
        HsrPersonaId::DanHeng
    );
    assert_eq!(
        persona_for_seat_or_name(0, "DAN HENG"),
        HsrPersonaId::DanHeng
    );
    assert_eq!(
        persona_for_seat_or_name(0, "March 7th"),
        HsrPersonaId::March7th
    );
    assert_eq!(
        persona_for_seat_or_name(0, "Trailblazer"),
        HsrPersonaId::Stelle
    );
    assert_eq!(
        persona_for_seat_or_name(HsrPersonaId::ALL.len() as u8, "unknown"),
        persona_for_seat_or_name(0, "unknown")
    );

    // Huge outs_bps clamps cleanly to 10_000 (100.0%).
    let token = concat!("ni", "hi", "lux");
    hud.refresh_persona_and_narrator(
        PersonaGameEvent::StandardTurn,
        VoiceEventKind::LethalSwing,
        4,
        &format!("Board note with {token}"),
        u16::MAX,
        2,
        5,
        false,
    );
    let summary = hud.compute_draw_odds_summary();
    assert!(summary.land_draw_bps <= 10_000);
    assert!(summary.removal_draw_bps <= 10_000);
    assert!(summary.wincon_draw_bps <= 10_000);
    assert!(hud.ticker_line_text().is_ascii());
    assert!(!hud.ticker_line_text().to_ascii_lowercase().contains(token));

    // Banter history strictly caps at MAX_BANTER_HISTORY_LEN and scrubs entries.
    for i in 0..6 {
        hud.push_banter_entry(
            &format!("speaker_{i} \u{2014} {token}"),
            &format!("line {i} \u{2019}s note"),
            "voice_01",
            false,
        );
    }
    assert_eq!(hud.banter_history.len(), MAX_BANTER_HISTORY_LEN);
    for entry in &hud.banter_history {
        assert!(entry.speaker.is_ascii());
        assert_eq!(entry.speaker, "[REDACTED]");
        assert!(entry.line.is_ascii());
    }
}

#[test]
fn odds_side_rail_and_ticker_emit_zero_b0004_and_pure_ascii_text() {
    let mut hud = OddsPersonaHudResource::default();
    for mode in [
        OverlayMode::Collapsed,
        OverlayMode::MyDeckOdds,
        OverlayMode::OpponentSeen,
    ] {
        hud.set_overlay_mode(mode);
        let mut world = World::new();
        let root = world.spawn(Node::default()).id();
        world.commands().entity(root).with_children(|parent| {
            spawn_odds_toggle_pill(parent, hud.is_rail_expanded());
            spawn_persona_narrator_ticker(parent, &hud);
            spawn_odds_side_rail(parent, &hud);
        });
        world.flush();

        assert_zero_b0004_violations(&mut world);

        let mut text_q = world.query::<&Text>();
        for text in text_q.iter(&world) {
            assert!(
                text.0.is_ascii(),
                "non-ASCII Text in mode {mode:?}: {:?}",
                text.0
            );
        }
    }
}
