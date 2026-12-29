//! Co-op Raid & Dramatic Trashy Raccoon Betrayal HUD view-model with strict agenda redaction.

use ef_pvpve_raccoon_mode::{
    AllianceState, BetrayalResponse, FORTIFY_BARRIER_BONUS, FORTIFY_STASH_REDUCTION_PCT,
    RaccoonRaidSession, RaidOutcome, RaidPhase, SeatId,
};
use serde::{Deserialize, Serialize};

/// Visual alliance badge displayed beside each raider seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatAllianceBadge {
    /// Loyal co-op raider defending the shared vault.
    LoyalRaider,
    /// Arch-Traitor holding the Raccoon Emblem in 1vN showdown.
    ArchTraitor,
    /// Hostile free-for-all combatant after table chaos escalation.
    FreeForAll,
}

impl SeatAllianceBadge {
    /// Badge label for HUD chips.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::LoyalRaider => "Loyal Raider",
            Self::ArchTraitor => "Arch-Traitor",
            Self::FreeForAll => "Free-For-All",
        }
    }
}

/// Shared raid boss health bar state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BossHudView {
    /// Boss display name.
    pub name: String,
    /// Current HP.
    pub hp: u32,
    /// Maximum HP.
    pub max_hp: u32,
    /// Remaining HP percentage (`0..=100`).
    pub hp_pct: u32,
    /// Whether the boss has been defeated.
    pub defeated: bool,
    /// Seat that struck the killing blow, if defeated.
    pub killed_by: Option<SeatId>,
}

/// Shared central loot vault summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultHudView {
    /// Fragments currently sitting in the vault.
    pub fragments: u64,
    /// Number of curios sitting in the vault.
    pub curio_count: usize,
    /// Display labels for vault curios (`"Name (Rarity)"`).
    pub curio_labels: Vec<String>,
}

/// Redacted public HUD row for one raider seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaidSeatHudView {
    /// Seat ID.
    pub seat: SeatId,
    /// Display name.
    pub name: String,
    /// Whether this row belongs to the local viewer.
    pub is_viewer: bool,
    /// Alliance badge.
    pub alliance_badge: SeatAllianceBadge,
    /// Current HP.
    pub hp: u32,
    /// Maximum HP.
    pub max_hp: u32,
    /// Whether still alive.
    pub alive: bool,
    /// Combined personal + stolen Cosmic Fragments.
    pub total_fragments: u64,
    /// Combined personal + stolen curio count.
    pub curio_count: usize,
    /// Escrowed bounty fragments on this seat's head.
    pub bounty_fragments: u64,
    /// Raccoon Emblem title if this seat betrayed.
    pub raccoon_emblem_title: Option<String>,
    /// Loyalist rally stacks accrued.
    pub rally_stacks: u32,
    /// Bonus cards drawn from loyalist rally.
    pub rally_bonus_cards: u32,
    /// Bonus mana granted by loyalist rally.
    pub rally_bonus_mana: u32,
    /// Temporary barrier HP from `FortifyStash`.
    pub rally_barrier: u32,
    /// Agenda description strictly revealed ONLY for viewer, revealed traitors, or finished raids.
    pub revealed_agenda_description: Option<String>,
}

/// Private secret Trash-Panda agenda card visible strictly to the owning local viewer seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretAgendaCardView {
    /// Owning viewer seat.
    pub seat: SeatId,
    /// Card header title.
    pub title: String,
    /// Secret objective description.
    pub description: String,
    /// Whether the secret objective is currently satisfied.
    pub completed: bool,
    /// Redaction notice displayed on the card footer.
    pub redaction_notice: String,
}

/// Action button view-model for **"Flip the Table (Betray!)"**.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BetrayalButtonView {
    /// Button caption.
    pub label: String,
    /// Whether clicking initiates the confirmation modal.
    pub enabled: bool,
    /// Tooltip explaining anti-griefing lockout when disabled (e.g. Turn 1 / empty vault).
    pub lockout_tooltip: Option<String>,
}

/// Confirmation modal protecting against accidental betrayal clicks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BetrayalConfirmModal {
    /// Whether the confirmation modal is currently open.
    pub open: bool,
    /// Modal header.
    pub title: String,
    /// Dramatic confirmation prompt detailing heist and bounty percentages.
    pub body: String,
    /// Estimated vault heist share (`%`).
    pub base_heist_pct: u64,
    /// Bounty escrow share (`%`) carved onto the traitor's head.
    pub bounty_escrow_pct: u64,
    /// Confirm button label.
    pub confirm_label: String,
    /// Cancel button label.
    pub cancel_label: String,
}

