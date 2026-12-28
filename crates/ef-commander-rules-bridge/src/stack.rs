//! APNAP LIFO stack, triggered/activated abilities, counterspells, fizzles, and board wipes.
//!
//! Aligns with `ef_mtg_rules::{AbilityId, CardDefId, ObjectId, PlayerId, TurnOrder}` and
//! implements:
//! - CR 603.3b Active Player -> Non-Active Player (APNAP) trigger ordering
//! - CR 602 activated ability descriptors (tap, mana, sacrifice, planeswalker loyalty)
//! - CR 608.2b fizzle check (all targets illegal on resolution -> countered by game rules)
//! - Counterspells removing target stack entries to graveyard or triggering CR 903.9a
//! - Global board wipes destroying or exiling matching battlefield permanents

use ef_mtg_rules::{AbilityId, CardDefId, ObjectId, PlayerId, TurnOrder};
use serde::{Deserialize, Serialize};

/// Reference to a target chosen when casting a spell or putting an ability on the stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetRef {
    /// Targets a battlefield permanent.
    Permanent(ObjectId),
    /// Targets a player.
    Player(PlayerId),
    /// Targets a spell or ability currently on the stack.
    StackItem(ObjectId),
}

/// High-level deterministic effect payload executed when a [`StackEntry`] resolves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackEffect {
    /// Resolves a permanent spell onto the battlefield under its controller.
    EnterBattlefieldPermanent {
        /// Display name.
        name: String,
        /// Whether it enters as a creature.
        is_creature: bool,
        /// Optional `(power, toughness)`.
        power_toughness: Option<(i32, i32)>,
        /// Whether it is a commander.
        is_commander: bool,
    },
    /// Counters the targeted spell on the stack (CR 701.5).
    CounterSpell,
    /// Destroys the targeted permanent (respects indestructible).
    DestroyTarget,
    /// Exiles the targeted permanent (bypasses indestructible; triggers CR 903.9a if commander).
    ExileTarget,
    /// Deals non-combat damage to the targeted player or creature.
    DealDamage {
        /// Damage amount.
        amount: u32,
    },
    /// Gives target player poison counters.
    GivePoison {
        /// Poison counter count.
        amount: u32,
    },
    /// Destroys all creatures on the battlefield (respecting indestructible).
    BoardWipeCreatures,
    /// Exiles all creatures on the battlefield (triggers CR 903.9a for commanders).
    ExileAllCreatures,
    /// Controller draws `count` cards.
    DrawCards {
        /// Card count.
        count: u32,
    },
    /// Controller becomes the Monarch (CR 724.1).
    BecomeMonarch,
    /// Controller takes the Initiative (CR 725.2).
    TakeInitiative,
    /// Controller gains life.
    GainLife {
        /// Life amount.
        amount: u32,
    },
    /// Planeswalker loyalty ability resolution note.
    LoyaltyEffect {
        /// Planeswalker object ID.
        planeswalker: ObjectId,
        /// Ability effect description.
        effect_label: String,
    },
    /// Custom/narrative effect with a descriptive label.
    Custom {
        /// Human-readable effect summary.
        label: String,
    },
}

/// Classification of an entry residing on the [`StackEngine`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackEntryKind {
    /// Spell cast from hand, command zone, graveyard, or exile.
    Spell {
        /// Backing card definition ID.
        card_def_id: CardDefId,
        /// Whether this spell is the owner's commander.
        is_commander: bool,
        /// Spell owner (for graveyard/command-zone routing).
        owner: PlayerId,
    },
    /// Triggered ability placed in APNAP order (CR 603.3b).
    TriggeredAbility {
        /// Source object that generated the trigger.
        source: ObjectId,
        /// Ability identifier.
        ability_id: AbilityId,
        /// Event timing label (e.g. "enters_battlefield", "dies").
        timing: String,
    },
    /// Activated ability (mana/tap/sacrifice/loyalty).
    ActivatedAbility {
        /// Source object that generated the ability.
        source: ObjectId,
        /// Ability identifier.
        ability_id: AbilityId,
        /// Activation summary label.
        label: String,
    },
}

