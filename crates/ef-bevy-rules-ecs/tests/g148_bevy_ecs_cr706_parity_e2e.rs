#![forbid(unsafe_code)]
//! Live Bevy `World` parity E2E tests for CR 706 die rolls, choice-amount queues,
//! mana auto-payment policy, CR 730 day/night, attacking objects, win flags,
//! emblems, and Undercity dungeon rooms.

use bevy::prelude::World;
use ef_bevy_rules_ecs::{
    AttackingObjectsResource, ChoiceAmountQueueResource, DayNightStateResource,
    DieRollQueueResource, ManaAutoPaymentPolicyResource, WonPlayersResource, diff_cr706_ecs_parity,
    sync_cr706_state_from_game,
};
use ef_mtg_rules::commander::RulesUndercityRoom;
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::mana::ManaAutoPaymentPolicy;
use ef_mtg_rules::planeswalker::EmblemDescriptor;
use ef_mtg_rules::random_and_choices::DayNightState;
use ef_mtg_rules::state::{FormatRules, GameState};

#[test]
fn bevy_ecs_world_syncs_and_diffs_cr706_and_state_queries_in_parity() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);
    let atk = ObjectId(42);
    let idle = ObjectId(43);

    let mut game = GameState::new_game(FormatRules::Commander, vec![p1, p2, p3, p4])
        .expect("4p Commander game initializes");
    assert!(game.die_rolls.set_die_roll_result(18));
    assert!(game.choice_amounts.set_choice_amount(5));
    game.disable_mana_auto_payment();
    game.set_day_night_state(DayNightState::Night);
    game.mark_attacking(atk);
    game.record_player_win(p2);
    let _ = game.emblems.push(EmblemDescriptor::new_command_zone(
        ObjectId(701),
        p1,
        "Test Emblem",
        "Creatures get +1/+1",
    ));
    let _ = game.initiative.take_initiative(p3);

    let mut world = World::new();
    sync_cr706_state_from_game(&mut world, &game);

    assert_eq!(world.resource::<DieRollQueueResource>().0.queued_len(), 1);
    assert_eq!(
        world.resource::<ChoiceAmountQueueResource>().0.peek(),
        Some(5)
    );
    assert_eq!(
        world.resource::<ManaAutoPaymentPolicyResource>().0,
        ManaAutoPaymentPolicy::Manual
    );
    assert_eq!(
        world.resource::<DayNightStateResource>().0,
        DayNightState::Night
    );
    assert!(
        world
            .resource::<AttackingObjectsResource>()
            .0
            .contains(&atk)
    );
    assert!(
        !world
            .resource::<AttackingObjectsResource>()
            .0
            .contains(&idle)
    );
    assert!(world.resource::<WonPlayersResource>().0.contains(&p2));
    assert_eq!(game.emblem_count(p1), 1);
    assert_eq!(
        game.current_dungeon_room(p3),
        Some(RulesUndercityRoom::SecretEntrance)
    );

    let players = [p1, p2, p3, p4];
    let objects = [atk, idle];
    assert!(diff_cr706_ecs_parity(&world, &game, &players, &objects).is_empty());

    // Mutating the rules game without re-syncing must report exact diffs.
    game.enable_mana_auto_payment();
    let _ = game.die_rolls.roll_d20();
    let _ = game.choice_amounts.take_choice_amount();
    game.clear_attacking();
    game.set_day_night_state(DayNightState::Day);
    let diffs = diff_cr706_ecs_parity(&world, &game, &players, &objects);
    assert!(diffs.iter().any(|d| d.contains("die_rolls")));
    assert!(diffs.iter().any(|d| d.contains("choice_amounts")));
    assert!(diffs.iter().any(|d| d.contains("mana_auto_payment")));
    assert!(diffs.iter().any(|d| d.contains("day_night")));
    assert!(diffs.iter().any(|d| d.contains("is_attacking")));

    // Re-sync restores exact single-source-of-truth parity.
    sync_cr706_state_from_game(&mut world, &game);
    assert!(diff_cr706_ecs_parity(&world, &game, &players, &objects).is_empty());
}
