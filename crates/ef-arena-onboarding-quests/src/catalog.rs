use crate::types::{
    CoachHint, ColorChallenge, GameModeId, HsrMentor, LessonNode, ManaColor, MechanicTag,
    MistakeRecovery, OnboardingCatalog, OnboardingReward, UnlockGate, VoiceLineRef,
};

struct LessonSpec {
    suffix: &'static str,
    title: &'static str,
    objective: &'static str,
    mechanics: &'static [MechanicTag],
    hint_one: (&'static str, &'static str, &'static str),
    hint_two: (&'static str, &'static str, &'static str),
    recovery_code: &'static str,
    recovery_diag: &'static str,
    recovery_step: &'static str,
    estimated_seconds: u32,
    xp: u32,
    commons: u32,
    uncommons: u32,
    is_finale: bool,
}

fn build_lesson_node(
    challenge_id: &str,
    color: ManaColor,
    mentor_id: &str,
    mentor_name: &str,
    index: u8,
    spec: &LessonSpec,
) -> (LessonNode, OnboardingReward) {
    let lesson_id = format!("{challenge_id}.{}", spec.suffix);
    let reward_id = format!("rwd.{lesson_id}");
    let clip_id = format!("vo.{lesson_id}.intro");
    let narrator_cue = VoiceLineRef::with_narrator_fallback(clip_id, mentor_id, mentor_name, true);
    let coach_hints = vec![
        CoachHint {
            tier: 1,
            headline: spec.hint_one.0.to_owned(),
            instruction: spec.hint_one.1.to_owned(),
            focus_zone: spec.hint_one.2.to_owned(),
        },
        CoachHint {
            tier: 2,
            headline: spec.hint_two.0.to_owned(),
            instruction: spec.hint_two.1.to_owned(),
            focus_zone: spec.hint_two.2.to_owned(),
        },
    ];
    let mistake_recovery = MistakeRecovery {
        trigger_code: spec.recovery_code.to_owned(),
        diagnosis: spec.recovery_diag.to_owned(),
        recovery_step: spec.recovery_step.to_owned(),
        allow_undo: true,
    };
    let node = LessonNode {
        lesson_id: lesson_id.clone(),
        challenge_id: challenge_id.to_owned(),
        color,
        index_in_challenge: index,
        is_finale: spec.is_finale,
        title: spec.title.to_owned(),
        objective: spec.objective.to_owned(),
        mechanic_tags: spec.mechanics.to_vec(),
        coach_hints,
        mistake_recovery,
        estimated_seconds: spec.estimated_seconds,
        narrator_cue,
        reward_id: reward_id.clone(),
    };
    let reward = OnboardingReward {
        reward_id,
        starter_deck_id: None,
        wildcard_common: spec.commons,
        wildcard_uncommon: spec.uncommons,
        wildcard_rare: u32::from(spec.is_finale),
        wildcard_mythic: 0,
        mastery_xp: spec.xp,
        cosmetic_ids: if spec.is_finale {
            vec![format!("cosmetic.sleeve.{}", color.code().to_lowercase())]
        } else {
            Vec::new()
        },
    };
    (node, reward)
}

fn push_challenge(
    challenges: &mut Vec<ColorChallenge>,
    rewards: &mut Vec<OnboardingReward>,
    mentor: HsrMentor,
    title: &str,
    starter_deck_id: &str,
    specs: &[LessonSpec; 5],
    challenge_reward: OnboardingReward,
) {
    let challenge_id = format!("ch.{}", mentor.color.code().to_lowercase());
    let mut lessons = Vec::with_capacity(5);
    for (idx, spec) in specs.iter().enumerate() {
        let index = u8::try_from(idx + 1).unwrap_or(5);
        let (node, lesson_reward) = build_lesson_node(
            &challenge_id,
            mentor.color,
            &mentor.mentor_id,
            &mentor.name,
            index,
            spec,
        );
        lessons.push(node);
        rewards.push(lesson_reward);
    }
    let challenge_reward_id = challenge_reward.reward_id.clone();
    rewards.push(challenge_reward);
    challenges.push(ColorChallenge {
        challenge_id,
        color: mentor.color,
        title: title.to_owned(),
        mentor,
        starter_deck_id: starter_deck_id.to_owned(),
        lessons,
        challenge_reward_id,
    });
}

fn white_specs() -> [LessonSpec; 5] {
    [
        LessonSpec {
            suffix: "l1_vigilance",
            title: "Hold the Wall with Vigilance",
            objective: "Attack with a Vigilance creature while leaving it upright to block.",
            mechanics: &[MechanicTag::Vigilance],
            hint_one: (
                "Vigilance stays untapped",
                "Select your Vigilance guardian and declare it as an attacker.",
                "battlefield.player",
            ),
            hint_two: (
                "Keep your guard up",
                "Pass to the opponent turn and observe your attacker can still block.",
                "combat.declare_attackers",
            ),
            recovery_code: "w.missed_vigilance_attack",
            recovery_diag: "You held back a Vigilance creature that could attack risk-free.",
            recovery_step: "Undo to Declare Attackers and swing with your Vigilance unit.",
            estimated_seconds: 120,
            xp: 150,
            commons: 1,
            uncommons: 0,
            is_finale: false,
        },
        LessonSpec {
            suffix: "l2_blockers",
            title: "Lines of Defense",
            objective: "Assign efficient blockers to trade favorably and protect your life total.",
            mechanics: &[MechanicTag::Blockers],
            hint_one: (
                "Assign blockers deliberately",
                "Drag your defender onto the highest-power attacker.",
                "combat.declare_blockers",
            ),
            hint_two: (
                "Trade up on board",
                "Avoid double-blocking unless it removes a major threat.",
                "battlefield.opponent",
            ),
            recovery_code: "w.bad_block_assignment",
            recovery_diag: "That block leaves lethal damage unblocked next turn.",
            recovery_step: "Reassign your blocker onto the larger incoming threat.",
            estimated_seconds: 135,
            xp: 150,
            commons: 1,
            uncommons: 0,
            is_finale: false,
        },
        LessonSpec {
            suffix: "l3_lifegain",
            title: "Steady Bastion Life Gain",
            objective: "Trigger life gain to stabilize below five life and swing the race.",
            mechanics: &[MechanicTag::LifeGain],
            hint_one: (
                "Cast your Lifelink ally",
                "Play the healing aura or Lifelink creature before entering combat.",
                "hand.player",
            ),
            hint_two: (
                "Verify the swing",
                "Gain enough life to survive the opponent's counterattack.",
                "hud.life_totals",
            ),
            recovery_code: "w.skipped_lifegain",
            recovery_diag: "Passing combat without casting your life-gain card loses the race.",
            recovery_step: "Cast the life-gain spell in Main Phase 1 before attacking.",
            estimated_seconds: 135,
            xp: 175,
            commons: 1,
            uncommons: 1,
            is_finale: false,
        },
        LessonSpec {
            suffix: "l4_combat_math",
            title: "Belobog Formation Math",
            objective: "Count lethal power across attackers and combat tricks to win this turn.",
            mechanics: &[MechanicTag::CombatMath],
            hint_one: (
                "Sum total unblocked power",
                "Compare your team power plus buff against opponent life and blockers.",
                "combat.preview_bar",
            ),
            hint_two: (
                "Sequence buffs after blocks",
                "Hold your combat trick until blockers are declared.",
                "stack.window",
            ),
            recovery_code: "w.premature_trick",
            recovery_diag: "Casting the buff before blocks lets the opponent dodge it.",
            recovery_step: "Undo to Declare Blockers and cast the buff after blocks lock in.",
            estimated_seconds: 160,
            xp: 200,
            commons: 0,
            uncommons: 1,
            is_finale: false,
        },
        LessonSpec {
            suffix: "finale_gepard",
            title: "Mentor Duel: Shield of Belobog",
            objective: "Defeat Gepard's Silvermane Vanguard using Vigilance, blocks, and combat math.",
            mechanics: &[
                MechanicTag::Vigilance,
                MechanicTag::Blockers,
                MechanicTag::LifeGain,
                MechanicTag::CombatMath,
            ],
            hint_one: (
                "Respect the front line",
                "Attack with Vigilance units and reserve blocks for counters.",
                "battlefield.player",
            ),
            hint_two: (
                "Break the stalemate",
                "Combine your final buff with a favorable double-block trade.",
                "combat.declare_attackers",
            ),
            recovery_code: "w.finale_overextended",
            recovery_diag: "Attacking all-out without Vigilance opened you to a lethal crackback.",
            recovery_step: "Keep at least one non-Vigilance blocker back until lethal is guaranteed.",
            estimated_seconds: 300,
            xp: 400,
            commons: 2,
            uncommons: 1,
            is_finale: true,
        },
    ]
}

fn blue_specs() -> [LessonSpec; 5] {
    [
        LessonSpec {
            suffix: "l1_instants",
            title: "Strike at Instant Speed",
            objective: "Hold mana open and cast an Instant during your opponent's turn.",
            mechanics: &[MechanicTag::Instants],
            hint_one: (
                "Wait for the right window",
                "Pass your main phase with blue mana untapped.",
                "battlefield.lands",
            ),
            hint_two: (
                "Act on end step",
                "Cast your Instant after the opponent commits mana.",
                "hand.player",
            ),
            recovery_code: "u.tapped_out_early",
            recovery_diag: "Tapping out on your main phase closed your Instant interaction window.",
            recovery_step: "Keep two Islands untapped and pass to the opponent's turn.",
            estimated_seconds: 120,
            xp: 150,
            commons: 1,
            uncommons: 0,
            is_finale: false,
        },
        LessonSpec {
            suffix: "l2_stack_priority",
            title: "The Stack and Priority",
            objective: "Resolve a counterspell on top of the opponent's spell using LIFO ordering.",
            mechanics: &[MechanicTag::StackPriority],
            hint_one: (
                "Last in, first out",
                "The spell at the top of the stack resolves first.",
                "stack.panel",
            ),
            hint_two: (
                "Target the key threat",
                "Counter the finisher on the stack rather than an early cantrip.",
                "stack.top_item",
            ),
            recovery_code: "u.let_spell_resolve",
            recovery_diag: "Passing priority allowed the opponent's threat to resolve.",
            recovery_step: "Rewind to the stack pause and cast your counterspell targeting the top item.",
            estimated_seconds: 150,
            xp: 175,
            commons: 1,
            uncommons: 0,
            is_finale: false,
        },
        LessonSpec {
            suffix: "l3_card_draw",
            title: "Charting the Data Bank",
            objective: "Use card draw at end of turn to pull ahead on card advantage.",
            mechanics: &[MechanicTag::CardDraw],
            hint_one: (
                "End-step draw keeps options open",
                "Leave counterspell mana up; draw only if no threat appears.",
                "phase.end_step",
            ),
            hint_two: (
                "Count cards in hand",
                "Stay ahead on cards to guarantee answers in the late game.",
                "hud.hand_count",
            ),
            recovery_code: "u.sorcery_speed_draw",
            recovery_diag: "Drawing during your main phase dropped your shields unnecessarily.",
            recovery_step: "Hold the draw Instant until the opponent's End Step.",
            estimated_seconds: 130,
            xp: 175,
            commons: 1,
            uncommons: 1,
            is_finale: false,
        },
        LessonSpec {
            suffix: "l4_smart_autopass",
            title: "Discipline of Smart Auto-Pass",
            objective: "Toggle phase stops and Smart Auto-Pass without skipping critical responses.",
            mechanics: &[MechanicTag::SmartAutoPass],
            hint_one: (
                "Set an End Step stop",
                "Click the End Step pip on the turn tracker to pause reliably.",
                "hud.phase_tracker",
            ),
            hint_two: (
                "Use Auto-Pass cleanly",
                "Skip empty upkeep steps while preserving stops when you hold Instants.",
                "hud.pass_button",
            ),
            recovery_code: "u.missed_end_step_stop",
            recovery_diag: "Auto-Pass skipped the opponent's End Step because no stop was armed.",
            recovery_step: "Place a stop on the End Step pip before enabling Smart Auto-Pass.",
            estimated_seconds: 140,
            xp: 200,
            commons: 0,
            uncommons: 1,
            is_finale: false,
        },
        LessonSpec {
            suffix: "finale_dan_heng",
            title: "Mentor Duel: Cloud-Piercer Timing",
            objective: "Out-tempo Dan Heng's Hunt list with clean stack plays and card advantage.",
            mechanics: &[
                MechanicTag::Instants,
                MechanicTag::StackPriority,
                MechanicTag::CardDraw,
                MechanicTag::SmartAutoPass,
            ],
            hint_one: (
                "Answer threats efficiently",
                "Save hard counters for spells that threaten lethal damage.",
                "stack.panel",
            ),
            hint_two: (
                "Press the card lead",
                "Refill your hand on End Steps until you assemble lethal evasion.",
                "hand.player",
            ),
            recovery_code: "u.wasted_counter",
            recovery_diag: "Spending your counter on a low-impact spell left the finisher unopposed.",
            recovery_step: "Hold interaction for spells that change the clock or board state.",
            estimated_seconds: 300,
            xp: 400,
            commons: 2,
            uncommons: 1,
            is_finale: true,
        },
    ]
}

fn black_specs() -> [LessonSpec; 5] {
    [
        LessonSpec {
            suffix: "l1_removal",
            title: "Clean Removal",
            objective: "Destroy the key opposing creature before it dominates combat.",
            mechanics: &[MechanicTag::Removal],
            hint_one: (
                "Identify the engine piece",
                "Target the creature generating value every turn, not the smallest blocker.",
                "battlefield.opponent",
            ),
            hint_two: (
                "Check target legality",
                "Ensure the target is not protected before committing your spell.",
                "card.inspector",
            ),
            recovery_code: "b.wrong_removal_target",
            recovery_diag: "Removing the minor token left the opponent's primary engine alive.",
            recovery_step: "Target the highest-threat creature with your destruction spell.",
            estimated_seconds: 120,
            xp: 150,
            commons: 1,
            uncommons: 0,
            is_finale: false,
        },
        LessonSpec {
            suffix: "l2_graveyard_value",
            title: "Echoes in the Graveyard",
            objective: "Return a fallen creature from your graveyard to maintain board pressure.",
            mechanics: &[MechanicTag::GraveyardValue],
            hint_one: (
                "Open the graveyard drawer",
                "Inspect your graveyard to see which creatures can be reanimated.",
                "zone.graveyard",
            ),
            hint_two: (
                "Double-dip value",
                "Reanimate creatures with enter-the-battlefield abilities first.",
                "hand.player",
            ),
            recovery_code: "b.exiled_own_value",
            recovery_diag: "You spent your recursion on a vanilla creature instead of an engine.",
            recovery_step: "Select the creature with an enter-the-battlefield trigger.",
            estimated_seconds: 140,
            xp: 175,
            commons: 1,
            uncommons: 0,
            is_finale: false,
        },
        LessonSpec {
            suffix: "l3_life_as_resource",
            title: "Life as a Resource",
            objective: "Pay life to draw extra cards and assemble a winning turn.",
            mechanics: &[MechanicTag::LifeAsResource],
            hint_one: (
                "One life wins the same as twenty",
                "Treat life above lethal as fuel for card advantage.",
                "hud.life_totals",
            ),
            hint_two: (
                "Calculate lethal buffer",
                "Never pay life that drops you inside opponent burn range.",
                "combat.preview_bar",
            ),
            recovery_code: "b.lethal_self_damage",
            recovery_diag: "Paying life dropped you below the opponent's visible burst damage.",
            recovery_step: "Stop paying life once you have enough cards to stabilize safely.",
            estimated_seconds: 135,
            xp: 175,
            commons: 1,
            uncommons: 1,
            is_finale: false,
        },
        LessonSpec {
            suffix: "l4_ward_hexproof",
            title: "Navigating Ward and Hexproof",
            objective: "Respect Ward costs and Hexproof immunity when choosing removal targets.",
            mechanics: &[MechanicTag::WardHexproof],
            hint_one: (
                "Ward adds a tax",
                "Keep extra mana open before targeting a Ward creature or it gets countered.",
                "stack.warning_badge",
            ),
            hint_two: (
                "Hexproof blocks targeting",
                "Use non-targeting sacrifice or board-sweeper effects against Hexproof.",
                "card.inspector",
            ),
            recovery_code: "b.unpaid_ward_tax",
            recovery_diag: "Your removal spell was countered because you could not pay the Ward cost.",
            recovery_step: "Untap an extra mana source or pick a non-Ward target.",
            estimated_seconds: 155,
            xp: 200,
            commons: 0,
            uncommons: 1,
            is_finale: false,
        },
        LessonSpec {
            suffix: "finale_kafka",
            title: "Mentor Duel: Strings of Nihility",
            objective: "Defeat Kafka by balancing removal, graveyard recursion, and life payments.",
            mechanics: &[
                MechanicTag::Removal,
                MechanicTag::GraveyardValue,
                MechanicTag::LifeAsResource,
                MechanicTag::WardHexproof,
            ],
            hint_one: (
                "Sequence removal carefully",
                "Pay Ward taxes only on the threat that closes the game.",
                "battlefield.opponent",
            ),
            hint_two: (
                "Grind out the late game",
                "Recur your best creature twice to drain the last points of life.",
                "zone.graveyard",
            ),
            recovery_code: "b.ignored_ward_lethal",
            recovery_diag: "Targeting a Ward creature tapped you out of your backup answer.",
            recovery_step: "Use a sacrifice edict or wait until you can pay the Ward tax comfortably.",
            estimated_seconds: 300,
            xp: 400,
            commons: 2,
            uncommons: 1,
            is_finale: true,
        },
    ]
}

fn red_specs() -> [LessonSpec; 5] {
    [
        LessonSpec {
            suffix: "l1_haste",
            title: "First-Turn Momentum with Haste",
            objective: "Attack the same turn your Haste creature enters to seize the clock.",
            mechanics: &[MechanicTag::Haste],
            hint_one: (
                "No summoning sickness",
                "Cast your Haste attacker in Main Phase 1 so it can swing immediately.",
                "hand.player",
            ),
            hint_two: (
                "Push early damage",
                "Force the opponent onto defense before their blockers come online.",
                "combat.declare_attackers",
            ),
            recovery_code: "r.cast_haste_postcombat",
            recovery_diag: "Casting a Haste creature in Main Phase 2 forfeits its immediate attack.",
            recovery_step: "Cast Haste threats in Main Phase 1 before declaring attackers.",
            estimated_seconds: 110,
            xp: 150,
            commons: 1,
            uncommons: 0,
            is_finale: false,
        },
        LessonSpec {
            suffix: "l2_direct_damage",
            title: "Direct Damage Precision",
            objective: "Choose between clearing a blocker or burning the opponent's face for lethal.",
            mechanics: &[MechanicTag::DirectDamage],
            hint_one: (
                "Always check lethal first",
                "Sum burn spells in hand before spending them on creatures.",
                "hud.life_totals",
            ),
            hint_two: (
                "Clear the road if short",
                "If not lethal yet, burn the blocker that stops your widest swing.",
                "battlefield.opponent",
            ),
            recovery_code: "r.burned_wrong_target",
            recovery_diag: "You used burn on a minor creature when face damage secured lethal.",
            recovery_step: "Target the opponent directly when total burn plus attackers is lethal.",
            estimated_seconds: 125,
            xp: 175,
            commons: 1,
            uncommons: 0,
            is_finale: false,
        },
        LessonSpec {
            suffix: "l3_tempo",
            title: "Riding the Tempo Curve",
            objective: "Spend all your mana efficiently each turn to keep the opponent behind.",
            mechanics: &[MechanicTag::Tempo],
            hint_one: (
                "Spend your mana curve",
                "Play a 1-drop, 2-drop, and 3-drop on schedule to maximize board impact.",
                "hud.mana_pool",
            ),
            hint_two: (
                "Punish slow hands",
                "Force taps and trades that prevent the opponent from double-spelling.",
                "battlefield.player",
            ),
            recovery_code: "r.off_curve_pass",
            recovery_diag: "Passing with unused red mana ceded the initiative.",
            recovery_step: "Deploy your curve spell before ending the turn.",
            estimated_seconds: 130,
            xp: 175,
            commons: 1,
            uncommons: 1,
            is_finale: false,
        },
        LessonSpec {
            suffix: "l4_autotapper",
            title: "Auto-Tapper Ordering Mastery",
            objective: "Preview and override the auto-tapper to preserve the exact colored mana needed.",
            mechanics: &[MechanicTag::AutoTapperOrdering],
            hint_one: (
                "Watch the amber glow",
                "Hover a spell to verify which lands the auto-tapper plans to tap.",
                "battlefield.lands",
            ),
            hint_two: (
                "Tap manually for double pips",
                "Manually tap utility lands first so colored sources stay open for follow-ups.",
                "hud.mana_pool",
            ),
            recovery_code: "r.autotapper_stranded_spell",
            recovery_diag: "Default tapping spent your only red source needed for the second spell.",
            recovery_step: "Undo the tap and manually pay with the colorless land first.",
            estimated_seconds: 145,
            xp: 200,
            commons: 0,
            uncommons: 1,
            is_finale: false,
        },
        LessonSpec {
            suffix: "finale_himeko",
            title: "Mentor Duel: Orbital Strike Tempo",
            objective: "Defeat Himeko by curving Haste threats, precise burn, and clean land tapping.",
            mechanics: &[
                MechanicTag::Haste,
                MechanicTag::DirectDamage,
                MechanicTag::Tempo,
                MechanicTag::AutoTapperOrdering,
            ],
            hint_one: (
                "Double-spell cleanly",
                "Override the auto-tapper so both your creature and burn spell fire this turn.",
                "battlefield.lands",
            ),
            hint_two: (
                "Close with precision",
                "Chain your final Haste attacker into direct damage for zero wasted mana.",
                "hand.player",
            ),
            recovery_code: "r.finale_short_mana",
            recovery_diag: "Auto-tapping left you one red pip short of lethal burn.",
            recovery_step: "Check the highlighted lands before clicking to cast your first spell.",
            estimated_seconds: 300,
            xp: 400,
            commons: 2,
            uncommons: 1,
            is_finale: true,
        },
    ]
}

fn green_specs() -> [LessonSpec; 5] {
    [
        LessonSpec {
            suffix: "l1_mana_ramp",
            title: "Accelerated Mana Ramp",
            objective: "Deploy extra lands and mana dorks to cast ahead of the normal curve.",
            mechanics: &[MechanicTag::ManaRamp],
            hint_one: (
                "Ramp early, stomp often",
                "Play your mana accelerator on turn one or two.",
                "hand.player",
            ),
            hint_two: (
                "Count available mana",
                "Notice your turn-three mana total unlocks five-mana threats.",
                "battlefield.lands",
            ),
            recovery_code: "g.skipped_ramp",
            recovery_diag: "Playing a vanilla creature delayed your key threat by a full turn.",
            recovery_step: "Cast your mana ramp spell first to unlock the faster curve.",
            estimated_seconds: 120,
            xp: 150,
            commons: 1,
            uncommons: 0,
            is_finale: false,
        },
        LessonSpec {
            suffix: "l2_big_creatures",
            title: "Titans on the Battlefield",
            objective: "Stabilize the board with massive creatures that demand double blocks.",
            mechanics: &[MechanicTag::BigCreatures],
            hint_one: (
                "Size breaks parity",
                "A single oversized blocker shuts down multiple small attackers.",
                "battlefield.player",
            ),
            hint_two: (
                "Respect removal",
                "Keep a backup threat in hand rather than overcommitting.",
                "hand.player",
            ),
            recovery_code: "g.traded_titan_poorly",
            recovery_diag: "You attacked into a deathtouch blocker unnecessarily.",
            recovery_step: "Hold the titan back until you can grant Trample or remove the blocker.",
            estimated_seconds: 135,
            xp: 175,
            commons: 1,
            uncommons: 0,
            is_finale: false,
        },
        LessonSpec {
            suffix: "l3_trample",
            title: "Break Through with Trample",
            objective: "Assign lethal damage to blockers and carry the excess straight to the player.",
            mechanics: &[MechanicTag::Trample],
            hint_one: (
                "Chump blocks fail",
                "Assign only enough damage to destroy the blocker; the rest hits face.",
                "combat.damage_assign",
            ),
            hint_two: (
                "Pair Trample with buffs",
                "Every point of bonus power translates into extra damage over small blockers.",
                "hand.player",
            ),
            recovery_code: "g.overassigned_blocker_damage",
            recovery_diag: "Over-assigning damage to the blocker prevented lethal trample damage.",
            recovery_step: "Leave only lethal damage on the blocker and push the remainder to the player.",
            estimated_seconds: 140,
            xp: 175,
            commons: 1,
            uncommons: 1,
            is_finale: false,
        },
        LessonSpec {
            suffix: "l4_london_mulligan",
            title: "London Mulligan Coach",
            objective: "Keep a balanced opening hand by evaluating lands, ramp, and curve with the coach.",
            mechanics: &[MechanicTag::LondonMulliganCoach],
            hint_one: (
                "Inspect the keep score",
                "A one-land hand with only 5-drops should be mulliganed.",
                "mulligan.coach_panel",
            ),
            hint_two: (
                "Bottom the slowest card",
                "After mulliganing to six, return the highest-cost card to the bottom of your library.",
                "mulligan.bottom_zone",
            ),
            recovery_code: "g.kept_greedy_one_lander",
            recovery_diag: "Keeping a one-land hand stalled your development for three turns.",
            recovery_step: "Use the London Mulligan coach to mulligan and keep a balanced two-to-four land hand.",
            estimated_seconds: 150,
            xp: 200,
            commons: 0,
            uncommons: 1,
            is_finale: false,
        },
        LessonSpec {
            suffix: "finale_march_7th",
            title: "Mentor Duel: Starlight Stampede",
            objective: "Defeat March 7th by mulliganing wisely, ramping fast, and trampling through.",
            mechanics: &[
                MechanicTag::ManaRamp,
                MechanicTag::BigCreatures,
                MechanicTag::Trample,
                MechanicTag::LondonMulliganCoach,
            ],
            hint_one: (
                "Start with a real hand",
                "Take one London Mulligan if your opener lacks ramp or lands.",
                "mulligan.coach_panel",
            ),
            hint_two: (
                "Push lethal over blockers",
                "Combine your ramp payoff with a Trample buff to finish cleanly.",
                "combat.damage_assign",
            ),
            recovery_code: "g.finale_bottomed_land",
            recovery_diag: "Bottoming a needed land slowed down your finisher by two turns.",
            recovery_step: "Return your redundant top-end card rather than a third land.",
            estimated_seconds: 300,
            xp: 400,
            commons: 2,
            uncommons: 1,
            is_finale: true,
        },
    ]
}

fn build_unlock_gates() -> Vec<UnlockGate> {
    vec![
        UnlockGate {
            mode: GameModeId::StandardQueue,
            required_challenges_completed: 1,
            required_lessons_completed: 5,
            allow_veteran_skip: true,
            description: "Complete 1 Color Challenge (or skip tutorial) to enter Standard Play."
                .to_owned(),
        },
        UnlockGate {
            mode: GameModeId::DeckbuilderAdvanced,
            required_challenges_completed: 2,
            required_lessons_completed: 10,
            allow_veteran_skip: true,
            description: "Complete 2 Color Challenges (or skip tutorial) to unlock the full Deckbuilder."
                .to_owned(),
        },
        UnlockGate {
            mode: GameModeId::CommanderFourPlayerPod,
            required_challenges_completed: 5,
            required_lessons_completed: 25,
            allow_veteran_skip: true,
            description: "Complete all 5 Color Challenges (or skip tutorial) to join 4-Player Commander Pods."
                .to_owned(),
        },
        UnlockGate {
            mode: GameModeId::RoguelikeDivergentUniverse,
            required_challenges_completed: 3,
            required_lessons_completed: 15,
            allow_veteran_skip: true,
            description: "Complete 3 Color Challenges (or skip tutorial) to enter Roguelike Divergent Universe."
                .to_owned(),
        },
    ]
}

/// Build the canonical 5-Color HSR Trailblazer onboarding catalog.
///
/// Guarantees:
/// - 5 Color Challenges (W/U/B/R/G)
/// - 4 progressive lessons + 1 mentor duel finale per color (20 lessons + 5 finales = 25 nodes)
/// - Commercial-safe `Aha - Calibre narrator` fallback on every voice line
/// - Strict spoiler firewall compliance
#[must_use]
pub fn default_onboarding_catalog() -> OnboardingCatalog {
    let mut challenges = Vec::with_capacity(5);
    let mut rewards = Vec::with_capacity(30);

    push_challenge(
        &mut challenges,
        &mut rewards,
        HsrMentor {
            mentor_id: "mentor.gepard".to_owned(),
            name: "Gepard".to_owned(),
            path_title: "Preservation".to_owned(),
            color: ManaColor::White,
            tagline: "A shield stands unbroken when discipline governs every step.".to_owned(),
            intro_voice: VoiceLineRef::with_narrator_fallback(
                "vo.ch.w.mentor_intro",
                "mentor.gepard",
                "Gepard",
                true,
            ),
        },
        "White Challenge: Preservation Line",
        "deck.starter.w.preservation",
        &white_specs(),
        OnboardingReward {
            reward_id: "rwd.ch.w.complete".to_owned(),
            starter_deck_id: Some("deck.starter.w.preservation".to_owned()),
            wildcard_common: 4,
            wildcard_uncommon: 2,
            wildcard_rare: 1,
            wildcard_mythic: 0,
            mastery_xp: 500,
            cosmetic_ids: vec!["cosmetic.avatar.gepard".to_owned()],
        },
    );

    push_challenge(
        &mut challenges,
        &mut rewards,
        HsrMentor {
            mentor_id: "mentor.dan_heng".to_owned(),
            name: "Dan Heng".to_owned(),
            path_title: "The Hunt".to_owned(),
            color: ManaColor::Blue,
            tagline: "Wait for the opening, control the stack, and strike once.".to_owned(),
            intro_voice: VoiceLineRef::with_narrator_fallback(
                "vo.ch.u.mentor_intro",
                "mentor.dan_heng",
                "Dan Heng",
                true,
            ),
        },
        "Blue Challenge: Hunt Timing",
        "deck.starter.u.hunt",
        &blue_specs(),
        OnboardingReward {
            reward_id: "rwd.ch.u.complete".to_owned(),
            starter_deck_id: Some("deck.starter.u.hunt".to_owned()),
            wildcard_common: 4,
            wildcard_uncommon: 2,
            wildcard_rare: 1,
            wildcard_mythic: 0,
            mastery_xp: 500,
            cosmetic_ids: vec!["cosmetic.avatar.dan_heng".to_owned()],
        },
    );

    push_challenge(
        &mut challenges,
        &mut rewards,
        HsrMentor {
            mentor_id: "mentor.kafka".to_owned(),
            name: "Kafka".to_owned(),
            path_title: "Nihility".to_owned(),
            color: ManaColor::Black,
            tagline: "Every cost has a price worth paying when you control the thread.".to_owned(),
            intro_voice: VoiceLineRef::with_narrator_fallback(
                "vo.ch.b.mentor_intro",
                "mentor.kafka",
                "Kafka",
                true,
            ),
        },
        "Black Challenge: Nihility Ledger",
        "deck.starter.b.nihility",
        &black_specs(),
        OnboardingReward {
            reward_id: "rwd.ch.b.complete".to_owned(),
            starter_deck_id: Some("deck.starter.b.nihility".to_owned()),
            wildcard_common: 4,
            wildcard_uncommon: 2,
            wildcard_rare: 1,
            wildcard_mythic: 0,
            mastery_xp: 500,
            cosmetic_ids: vec!["cosmetic.avatar.kafka".to_owned()],
        },
    );

    push_challenge(
        &mut challenges,
        &mut rewards,
        HsrMentor {
            mentor_id: "mentor.himeko".to_owned(),
            name: "Himeko".to_owned(),
            path_title: "Erudition".to_owned(),
            color: ManaColor::Red,
            tagline: "Keep the Express moving fast and waste not a single spark.".to_owned(),
            intro_voice: VoiceLineRef::with_narrator_fallback(
                "vo.ch.r.mentor_intro",
                "mentor.himeko",
                "Himeko",
                true,
            ),
        },
        "Red Challenge: Erudition Tempo",
        "deck.starter.r.erudition",
        &red_specs(),
        OnboardingReward {
            reward_id: "rwd.ch.r.complete".to_owned(),
            starter_deck_id: Some("deck.starter.r.erudition".to_owned()),
            wildcard_common: 4,
            wildcard_uncommon: 2,
            wildcard_rare: 1,
            wildcard_mythic: 0,
            mastery_xp: 500,
            cosmetic_ids: vec!["cosmetic.avatar.himeko".to_owned()],
        },
    );

    push_challenge(
        &mut challenges,
        &mut rewards,
        HsrMentor {
            mentor_id: "mentor.march_7th".to_owned(),
            name: "March 7th".to_owned(),
            path_title: "Remembrance / Ramp".to_owned(),
            color: ManaColor::Green,
            tagline: "Keep a good hand, ramp up fast, and bring the biggest camera!".to_owned(),
            intro_voice: VoiceLineRef::with_narrator_fallback(
                "vo.ch.g.mentor_intro",
                "mentor.march_7th",
                "March 7th",
                true,
            ),
        },
        "Green Challenge: Remembrance Growth",
        "deck.starter.g.remembrance",
        &green_specs(),
        OnboardingReward {
            reward_id: "rwd.ch.g.complete".to_owned(),
            starter_deck_id: Some("deck.starter.g.remembrance".to_owned()),
            wildcard_common: 4,
            wildcard_uncommon: 2,
            wildcard_rare: 1,
            wildcard_mythic: 1,
            mastery_xp: 600,
            cosmetic_ids: vec!["cosmetic.avatar.march_7th".to_owned()],
        },
    );

    OnboardingCatalog {
        schema_version: 1,
        challenges,
        rewards,
        unlock_gates: build_unlock_gates(),
    }
}
