//! Post-game Commander stat sheet, 4x4 commander damage matrix, life curve, and FNV-1a digest.

use std::collections::BTreeMap;

use ef_commander_live_session::{ClientCommand, CommanderLiveSession, DeckId, fnv1a_64};
use ef_format_ruleset_engine::FormatId;
use ef_mtg_rules::{ObjectId, PlayerId, PlayerStatus};
use serde::{Deserialize, Serialize};

use crate::highlights::HighlightMarker;
use crate::schema::{ReplayCommandRecord, ReplayHeader};

/// Fixed dimension of the Commander damage matrix (`4x4` pod ceiling).
pub const MAX_MATRIX_SEATS: usize = 4;

/// Single non-zero entry inside [`CommanderDamageMatrix`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDamageMatrixEntry {
    /// Attacking commander owner seat index.
    pub attacker_seat: u8,
    /// Defending player seat index.
    pub defender_seat: u8,
    /// Commander object ID.
    pub commander_object_id: ObjectId,
    /// Commander display name.
    pub commander_name: String,
    /// Cumulative commander combat damage dealt (21 is lethal per CR 903.10a).
    pub damage: u32,
}

/// Fixed 4x4 Commander combat damage matrix indexed by seating slot `[attacker][defender]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDamageMatrix {
    /// Seat IDs corresponding to matrix slots `0..seats.len()`.
    pub seats: Vec<u8>,
    /// Cumulative commander damage matrix (`damage[attacker_slot][defender_slot]`).
    pub damage: [[u32; MAX_MATRIX_SEATS]; MAX_MATRIX_SEATS],
    /// Detailed per-commander breakdown for non-zero entries.
    #[serde(default)]
    pub entries: Vec<CommanderDamageMatrixEntry>,
}

impl CommanderDamageMatrix {
    /// Returns the cumulative commander damage dealt from `attacker_slot` to `defender_slot`.
    #[must_use]
    pub fn damage_between(&self, attacker_slot: usize, defender_slot: usize) -> u32 {
        if attacker_slot < MAX_MATRIX_SEATS && defender_slot < MAX_MATRIX_SEATS {
            self.damage[attacker_slot][defender_slot]
        } else {
            0
        }
    }
}

/// Highlighted MVP card for a seat or for the overall match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MvpCardHighlight {
    /// Card display name.
    pub name: String,
    /// Backing object ID when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_id: Option<u64>,
    /// Owning seat index.
    pub owner_seat: u8,
    /// Deterministic impact score used to rank MVP candidates.
    pub score: u32,
    /// Human-readable reason explaining why this card stood out.
    pub reason: String,
}

/// Life total recorded for one seat at a given turn checkpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatLifePoint {
    /// Seat index (`player.0`).
    pub seat: u8,
    /// Life total at the recorded turn.
    pub life: i32,
}

/// Life totals across all seats captured for one turn number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnLifePoint {
    /// 1-based turn number.
    pub turn_number: u32,
    /// Per-seat life totals in seating order.
    pub lives: Vec<SeatLifePoint>,
}

/// Comprehensive post-game statistics for one seated player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatAnalytics {
    /// Numeric seat index (`player.0`).
    pub seat: u8,
    /// Player identifier.
    pub player_id: PlayerId,
    /// Display name.
    pub display_name: String,
    /// Commander deck blueprint played.
    pub deck_id: DeckId,
    /// Total non-land spells cast (including commanders).
    pub spells_cast: u32,
    /// Total lands played from hand.
    pub lands_played: u32,
    /// Total times this seat cast its commander from the command zone.
    pub commander_casts: u32,
    /// Highest commander tax (in generic mana) paid on any single cast.
    pub max_commander_tax_paid: u32,
    /// Total damage dealt to opponents (life drops attributed to this seat + commander combat).
    pub total_damage_dealt: u32,
    /// Total commander combat damage dealt by this seat's commander(s).
    pub commander_damage_dealt: u32,
    /// Total commander combat damage taken by this seat.
    pub commander_damage_taken: u32,
    /// Number of turns survived.
    pub turns_survived: u32,
    /// Turn number when eliminated, or `None` if surviving at match end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eliminated_on_turn: Option<u32>,
    /// Final life total at match end.
    pub final_life: i32,
    /// Whether this seat won the match.
    pub is_winner: bool,
    /// Top impact card for this seat, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mvp_card: Option<MvpCardHighlight>,
}

