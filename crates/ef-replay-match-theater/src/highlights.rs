//! Automatic highlight clip bookmarking for `.efreplay` timelines.

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_live_session::{ClientCommand, CommanderLiveSession};
use ef_format_ruleset_engine::{apply_ruleset_override, builtin_ruleset};
use ef_mtg_rules::{ObjectId, PlayerId, PlayerStatus, StackItemKind};
use serde::{Deserialize, Serialize};

use crate::schema::{ReplayCommandRecord, ReplayHeader};

/// Categories of key match moments automatically bookmarked on the replay timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HighlightKind {
    /// A commander was cast from the command zone.
    CommanderCast,
    /// Multiple permanents were swept off the battlefield in one resolution (or wipe spell).
    BoardWipe,
    /// Multiple responses/counters battled on the same stack window.
    CounterspellWar,
    /// Lethal combat or commander damage dealt to a defender.
    LethalCombat,
    /// A seated player was eliminated or conceded.
    PlayerEliminated,
    /// A PvPvE raccoon betrayal event or betrayal callout occurred.
    RaccoonBetrayal,
    /// Rule-0 lobby override active at match start or updated during the match.
    Rule0Override,
}

impl HighlightKind {
    /// Stable snake_case identifier suitable for analytics maps and HUD badges.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CommanderCast => "commander_cast",
            Self::BoardWipe => "board_wipe",
            Self::CounterspellWar => "counterspell_war",
            Self::LethalCombat => "lethal_combat",
            Self::PlayerEliminated => "player_eliminated",
            Self::RaccoonBetrayal => "raccoon_betrayal",
            Self::Rule0Override => "rule0_override",
        }
    }

    /// Short human-readable label for timeline pins.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::CommanderCast => "Commander Cast",
            Self::BoardWipe => "Board Wipe",
            Self::CounterspellWar => "Counterspell War",
            Self::LethalCombat => "Lethal Combat",
            Self::PlayerEliminated => "Player Eliminated",
            Self::RaccoonBetrayal => "Raccoon Betrayal",
            Self::Rule0Override => "Rule-0 Override",
        }
    }
}

/// A single bookmarked clip range on the replay timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HighlightMarker {
    /// Zero-based bookmark index in sorted timeline order.
    pub index: usize,
    /// Category of highlight event.
    pub kind: HighlightKind,
    /// Concise clip title.
    pub title: String,
    /// Descriptive caption summarizing what happened.
    pub summary: String,
    /// Turn number when the highlight began.
    pub turn_number: u32,
    /// Starting timeline frame index (inclusive).
    pub start_frame: usize,
    /// Ending timeline frame index (inclusive).
    pub end_frame: usize,
    /// Primary seat associated with the highlight, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_seat: Option<u8>,
    /// All seats involved in the highlight.
    #[serde(default)]
    pub affected_seats: Vec<u8>,
}

/// Lightweight per-frame snapshot captured during replay load for highlight scanning.
#[derive(Debug, Clone)]
pub(crate) struct FrameObservation {
    pub(crate) frame_idx: usize,
    pub(crate) turn_number: u32,
    pub(crate) battlefield_ids: BTreeSet<ObjectId>,
    pub(crate) stack_len: usize,
    pub(crate) stack_controllers: BTreeSet<PlayerId>,
    pub(crate) lives: BTreeMap<PlayerId, i32>,
    pub(crate) statuses: BTreeMap<PlayerId, PlayerStatus>,
    pub(crate) commander_damage_by_defender: BTreeMap<PlayerId, u32>,
    pub(crate) in_combat: bool,
}

