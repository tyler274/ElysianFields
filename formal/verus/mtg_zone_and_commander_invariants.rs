//! Verus inductive specification for MTG zone conservation, commander damage,
//! and CR 104.4b mandatory-loop termination bounds.

use vstd::prelude::*;

verus! {

pub enum Zone {
    Library,
    Hand,
    Battlefield,
    Graveyard,
    Exile,
    Stack,
    Command,
}

pub open spec fn move_object(zones: Map<nat, Zone>, id: nat, dst: Zone) -> Map<nat, Zone> {
    zones.insert(id, dst)
}

pub proof fn lemma_single_zone_conservation(zones: Map<nat, Zone>, id: nat, dst: Zone)
    requires
        zones.dom().contains(id),
    ensures
        move_object(zones, id, dst).dom() =~= zones.dom(),
        move_object(zones, id, dst).dom().len() == zones.dom().len(),
        move_object(zones, id, dst).index(id) == dst,
        forall|other: nat| other != id && zones.dom().contains(other) ==>
            move_object(zones, id, dst).index(other) == #[trigger] zones.index(other),
{
    assert(move_object(zones, id, dst).dom() =~= zones.dom());
}

pub proof fn lemma_zone_membership_update(
    in_zone_src: Set<nat>,
    in_zone_dst: Set<nat>,
    id: nat,
)
    requires
        in_zone_src.contains(id),
        !in_zone_dst.contains(id),
        in_zone_src.disjoint(in_zone_dst),
    ensures
        in_zone_src.remove(id).disjoint(in_zone_dst.insert(id)),
        in_zone_src.remove(id).len() + in_zone_dst.insert(id).len()
            == in_zone_src.len() + in_zone_dst.len(),
{
    assert(in_zone_src.remove(id).len() + 1 == in_zone_src.len());
    assert(in_zone_dst.insert(id).len() == in_zone_dst.len() + 1);
}

pub struct CommanderDamageLedger {
    pub dealt: nat,
    pub lethal_threshold: nat,
}

pub open spec fn is_commander_lethal(ledger: CommanderDamageLedger) -> bool {
    ledger.dealt >= ledger.lethal_threshold
}

pub open spec fn apply_commander_damage(
    ledger: CommanderDamageLedger,
    delta: nat,
) -> CommanderDamageLedger {
    CommanderDamageLedger {
        dealt: ledger.dealt + delta,
        lethal_threshold: ledger.lethal_threshold,
    }
}

pub proof fn lemma_commander_damage_monotone_and_lethal(
    ledger: CommanderDamageLedger,
    delta: nat,
)
    requires
        ledger.lethal_threshold == 21,
    ensures
        apply_commander_damage(ledger, delta).dealt >= ledger.dealt,
        is_commander_lethal(ledger) ==> is_commander_lethal(apply_commander_damage(ledger, delta)),
        ledger.dealt + delta >= 21 ==> is_commander_lethal(apply_commander_damage(ledger, delta)),
{
}

pub struct LoopGuardState {
    pub iterations: nat,
    pub max_iterations: nat,
    pub declared_draw: bool,
}

pub open spec fn loop_inv(s: LoopGuardState) -> bool {
    s.iterations <= s.max_iterations
        && (s.declared_draw ==> s.iterations == s.max_iterations)
}

pub open spec fn loop_step(s: LoopGuardState) -> LoopGuardState {
    if s.iterations < s.max_iterations {
        LoopGuardState {
            iterations: s.iterations + 1,
            max_iterations: s.max_iterations,
            declared_draw: s.iterations + 1 == s.max_iterations,
        }
    } else {
        LoopGuardState {
            iterations: s.max_iterations,
            max_iterations: s.max_iterations,
            declared_draw: true,
        }
    }
}

pub proof fn lemma_loop_guard_bounded_and_terminates(s: LoopGuardState)
    requires
        loop_inv(s),
    ensures
        loop_inv(loop_step(s)),
        s.iterations < s.max_iterations ==>
            (s.max_iterations - loop_step(s).iterations) < (s.max_iterations - s.iterations),
        s.iterations == s.max_iterations ==> loop_step(s).declared_draw,
{
}

} // verus!