/// Single deterministic entry on the [`StackEngine`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackEntry {
    /// Unique object ID on the stack.
    pub id: ObjectId,
    /// Player who controls this stack entry.
    pub controller: PlayerId,
    /// Entry classification.
    pub kind: StackEntryKind,
    /// Targets locked when cast or placed on stack.
    pub targets: Vec<TargetRef>,
    /// Effect executed on resolution.
    pub effect: StackEffect,
}

impl StackEntry {
    /// Returns `true` if this entry requires at least one target to remain legal on resolution.
    #[must_use]
    pub fn is_targeted(&self) -> bool {
        !self.targets.is_empty()
    }
}

/// Pending triggered ability awaiting CR 603.3b APNAP ordering onto the stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueuedTrigger {
    /// Source permanent or object ID.
    pub source: ObjectId,
    /// Player controlling the trigger.
    pub controller: PlayerId,
    /// Ability identifier.
    pub ability_id: AbilityId,
    /// Timing label.
    pub timing: String,
    /// Deterministic ordering hint within the same controller's simultaneous triggers.
    pub order_hint: u32,
    /// Targets chosen for the trigger.
    pub targets: Vec<TargetRef>,
    /// Trigger effect payload.
    pub effect: StackEffect,
}

/// Outcome of resolving or popping a [`StackEntry`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackPopOutcome {
    /// Stack was empty; nothing resolved.
    Empty,
    /// Entry had targets and all of them were illegal on resolution (CR 608.2b).
    Fizzled {
        /// Fizzled stack entry.
        entry: StackEntry,
    },
    /// Entry resolved with at least one legal target (or no targets).
    Resolved {
        /// Resolved stack entry.
        entry: StackEntry,
        /// Targets that were still legal at resolution time.
        legal_targets: Vec<TargetRef>,
    },
}

/// LIFO stack engine supporting APNAP trigger ordering, countering, and fizzling.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackEngine {
    entries: Vec<StackEntry>,
    next_id: u64,
}