/// Full deterministic post-game Commander stat sheet for a replay match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostGameAnalytics {
    /// Room identifier from the replay header.
    pub room_id: String,
    /// Format ruleset identifier.
    pub format: FormatId,
    /// Final turn number reached.
    pub total_turns: u32,
    /// Total commands executed in the replay.
    pub total_commands: usize,
    /// Winning player ID, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winner: Option<PlayerId>,
    /// Winning seat index, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winner_seat: Option<u8>,
    /// Per-seat stat breakdown in seating order.
    pub seats: Vec<SeatAnalytics>,
    /// Fixed 4x4 commander combat damage matrix.
    pub commander_damage_matrix: CommanderDamageMatrix,
    /// Per-turn life total curve across all seats.
    pub life_curve: Vec<TurnLifePoint>,
    /// Highest-impact card across the entire match, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mvp_card: Option<MvpCardHighlight>,
    /// Count of bookmarked highlights keyed by `HighlightKind::as_str()`.
    pub highlight_counts: BTreeMap<String, usize>,
    /// Deterministic FNV-1a 64-bit digest covering all fields of this stat sheet.
    pub analytics_digest: u64,
}

#[derive(Serialize)]
struct AnalyticsDigestPayload<'a> {
    room_id: &'a str,
    format: FormatId,
    total_turns: u32,
    total_commands: usize,
    winner: Option<PlayerId>,
    winner_seat: Option<u8>,
    seats: &'a [SeatAnalytics],
    commander_damage_matrix: &'a CommanderDamageMatrix,
    life_curve: &'a [TurnLifePoint],
    mvp_card: &'a Option<MvpCardHighlight>,
    highlight_counts: &'a BTreeMap<String, usize>,
}

/// Recomputes the deterministic FNV-1a 64-bit digest for a [`PostGameAnalytics`] struct.
#[must_use]
pub fn compute_analytics_digest(analytics: &PostGameAnalytics) -> u64 {
    let payload = AnalyticsDigestPayload {
        room_id: &analytics.room_id,
        format: analytics.format,
        total_turns: analytics.total_turns,
        total_commands: analytics.total_commands,
        winner: analytics.winner,
        winner_seat: analytics.winner_seat,
        seats: &analytics.seats,
        commander_damage_matrix: &analytics.commander_damage_matrix,
        life_curve: &analytics.life_curve,
        mvp_card: &analytics.mvp_card,
        highlight_counts: &analytics.highlight_counts,
    };
    let bytes = serde_json::to_vec(&payload).unwrap_or_default();
    fnv1a_64(&bytes)
}

#[derive(Debug, Default)]
struct CardScoreTracker {
    name: String,
    object_id: u64,
    owner_seat: u8,
    casts: u32,
    damage: u32,
    is_commander: bool,
}

impl CardScoreTracker {
    fn score(&self) -> u32 {
        let base = if self.is_commander { 2 } else { 1 };
        self.casts
            .saturating_mul(3)
            .saturating_add(self.damage.saturating_mul(2))
            .saturating_add(base)
    }

    fn reason(&self) -> String {
        if self.damage > 0 {
            format!("{} cast(s), {} commander damage", self.casts, self.damage)
        } else if self.is_commander {
            format!("Commander deployed {} time(s)", self.casts)
        } else {
            format!("Played {} time(s)", self.casts)
        }
    }
}

/// Incremental accumulator used during replay load to build [`PostGameAnalytics`].
#[derive(Debug)]
pub(crate) struct AnalyticsAccumulator {
    room_id: String,
    format: FormatId,
    seat_order: Vec<PlayerId>,
    spells_cast: BTreeMap<PlayerId, u32>,
    lands_played: BTreeMap<PlayerId, u32>,
    commander_casts: BTreeMap<PlayerId, u32>,
    max_commander_tax_paid: BTreeMap<PlayerId, u32>,
    total_damage_dealt: BTreeMap<PlayerId, u32>,
    eliminated_on_turn: BTreeMap<PlayerId, u32>,
    life_curve: BTreeMap<u32, Vec<SeatLifePoint>>,
    card_scores: BTreeMap<ObjectId, CardScoreTracker>,
    prev_lives: BTreeMap<PlayerId, i32>,
}

