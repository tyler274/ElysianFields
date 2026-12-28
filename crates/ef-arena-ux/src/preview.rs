//! Non-mutating LIFO stack and combat damage preview models.

use ef_mtg_rules::{CommanderStatus, KeywordAbility, ObjectId, PlayerId, Stack, StackItemKind};
use serde::{Deserialize, Serialize};

/// Read-only display entry for one spell or ability on the stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackPreviewEntry {
    /// Bottom-based index on the stack (`0` = bottom, `len - 1` = top).
    pub index: usize,
    /// Short player-facing label for the spell or ability.
    pub label: String,
    /// Player who controls this stack entry.
    pub controller: PlayerId,
    /// Resolution rank (`1` = resolves next / top of stack).
    pub resolves_order: usize,
}

/// Projects a [`Stack`] into LIFO top-down preview order without mutating state.
#[must_use]
pub fn preview_stack(stack: &Stack) -> Vec<StackPreviewEntry> {
    let len = stack.len();
    stack
        .iter_top_down()
        .enumerate()
        .map(|(pos, item)| {
            let label = match &item.kind {
                StackItemKind::Spell { card_def_id, .. } => format!("Spell: {card_def_id}"),
                StackItemKind::ActivatedAbility {
                    source, ability_id, ..
                } => format!("Activated ability {ability_id} from {source}"),
                StackItemKind::TriggeredAbility {
                    source, ability_id, ..
                } => format!("Triggered ability {ability_id} from {source}"),
            };
            StackPreviewEntry {
                index: len - 1 - pos,
                label,
                controller: item.controller(),
                resolves_order: pos + 1,
            }
        })
        .collect()
}

/// Minimal creature snapshot used to preview combat math without mutating live [`GameState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatPreviewCreature {
    /// Unique object ID of the creature.
    pub object_id: ObjectId,
    /// Effective power.
    pub power: i32,
    /// Effective toughness.
    pub toughness: i32,
    /// Damage already marked on this creature before combat damage.
    pub marked_damage: u32,
    /// Active keyword abilities on this creature.
    pub keywords: Vec<KeywordAbility>,
    /// Whether this creature counts as a designated commander (CR 903.10a).
    pub commander_status: CommanderStatus,
}

impl CombatPreviewCreature {
    fn has_keyword(&self, keyword: KeywordAbility) -> bool {
        self.keywords.contains(&keyword)
    }

    const fn is_commander(&self) -> bool {
        matches!(self.commander_status, CommanderStatus::Commander)
    }
}

/// Predicted outcome of one attacker engaging zero or more ordered blockers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CombatPreviewSummary {
    /// Combat damage dealt by the attacker to the defending player.
    pub attacker_damage_to_defending_player: u32,
    /// Portion of defending-player damage that counts as commander combat damage.
    pub commander_damage_delta: u32,
    /// Life gained by the attacking player if the attacker has `Lifelink`.
    pub lifelink_gain: u32,
    /// All creatures (attacker and/or blockers) predicted to die from lethal damage.
    pub creatures_dying: Vec<ObjectId>,
    /// Subset of `creatures_dying` killed during the first-strike sub-step.
    pub first_strike_kills: Vec<ObjectId>,
}

fn non_negative_power(power: i32) -> u32 {
    u32::try_from(power.max(0)).unwrap_or(u32::MAX)
}

fn effective_toughness_threshold(toughness: i32) -> u32 {
    u32::try_from(toughness.max(0)).unwrap_or(u32::MAX)
}

fn remaining_lethal_damage(
    creature: &CombatPreviewCreature,
    current_damage: u32,
    source_has_deathtouch: bool,
) -> u32 {
    if creature.toughness <= 0 {
        return 0;
    }
    let threshold = effective_toughness_threshold(creature.toughness);
    let remaining = threshold.saturating_sub(current_damage);
    if remaining == 0 {
        return 0;
    }
    if source_has_deathtouch { 1 } else { remaining }
}