impl FrameObservation {
    pub(crate) fn capture(session: &CommanderLiveSession, frame_idx: usize) -> Self {
        let state = &session.engine().state;
        let battlefield_ids = state.game.permanents.keys().copied().collect();
        let stack_len = state.game.stack.len();
        let stack_controllers = state
            .game
            .stack
            .iter_top_down()
            .filter(|item| matches!(item.kind, StackItemKind::Spell { .. }))
            .map(ef_mtg_rules::StackItem::controller)
            .collect();
        let lives = state
            .game
            .players
            .iter()
            .map(|(&pid, ps)| (pid, ps.life))
            .collect();
        let statuses = state
            .game
            .players
            .iter()
            .map(|(&pid, ps)| (pid, ps.status))
            .collect();
        let mut commander_damage_by_defender: BTreeMap<PlayerId, u32> = BTreeMap::new();
        for (&(defender, _cmdr_id), &dmg) in &state.game.commander_tracker.combat_damage {
            let entry = commander_damage_by_defender.entry(defender).or_insert(0);
            if dmg > *entry {
                *entry = dmg;
            }
        }
        let in_combat = !state.current_attackers.is_empty()
            || !state.current_blockers.is_empty()
            || matches!(session.phase(), ef_mtg_rules::Phase::Combat(_));
        Self {
            frame_idx,
            turn_number: session.turn_number(),
            battlefield_ids,
            stack_len,
            stack_controllers,
            lives,
            statuses,
            commander_damage_by_defender,
            in_combat,
        }
    }
}

/// Stateful scanner that collects [`HighlightMarker`] entries during the replay load pass.
#[derive(Debug, Default)]
pub(crate) struct HighlightScanner {
    markers: Vec<HighlightMarker>,
    counter_war_start: Option<(usize, u32, BTreeSet<u8>)>,
    last_counter_mention_frame: Option<usize>,
}

impl HighlightScanner {
    pub(crate) fn new(header: &ReplayHeader) -> Self {
        let mut scanner = Self::default();
        if header_has_rule0_override(header) {
            let base = builtin_ruleset(header.format);
            let badge_summary = apply_ruleset_override(&base, &header.rule0_override, 0, 0)
                .ok()
                .map(|eff| {
                    let labels: Vec<String> =
                        eff.rule0_diffs.into_iter().map(|d| d.summary).collect();
                    labels.join("; ")
                })
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Custom Rule-0 ruleset active at match start".to_owned());
            scanner.push(
                HighlightKind::Rule0Override,
                "Rule-0 Lobby Override".to_owned(),
                badge_summary,
                1,
                0,
                0,
                None,
                header
                    .seats
                    .iter()
                    .map(|s| u8::try_from(s.seat.0).unwrap_or(u8::MAX))
                    .collect(),
            );
        }
        scanner
    }