/// Dramatic alert banner shown during a pending betrayal warning or active table fracture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BetrayalAlertBannerView {
    /// Public warning headline.
    pub headline: String,
    /// Seat that flipped the table.
    pub instigator: SeatId,
    /// Turn number when the alert fired.
    pub turn_number: u32,
    /// True during pending priority response window, false once fracture committed.
    pub awaiting_responses: bool,
    /// True when the table escalated to Free-For-All.
    pub is_chaos_escalation: bool,
}

/// Option entry inside the Loyalist Response Priority Bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoyalistResponseOptionView {
    /// Response action enum value.
    pub response: BetrayalResponse,
    /// Short button label.
    pub label: String,
    /// Tooltip summarizing the tactical effect.
    pub effect_summary: String,
}

/// Priority bar allowing loyalists to respond during an open betrayal window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoyalistResponseBarView {
    /// Ordered loyalist seats awaiting response.
    pub priority_order: Vec<SeatId>,
    /// Next seat in priority order that has not yet responded.
    pub next_pending_seat: Option<SeatId>,
    /// True if every eligible loyalist has responded.
    pub all_responded: bool,
    /// True if the local viewer seat is eligible and has not yet responded.
    pub viewer_can_respond: bool,
    /// Recorded response submitted by the local viewer, if any.
    pub viewer_response: Option<BetrayalResponse>,
    /// Count of responses recorded so far.
    pub responses_recorded: usize,
    /// Selectable tactical response options.
    pub options: Vec<LoyalistResponseOptionView>,
}

/// Active bounty escrow entry on a traitor seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatBountyView {
    /// Traitor seat carrying the bounty.
    pub seat: SeatId,
    /// Traitor display name.
    pub name: String,
    /// Escrowed Cosmic Fragments awarded on elimination.
    pub fragments: u64,
}

/// Tracker summarizing all active escrowed traitor bounties.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BountyPoolTrackerView {
    /// Combined escrowed fragments across all traitors.
    pub total_bounty_fragments: u64,
    /// Per-traitor bounty breakdown.
    pub active_bounties: Vec<SeatBountyView>,
}

/// Complete redacted Co-op Raid & Dramatic Raccoon Betrayal HUD view-model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaccoonRaidHudView {
    /// Local viewer seat (strictly controls private agenda visibility).
    pub viewer_seat: SeatId,
    /// Session identifier.
    pub session_id: String,
    /// Current turn number.
    pub turn_number: u32,
    /// High-level raid phase.
    pub phase: RaidPhase,
    /// Current dynamic table alliance state.
    pub alliance_state: AllianceState,
    /// Shared boss HP bar.
    pub boss: BossHudView,
    /// Shared central vault loot counter.
    pub vault: VaultHudView,
    /// Public seat rows with per-seat alliance badges (rival secret agendas strictly redacted).
    pub seats: Vec<RaidSeatHudView>,
    /// Private secret Trash-Panda agenda card strictly for `viewer_seat`.
    pub my_secret_agenda: Option<SecretAgendaCardView>,
    /// "Flip the Table (Betray!)" action button with anti-griefing lockout tooltip.
    pub betray_button: BetrayalButtonView,
    /// Confirmation modal state.
    pub confirm_modal: BetrayalConfirmModal,
    /// Dramatic alert banner when betrayal is pending or alliance fractured.
    pub alert_banner: Option<BetrayalAlertBannerView>,
    /// Loyalist response priority bar when a warning window is open.
    pub response_bar: Option<LoyalistResponseBarView>,
    /// Active escrowed bounty pool tracker.
    pub bounty_tracker: BountyPoolTrackerView,
    /// Whether the viewer can currently trigger a Chaos Flip into FFA.
    pub can_chaos_flip: bool,
    /// Whether the viewer can currently attempt traitor extraction escape.
    pub can_attempt_escape: bool,
    /// Total fragments required for traitor extraction escape.
    pub escape_fragment_threshold: u64,
    /// Terminal outcome summary banner when raid ends.
    pub outcome_summary: Option<String>,
}

