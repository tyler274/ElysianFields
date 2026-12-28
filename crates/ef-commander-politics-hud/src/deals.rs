//! Table deals, truce lifecycle, automatic expiry, and Oathbreaker reputation tracking.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::PoliticsHudError;

/// Category of multiplayer Commander deal proposed between two seats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DealKind {
    /// Mutual promise not to attack or target each other for `turns` turns.
    NonAggressionTruce { turns: u32 },
    /// Coordinated pact to pressure or remove a specific seat's threats.
    TargetRemovalPact { target_seat: u8 },
    /// Mutual agreement to allow card draw or symmetrical value without interference.
    MutualDrawPact,
    /// Table-agreed Rule 0 custom bargain.
    CustomRule0Deal { summary: String },
}

impl DealKind {
    /// Default duration in turns when a deal does not carry an explicit length.
    #[must_use]
    pub fn duration_turns(&self) -> Option<u32> {
        match self {
            Self::NonAggressionTruce { turns } => Some(*turns),
            Self::TargetRemovalPact { .. }
            | Self::MutualDrawPact
            | Self::CustomRule0Deal { .. } => None,
        }
    }

    /// Concise label for HUD rendering and hashing.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::NonAggressionTruce { turns } => format!("truce({turns}t)"),
            Self::TargetRemovalPact { target_seat } => format!("removal_pact(seat_{target_seat})"),
            Self::MutualDrawPact => "mutual_draw_pact".to_string(),
            Self::CustomRule0Deal { summary } => format!("rule0({summary})"),
        }
    }
}

/// Lifecycle state of a [`TableDeal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DealStatus {
    Pending,
    Active,
    Declined,
    Expired,
    Broken {
        violator_seat: u8,
        reason: String,
        turn: u32,
    },
}

impl DealStatus {
    /// Short state tag suitable for errors, HUD chips, and digests.
    #[must_use]
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Active => "active",
            Self::Declined => "declined",
            Self::Expired => "expired",
            Self::Broken { .. } => "broken",
        }
    }
}

/// Hostile table interaction checked against active non-aggression truces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PoliticsActionKind {
    Attack,
    Target,
}

impl PoliticsActionKind {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Attack => "attacked truce partner",
            Self::Target => "targeted truce partner",
        }
    }
}

/// A single political deal between a proposer and a counterparty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableDeal {
    pub id: u64,
    pub proposer_seat: u8,
    pub counterparty_seat: u8,
    pub kind: DealKind,
    pub status: DealStatus,
    pub proposed_turn: u32,
    pub accepted_turn: Option<u32>,
    pub expires_after_turn: Option<u32>,
}

impl TableDeal {
    /// Returns `true` if `seat_a` and `seat_b` are the two parties to this deal.
    #[must_use]
    pub fn involves_pair(&self, seat_a: u8, seat_b: u8) -> bool {
        (self.proposer_seat == seat_a && self.counterparty_seat == seat_b)
            || (self.proposer_seat == seat_b && self.counterparty_seat == seat_a)
    }

    /// Returns `true` if this deal is currently an active non-aggression truce.
    #[must_use]
    pub fn is_active_truce(&self) -> bool {
        self.status == DealStatus::Active
            && matches!(self.kind, DealKind::NonAggressionTruce { .. })
    }
}

/// Emitted whenever a seat violates an active deal before expiry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DealViolationEvent {
    pub deal_id: u64,
    pub violator_seat: u8,
    pub victim_seat: u8,
    pub reason: String,
    pub turn: u32,
}

/// Per-seat political reputation tracked across the match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatReputation {
    pub seat: u8,
    pub oathbreaker_badge: bool,
    pub broken_deals_count: u32,
    pub honored_deals_count: u32,
    pub active_deals_count: u32,
}

impl SeatReputation {
    #[must_use]
    pub fn new(seat: u8) -> Self {
        Self {
            seat,
            oathbreaker_badge: false,
            broken_deals_count: 0,
            honored_deals_count: 0,
            active_deals_count: 0,
        }
    }
}

/// Ledger owning all proposed/resolved deals and seat reputations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DealLedger {
    seat_count: u8,
    next_deal_id: u64,
    deals: Vec<TableDeal>,
    reputations: Vec<SeatReputation>,
}

fn has_control_or_invisible(text: &str) -> bool {
    text.chars().any(|ch| {
        ch.is_control()
            || matches!(
                ch,
                '\u{00AD}'
                    | '\u{061C}'
                    | '\u{180E}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2060}'..='\u{2069}'
                    | '\u{FEFF}'
            )
    })
}