    pub(crate) fn observe_step(
        &mut self,
        prev: &FrameObservation,
        curr: &FrameObservation,
        record: &ReplayCommandRecord,
    ) {
        let summary_lower = record.summary.to_ascii_lowercase();
        let frame_idx = curr.frame_idx;
        let turn = curr.turn_number;
        let actor = record.seat;

        // 1. Rule-0 override command.
        if matches!(record.command, ClientCommand::UpdateLobbyRuleset { .. }) {
            self.push(
                HighlightKind::Rule0Override,
                "Rule-0 Override Updated".to_owned(),
                record.summary.clone(),
                turn,
                frame_idx,
                frame_idx,
                Some(actor),
                vec![actor],
            );
        }

        // 2. Commander cast.
        let is_commander_cast = matches!(
            record.command,
            ClientCommand::CastCommander { .. }
                | ClientCommand::AutoTapAndCast {
                    from_command_zone: true,
                    ..
                }
        ) || summary_lower.contains("casts commander")
            || summary_lower.contains("commander from the command zone");
        if is_commander_cast {
            self.push(
                HighlightKind::CommanderCast,
                format!("Seat {actor} Casts Commander"),
                record.summary.clone(),
                turn,
                frame_idx,
                frame_idx,
                Some(actor),
                vec![actor],
            );
        }

        // 3. Board wipe (3+ permanents removed in one command or explicit wipe keywords).
        let removed_count = prev
            .battlefield_ids
            .difference(&curr.battlefield_ids)
            .count();
        let is_wipe_keyword = contains_any(
            &summary_lower,
            &[
                "board wipe",
                "wrath of god",
                "damnation",
                "farewell",
                "day of judgment",
                "blasphemous act",
                "cyclonic rift",
                "destroy all",
                "exile all",
                "sweep",
            ],
        );
        if removed_count >= 3 || is_wipe_keyword {
            let caption = if removed_count >= 3 {
                format!("{removed_count} permanents cleared - {}", record.summary)
            } else {
                record.summary.clone()
            };
            self.push(
                HighlightKind::BoardWipe,
                "Board Wipe!".to_owned(),
                caption,
                turn,
                prev.frame_idx,
                frame_idx,
                Some(actor),
                vec![actor],
            );
        }

        // 4. Counterspell war (stack depth >= 2 with 2+ distinct controllers, or consecutive counters).
        let is_counter_keyword = contains_any(
            &summary_lower,
            &[
                "counterspell",
                "negate",
                "force of will",
                "swan song",
                "fierce guardianship",
                "counters ",
                "countered",
                "counter target",
            ],
        );
        let stack_war_active = curr.stack_len >= 2 && curr.stack_controllers.len() >= 2;
        if stack_war_active {
            let seats_involved: BTreeSet<u8> = curr
                .stack_controllers
                .iter()
                .map(|p| u8::try_from(p.0).unwrap_or(u8::MAX))
                .collect();
            if let Some((_, _, ref mut existing)) = self.counter_war_start {
                existing.extend(seats_involved);
            } else {
                self.counter_war_start = Some((frame_idx, turn, seats_involved));
            }
        } else if let Some((start_f, start_turn, seats)) = self.counter_war_start.take() {
            let affected: Vec<u8> = seats.into_iter().collect();
            self.push(
                HighlightKind::CounterspellWar,
                "Stack Interaction War".to_owned(),
                format!("Multi-player stack battle resolved (frames {start_f}..={frame_idx})"),
                start_turn,
                start_f,
                frame_idx,
                Some(actor),
                affected,
            );
        }

        if is_counter_keyword {
            if let Some(prev_f) = self.last_counter_mention_frame
                && frame_idx <= prev_f.saturating_add(4)
                && self.counter_war_start.is_none()
            {
                let already_marked = self
                    .markers
                    .iter()
                    .any(|m| m.kind == HighlightKind::CounterspellWar && m.start_frame == prev_f);
                if !already_marked {
                    self.push(
                        HighlightKind::CounterspellWar,
                        "Counterspell War".to_owned(),
                        format!("Back-to-back counters - {}", record.summary),
                        turn,
                        prev_f,
                        frame_idx,
                        Some(actor),
                        vec![actor],
                    );
                }
            }
            self.last_counter_mention_frame = Some(frame_idx);
        }

        // 5. Lethal combat & player eliminations.
        let mut lethal_defenders: Vec<u8> = Vec::new();
        let mut eliminated_seats: Vec<u8> = Vec::new();
        for (&pid, &curr_life) in &curr.lives {
            let prev_life = prev.lives.get(&pid).copied().unwrap_or(curr_life);
            let seat_idx = u8::try_from(pid.0).unwrap_or(u8::MAX);
            let prev_cmdr = prev
                .commander_damage_by_defender
                .get(&pid)
                .copied()
                .unwrap_or(0);
            let curr_cmdr = curr
                .commander_damage_by_defender
                .get(&pid)
                .copied()
                .unwrap_or(0);
            let life_drop = prev_life.saturating_sub(curr_life);
            let crossed_zero_in_combat = (prev.in_combat || curr.in_combat)
                && prev_life > 0
                && curr_life <= 0
                && life_drop > 0;
            let big_combat_swing = (prev.in_combat || curr.in_combat) && life_drop >= 10;
            let lethal_cmdr_dmg = prev_cmdr < 21 && curr_cmdr >= 21;

            if crossed_zero_in_combat || lethal_cmdr_dmg || big_combat_swing {
                lethal_defenders.push(seat_idx);
            }

            let was_active = prev
                .statuses
                .get(&pid)
                .is_none_or(|s| matches!(s, PlayerStatus::Active));
            let now_lost = curr
                .statuses
                .get(&pid)
                .is_some_and(|s| !matches!(s, PlayerStatus::Active));
            if was_active && now_lost {
                eliminated_seats.push(seat_idx);
            }
        }

        if !lethal_defenders.is_empty()
            || ((prev.in_combat || curr.in_combat) && summary_lower.contains("lethal"))
        {
            let mut affected = lethal_defenders;
            affected.push(actor);
            affected.sort_unstable();
            affected.dedup();
            self.push(
                HighlightKind::LethalCombat,
                "Lethal Combat Blow".to_owned(),
                record.summary.clone(),
                turn,
                prev.frame_idx,
                frame_idx,
                Some(actor),
                affected,
            );
        }

        if !eliminated_seats.is_empty() || matches!(record.command, ClientCommand::Concede) {
            if eliminated_seats.is_empty() {
                eliminated_seats.push(actor);
            }
            eliminated_seats.sort_unstable();
            eliminated_seats.dedup();
            let primary = eliminated_seats.first().copied().or(Some(actor));
            self.push(
                HighlightKind::PlayerEliminated,
                format!("Seat {} Eliminated", primary.unwrap_or(actor)),
                record.summary.clone(),
                turn,
                frame_idx,
                frame_idx,
                primary,
                eliminated_seats,
            );
        }

        // 6. Raccoon betrayal callouts / PvPvE betrayal events.
        let is_betrayal = match &record.command {
            ClientCommand::ChatEmote { emote_id, message } => {
                let id_l = emote_id.to_ascii_lowercase();
                let msg_l = message.to_ascii_lowercase();
                id_l.contains("betray")
                    || id_l.contains("raccoon")
                    || msg_l.contains("raccoon betrayal")
                    || (msg_l.contains("raccoon") && msg_l.contains("betray"))
                    || msg_l.contains("backstab")
            }
            _ => {
                (summary_lower.contains("raccoon") && summary_lower.contains("betray"))
                    || summary_lower.contains("raccoon betrayal")
                    || summary_lower.contains("backstab")
            }
        };
        if is_betrayal {
            self.push(
                HighlightKind::RaccoonBetrayal,
                "Raccoon Betrayal!".to_owned(),
                record.summary.clone(),
                turn,
                frame_idx,
                frame_idx,
                Some(actor),
                vec![actor],
            );
        }
    }