fn assign_attacker_damage(
    attacker: &CombatPreviewCreature,
    blockers: &[CombatPreviewCreature],
    blocker_damage: &[u32],
    blocker_dead: &[bool],
) -> (Vec<u32>, u32) {
    let mut remaining = non_negative_power(attacker.power);
    let mut assignments = vec![0u32; blockers.len()];
    let has_deathtouch = attacker.has_keyword(KeywordAbility::Deathtouch);
    let has_trample = attacker.has_keyword(KeywordAbility::Trample);
    let last_alive_idx = blocker_dead.iter().rposition(|&dead| !dead);

    for (idx, blocker) in blockers.iter().enumerate() {
        if remaining == 0 {
            break;
        }
        if blocker_dead[idx] {
            continue;
        }
        let lethal = remaining_lethal_damage(blocker, blocker_damage[idx], has_deathtouch);
        let is_last_blocker = last_alive_idx == Some(idx);
        let assigned = if is_last_blocker && !has_trample {
            remaining
        } else {
            remaining.min(lethal)
        };
        assignments[idx] = assigned;
        remaining = remaining.saturating_sub(assigned);
    }

    let trample_to_player = if has_trample { remaining } else { 0 };
    (assignments, trample_to_player)
}

/// Previews combat damage between `attacker` and ordered `blockers` without mutating any state.
///
/// Accurately models `FirstStrike` (killing blockers before the regular damage sub-step),
/// `Deathtouch` (1 damage is lethal), `Trample` (excess spillover to defending player),
/// `Lifelink` (life gain equal to total damage dealt by the attacker), and `CommanderStatus`
/// (commander combat damage delta to the defending player).
#[must_use]
pub fn preview_combat_outcome(
    attacker: &CombatPreviewCreature,
    blockers: &[CombatPreviewCreature],
) -> CombatPreviewSummary {
    let attacker_has_lifelink = attacker.has_keyword(KeywordAbility::Lifelink);
    let attacker_has_first_strike = attacker.has_keyword(KeywordAbility::FirstStrike);
    let attacker_has_deathtouch = attacker.has_keyword(KeywordAbility::Deathtouch);

    if blockers.is_empty() {
        let dmg = non_negative_power(attacker.power);
        let commander_damage_delta = if attacker.is_commander() { dmg } else { 0 };
        let lifelink_gain = if attacker_has_lifelink { dmg } else { 0 };
        return CombatPreviewSummary {
            attacker_damage_to_defending_player: dmg,
            commander_damage_delta,
            lifelink_gain,
            creatures_dying: Vec::new(),
            first_strike_kills: Vec::new(),
        };
    }

    let mut attacker_damage = attacker.marked_damage;
    let mut attacker_dead = attacker.toughness <= 0
        || attacker_damage >= effective_toughness_threshold(attacker.toughness);

    let mut blocker_damage: Vec<u32> = blockers.iter().map(|b| b.marked_damage).collect();
    let mut blocker_dead: Vec<bool> = blockers
        .iter()
        .map(|b| b.toughness <= 0 || b.marked_damage >= effective_toughness_threshold(b.toughness))
        .collect();

    let mut attacker_damage_to_defending_player = 0u32;
    let mut lifelink_gain = 0u32;
    let mut first_strike_kills = Vec::new();

    let any_first_strike = attacker_has_first_strike
        || blockers
            .iter()
            .any(|b| b.has_keyword(KeywordAbility::FirstStrike));

    if any_first_strike {
        resolve_combat_substep(
            attacker,
            blockers,
            attacker_has_first_strike,
            attacker_has_deathtouch,
            attacker_has_lifelink,
            &mut attacker_damage,
            &mut attacker_dead,
            &mut blocker_damage,
            &mut blocker_dead,
            &mut attacker_damage_to_defending_player,
            &mut lifelink_gain,
            Some(&mut first_strike_kills),
            CombatStepKind::FirstStrike,
        );
    }

    resolve_combat_substep(
        attacker,
        blockers,
        attacker_has_first_strike,
        attacker_has_deathtouch,
        attacker_has_lifelink,
        &mut attacker_damage,
        &mut attacker_dead,
        &mut blocker_damage,
        &mut blocker_dead,
        &mut attacker_damage_to_defending_player,
        &mut lifelink_gain,
        None,
        CombatStepKind::Regular,
    );

    let mut creatures_dying = Vec::new();
    if attacker_dead {
        creatures_dying.push(attacker.object_id);
    }
    for (idx, blocker) in blockers.iter().enumerate() {
        if blocker_dead[idx] {
            creatures_dying.push(blocker.object_id);
        }
    }

    let commander_damage_delta = if attacker.is_commander() {
        attacker_damage_to_defending_player
    } else {
        0
    };

    CombatPreviewSummary {
        attacker_damage_to_defending_player,
        commander_damage_delta,
        lifelink_gain,
        creatures_dying,
        first_strike_kills,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CombatStepKind {
    FirstStrike,
    Regular,
}

#[allow(clippy::too_many_arguments)]
fn resolve_combat_substep(
    attacker: &CombatPreviewCreature,
    blockers: &[CombatPreviewCreature],
    attacker_has_first_strike: bool,
    attacker_has_deathtouch: bool,
    attacker_has_lifelink: bool,
    attacker_damage: &mut u32,
    attacker_dead: &mut bool,
    blocker_damage: &mut [u32],
    blocker_dead: &mut [bool],
    attacker_damage_to_defending_player: &mut u32,
    lifelink_gain: &mut u32,
    mut first_strike_kills: Option<&mut Vec<ObjectId>>,
    step: CombatStepKind,
) {
    let matches_step = |has_fs: bool| match step {
        CombatStepKind::FirstStrike => has_fs,
        CombatStepKind::Regular => !has_fs,
    };

    let attacker_strikes = matches_step(attacker_has_first_strike) && !*attacker_dead;
    let attacker_plan = attacker_strikes
        .then(|| assign_attacker_damage(attacker, blockers, blocker_damage, blocker_dead));

    let mut total_blocker_dmg_to_attacker = 0u32;
    let mut blocker_deathtouch_hit = false;
    for (idx, blocker) in blockers.iter().enumerate() {
        if matches_step(blocker.has_keyword(KeywordAbility::FirstStrike)) && !blocker_dead[idx] {
            let dmg = non_negative_power(blocker.power);
            total_blocker_dmg_to_attacker = total_blocker_dmg_to_attacker.saturating_add(dmg);
            if dmg > 0 && blocker.has_keyword(KeywordAbility::Deathtouch) {
                blocker_deathtouch_hit = true;
            }
        }
    }

    if let Some((assignments, trample_dmg)) = attacker_plan {
        let mut dealt_to_blockers = 0u32;
        for (idx, &dmg) in assignments.iter().enumerate() {
            dealt_to_blockers = dealt_to_blockers.saturating_add(dmg);
            blocker_damage[idx] = blocker_damage[idx].saturating_add(dmg);
            let lethal_from_deathtouch = dmg > 0 && attacker_has_deathtouch;
            let lethal_from_toughness =
                blocker_damage[idx] >= effective_toughness_threshold(blockers[idx].toughness);
            if !blocker_dead[idx] && (lethal_from_deathtouch || lethal_from_toughness) {
                blocker_dead[idx] = true;
                if let Some(kills) = first_strike_kills.as_deref_mut() {
                    kills.push(blockers[idx].object_id);
                }
            }
        }
        *attacker_damage_to_defending_player =
            attacker_damage_to_defending_player.saturating_add(trample_dmg);
        if attacker_has_lifelink {
            let total_dealt = dealt_to_blockers.saturating_add(trample_dmg);
            *lifelink_gain = lifelink_gain.saturating_add(total_dealt);
        }
    }

    if total_blocker_dmg_to_attacker > 0 || blocker_deathtouch_hit {
        *attacker_damage = attacker_damage.saturating_add(total_blocker_dmg_to_attacker);
        let lethal_from_toughness =
            *attacker_damage >= effective_toughness_threshold(attacker.toughness);
        if !*attacker_dead && (blocker_deathtouch_hit || lethal_from_toughness) {
            *attacker_dead = true;
            if let Some(kills) = first_strike_kills {
                kills.push(attacker.object_id);
            }
        }
    }
}