impl DealLedger {
    /// Creates a new ledger for a `seat_count`-seat pod.
    #[must_use]
    pub fn new(seat_count: u8) -> Self {
        let reputations = (0..seat_count).map(SeatReputation::new).collect();
        Self {
            seat_count,
            next_deal_id: 1,
            deals: Vec::new(),
            reputations,
        }
    }

    fn validate_seat(&self, seat: u8) -> Result<(), PoliticsHudError> {
        if seat >= self.seat_count {
            return Err(PoliticsHudError::InvalidSeat {
                seat,
                seat_count: self.seat_count,
            });
        }
        Ok(())
    }

    fn refresh_active_counts(&mut self) {
        for rep in &mut self.reputations {
            rep.active_deals_count = 0;
        }
        for deal in &self.deals {
            if deal.status == DealStatus::Active {
                if let Some(rep) = self.reputations.get_mut(usize::from(deal.proposer_seat)) {
                    rep.active_deals_count = rep.active_deals_count.saturating_add(1);
                }
                if let Some(rep) = self
                    .reputations
                    .get_mut(usize::from(deal.counterparty_seat))
                {
                    rep.active_deals_count = rep.active_deals_count.saturating_add(1);
                }
            }
        }
    }

    /// Proposes a new deal from `proposer_seat` to `counterparty_seat` on `current_turn`.
    pub fn propose(
        &mut self,
        proposer_seat: u8,
        counterparty_seat: u8,
        kind: DealKind,
        current_turn: u32,
    ) -> Result<u64, PoliticsHudError> {
        self.validate_seat(proposer_seat)?;
        self.validate_seat(counterparty_seat)?;
        if proposer_seat == counterparty_seat {
            return Err(PoliticsHudError::SameSeat {
                seat: proposer_seat,
            });
        }
        match &kind {
            DealKind::NonAggressionTruce { turns } if *turns == 0 => {
                return Err(PoliticsHudError::InvalidTurnDuration { turns: 0 });
            }
            DealKind::TargetRemovalPact { target_seat } => {
                self.validate_seat(*target_seat)?;
            }
            DealKind::CustomRule0Deal { summary }
                if summary.trim().is_empty() || has_control_or_invisible(summary) =>
            {
                return Err(PoliticsHudError::EmptySummary);
            }
            _ => {}
        }

        let id = self.next_deal_id;
        let next_id = id
            .checked_add(1)
            .ok_or_else(|| PoliticsHudError::InvalidDealState {
                deal_id: id,
                status: "exhausted".to_string(),
                expected: "available_deal_id",
            })?;
        self.next_deal_id = next_id;
        self.deals.push(TableDeal {
            id,
            proposer_seat,
            counterparty_seat,
            kind,
            status: DealStatus::Pending,
            proposed_turn: current_turn,
            accepted_turn: None,
            expires_after_turn: None,
        });
        Ok(id)
    }

    /// Accepts a pending deal on behalf of its counterparty.
    pub fn accept(
        &mut self,
        deal_id: u64,
        actor_seat: u8,
        current_turn: u32,
    ) -> Result<&TableDeal, PoliticsHudError> {
        self.validate_seat(actor_seat)?;
        let idx = self.find_index(deal_id)?;
        let deal = &mut self.deals[idx];
        if deal.status != DealStatus::Pending {
            return Err(PoliticsHudError::InvalidDealState {
                deal_id,
                status: deal.status.tag().to_string(),
                expected: "pending",
            });
        }
        if deal.counterparty_seat != actor_seat {
            return Err(PoliticsHudError::NotDealCounterparty {
                deal_id,
                actor: actor_seat,
                expected: deal.counterparty_seat,
            });
        }
        deal.status = DealStatus::Active;
        deal.accepted_turn = Some(current_turn);
        if let Some(turns) = deal.kind.duration_turns() {
            deal.expires_after_turn = Some(current_turn.saturating_add(turns));
        }
        self.refresh_active_counts();
        Ok(&self.deals[idx])
    }

    /// Declines a pending deal on behalf of its counterparty.
    pub fn decline(
        &mut self,
        deal_id: u64,
        actor_seat: u8,
    ) -> Result<&TableDeal, PoliticsHudError> {
        self.validate_seat(actor_seat)?;
        let idx = self.find_index(deal_id)?;
        let deal = &mut self.deals[idx];
        if deal.status != DealStatus::Pending {
            return Err(PoliticsHudError::InvalidDealState {
                deal_id,
                status: deal.status.tag().to_string(),
                expected: "pending",
            });
        }
        if deal.counterparty_seat != actor_seat {
            return Err(PoliticsHudError::NotDealCounterparty {
                deal_id,
                actor: actor_seat,
                expected: deal.counterparty_seat,
            });
        }
        deal.status = DealStatus::Declined;
        Ok(&self.deals[idx])
    }