impl AnalyticsAccumulator {
    pub(crate) fn new(header: &ReplayHeader, initial_session: &CommanderLiveSession) -> Self {
        let seat_order: Vec<PlayerId> = header.seats.iter().map(|s| s.seat).collect();
        let mut prev_lives = BTreeMap::new();
        for &pid in &seat_order {
            let life = initial_session
                .engine()
                .state
                .game
                .players
                .get(&pid)
                .map_or(header.starting_life, |p| p.life);
            let _ = prev_lives.insert(pid, life);
        }

        let mut acc = Self {
            room_id: header.room_id.clone(),
            format: header.format,
            seat_order,
            spells_cast: BTreeMap::new(),
            lands_played: BTreeMap::new(),
            commander_casts: BTreeMap::new(),
            max_commander_tax_paid: BTreeMap::new(),
            total_damage_dealt: BTreeMap::new(),
            eliminated_on_turn: BTreeMap::new(),
            life_curve: BTreeMap::new(),
            card_scores: BTreeMap::new(),
            prev_lives,
        };
        acc.record_life_curve(initial_session);
        acc
    }

    pub(crate) fn observe_command(
        &mut self,
        prev_active_pid: PlayerId,
        prev_commander_tax: u32,
        curr_session: &CommanderLiveSession,
        record: &ReplayCommandRecord,
    ) {
        let actor_pid = PlayerId(u32::from(record.seat));
        let actor_seat = record.seat;
        let turn = curr_session.turn_number();

        match &record.command {
            ClientCommand::PlayLand { .. } => {
                let entry = self.lands_played.entry(actor_pid).or_insert(0);
                *entry = entry.saturating_add(1);
            }
            ClientCommand::CastSpell { object_id, .. } => {
                let entry = self.spells_cast.entry(actor_pid).or_insert(0);
                *entry = entry.saturating_add(1);
                self.bump_card_cast(curr_session, *object_id, actor_seat, false);
            }
            ClientCommand::CastCommander { object_id, .. } => {
                let spells = self.spells_cast.entry(actor_pid).or_insert(0);
                *spells = spells.saturating_add(1);
                let casts = self.commander_casts.entry(actor_pid).or_insert(0);
                *casts = casts.saturating_add(1);
                let max_tax = self.max_commander_tax_paid.entry(actor_pid).or_insert(0);
                if prev_commander_tax > *max_tax {
                    *max_tax = prev_commander_tax;
                }
                self.bump_card_cast(curr_session, *object_id, actor_seat, true);
            }
            ClientCommand::AutoTapAndCast {
                object_id,
                from_command_zone,
                ..
            } => {
                let spells = self.spells_cast.entry(actor_pid).or_insert(0);
                *spells = spells.saturating_add(1);
                if *from_command_zone {
                    let casts = self.commander_casts.entry(actor_pid).or_insert(0);
                    *casts = casts.saturating_add(1);
                    let max_tax = self.max_commander_tax_paid.entry(actor_pid).or_insert(0);
                    if prev_commander_tax > *max_tax {
                        *max_tax = prev_commander_tax;
                    }
                }
                self.bump_card_cast(curr_session, *object_id, actor_seat, *from_command_zone);
            }
            _ => {}
        }

        // Attribute non-self life drops to the active player (combat) or command actor (burn/loss).
        let active_pid = prev_active_pid;
        for &pid in &self.seat_order {
            let curr_life = curr_session
                .engine()
                .state
                .game
                .players
                .get(&pid)
                .map_or(0, |p| p.life);
            let prev_life = self.prev_lives.get(&pid).copied().unwrap_or(curr_life);
            if curr_life < prev_life {
                let drop = u32::try_from(prev_life.saturating_sub(curr_life)).unwrap_or(0);
                let dealer = if active_pid != pid {
                    active_pid
                } else {
                    actor_pid
                };
                if dealer != pid {
                    let dealt = self.total_damage_dealt.entry(dealer).or_insert(0);
                    *dealt = dealt.saturating_add(drop);
                }
            }
            let _ = self.prev_lives.insert(pid, curr_life);

            if !self.eliminated_on_turn.contains_key(&pid)
                && let Some(ps) = curr_session.engine().state.game.players.get(&pid)
                && !matches!(ps.status, PlayerStatus::Active)
            {
                let _ = self.eliminated_on_turn.insert(pid, turn);
            }
        }

        self.record_life_curve(curr_session);
    }