    pub(crate) fn finish(mut self, last_frame_idx: usize) -> Vec<HighlightMarker> {
        if let Some((start_f, start_turn, seats)) = self.counter_war_start.take() {
            let affected: Vec<u8> = seats.into_iter().collect();
            self.push(
                HighlightKind::CounterspellWar,
                "Stack Interaction War".to_owned(),
                format!("Multi-player stack battle active through frame {last_frame_idx}"),
                start_turn,
                start_f,
                last_frame_idx,
                affected.first().copied(),
                affected,
            );
        }

        self.markers.sort_by_key(|m| (m.start_frame, m.kind));
        for (idx, marker) in self.markers.iter_mut().enumerate() {
            marker.index = idx;
        }
        self.markers
    }

    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        kind: HighlightKind,
        title: String,
        summary: String,
        turn_number: u32,
        start_frame: usize,
        end_frame: usize,
        primary_seat: Option<u8>,
        affected_seats: Vec<u8>,
    ) {
        self.markers.push(HighlightMarker {
            index: 0,
            kind,
            title,
            summary,
            turn_number,
            start_frame,
            end_frame,
            primary_seat,
            affected_seats,
        });
    }
}

fn header_has_rule0_override(header: &ReplayHeader) -> bool {
    let ov = &header.rule0_override;
    ov.disable_banlist
        || !ov.unbanned_cards.is_empty()
        || !ov.house_banned_cards.is_empty()
        || !ov.house_restricted_cards.is_empty()
        || ov.enforce_color_identity.is_some()
        || ov.hybrid_counts_as_either_color.is_some()
        || ov.allow_planeswalker_commander.is_some()
        || ov.allow_any_creature_commander.is_some()
        || ov.copy_limit_override.is_some()
        || ov.unlimited_copies
        || ov.min_deck_size_override.is_some()
        || ov.max_deck_size_override.is_some()
        || ov.starting_life_override.is_some()
        || ov.max_mana_value_override.is_some()
        || ov.free_commander_tax_override.is_some()
        || ov.custom_label.is_some()
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}