    /// Expires any active deals whose `expires_after_turn` is strictly before `current_turn`.
    /// Honoring parties receive `+1` on `honored_deals_count`.
    pub fn expire_for_turn(&mut self, current_turn: u32) -> Vec<u64> {
        let mut expired_ids = Vec::new();
        for deal in &mut self.deals {
            if deal.status == DealStatus::Active
                && let Some(expires_after) = deal.expires_after_turn
                && current_turn > expires_after
            {
                deal.status = DealStatus::Expired;
                expired_ids.push(deal.id);
                if let Some(rep) = self.reputations.get_mut(usize::from(deal.proposer_seat)) {
                    rep.honored_deals_count = rep.honored_deals_count.saturating_add(1);
                }
                if let Some(rep) = self
                    .reputations
                    .get_mut(usize::from(deal.counterparty_seat))
                {
                    rep.honored_deals_count = rep.honored_deals_count.saturating_add(1);
                }
            }
        }
        if !expired_ids.is_empty() {
            self.refresh_active_counts();
        }
        expired_ids
    }

    /// Explicitly marks an active deal as broken by `violator_seat`, applying `Oathbreaker`.
    pub fn break_deal(
        &mut self,
        deal_id: u64,
        violator_seat: u8,
        reason: impl Into<String>,
        current_turn: u32,
    ) -> Result<DealViolationEvent, PoliticsHudError> {
        self.validate_seat(violator_seat)?;
        let idx = self.find_index(deal_id)?;
        let deal = &mut self.deals[idx];
        if deal.status != DealStatus::Active {
            return Err(PoliticsHudError::InvalidDealState {
                deal_id,
                status: deal.status.tag().to_string(),
                expected: "active",
            });
        }
        if violator_seat != deal.proposer_seat && violator_seat != deal.counterparty_seat {
            return Err(PoliticsHudError::NotDealCounterparty {
                deal_id,
                actor: violator_seat,
                expected: deal.proposer_seat,
            });
        }
        let victim_seat = if violator_seat == deal.proposer_seat {
            deal.counterparty_seat
        } else {
            deal.proposer_seat
        };
        let reason_str = reason.into();
        deal.status = DealStatus::Broken {
            violator_seat,
            reason: reason_str.clone(),
            turn: current_turn,
        };
        if let Some(rep) = self.reputations.get_mut(usize::from(violator_seat)) {
            rep.oathbreaker_badge = true;
            rep.broken_deals_count = rep.broken_deals_count.saturating_add(1);
        }
        self.refresh_active_counts();
        Ok(DealViolationEvent {
            deal_id,
            violator_seat,
            victim_seat,
            reason: reason_str,
            turn: current_turn,
        })
    }

    /// Checks a hostile action (`Attack` / `Target`) against all active non-aggression truces.
    /// Any violated truce is marked `Broken` and stamps the actor with `Oathbreaker`.
    pub fn check_hostile_action(
        &mut self,
        actor_seat: u8,
        target_seat: u8,
        action: PoliticsActionKind,
        current_turn: u32,
    ) -> Result<Vec<DealViolationEvent>, PoliticsHudError> {
        self.validate_seat(actor_seat)?;
        self.validate_seat(target_seat)?;
        let mut events = Vec::new();
        for deal in &mut self.deals {
            if deal.is_active_truce() && deal.involves_pair(actor_seat, target_seat) {
                let not_expired = deal
                    .expires_after_turn
                    .is_none_or(|exp| current_turn <= exp);
                if not_expired {
                    let reason = action.label().to_string();
                    deal.status = DealStatus::Broken {
                        violator_seat: actor_seat,
                        reason: reason.clone(),
                        turn: current_turn,
                    };
                    if let Some(rep) = self.reputations.get_mut(usize::from(actor_seat)) {
                        rep.oathbreaker_badge = true;
                        rep.broken_deals_count = rep.broken_deals_count.saturating_add(1);
                    }
                    events.push(DealViolationEvent {
                        deal_id: deal.id,
                        violator_seat: actor_seat,
                        victim_seat: target_seat,
                        reason,
                        turn: current_turn,
                    });
                }
            }
        }
        if !events.is_empty() {
            self.refresh_active_counts();
        }
        Ok(events)
    }