    fn bump_card_cast(
        &mut self,
        session: &CommanderLiveSession,
        object_id: ObjectId,
        owner_seat: u8,
        is_commander: bool,
    ) {
        let name = session
            .engine()
            .state
            .objects
            .get(&object_id)
            .map_or_else(|| format!("Card #{}", object_id.0), |m| m.name.clone());
        let tracker = self
            .card_scores
            .entry(object_id)
            .or_insert_with(|| CardScoreTracker {
                name,
                object_id: object_id.0,
                owner_seat,
                casts: 0,
                damage: 0,
                is_commander,
            });
        tracker.casts = tracker.casts.saturating_add(1);
        tracker.is_commander |= is_commander;
    }

    fn record_life_curve(&mut self, session: &CommanderLiveSession) {
        let turn = session.turn_number();
        let lives = self
            .seat_order
            .iter()
            .map(|&pid| SeatLifePoint {
                seat: u8::try_from(pid.0).unwrap_or(u8::MAX),
                life: session
                    .engine()
                    .state
                    .game
                    .players
                    .get(&pid)
                    .map_or(0, |p| p.life),
            })
            .collect();
        let _ = self.life_curve.insert(turn, lives);
    }

    pub(crate) fn finish(
        mut self,
        header: &ReplayHeader,
        final_session: &CommanderLiveSession,
        total_commands: usize,
        winner: Option<PlayerId>,
        highlights: &[HighlightMarker],
    ) -> PostGameAnalytics {
        let total_turns = final_session.turn_number().max(1);
        let winner_seat = winner.map(|p| u8::try_from(p.0).unwrap_or(u8::MAX));

        // Build 4x4 commander damage matrix from authoritative commander tracker.
        let mut slot_of: BTreeMap<PlayerId, usize> = BTreeMap::new();
        let mut matrix_seats = Vec::with_capacity(self.seat_order.len());
        for (slot, &pid) in self.seat_order.iter().enumerate() {
            let _ = slot_of.insert(pid, slot);
            matrix_seats.push(u8::try_from(pid.0).unwrap_or(u8::MAX));
        }

        let mut damage = [[0u32; MAX_MATRIX_SEATS]; MAX_MATRIX_SEATS];
        let mut entries = Vec::new();
        let mut cmdr_dealt_by_pid: BTreeMap<PlayerId, u32> = BTreeMap::new();
        let mut cmdr_taken_by_pid: BTreeMap<PlayerId, u32> = BTreeMap::new();

        for (&(defender_pid, cmdr_obj_id), &dmg) in &final_session
            .engine()
            .state
            .game
            .commander_tracker
            .combat_damage
        {
            if dmg == 0 {
                continue;
            }
            let (attacker_pid, cmdr_name) = final_session
                .engine()
                .state
                .objects
                .get(&cmdr_obj_id)
                .map_or_else(
                    || (defender_pid, format!("Commander #{}", cmdr_obj_id.0)),
                    |m| (m.owner, m.name.clone()),
                );
            let attacker_seat = u8::try_from(attacker_pid.0).unwrap_or(u8::MAX);
            let defender_seat = u8::try_from(defender_pid.0).unwrap_or(u8::MAX);

            if let (Some(&a_slot), Some(&d_slot)) =
                (slot_of.get(&attacker_pid), slot_of.get(&defender_pid))
                && a_slot < MAX_MATRIX_SEATS
                && d_slot < MAX_MATRIX_SEATS
            {
                damage[a_slot][d_slot] = damage[a_slot][d_slot].saturating_add(dmg);
            }

            let dealt = cmdr_dealt_by_pid.entry(attacker_pid).or_insert(0);
            *dealt = dealt.saturating_add(dmg);
            let taken = cmdr_taken_by_pid.entry(defender_pid).or_insert(0);
            *taken = taken.saturating_add(dmg);

            let tracker = self
                .card_scores
                .entry(cmdr_obj_id)
                .or_insert_with(|| CardScoreTracker {
                    name: cmdr_name.clone(),
                    object_id: cmdr_obj_id.0,
                    owner_seat: attacker_seat,
                    casts: 0,
                    damage: 0,
                    is_commander: true,
                });
            tracker.damage = tracker.damage.saturating_add(dmg);
            tracker.is_commander = true;

            entries.push(CommanderDamageMatrixEntry {
                attacker_seat,
                defender_seat,
                commander_object_id: cmdr_obj_id,
                commander_name: cmdr_name,
                damage: dmg,
            });
        }
        entries.sort_by_key(|e| (e.attacker_seat, e.defender_seat, e.commander_object_id.0));

        // Seed commander fallback MVP candidates when no spells were cast yet.
        let mut seat_mvps: BTreeMap<u8, MvpCardHighlight> = BTreeMap::new();
        for tracker in self.card_scores.values() {
            let candidate = MvpCardHighlight {
                name: tracker.name.clone(),
                object_id: Some(tracker.object_id),
                owner_seat: tracker.owner_seat,
                score: tracker.score(),
                reason: tracker.reason(),
            };
            let replace = seat_mvps
                .get(&tracker.owner_seat)
                .is_none_or(|cur| candidate.score > cur.score);
            if replace {
                let _ = seat_mvps.insert(tracker.owner_seat, candidate);
            }
        }

        // Also include surviving permanents on the battlefield if a seat has no cast-tracked MVP.
        for &obj_id in final_session.engine().state.game.permanents.keys() {
            if let Some(meta) = final_session.engine().state.objects.get(&obj_id) {
                let owner_seat = u8::try_from(meta.owner.0).unwrap_or(u8::MAX);
                let is_cmdr = meta.commander_status == ef_mtg_rules::CommanderStatus::Commander;
                let _ = seat_mvps
                    .entry(owner_seat)
                    .or_insert_with(|| MvpCardHighlight {
                        name: meta.name.clone(),
                        object_id: Some(obj_id.0),
                        owner_seat,
                        score: if is_cmdr { 2 } else { 1 },
                        reason: "Board presence".to_owned(),
                    });
            }
        }

        let mut seats = Vec::with_capacity(header.seats.len());
        let mut overall_mvp: Option<MvpCardHighlight> = None;
        for seat_cfg in &header.seats {
            let pid = seat_cfg.seat;
            let seat_idx = u8::try_from(pid.0).unwrap_or(u8::MAX);
            let final_life = final_session
                .engine()
                .state
                .game
                .players
                .get(&pid)
                .map_or(0, |p| p.life);
            let eliminated_on_turn = self.eliminated_on_turn.get(&pid).copied();
            let turns_survived = eliminated_on_turn.unwrap_or(total_turns);
            let cmdr_dealt = cmdr_dealt_by_pid.get(&pid).copied().unwrap_or(0);
            let cmdr_taken = cmdr_taken_by_pid.get(&pid).copied().unwrap_or(0);
            let life_drop_damage = self.total_damage_dealt.get(&pid).copied().unwrap_or(0);
            let total_damage_dealt = life_drop_damage.max(cmdr_dealt);
            let mvp = seat_mvps.get(&seat_idx).cloned();

            if let Some(ref candidate) = mvp {
                let replace = overall_mvp
                    .as_ref()
                    .is_none_or(|cur| candidate.score > cur.score);
                if replace {
                    overall_mvp = Some(candidate.clone());
                }
            }

            seats.push(SeatAnalytics {
                seat: seat_idx,
                player_id: pid,
                display_name: seat_cfg.display_name.clone(),
                deck_id: seat_cfg.deck,
                spells_cast: self.spells_cast.get(&pid).copied().unwrap_or(0),
                lands_played: self.lands_played.get(&pid).copied().unwrap_or(0),
                commander_casts: self.commander_casts.get(&pid).copied().unwrap_or(0),
                max_commander_tax_paid: self.max_commander_tax_paid.get(&pid).copied().unwrap_or(0),
                total_damage_dealt,
                commander_damage_dealt: cmdr_dealt,
                commander_damage_taken: cmdr_taken,
                turns_survived,
                eliminated_on_turn,
                final_life,
                is_winner: winner == Some(pid),
                mvp_card: mvp,
            });
        }

        let life_curve: Vec<TurnLifePoint> = self
            .life_curve
            .into_iter()
            .map(|(turn_number, lives)| TurnLifePoint { turn_number, lives })
            .collect();

        let mut highlight_counts: BTreeMap<String, usize> = BTreeMap::new();
        for h in highlights {
            let entry = highlight_counts
                .entry(h.kind.as_str().to_owned())
                .or_insert(0);
            *entry = entry.saturating_add(1);
        }

        let mut analytics = PostGameAnalytics {
            room_id: self.room_id,
            format: self.format,
            total_turns,
            total_commands,
            winner,
            winner_seat,
            seats,
            commander_damage_matrix: CommanderDamageMatrix {
                seats: matrix_seats,
                damage,
                entries,
            },
            life_curve,
            mvp_card: overall_mvp,
            highlight_counts,
            analytics_digest: 0,
        };
        analytics.analytics_digest = compute_analytics_digest(&analytics);
        analytics
    }
}