#[cfg(test)]
mod tests {
    use ef_commander_live_session::{DeckId, SeatConfig, SeatRole};
    use ef_format_ruleset_engine::{FormatId, LobbyRulesetOverride};
    use ef_mtg_rules::{LossReason, Phase};

    use super::*;

    fn test_header() -> ReplayHeader {
        ReplayHeader {
            version: 1,
            room_id: "unit".to_owned(),
            room_name: "Unit".to_owned(),
            format: FormatId::Commander,
            seed: 1,
            seats: vec![
                SeatConfig {
                    seat: PlayerId(0),
                    display_name: "A".to_owned(),
                    role: SeatRole::Human,
                    deck: DeckId::AstralExpress,
                },
                SeatConfig {
                    seat: PlayerId(1),
                    display_name: "B".to_owned(),
                    role: SeatRole::Human,
                    deck: DeckId::BelobogCitadel,
                },
            ],
            rule0_override: LobbyRulesetOverride::none(),
            effective_ruleset_hash: 0,
            starting_life: 40,
            chess_clock_secs: 0,
            custom_decks: Vec::new(),
        }
    }

    fn base_obs(frame_idx: usize, turn_number: u32) -> FrameObservation {
        FrameObservation {
            frame_idx,
            turn_number,
            battlefield_ids: BTreeSet::new(),
            stack_len: 0,
            stack_controllers: BTreeSet::new(),
            lives: BTreeMap::from([(PlayerId(0), 40), (PlayerId(1), 40)]),
            statuses: BTreeMap::from([
                (PlayerId(0), PlayerStatus::Active),
                (PlayerId(1), PlayerStatus::Active),
            ]),
            commander_damage_by_defender: BTreeMap::new(),
            in_combat: false,
        }
    }

    fn dummy_rec(seq: u64, seat: u8, summary: &str) -> ReplayCommandRecord {
        ReplayCommandRecord {
            seq,
            seat,
            command: ClientCommand::PassPriority,
            state_digest_after: seq,
            turn_number: 4,
            phase: Phase::PrecombatMain,
            summary: summary.to_owned(),
        }
    }

    #[test]
    fn state_delta_detects_board_wipe_counter_war_lethal_and_elim() {
        let mut scanner = HighlightScanner::new(&test_header());

        // Board wipe: 4 permanents removed in one command.
        let mut f0 = base_obs(0, 4);
        f0.battlefield_ids = [10, 11, 12, 13].into_iter().map(ObjectId).collect();
        let f1 = base_obs(1, 4);
        scanner.observe_step(&f0, &f1, &dummy_rec(1, 0, "Resolves sweep"));

        // Counterspell war: 2 spells on stack from 2 distinct controllers.
        let mut f2 = base_obs(2, 4);
        f2.stack_len = 2;
        f2.stack_controllers = [PlayerId(0), PlayerId(1)].into_iter().collect();
        scanner.observe_step(&f1, &f2, &dummy_rec(2, 1, "Response on stack"));
        let f3 = base_obs(3, 4);
        scanner.observe_step(&f2, &f3, &dummy_rec(3, 0, "Stack resolves"));

        // Lethal combat + commander damage >= 21 + player eliminated.
        let mut f4 = base_obs(4, 5);
        f4.in_combat = true;
        f4.lives.insert(PlayerId(1), 0);
        f4.commander_damage_by_defender.insert(PlayerId(1), 21);
        f4.statuses.insert(
            PlayerId(1),
            PlayerStatus::Lost(LossReason::LethalCommanderDamage(ObjectId(1))),
        );
        scanner.observe_step(&f3, &f4, &dummy_rec(4, 0, "Commander connects"));

        let markers = scanner.finish(4);
        let kinds: BTreeSet<HighlightKind> = markers.iter().map(|m| m.kind).collect();
        assert!(kinds.contains(&HighlightKind::BoardWipe));
        assert!(kinds.contains(&HighlightKind::CounterspellWar));
        assert!(kinds.contains(&HighlightKind::LethalCombat));
        assert!(kinds.contains(&HighlightKind::PlayerEliminated));
    }
}
