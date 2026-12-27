#![forbid(unsafe_code)]

use ef_pvpve_raccoon_mode::{
    AHA_COMMERCIAL_NARRATOR_UUID, BetrayalGuard, BossState, BountyPool, EscalationStage,
    RaccoonRaidSession, SeatId, SeatSetup, TrashPandaAgenda, build_narrator_callout,
};

fn two_player_session(initial_vault: u64, boss_hp: u32) -> RaccoonRaidSession {
    let setups = vec![
        SeatSetup {
            seat: SeatId(0),
            name: "Alpha".to_owned(),
            max_hp: 40,
            starting_fragments: 0,
            agenda: TrashPandaAgenda::SurviveAsLoyalTrailblazer,
        },
        SeatSetup {
            seat: SeatId(1),
            name: "Beta".to_owned(),
            max_hp: 40,
            starting_fragments: 0,
            agenda: TrashPandaAgenda::DealKillingBlowToBoss,
        },
    ];
    RaccoonRaidSession::new(
        "audit-session",
        setups,
        "Vault Warden",
        boss_hp,
        initial_vault,
        BetrayalGuard::default(),
    )
    .expect("valid session")
}

#[test]
fn boss_hp_percent_does_not_saturate_on_large_hp() {
    let full = BossState {
        name: "Colossus".to_owned(),
        hp: u32::MAX,
        max_hp: u32::MAX,
        shield: 0,
        max_shield: 0,
        killed_by: None,
    };
    assert_eq!(full.hp_percent(), 100);

    let half = BossState {
        hp: u32::MAX / 2,
        ..full.clone()
    };
    assert!((49..=50).contains(&half.hp_percent()));

    let over = BossState {
        hp: u32::MAX,
        max_hp: 10,
        ..full
    };
    assert_eq!(over.hp_percent(), 100);
}

#[test]
fn heist_cut_and_bounty_sum_do_not_overflow_on_large_vaults() {
    let mut session = two_player_session(u64::MAX, 100);
    session.advance_turn().expect("advance to turn 2");
    let _ = session.trigger_betrayal(SeatId(0)).expect("trigger");
    let res = session.finalize_betrayal_window().expect("finalize");
    // 50% of u64::MAX must be ~u64::MAX / 2, not ~u64::MAX / 100.
    assert_eq!(res.heist_fragments, u64::MAX / 2);
    assert!(session.verify_loot_conservation().conserved);

    // Multiple max bounties saturate instead of panicking or wrapping.
    session.bounty_escrow.insert(
        SeatId(0),
        BountyPool {
            fragments: u64::MAX,
            curios: Vec::new(),
        },
    );
    session.bounty_escrow.insert(
        SeatId(1),
        BountyPool {
            fragments: 10,
            curios: Vec::new(),
        },
    );
    assert_eq!(session.total_bounty_fragments(), u64::MAX);
}

#[test]
fn narrator_callout_strips_control_chars_and_preserves_commercial_uuid() {
    let callout = build_narrator_callout(EscalationStage::CoopRaid, "  \x1b[31m\r\n\t  ", 0);
    assert!(callout.commercial_safe);
    assert_eq!(callout.narrator_uuid, AHA_COMMERCIAL_NARRATOR_UUID);
    assert!(callout.line.is_ascii());
    assert!(!callout.line.chars().any(char::is_control));

    let blank = build_narrator_callout(EscalationStage::CoopRaid, "   \r\n\t", 0);
    assert!(blank.line.contains("Trailblazer"));
}
