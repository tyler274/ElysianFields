#![forbid(unsafe_code)]

use ef_commander_live_session::CommanderLiveSession;
use ef_mtg_rules::state::{FormatRules, GameState, LkiRegistry, RollbackJournal};
use ef_mtg_rules::triggers::{
    InterveningIfCondition, InterveningIfResolution, TurnWatchers,
    resolve_triggered_with_intervening_if,
};
use ef_mtg_rules::{ObjectId, PlayerId, ZoneKind};

#[test]
fn live_session_digest_matches_deterministic_watchers_lki_and_rollback() {
    let s1 = CommanderLiveSession::new_mid_combat_stack_showcase(42).expect("showcase 1");
    let s2 = CommanderLiveSession::new_mid_combat_stack_showcase(42).expect("showcase 2");
    assert_eq!(s1.replay_digest(), s2.replay_digest());

    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let mut state =
        GameState::new_game(FormatRules::Commander, vec![p0, p1, p2, p3]).expect("4p game");

    let mut watchers = TurnWatchers::new();
    watchers.record_spell_cast(p0, false);
    watchers.record_player_attacked(p0);
    let cond = InterveningIfCondition::All(vec![
        InterveningIfCondition::Raid { player: p0 },
        InterveningIfCondition::MinSpellsCastThisTurn(1),
    ]);
    assert_eq!(
        resolve_triggered_with_intervening_if(&cond, &state, &watchers),
        InterveningIfResolution::Resolve
    );

    let mut journal = RollbackJournal::new();
    let _ = journal.begin(&state, s1.replay_digest(), 900);
    let before = state.to_snapshot_json().expect("before json");
    if let Some(player) = state.players.get_mut(&p1) {
        player.life = 1;
    }
    let (rng, next_id) = journal.rollback_last(&mut state).expect("rollback ok");
    assert_eq!(rng, s1.replay_digest());
    assert_eq!(next_id, 900);
    assert_eq!(state.to_snapshot_json().expect("after json"), before);

    let lki = LkiRegistry::new();
    assert!(lki.lookup(ObjectId(999)).is_none());
    assert!(lki.get_or_live(&state, ObjectId(999)).is_none());
    let _ = ZoneKind::Command;
}