impl RaccoonRaidHudView {
    /// Projects a strictly redacted HUD view for `viewer_seat` from `session`.
    #[must_use]
    pub fn from_session(
        session: &RaccoonRaidSession,
        viewer_seat: SeatId,
        confirm_modal_open: bool,
    ) -> Self {
        let view = session.player_view(viewer_seat);

        let boss = BossHudView {
            hp_pct: view.boss.hp_percent(),
            defeated: view.boss.is_defeated(),
            name: view.boss.name,
            hp: view.boss.hp,
            max_hp: view.boss.max_hp,
            killed_by: view.boss.killed_by,
        };

        let vault = VaultHudView {
            fragments: view.vault.fragments,
            curio_count: view.vault.curios.len(),
            curio_labels: view
                .vault
                .curios
                .iter()
                .map(|c| format!("{} ({})", c.name, c.rarity))
                .collect(),
        };

        let mut active_bounties = Vec::new();
        let seats = view
            .players
            .into_iter()
            .map(|p| {
                let alliance_badge = match view.alliance_state {
                    AllianceState::AllAgainstAll => SeatAllianceBadge::FreeForAll,
                    AllianceState::ArchTraitorVsLoyalists { traitor } if traitor == p.seat => {
                        SeatAllianceBadge::ArchTraitor
                    }
                    AllianceState::ArchTraitorVsLoyalists { .. } | AllianceState::CoopRaiders => {
                        if p.is_traitor {
                            SeatAllianceBadge::ArchTraitor
                        } else {
                            SeatAllianceBadge::LoyalRaider
                        }
                    }
                };
                if p.bounty_fragments > 0 {
                    active_bounties.push(SeatBountyView {
                        seat: p.seat,
                        name: p.name.clone(),
                        fragments: p.bounty_fragments,
                    });
                }
                let is_viewer = p.seat == viewer_seat;
                let revealed_agenda_description = p.revealed_agenda.map(|a| a.description());
                RaidSeatHudView {
                    seat: p.seat,
                    name: p.name,
                    is_viewer,
                    alliance_badge,
                    hp: p.hp,
                    max_hp: p.max_hp,
                    alive: p.hp > 0,
                    total_fragments: p.total_fragments,
                    curio_count: p.curio_count,
                    bounty_fragments: p.bounty_fragments,
                    raccoon_emblem_title: p.raccoon_emblem.map(|e| e.title),
                    rally_stacks: p.rally.rally_stacks,
                    rally_bonus_cards: p.rally.bonus_cards_drawn,
                    rally_bonus_mana: p.rally.bonus_mana,
                    rally_barrier: p.rally.barrier,
                    revealed_agenda_description,
                }
            })
            .collect();

        let (my_secret_agenda, can_betray_now, raw_block_reason) = match view.my_secret {
            Some(secret) => (
                Some(SecretAgendaCardView {
                    seat: secret.seat,
                    title: "My Secret Trash-Panda Agenda".to_owned(),
                    description: secret.agenda_description,
                    completed: secret.agenda_completed,
                    redaction_notice: "PRIVATE: Visible only to your seat".to_owned(),
                }),
                secret.can_betray_now,
                secret.betrayal_block_reason,
            ),
            None => (None, false, Some("Viewer seat is not seated.".to_owned())),
        };

        let lockout_tooltip = if can_betray_now {
            None
        } else {
            raw_block_reason.map(|reason| {
                if reason.contains("turn ") && reason.contains("allowed starting") {
                    format!("Locked by Anti-Griefing Guard: {reason}")
                } else if reason.contains("vault has no loot") {
                    format!("Locked - Fill the Shared Vault first: {reason}")
                } else {
                    format!("Betrayal unavailable: {reason}")
                }
            })
        };

        let betray_button = BetrayalButtonView {
            label: "Flip the Table (Betray!)".to_owned(),
            enabled: can_betray_now,
            lockout_tooltip,
        };

        let confirm_modal = BetrayalConfirmModal {
            open: confirm_modal_open && can_betray_now,
            title: "Flip the Table?".to_owned(),
            body: format!(
                "Seize up to {}% of the Shared Vault and claim the Raccoon Emblem! {}% of the remainder becomes a Bounty on your head.",
                session.guard.base_heist_pct, session.guard.bounty_escrow_pct
            ),
            base_heist_pct: session.guard.base_heist_pct,
            bounty_escrow_pct: session.guard.bounty_escrow_pct,
            confirm_label: "Betray Now!".to_owned(),
            cancel_label: "Stay Loyal".to_owned(),
        };

        let (alert_banner, response_bar) = if let Some(window) = view.pending_warning {
            let viewer_response = window.responses.get(&viewer_seat).copied();
            let viewer_can_respond =
                window.priority_order.contains(&viewer_seat) && viewer_response.is_none();
            let banner = BetrayalAlertBannerView {
                headline: window.warning_banner.clone(),
                instigator: window.instigator,
                turn_number: window.turn_number,
                awaiting_responses: true,
                is_chaos_escalation: !matches!(view.alliance_state, AllianceState::CoopRaiders),
            };
            let bar = LoyalistResponseBarView {
                priority_order: window.priority_order.clone(),
                next_pending_seat: window.next_pending_seat(),
                all_responded: window.all_responded(),
                viewer_can_respond,
                viewer_response,
                responses_recorded: window.responses.len(),
                options: vec![
                    LoyalistResponseOptionView {
                        response: BetrayalResponse::FortifyStash,
                        label: "Fortify Stash".to_owned(),
                        effect_summary: format!(
                            "-{FORTIFY_STASH_REDUCTION_PCT}% heist cut, +{FORTIFY_BARRIER_BONUS} barrier HP"
                        ),
                    },
                    LoyalistResponseOptionView {
                        response: BetrayalResponse::BraceForCounterattack,
                        label: "Brace for Counterattack".to_owned(),
                        effect_summary: "+1 extra rally card draw on fracture".to_owned(),
                    },
                    LoyalistResponseOptionView {
                        response: BetrayalResponse::Pass,
                        label: "Pass".to_owned(),
                        effect_summary: "Acknowledge warning and keep standard rally".to_owned(),
                    },
                ],
            };
            (Some(banner), Some(bar))
        } else {
            let banner = match &view.alliance_state {
                AllianceState::CoopRaiders => None,
                AllianceState::ArchTraitorVsLoyalists { traitor } => {
                    Some(BetrayalAlertBannerView {
                        headline: format!(
                            "ARCH-TRAITOR ON THE LOOSE! Hunt Seat {} for {} Bounty Fragments!",
                            traitor.0, view.total_bounty_fragments
                        ),
                        instigator: *traitor,
                        turn_number: view.turn_number,
                        awaiting_responses: false,
                        is_chaos_escalation: false,
                    })
                }
                AllianceState::AllAgainstAll => Some(BetrayalAlertBannerView {
                    headline: "FREE-FOR-ALL CHAOS! Every raccoon and the boss are hostile!"
                        .to_owned(),
                    instigator: viewer_seat,
                    turn_number: view.turn_number,
                    awaiting_responses: false,
                    is_chaos_escalation: true,
                }),
            };
            (banner, None)
        };

        let bounty_tracker = BountyPoolTrackerView {
            total_bounty_fragments: view.total_bounty_fragments,
            active_bounties,
        };

        let viewer_fragments = session
            .players
            .get(&viewer_seat)
            .map_or(0, |p| p.total_fragments());
        let can_chaos_flip = view.phase == RaidPhase::Active
            && matches!(
                view.alliance_state,
                AllianceState::ArchTraitorVsLoyalists { traitor } if traitor == viewer_seat
            );
        let can_attempt_escape =
            can_chaos_flip && viewer_fragments >= session.guard.escape_fragment_threshold;

        let outcome_summary = view.outcome.as_ref().map(format_outcome_summary);

        Self {
            viewer_seat,
            session_id: view.session_id,
            turn_number: view.turn_number,
            phase: view.phase,
            alliance_state: view.alliance_state,
            boss,
            vault,
            seats,
            my_secret_agenda,
            betray_button,
            confirm_modal,
            alert_banner,
            response_bar,
            bounty_tracker,
            can_chaos_flip,
            can_attempt_escape,
            escape_fragment_threshold: session.guard.escape_fragment_threshold,
            outcome_summary,
        }
    }
}

fn format_outcome_summary(outcome: &RaidOutcome) -> String {
    match outcome {
        RaidOutcome::CoopJointVictory {
            survivors,
            agendas_completed,
        } => format!(
            "Co-op Joint Victory! Survivors: {}, Agendas Completed: {}",
            survivors.len(),
            agendas_completed.len()
        ),
        RaidOutcome::ArchTraitorHeistVictory {
            traitor,
            reason,
            loot_escaped,
            ..
        } => format!(
            "Arch-Traitor Seat {} wins ({reason:?}) escaping with {loot_escaped} fragments!",
            traitor.0
        ),
        RaidOutcome::FfaLastRaccoonStanding { winner, .. } => {
            format!("Free-For-All Winner: Seat {} stands alone!", winner.0)
        }
        RaidOutcome::BossWipe { boss_hp_remaining } => {
            format!("Boss Wipe! {boss_hp_remaining} HP remained.")
        }
    }
}
