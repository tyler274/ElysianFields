#![forbid(unsafe_code)]
//! E2E regression tests for Commander combat-phase softlock fixes across
//! `ef-commander-live-session`, `ef-arena-bevy-gui::adapter`, and `ef-arena-gui-state`.

use std::collections::BTreeSet;

use ef_arena_bevy_gui::project_snapshot_to_gui_view;
use ef_arena_gui_state::{
    ArenaGuiState, ArenaScreen, ArenaUiInput, CombatStepMode, PrimaryActionKind,
};
use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig, SessionPhase,
};
use ef_mtg_rules::{
    AttackerDeclaration, CardDefId, CardKind, ColorIdentity, CombatStep, CommanderStatus, ManaCost,
    ObjectId, ObjectMetadata, Phase, PlayerId, SpellTiming, SummoningSickness, TargetRequirement,
    ZoneKind,
};

fn one_human_three_bots() -> Vec<SeatConfig> {
    vec![
        SeatConfig {
            seat: PlayerId(1),
            display_name: "Stelle".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "March Bot".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::BelobogCitadel,
        },
        SeatConfig {
            seat: PlayerId(3),
            display_name: "Dan Heng Bot".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::XianzhouLuofu,
        },
        SeatConfig {
            seat: PlayerId(4),
            display_name: "Welt Bot".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::PenaconyReverie,
        },
    ]
}

fn new_active_pod(seed: u64) -> CommanderLiveSession {
    let cfg = SessionConfig::new(seed, one_human_three_bots());
    let mut session = CommanderLiveSession::new(cfg).expect("create session");
    for seat in session.seat_ids() {
        session
            .submit_command(
                seat,
                ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            )
            .expect("keep hand");
    }
    assert_eq!(session.session_phase(), SessionPhase::ActiveGame);
    assert_eq!(session.phase(), Phase::PrecombatMain);
    session
}

fn add_ready_creature(
    session: &mut CommanderLiveSession,
    id: u64,
    owner: PlayerId,
    name: &str,
    pt: (i32, i32),
) -> ObjectId {
    let oid = ObjectId(id);
    let meta = ObjectMetadata {
        object_id: oid,
        card_def_id: CardDefId::new(format!("combat_fix_crea_{id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Creature,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: Some(pt),
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Creature".to_owned()],
        color_identity: ColorIdentity::EMPTY,
    };
    session
        .engine_mut()
        .register_card_in_zone(meta, ZoneKind::Battlefield, None);
    oid
}

fn gui_state_for_viewer(session: &CommanderLiveSession, viewer: PlayerId) -> ArenaGuiState {
    let snap = session.snapshot_for(viewer).expect("snapshot");
    let viewer_seat = (viewer.0 - 1) as u8;
    let view = project_snapshot_to_gui_view(&snap, viewer_seat);
    let mut gui = ArenaGuiState::new();
    gui.screen = ArenaScreen::LiveTabletop;
    let _ = gui.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(view)));
    gui
}

fn pass_until_phase(session: &mut CommanderLiveSession, target: Phase, max_steps: usize) {
    for _ in 0..max_steps {
        if session.phase() == target {
            return;
        }
        let _ = session
            .run_bots_until_human_or_end(32)
            .expect("bots advance");
        if session.phase() == target {
            return;
        }
        if let Some(holder) = session.priority_player()
            && session
                .seat_config(holder)
                .is_some_and(|c| c.role == SeatRole::Human)
        {
            session
                .submit_command(holder, ClientCommand::PassPriority)
                .expect("human pass priority");
        }
    }
    panic!(
        "did not reach target phase {target:?}, stuck at {:?}",
        session.phase()
    );
}

#[test]
fn skip_attackers_flips_combat_mode_to_none_and_reaches_postcombat_main() {
    let mut session = new_active_pod(0xC0BA_7001);
    let human = PlayerId(1);
    let _ = add_ready_creature(&mut session, 901_001, human, "Trailblazer Guard", (3, 3));

    pass_until_phase(
        &mut session,
        Phase::Combat(CombatStep::DeclareAttackers),
        40,
    );
    assert_eq!(session.active_player(), human);

    let before_gui = gui_state_for_viewer(&session, human);
    let before_table = before_gui.table.as_ref().expect("table");
    assert_eq!(before_table.combat_mode, CombatStepMode::DeclareAttackers);
    let before_btn = before_gui.active_primary_action();
    assert_eq!(before_btn.kind, PrimaryActionKind::ConfirmAttackers);
    assert_eq!(before_btn.label, "Skip Attackers");
    assert!(before_btn.enabled);

    session
        .submit_command(
            human,
            ClientCommand::DeclareAttackers {
                declarations: Vec::new(),
            },
        )
        .expect("skip attackers succeeds");

    // Viewer-aware adapter must clear DeclareAttackers once attackers are declared/skipped
    // so Space advances via PassPriority instead of resending DeclareAttackers.
    let after_gui = gui_state_for_viewer(&session, human);
    let after_table = after_gui.table.as_ref().expect("table");
    assert_eq!(after_table.combat_mode, CombatStepMode::None);
    let after_btn = after_gui.active_primary_action();
    assert_eq!(after_btn.kind, PrimaryActionKind::PassPriority);
    assert_eq!(after_btn.label, "Pass Priority");
    assert!(after_btn.enabled);

    pass_until_phase(&mut session, Phase::PostcombatMain, 40);
    assert_eq!(session.phase(), Phase::PostcombatMain);
}