    /// Returns all deals in creation order.
    #[must_use]
    pub fn deals(&self) -> &[TableDeal] {
        &self.deals
    }

    /// Looks up a single deal by ID.
    #[must_use]
    pub fn deal(&self, deal_id: u64) -> Option<&TableDeal> {
        self.deals.iter().find(|deal| deal.id == deal_id)
    }

    /// Returns all per-seat reputations.
    #[must_use]
    pub fn reputations(&self) -> &[SeatReputation] {
        &self.reputations
    }

    /// Returns reputation for a specific seat.
    #[must_use]
    pub fn reputation(&self, seat: u8) -> Option<&SeatReputation> {
        self.reputations.get(usize::from(seat))
    }

    /// Validates internal ledger invariants after deserialization.
    pub(crate) fn validate_layout(&self, expected_seat_count: u8) -> Result<(), PoliticsHudError> {
        if self.seat_count != expected_seat_count {
            return Err(PoliticsHudError::Serialization(format!(
                "deal ledger seat_count {} does not match pod seat_count {expected_seat_count}",
                self.seat_count
            )));
        }
        if self.reputations.len() != usize::from(expected_seat_count) {
            return Err(PoliticsHudError::Serialization(format!(
                "reputations length {} does not match seat_count {expected_seat_count}",
                self.reputations.len()
            )));
        }
        for (idx, rep) in self.reputations.iter().enumerate() {
            if usize::from(rep.seat) != idx {
                return Err(PoliticsHudError::Serialization(format!(
                    "reputation at index {idx} has mismatched seat {}",
                    rep.seat
                )));
            }
        }
        let mut seen_ids = BTreeSet::new();
        for deal in &self.deals {
            if deal.id == 0 || deal.id >= self.next_deal_id {
                return Err(PoliticsHudError::Serialization(format!(
                    "deal id {} outside valid range 1..{}",
                    deal.id, self.next_deal_id
                )));
            }
            if !seen_ids.insert(deal.id) {
                return Err(PoliticsHudError::Serialization(format!(
                    "duplicate deal id {} in ledger",
                    deal.id
                )));
            }
            if deal.proposer_seat >= expected_seat_count
                || deal.counterparty_seat >= expected_seat_count
            {
                return Err(PoliticsHudError::Serialization(format!(
                    "deal {} references out-of-range seat ({}, {})",
                    deal.id, deal.proposer_seat, deal.counterparty_seat
                )));
            }
            if deal.proposer_seat == deal.counterparty_seat {
                return Err(PoliticsHudError::Serialization(format!(
                    "deal {} has identical proposer and counterparty seat {}",
                    deal.id, deal.proposer_seat
                )));
            }
            if let DealKind::TargetRemovalPact { target_seat } = deal.kind
                && target_seat >= expected_seat_count
            {
                return Err(PoliticsHudError::Serialization(format!(
                    "deal {} references out-of-range target seat {target_seat}",
                    deal.id
                )));
            }
            if let DealStatus::Broken { violator_seat, .. } = deal.status
                && violator_seat != deal.proposer_seat
                && violator_seat != deal.counterparty_seat
            {
                return Err(PoliticsHudError::Serialization(format!(
                    "deal {} broken violator seat {violator_seat} is not a party to the deal",
                    deal.id
                )));
            }
        }
        Ok(())
    }

    /// Appends canonical string segments for FNV-1a state digesting.
    pub fn append_digest_parts(&self, parts: &mut Vec<String>) {
        parts.push(format!("deals_next:{}", self.next_deal_id));
        for deal in &self.deals {
            parts.push(format!(
                "deal:{}:{}:{}:{}:{}:{:?}:{:?}",
                deal.id,
                deal.proposer_seat,
                deal.counterparty_seat,
                deal.kind.label(),
                deal.status.tag(),
                deal.accepted_turn,
                deal.expires_after_turn,
            ));
        }
        for rep in &self.reputations {
            parts.push(format!(
                "rep:{}:{}:{}:{}:{}",
                rep.seat,
                rep.oathbreaker_badge,
                rep.broken_deals_count,
                rep.honored_deals_count,
                rep.active_deals_count,
            ));
        }
    }

    fn find_index(&self, deal_id: u64) -> Result<usize, PoliticsHudError> {
        self.deals
            .iter()
            .position(|deal| deal.id == deal_id)
            .ok_or(PoliticsHudError::DealNotFound { deal_id })
    }
}
