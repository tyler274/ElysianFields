#![forbid(unsafe_code)]

//! Regression tests for G140.513 `ef-roguelike-pvpve` audit hardening:
//! duplicate extraction blocking, syndicate ID collision avoidance at `u8::MAX`,
//! invalid `curio_id` rejection, and bounded JSON snapshot/profile decoding.

use ef_mtg_rules::PlayerId;
use ef_roguelike_pvpve::{
    Allegiance, BetrayalLobbyRule, BetrayalMode, ExtractionProfileError, ExtractionVaultProfileV1,
    MAX_EXTRACTION_PROFILE_JSON_BYTES, MAX_PVPVE_SNAPSHOT_BYTES, PvPvEError, PvPvERaidState,
    RaccoonAction,
};

fn enabled_raid(target_stash: u32) -> PvPvERaidState {
    PvPvERaidState::new(
        BetrayalLobbyRule::PvPvEBetrayalEnabled {
            extraction_stash_target: target_stash,
            max_syndicate_size: 2,
        },
        [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)],
        200,
        40,
    )
}

#[test]
fn syndicate_id_allocation_skips_in_use_id_at_u8_max() {
    let mut raid = enabled_raid(100);
    // Pre-seed seat 1 inside syndicate 255 and set next_syndicate_id = 255.
    let _ = raid.seats.insert(
        PlayerId(1),
        Allegiance::RaccoonSyndicate {
            syndicate_id: u8::MAX,
            personal_hp: 40,
            bounty_gold: 25,
            stash_value: 0,
        },
    );
    raid.next_syndicate_id = u8::MAX;

    assert!(
        raid.apply_action(
            PlayerId(2),
            RaccoonAction::TriggerOvertBetrayal {
                mode: BetrayalMode::FormTrashSyndicate,
            },
        )
        .is_ok()
    );
    assert!(
        raid.apply_action(
            PlayerId(3),
            RaccoonAction::AcceptSyndicate {
                inviter: PlayerId(2),
            },
        )
        .is_ok()
    );

    let seat2_id = match raid.seats.get(&PlayerId(2)) {
        Some(Allegiance::RaccoonSyndicate { syndicate_id, .. }) => *syndicate_id,
        other => panic!("expected seat 2 in syndicate, got {other:?}"),
    };
    assert_ne!(
        seat2_id,
        u8::MAX,
        "new syndicate must not collide with existing syndicate 255"
    );
    assert!(raid.can_target_pvp(PlayerId(1), PlayerId(2)));
}

#[test]
fn second_extraction_cannot_overwrite_winning_seat() {
    let mut raid = enabled_raid(10);
    for seat in [PlayerId(1), PlayerId(2)] {
        assert!(
            raid.apply_action(seat, RaccoonAction::EnterCovertRaccoon)
                .is_ok()
        );
        assert!(
            raid.apply_action(seat, RaccoonAction::SkimSharedLoot { amount: 15 })
                .is_ok()
        );
        assert!(
            raid.apply_action(
                seat,
                RaccoonAction::TriggerOvertBetrayal {
                    mode: BetrayalMode::SoloHeist,
                },
            )
            .is_ok()
        );
    }

    assert!(
        raid.apply_action(PlayerId(1), RaccoonAction::AttemptDumpsterExtraction)
            .is_ok()
    );
    assert_eq!(raid.extraction_winners, Some(vec![PlayerId(1)]));

    let second = raid.apply_action(PlayerId(2), RaccoonAction::AttemptDumpsterExtraction);
    assert_eq!(
        second,
        Err(PvPvEError::InvalidTransition {
            player: PlayerId(2),
            action: "attempt_dumpster_extraction",
        })
    );
    assert_eq!(raid.extraction_winners, Some(vec![PlayerId(1)]));
}

#[test]
fn slip_curio_and_json_loaders_reject_malformed_and_oversized_inputs() {
    let mut raid = enabled_raid(100);
    assert!(
        raid.apply_action(PlayerId(1), RaccoonAction::EnterCovertRaccoon)
            .is_ok()
    );

    for bad_curio in ["", "   ", "curio\nline", "c".repeat(129).as_str()] {
        let err = raid.apply_action(
            PlayerId(1),
            RaccoonAction::SlipNegativeCurio {
                victim: PlayerId(2),
                curio_id: bad_curio.to_owned(),
            },
        );
        assert_eq!(
            err,
            Err(PvPvEError::InvalidTransition {
                player: PlayerId(1),
                action: "slip_negative_curio",
            })
        );
    }
    assert!(raid.planted_curios.is_empty());

    let oversized_raid = " ".repeat(MAX_PVPVE_SNAPSHOT_BYTES + 1);
    assert!(PvPvERaidState::from_snapshot_json(&oversized_raid).is_err());

    let oversized_profile = " ".repeat(MAX_EXTRACTION_PROFILE_JSON_BYTES + 1);
    assert!(matches!(
        ExtractionVaultProfileV1::from_json(&oversized_profile),
        Err(ExtractionProfileError::Json(_))
    ));
}