#[test]
fn confirm_attackers_bots_block_and_combat_resolves_to_postcombat_main() {
    let mut session = new_active_pod(0xC0BA_7002);
    let human = PlayerId(1);
    let bot2 = PlayerId(2);
    let attacker = add_ready_creature(&mut session, 902_001, human, "Express Vanguard", (4, 4));
    let _blocker = add_ready_creature(&mut session, 902_002, bot2, "Belobog Sentinel", (2, 5));

    pass_until_phase(
        &mut session,
        Phase::Combat(CombatStep::DeclareAttackers),
        40,
    );

    session
        .submit_command(
            human,
            ClientCommand::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker,
                    defender: bot2,
                }],
            },
        )
        .expect("confirm attackers succeeds");

    // Confirm adapter clears DeclareAttackers immediately after confirming attack.
    let post_declare = gui_state_for_viewer(&session, human);
    assert_eq!(
        post_declare.table.as_ref().expect("table").combat_mode,
        CombatStepMode::None
    );
    assert_eq!(
        post_declare.active_primary_action().kind,
        PrimaryActionKind::PassPriority
    );

    // Drive through bot blocker declaration, combat damage, and into PostcombatMain.
    let mut saw_damage_or_postcombat = false;
    for _ in 0..40 {
        let _ = session
            .run_bots_until_human_or_end(32)
            .expect("bots block and pass");
        if matches!(
            session.phase(),
            Phase::Combat(CombatStep::CombatDamage) | Phase::PostcombatMain
        ) {
            saw_damage_or_postcombat = true;
        }
        if session.phase() == Phase::PostcombatMain {
            break;
        }
        if session.priority_player() == Some(human) {
            session
                .submit_command(human, ClientCommand::PassPriority)
                .expect("human passes priority");
        }
    }
    assert!(saw_damage_or_postcombat);
    assert_eq!(session.phase(), Phase::PostcombatMain);
}

#[test]
fn bot_attacking_human_pauses_in_declare_blockers_and_allows_human_no_blocks_while_bot_holds_priority()
 {
    let mut session = new_active_pod(0xC0BA_7003);
    let human = PlayerId(1);
    let bot2 = PlayerId(2);

    // Advance Seat 1's turn until Bot Seat 2 becomes the active player.
    for _ in 0..120 {
        if session.active_player() == bot2 && session.phase() == Phase::PrecombatMain {
            break;
        }
        let _ = session
            .run_bots_until_human_or_end(32)
            .expect("advance to bot2 turn");
        if session.active_player() == bot2 && session.phase() == Phase::PrecombatMain {
            break;
        }
        if session.priority_player() == Some(human) {
            session
                .submit_command(human, ClientCommand::PassPriority)
                .expect("human passes priority");
        }
    }
    assert_eq!(session.active_player(), bot2);

    // Give Bot Seat 2 a ready attacker and Human Seat 1 a creature that can block.
    let bot_attacker = add_ready_creature(&mut session, 903_001, bot2, "Wildfire Striker", (3, 3));
    let _human_blocker =
        add_ready_creature(&mut session, 903_002, human, "Astral Defender", (2, 4));

    // Advance to Bot Seat 2's DeclareAttackers step, then attack Human Seat 1.
    for _ in 0..60 {
        if session.phase() == Phase::Combat(CombatStep::DeclareAttackers) {
            break;
        }
        if session.priority_player() == Some(human) {
            session
                .submit_command(human, ClientCommand::PassPriority)
                .expect("human passes priority");
        } else {
            let _ = session
                .step_bot_if_priority()
                .expect("bot advances toward DeclareAttackers");
        }
    }
    assert_eq!(session.phase(), Phase::Combat(CombatStep::DeclareAttackers));

    session
        .submit_command(
            bot2,
            ClientCommand::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: bot_attacker,
                    defender: human,
                }],
            },
        )
        .expect("bot declares attacker at human");

    // Advance into DeclareBlockers where Bot Seat 2 holds priority and Human Seat 1 must block.
    for _ in 0..20 {
        if session.phase() == Phase::Combat(CombatStep::DeclareBlockers) {
            break;
        }
        if session.priority_player() == Some(human) {
            session
                .submit_command(human, ClientCommand::PassPriority)
                .expect("human passes priority");
        } else {
            let _ = session.step_bot_if_priority().expect("step bot");
        }
    }
    assert_eq!(session.phase(), Phase::Combat(CombatStep::DeclareBlockers));
    assert!(session.awaiting_blockers_from().contains(&human));

    // Regression check: bots MUST pause while awaiting human blockers instead of passing through.
    let bot_step = session
        .step_bot_if_priority()
        .expect("step_bot_if_priority while awaiting human blockers");
    assert!(
        bot_step.is_none(),
        "bot must pause in DeclareBlockers while waiting for human defender"
    );
    assert!(session.awaiting_blockers_from().contains(&human));

    // Regression check: adapter projects DeclareBlockers AND primary button is enabled
    // even while the attacking bot holds priority.
    let gui = gui_state_for_viewer(&session, human);
    let table = gui.table.as_ref().expect("table");
    assert_eq!(table.combat_mode, CombatStepMode::DeclareBlockers);
    let btn = gui.active_primary_action();
    assert_eq!(btn.kind, PrimaryActionKind::ConfirmBlockers);
    assert_eq!(btn.label, "No Blocks");
    assert!(btn.enabled);

    // Human declares No Blocks -> combat resolves cleanly to PostcombatMain.
    session
        .submit_command(
            human,
            ClientCommand::DeclareBlockers {
                declarations: Vec::new(),
            },
        )
        .expect("human submits No Blocks");

    let life_before_combat_ends = session.snapshot_for(human).expect("snap");
    assert!(
        !life_before_combat_ends
            .combat
            .awaiting_blockers_from
            .contains(&human)
    );

    pass_until_phase(&mut session, Phase::PostcombatMain, 60);
    assert_eq!(session.phase(), Phase::PostcombatMain);
}
