#![forbid(unsafe_code)]

use ef_lapidary_extraction::PlayerVault;
use ef_mtg_rules::PlayerId;
use ef_roguelike_pvpve::{
    BetrayalLobbyRule, BetrayalWindowError, ExtractionVaultProfileV1, PvPvEError, PvPvERaidState,
    RaccoonAction, RaidSeatOutcome, RaidSeatVaultState, settle_four_seat_raid,
    split_loot_exact_conserved,
};

#[test]
fn extraction_profile_and_slip_curio_reject_bidi_and_format_chars() {
    let vault =
        PlayerVault::new_with_starter_deck("p1", 1, "Starter", vec![(1, "Plains".to_owned())]);
    assert!(ExtractionVaultProfileV1::new("alice\u{202E}bob", 1, vault.clone()).is_err());
    assert!(ExtractionVaultProfileV1::new("alice\u{00AD}bob", 1, vault).is_err());

    let rule = BetrayalLobbyRule::PvPvEBetrayalEnabled {
        extraction_stash_target: 100,
        max_syndicate_size: 2,
    };
    let mut state = PvPvERaidState::new(rule, [PlayerId(1), PlayerId(2)], 200, 40);
    let _ = state
        .apply_action(PlayerId(1), RaccoonAction::EnterCovertRaccoon)
        .expect("enter covert");
    for bad_curio in ["curio\u{202E}id", "curio\u{200B}id", "curio\u{00AD}id"] {
        assert!(matches!(
            state.apply_action(
                PlayerId(1),
                RaccoonAction::SlipNegativeCurio {
                    victim: PlayerId(2),
                    curio_id: bad_curio.to_owned(),
                }
            ),
            Err(PvPvEError::InvalidTransition { .. })
        ));
    }
}

#[test]
fn raid_settlement_preserves_starters_and_loot_split_conserves_exact_sum() {
    let seats = [
        RaidSeatVaultState::new(0, 2).with_learned_design(3),
        RaidSeatVaultState::new(1, 3).with_learned_design(5),
        RaidSeatVaultState::new(2, 1),
        RaidSeatVaultState::new(3, 4),
    ];
    let outcomes = [
        RaidSeatOutcome::Extracted,
        RaidSeatOutcome::Betrayed,
        RaidSeatOutcome::Eliminated,
        RaidSeatOutcome::Extracted,
    ];
    let report = settle_four_seat_raid(seats, outcomes).expect("settlement ok");
    assert_eq!(report.starters_lost, 0);
    assert_eq!(report.learned_designs_lost, 0);

    assert_eq!(
        split_loot_exact_conserved(100, [0, 0, 0, 0]),
        Err(BetrayalWindowError::ZeroTotalWeights)
    );
    let shares = split_loot_exact_conserved(101, [1, 2, 3, 4]).expect("exact split");
    let sum: u64 = shares.iter().sum();
    assert_eq!(sum, 101);
}