impl Default for StackEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl StackEngine {
    /// Creates an empty stack engine.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
            next_id: 900_000,
        }
    }

    /// Allocates the next unique stack object ID.
    pub fn alloc_id(&mut self) -> ObjectId {
        let id = ObjectId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    /// Pushes a pre-constructed entry onto the top of the stack.
    pub fn push(&mut self, entry: StackEntry) -> ObjectId {
        let id = entry.id;
        self.entries.push(entry);
        id
    }

    /// Orders simultaneous triggers in CR 603.3b APNAP order and pushes them onto the stack.
    ///
    /// Returns the pushed entries in **push order** (active player bottom-most, last
    /// non-active player top-most and first to resolve).
    pub fn push_triggers_apnap(
        &mut self,
        turn_order: &TurnOrder,
        triggers: Vec<QueuedTrigger>,
    ) -> Vec<StackEntry> {
        let apnap = turn_order.apnap_order();
        let mut ranked: Vec<(usize, QueuedTrigger)> = triggers
            .into_iter()
            .filter_map(|t| {
                let rank = apnap.iter().position(|&p| p == t.controller)?;
                Some((rank, t))
            })
            .collect();

        ranked.sort_by_key(|(rank, t)| (*rank, t.order_hint, t.source, t.ability_id));

        let mut pushed = Vec::with_capacity(ranked.len());
        for (_, trigger) in ranked {
            let entry = StackEntry {
                id: self.alloc_id(),
                controller: trigger.controller,
                kind: StackEntryKind::TriggeredAbility {
                    source: trigger.source,
                    ability_id: trigger.ability_id,
                    timing: trigger.timing,
                },
                targets: trigger.targets,
                effect: trigger.effect,
            };
            self.entries.push(entry.clone());
            pushed.push(entry);
        }
        pushed
    }

    /// Removes and returns a specific stack entry (used by counterspells, CR 701.5).
    pub fn remove_by_id(&mut self, id: ObjectId) -> Option<StackEntry> {
        let idx = self.entries.iter().position(|e| e.id == id)?;
        Some(self.entries.remove(idx))
    }

    /// Removes all stack entries controlled by `player` (CR 800.4a).
    pub fn remove_by_player(&mut self, player: PlayerId) -> Vec<StackEntry> {
        let mut removed = Vec::new();
        let mut kept = Vec::with_capacity(self.entries.len());
        for entry in self.entries.drain(..) {
            if entry.controller == player {
                removed.push(entry);
            } else {
                kept.push(entry);
            }
        }
        self.entries = kept;
        removed
    }

    /// Pops the top stack entry and checks CR 608.2b target legality.
    pub fn pop_checked<F>(&mut self, is_legal_target: F) -> StackPopOutcome
    where
        F: Fn(&StackEntry, TargetRef) -> bool,
    {
        let Some(entry) = self.entries.pop() else {
            return StackPopOutcome::Empty;
        };

        if entry.targets.is_empty() {
            return StackPopOutcome::Resolved {
                entry,
                legal_targets: Vec::new(),
            };
        }

        let legal_targets: Vec<TargetRef> = entry
            .targets
            .iter()
            .copied()
            .filter(|&target| is_legal_target(&entry, target))
            .collect();

        if legal_targets.is_empty() {
            StackPopOutcome::Fizzled { entry }
        } else {
            StackPopOutcome::Resolved {
                entry,
                legal_targets,
            }
        }
    }

    /// Returns `true` if `id` is currently on the stack.
    #[must_use]
    pub fn contains(&self, id: ObjectId) -> bool {
        self.entries.iter().any(|e| e.id == id)
    }

    /// Returns the top entry without removing it.
    #[must_use]
    pub fn peek(&self) -> Option<&StackEntry> {
        self.entries.last()
    }

    /// Iterates entries from top (next to resolve) to bottom.
    pub fn iter_top_down(&self) -> impl Iterator<Item = &StackEntry> {
        self.entries.iter().rev()
    }

    /// Returns the number of entries currently on the stack.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when the stack is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Finds the topmost stack entry matching `label` (CR 405, LIFO top-down).
    ///
    /// Matches spell `CardDefId` strings, numeric ability IDs, or activated ability
    /// summary labels using trimmed ASCII case-insensitive comparison.
    #[must_use]
    pub fn find_entry_by_name(&self, label: &str) -> Option<&StackEntry> {
        let needle = label.trim();
        if needle.is_empty() {
            return None;
        }
        self.iter_top_down()
            .find(|entry| stack_entry_matches_label(entry, needle))
    }

    /// Counts how many entries currently on the stack are controlled by `controller`.
    #[must_use]
    pub fn count_entries_for_controller(&self, controller: PlayerId) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.controller == controller)
            .count()
    }

    /// Asserts that a matching entry exists on the stack (CR 405), returning its
    /// [`ObjectId`] or a deterministic top-down diagnostic message on mismatch.
    pub fn assert_stack_entry_exists(&self, label: &str) -> Result<ObjectId, String> {
        if let Some(entry) = self.find_entry_by_name(label) {
            return Ok(entry.id);
        }
        let present: Vec<String> = self.iter_top_down().map(stack_entry_label).collect();
        Err(format!(
            "stack entry '{}' not found (top-down stack: [{}])",
            label.trim(),
            present.join(", ")
        ))
    }
}

/// Formats a stable display label for a [`StackEntry`] matching `ef-mtg-rules` diagnostics.
#[must_use]
pub fn stack_entry_label(entry: &StackEntry) -> String {
    match &entry.kind {
        StackEntryKind::Spell { card_def_id, .. } => card_def_id.as_str().to_owned(),
        StackEntryKind::TriggeredAbility { ability_id, .. } => ability_id.0.to_string(),
        StackEntryKind::ActivatedAbility {
            ability_id, label, ..
        } => {
            if label.is_empty() {
                ability_id.0.to_string()
            } else {
                label.clone()
            }
        }
    }
}

fn stack_entry_matches_label(entry: &StackEntry, needle: &str) -> bool {
    match &entry.kind {
        StackEntryKind::Spell { card_def_id, .. } => {
            card_def_id.as_str().eq_ignore_ascii_case(needle)
        }
        StackEntryKind::TriggeredAbility { ability_id, .. } => ability_id.0.to_string() == needle,
        StackEntryKind::ActivatedAbility {
            ability_id, label, ..
        } => ability_id.0.to_string() == needle || label.eq_ignore_ascii_case(needle),
    }
}
