//! Interactive headless GUI screen state and view-models for Divergent Universe
//! roguelike runs and Co-op -> PvPvE Trashy Raccoon Betrayal raids.
//!
//! Directly drives [`ef_divergent_roguelike_session::DivergentRunSession`] and
//! [`ef_pvpve_raccoon_mode::RaccoonRaidSession`] with deterministic FNV-1a state
//! digests, strict secret-agenda redaction, toast feedback, and zero unsafe code.

#![forbid(unsafe_code)]

pub mod blessing_draft;
pub mod raccoon_hud;
pub mod screen_transition_and_depth_bounds;
pub mod shop_respite;
pub mod star_map_view;

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    RoguelikeBodyPane, RoguelikeHeaderText, RoguelikeRaidHudPanel, RoguelikeScreenActionEvent,
    RoguelikeScreenState, RoguelikeScreenToastEvent, RoguelikeScreensBevyPlugin,
    RoguelikeScreensResource, RoguelikeScreensSystemSet, RoguelikeStatusText, RoguelikeToastBanner,
    RoguelikeUiRoot,
};

pub use blessing_draft::{
    ActiveEquationBadge, ActiveResonanceBadge, BlessingCardView, BlessingDraftModal,
};
pub use raccoon_hud::{
    BetrayalAlertBannerView, BetrayalButtonView, BetrayalConfirmModal, BossHudView,
    BountyPoolTrackerView, LoyalistResponseBarView, LoyalistResponseOptionView, RaccoonRaidHudView,
    RaidSeatHudView, SeatAllianceBadge, SeatBountyView, SecretAgendaCardView, VaultHudView,
};
pub use screen_transition_and_depth_bounds::{
    DEFAULT_SCREEN_HISTORY_CAP, MAX_MAP_DEPTH, MAX_SCREEN_HISTORY_CAP, MIN_MAP_DEPTH,
    MIN_SCREEN_HISTORY_CAP, ScreenBoundError, ScreenHistoryStack, clamp_map_depth_pure,
    clamp_screen_history_cap_pure, is_screen_transition_allowed_pure, pop_depth_checked_pure,
    push_depth_checked_pure, screen_from_rank_pure, validate_map_depth_pure,
    validate_screen_transition_pure,
};
pub use shop_respite::{
    CardPackOfferView, CoopBlessingShareView, CurioOfferView, DeckCardView, ShopCardOfferView,
    ShopRespiteMode, ShopRespiteView, TeammateSummaryView,
};
pub use star_map_view::{
    EdgeHighlightState, NodeHighlightState, OccurrenceChoiceView, OccurrenceView, SeatStatusView,
    StarMapEdgeView, StarMapNodeView, StarMapView, TeamStatusBarView,
};

use ef_commander_live_session::DeckId;
use ef_divergent_roguelike_session::{
    DEFAULT_MAX_DUEL_BOT_STEPS, DivergentRunSession, NodeId, RunConfig, RunError, RunPhase,
    WalletMode, digest_bytes,
};
use ef_mtg_rules::PlayerId;
use ef_pvpve_raccoon_mode::{
    BetrayalGuard, BetrayalResponse, DEFAULT_BETRAY_HP_THRESHOLD_PCT, RaccoonRaidSession,
    RaidError, SeatId, SeatSetup, TrashPandaAgenda,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Which primary GUI screen is currently displayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActiveScreen {
    /// Layered 3-Act Star-Map DAG screen.
    StarMap,
    /// 3-card Path Blessing draft modal.
    BlessingDraft,
    /// Currency Wars Curio Shop or Respite screen.
    ShopRespite,
    /// Branching risk/reward Occurrence modal.
    Occurrence,
    /// Co-op Raid & Dramatic Raccoon Betrayal HUD.
    RaccoonRaidHud,
}

/// Severity category for transient UI feedback toasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToastKind {
    /// Neutral informational notice.
    Info,
    /// Successful purchase, pick, heal, or action.
    Success,
    /// Anti-griefing guard or warning notice.
    Warning,
    /// Rejected action (e.g. insufficient Cosmic Fragments).
    Error,
}

/// Transient feedback toast rendered above active screens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToastMessage {
    /// Monotonic toast ID.
    pub id: u64,
    /// Visual severity.
    pub kind: ToastKind,
    /// Short headline.
    pub title: String,
    /// Detail message.
    pub detail: String,
}

/// Typed error returned by [`RoguelikeScreensState::apply`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScreensError {
    /// Underlying Divergent Universe run error.
    #[error("run error: {0}")]
    Run(#[from] RunError),
    /// Underlying Raccoon Raid error.
    #[error("raid error: {0}")]
    Raid(#[from] RaidError),
    /// No Raccoon Raid session is attached to this screen controller.
    #[error("no active raccoon raid session attached")]
    NoRaidSession,
    /// Tried to confirm betrayal when the confirmation modal was not open.
    #[error("betrayal confirmation modal is not open")]
    ConfirmModalClosed,
}

/// User-initiated GUI actions dispatched into [`RoguelikeScreensState::apply`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScreensAction {
    /// Switch active screen tab directly.
    SwitchScreen { screen: ActiveScreen },
    /// Change active player seat for roguelike Shop/Respite/Draft actions.
    SelectRunActor { player: PlayerId },
    /// Change local viewer seat for redacted Raccoon Raid HUD projection.
    SelectRaidViewer { seat: SeatId },
    /// Click-to-travel to a reachable Star-Map node.
    TravelToNode { node: NodeId },
    /// Resolve the active Combat/Elite/ActBoss node duel via Commander live session.
    ResolveCurrentDuel { max_bot_steps: usize },
    /// Select a Blessing card (`0..3`) in the 3-card draft modal.
    PickBlessing { option_index: usize },
    /// Spend Cosmic Fragments to reroll the active 3-card Blessing draft.
    RerollBlessingDraft,
    /// Skip/dismiss the active Blessing draft modal without consuming the underlying offer.
    SkipBlessingDraft,
    /// Reopen a previously skipped Blessing draft modal.
    ReopenBlessingDraft,
    /// Pick a branching option on the active Occurrence modal.
    ChooseOccurrence { choice_index: usize },
    /// Claim a Reward Vault node and open the resulting Blessing draft.
    ClaimRewardVault,
    /// Buy a Curio from the Currency Wars Shop.
    ShopBuyCurio { curio_index: usize },
    /// Buy a card from a shop card pack.
    ShopBuyCard {
        pack_index: usize,
        card_index: usize,
    },
    /// Purchase a deck card upgrade in the Currency Wars Shop.
    ShopUpgradeCard { deck_index: usize },
    /// Purchase a deck card removal in the Currency Wars Shop.
    ShopRemoveCard { deck_index: usize },
    /// Leave the active Curio Shop and return to the Star-Map.
    LeaveShop,
    /// Heal the active seat at a Respite node.
    RespiteHeal { amount: i32 },
    /// Free card upgrade at a Respite node.
    RespiteUpgradeCard { deck_index: usize },
    /// Free card removal at a Respite node.
    RespiteRemoveCard { deck_index: usize },
    /// Co-op Respite blessing share to a teammate seat.
    RespiteShareBlessing {
        to_player: PlayerId,
        blessing_index: usize,
    },
    /// Co-op Respite fragment share (available in `Individual` wallet mode).
    RespiteShareFragments { to_player: PlayerId, amount: u64 },
    /// Leave the active Respite node and return to the Star-Map.
    LeaveRespite,
    /// Deposit loot into the Raccoon Raid shared vault.
    RaidDepositLoot {
        fragments: u64,
        curio: Option<(String, String)>,
    },
    /// Advance the Raccoon Raid turn counter.
    RaidAdvanceTurn,
    /// Attack the shared raid boss.
    RaidAttackBoss { attacker: SeatId, damage: u32 },
    /// Attack a rival raider once betrayal fractures alliances.
    RaidAttackPlayer {
        attacker: SeatId,
        target: SeatId,
        damage: u32,
    },
    /// Open the "Flip the Table (Betray!)" confirmation modal (blocked if guard forbids betrayal).
    OpenBetrayalConfirm,
    /// Cancel and close the betrayal confirmation modal.
    CancelBetrayalConfirm,
    /// Confirm betrayal from the open confirmation modal, raising the warning banner.
    ConfirmBetrayal,
    /// Submit a loyalist response inside the pending betrayal warning window.
    RespondToBetrayal {
        seat: SeatId,
        response: BetrayalResponse,
    },
    /// Commit the pending betrayal warning window into alliance fracture.
    FinalizeBetrayalWindow,
    /// Active Arch-Traitor flips the table again into Free-For-All PvPvE.
    ChaosFlip { traitor: SeatId },
    /// Active Arch-Traitor attempts to escape with stolen vault loot.
    AttemptTraitorEscape { traitor: SeatId },
    /// Clear all transient toast messages.
    ClearToasts,
}

/// Maximum number of transient toast notifications retained in [`RoguelikeScreensState::toasts`].
pub const MAX_TOAST_MESSAGES: usize = 256;

/// Interactive GUI Screen State & ViewModel controller driving both roguelike and PvPvE raids.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoguelikeScreensState {
    /// Active screen displayed by the GUI shell.
    pub active_screen: ActiveScreen,
    /// Authoritative Divergent Universe solo/co-op run session.
    pub run_session: DivergentRunSession,
    /// Selected seat performing run actions (draft/shop/respite).
    pub run_actor: PlayerId,
    /// Whether the active Blessing draft modal was dismissed via Skip.
    pub blessing_draft_dismissed: bool,
    /// Optional authoritative PvPvE Trashy Raccoon raid session.
    pub raid_session: Option<RaccoonRaidSession>,
    /// Local viewer seat for redacted Raccoon Raid HUD projection.
    pub raid_viewer: SeatId,
    /// Whether the betrayal confirmation modal is open.
    pub betrayal_confirm_open: bool,
    /// Transient toast notification queue.
    pub toasts: Vec<ToastMessage>,
    next_toast_id: u64,
}

impl RoguelikeScreensState {
    /// Creates a new screen state wrapping `run_session` (and optional `raid_session`).
    #[must_use]
    pub fn new(run_session: DivergentRunSession, raid_session: Option<RaccoonRaidSession>) -> Self {
        let run_actor = run_session
            .players()
            .first()
            .map_or(PlayerId(1), |p| p.seat);
        let raid_viewer = raid_session
            .as_ref()
            .and_then(|r| r.players.keys().next().copied())
            .unwrap_or(SeatId(0));
        Self {
            active_screen: ActiveScreen::StarMap,
            run_session,
            run_actor,
            blessing_draft_dismissed: false,
            raid_session,
            raid_viewer,
            betrayal_confirm_open: false,
            toasts: Vec::new(),
            next_toast_id: 1,
        }
    }

    /// Builds the Star-Map node graph view-model.
    #[must_use]
    pub fn star_map_view(&self) -> StarMapView {
        StarMapView::from_session(&self.run_session)
    }

    /// Builds the 3-card Path Blessing draft modal view-model, if a draft is active.
    #[must_use]
    pub fn blessing_draft_modal(&self) -> Option<BlessingDraftModal> {
        let drafting_player = match self.run_session.phase() {
            RunPhase::BlessingDraft { player } => *player,
            _ => self.run_actor,
        };
        BlessingDraftModal::from_session(
            &self.run_session,
            drafting_player,
            self.blessing_draft_dismissed,
        )
    }

    /// Builds the Currency Wars Shop & Respite view-model.
    #[must_use]
    pub fn shop_respite_view(&self) -> ShopRespiteView {
        ShopRespiteView::from_session(&self.run_session, self.run_actor)
    }

    /// Builds the active branching Occurrence modal view-model, if any.
    #[must_use]
    pub fn occurrence_view(&self) -> Option<OccurrenceView> {
        OccurrenceView::from_session(&self.run_session)
    }

    /// Builds the strictly redacted Raccoon Raid HUD view-model for `self.raid_viewer`.
    #[must_use]
    pub fn raccoon_raid_hud(&self) -> Option<RaccoonRaidHudView> {
        self.raid_session.as_ref().map(|session| {
            RaccoonRaidHudView::from_session(session, self.raid_viewer, self.betrayal_confirm_open)
        })
    }

    /// Builds a strictly redacted Raccoon Raid HUD view-model for an explicit viewer seat.
    #[must_use]
    pub fn raccoon_raid_hud_for(&self, viewer: SeatId) -> Option<RaccoonRaidHudView> {
        self.raid_session.as_ref().map(|session| {
            let show_confirm = self.betrayal_confirm_open && viewer == self.raid_viewer;
            RaccoonRaidHudView::from_session(session, viewer, show_confirm)
        })
    }

    /// Attaches or replaces the active [`RaccoonRaidSession`].
    pub fn attach_raid_session(&mut self, raid_session: RaccoonRaidSession, viewer: SeatId) {
        self.raid_session = Some(raid_session);
        self.raid_viewer = viewer;
        self.betrayal_confirm_open = false;
    }

    /// Dispatches a GUI action, mutating underlying sessions and updating screen/toast state.
    pub fn apply(&mut self, action: ScreensAction) -> Result<(), ScreensError> {
        match action {
            ScreensAction::SwitchScreen { screen } => {
                self.active_screen = screen;
                Ok(())
            }
            ScreensAction::SelectRunActor { player } => {
                if self.run_session.player(player).is_some() {
                    self.run_actor = player;
                }
                Ok(())
            }
            ScreensAction::SelectRaidViewer { seat } => {
                self.raid_viewer = seat;
                self.betrayal_confirm_open = false;
                Ok(())
            }
            ScreensAction::TravelToNode { node } => match self.run_session.move_to_node(node) {
                Ok(star_node) => {
                    let label = star_node.label.clone();
                    self.blessing_draft_dismissed = false;
                    self.sync_screen_from_run_phase();
                    self.push_toast(
                        ToastKind::Info,
                        "Arrived",
                        format!("Entered {label} ({node})."),
                    );
                    Ok(())
                }
                Err(err) => {
                    self.push_toast(ToastKind::Error, "Travel Blocked", err.to_string());
                    Err(ScreensError::Run(err))
                }
            },
            ScreensAction::ResolveCurrentDuel { max_bot_steps } => {
                match self.run_session.resolve_node_duel(max_bot_steps) {
                    Ok(res) => {
                        self.blessing_draft_dismissed = false;
                        self.sync_screen_from_run_phase();
                        let kind = if res.won {
                            ToastKind::Success
                        } else {
                            ToastKind::Warning
                        };
                        self.push_toast(
                            kind,
                            if res.won {
                                "Encounter Cleared"
                            } else {
                                "Encounter Lost"
                            },
                            res.summary,
                        );
                        Ok(())
                    }
                    Err(err) => {
                        self.push_toast(ToastKind::Error, "Duel Error", err.to_string());
                        Err(ScreensError::Run(err))
                    }
                }
            }
            ScreensAction::PickBlessing { option_index } => {
                let actor = match self.run_session.phase() {
                    RunPhase::BlessingDraft { player } => *player,
                    _ => self.run_actor,
                };
                match self.run_session.pick_blessing(actor, option_index) {
                    Ok(outcome) => {
                        self.blessing_draft_dismissed = false;
                        self.sync_screen_from_run_phase();
                        let eq_note = if outcome.equations.is_empty() {
                            String::new()
                        } else {
                            format!(" ({} Equation(s) active)", outcome.equations.len())
                        };
                        self.push_toast(
                            ToastKind::Success,
                            "Blessing Claimed",
                            format!("Picked {}{eq_note}.", outcome.picked.name),
                        );
                        Ok(())
                    }
                    Err(err) => {
                        self.push_toast(ToastKind::Error, "Draft Error", err.to_string());
                        Err(ScreensError::Run(err))
                    }
                }
            }
            ScreensAction::RerollBlessingDraft => {
                let actor = match self.run_session.phase() {
                    RunPhase::BlessingDraft { player } => *player,
                    _ => self.run_actor,
                };
                match self.run_session.reroll_blessing_draft(actor) {
                    Ok(offer) => {
                        self.push_toast(
                            ToastKind::Info,
                            "Blessings Rerolled",
                            format!(
                                "New 3-card offer ready (next reroll: {} frags).",
                                offer.reroll_cost
                            ),
                        );
                        Ok(())
                    }
                    Err(err) => {
                        let title = if matches!(err, RunError::InsufficientFragments { .. }) {
                            "Insufficient Cosmic Fragments"
                        } else {
                            "Reroll Failed"
                        };
                        self.push_toast(ToastKind::Error, title, err.to_string());
                        Err(ScreensError::Run(err))
                    }
                }
            }
            ScreensAction::SkipBlessingDraft => {
                self.blessing_draft_dismissed = true;
                self.active_screen = ActiveScreen::StarMap;
                self.push_toast(
                    ToastKind::Info,
                    "Draft Skipped",
                    "Blessing draft deferred; reopen it before traveling.",
                );
                Ok(())
            }
            ScreensAction::ReopenBlessingDraft => {
                self.blessing_draft_dismissed = false;
                if self.run_session.active_draft().is_some() {
                    self.active_screen = ActiveScreen::BlessingDraft;
                }
                Ok(())
            }
            ScreensAction::ChooseOccurrence { choice_index } => {
                match self
                    .run_session
                    .choose_occurrence_option(self.run_actor, choice_index)
                {
                    Ok(out) => {
                        self.sync_screen_from_run_phase();
                        self.push_toast(
                            ToastKind::Info,
                            "Occurrence Resolved",
                            format!(
                                "Chose '{}': +{} frags, hp delta {}.",
                                out.choice_id, out.fragments_gained, out.hp_delta
                            ),
                        );
                        Ok(())
                    }
                    Err(err) => {
                        self.push_toast(ToastKind::Error, "Occurrence Error", err.to_string());
                        Err(ScreensError::Run(err))
                    }
                }
            }
            ScreensAction::ClaimRewardVault => {
                match self.run_session.claim_reward_vault(self.run_actor) {
                    Ok(out) => {
                        self.blessing_draft_dismissed = false;
                        self.sync_screen_from_run_phase();
                        self.push_toast(
                            ToastKind::Success,
                            "Vault Claimed",
                            format!(
                                "+{} frags (interest +{}). Choose a Blessing!",
                                out.fragments_gained, out.interest_accrued
                            ),
                        );
                        Ok(())
                    }
                    Err(err) => {
                        self.push_toast(ToastKind::Error, "Vault Error", err.to_string());
                        Err(ScreensError::Run(err))
                    }
                }
            }
            ScreensAction::ShopBuyCurio { curio_index } => {
                match self.run_session.shop_buy_curio(self.run_actor, curio_index) {
                    Ok(curio) => {
                        self.push_toast(
                            ToastKind::Success,
                            "Curio Purchased",
                            format!("Acquired {}.", curio.name),
                        );
                        Ok(())
                    }
                    Err(err) => {
                        self.emit_shop_error_toast("Curio Purchase Failed", &err);
                        Err(ScreensError::Run(err))
                    }
                }
            }
            ScreensAction::ShopBuyCard {
                pack_index,
                card_index,
            } => {
                match self
                    .run_session
                    .shop_buy_card(self.run_actor, pack_index, card_index)
                {
                    Ok(card) => {
                        self.push_toast(
                            ToastKind::Success,
                            "Card Drafted",
                            format!("Added {} to deck.", card.name),
                        );
                        Ok(())
                    }
                    Err(err) => {
                        self.emit_shop_error_toast("Card Purchase Failed", &err);
                        Err(ScreensError::Run(err))
                    }
                }
            }
            ScreensAction::ShopUpgradeCard { deck_index } => {
                match self
                    .run_session
                    .shop_upgrade_card(self.run_actor, deck_index)
                {
                    Ok(card) => {
                        self.push_toast(
                            ToastKind::Success,
                            "Card Upgraded",
                            format!("Upgraded {} (power {}).", card.name, card.power_rating),
                        );
                        Ok(())
                    }
                    Err(err) => {
                        self.emit_shop_error_toast("Upgrade Failed", &err);
                        Err(ScreensError::Run(err))
                    }
                }
            }
            ScreensAction::ShopRemoveCard { deck_index } => {
                match self
                    .run_session
                    .shop_remove_card(self.run_actor, deck_index)
                {
                    Ok(card) => {
                        self.push_toast(
                            ToastKind::Info,
                            "Card Removed",
                            format!("Removed {} from deck.", card.name),
                        );
                        Ok(())
                    }
                    Err(err) => {
                        self.emit_shop_error_toast("Removal Failed", &err);
                        Err(ScreensError::Run(err))
                    }
                }
            }
            ScreensAction::LeaveShop => match self.run_session.leave_shop() {
                Ok(()) => {
                    self.sync_screen_from_run_phase();
                    self.push_toast(ToastKind::Info, "Shop Closed", "Returned to Star-Map.");
                    Ok(())
                }
                Err(err) => {
                    self.push_toast(ToastKind::Error, "Leave Shop Failed", err.to_string());
                    Err(ScreensError::Run(err))
                }
            },
            ScreensAction::RespiteHeal { amount } => {
                match self.run_session.respite_heal(self.run_actor, amount) {
                    Ok(healed) => {
                        self.push_toast(
                            ToastKind::Success,
                            "Respite Heal",
                            format!("Restored {healed} HP."),
                        );
                        Ok(())
                    }
                    Err(err) => {
                        self.push_toast(ToastKind::Error, "Heal Failed", err.to_string());
                        Err(ScreensError::Run(err))
                    }
                }
            }
            ScreensAction::RespiteUpgradeCard { deck_index } => {
                match self
                    .run_session
                    .respite_upgrade_card(self.run_actor, deck_index)
                {
                    Ok(card) => {
                        self.push_toast(
                            ToastKind::Success,
                            "Respite Upgrade",
                            format!("Upgraded {} for free.", card.name),
                        );
                        Ok(())
                    }
                    Err(err) => {
                        self.push_toast(ToastKind::Error, "Upgrade Failed", err.to_string());
                        Err(ScreensError::Run(err))
                    }
                }
            }
            ScreensAction::RespiteRemoveCard { deck_index } => {
                match self
                    .run_session
                    .respite_remove_card(self.run_actor, deck_index)
                {
                    Ok(card) => {
                        self.push_toast(
                            ToastKind::Info,
                            "Respite Removal",
                            format!("Removed {} for free.", card.name),
                        );
                        Ok(())
                    }
                    Err(err) => {
                        self.push_toast(ToastKind::Error, "Removal Failed", err.to_string());
                        Err(ScreensError::Run(err))
                    }
                }
            }
            ScreensAction::RespiteShareBlessing {
                to_player,
                blessing_index,
            } => {
                match self.run_session.respite_trade_blessing(
                    self.run_actor,
                    to_player,
                    blessing_index,
                ) {
                    Ok(blessing) => {
                        self.push_toast(
                            ToastKind::Success,
                            "Blessing Shared",
                            format!("Transferred {} to Seat {}.", blessing.name, to_player.0),
                        );
                        Ok(())
                    }
                    Err(err) => {
                        self.push_toast(ToastKind::Error, "Share Failed", err.to_string());
                        Err(ScreensError::Run(err))
                    }
                }
            }
            ScreensAction::RespiteShareFragments { to_player, amount } => {
                match self
                    .run_session
                    .respite_transfer_fragments(self.run_actor, to_player, amount)
                {
                    Ok(()) => {
                        self.push_toast(
                            ToastKind::Success,
                            "Fragments Shared",
                            format!("Sent {amount} Cosmic Fragments to Seat {}.", to_player.0),
                        );
                        Ok(())
                    }
                    Err(err) => {
                        self.emit_shop_error_toast("Fragment Share Failed", &err);
                        Err(ScreensError::Run(err))
                    }
                }
            }
            ScreensAction::LeaveRespite => match self.run_session.leave_respite() {
                Ok(()) => {
                    self.sync_screen_from_run_phase();
                    self.push_toast(ToastKind::Info, "Respite Complete", "Returned to map.");
                    Ok(())
                }
                Err(err) => {
                    self.push_toast(ToastKind::Error, "Leave Respite Failed", err.to_string());
                    Err(ScreensError::Run(err))
                }
            },
            ScreensAction::RaidDepositLoot { fragments, curio } => {
                let raid = self
                    .raid_session
                    .as_mut()
                    .ok_or(ScreensError::NoRaidSession)?;
                raid.deposit_loot(fragments, curio)?;
                self.push_toast(
                    ToastKind::Info,
                    "Vault Updated",
                    format!("Deposited {fragments} fragments into Shared Vault."),
                );
                Ok(())
            }
            ScreensAction::RaidAdvanceTurn => {
                let raid = self
                    .raid_session
                    .as_mut()
                    .ok_or(ScreensError::NoRaidSession)?;
                raid.advance_turn()?;
                let turn = raid.turn_number;
                self.push_toast(
                    ToastKind::Info,
                    "Next Turn",
                    format!("Turn {turn} started."),
                );
                Ok(())
            }
            ScreensAction::RaidAttackBoss { attacker, damage } => {
                let raid = self
                    .raid_session
                    .as_mut()
                    .ok_or(ScreensError::NoRaidSession)?;
                let killed = raid.attack_boss(attacker, damage)?;
                let msg = if killed {
                    format!("Seat {} struck the killing blow!", attacker.0)
                } else {
                    format!("Seat {} dealt {damage} to the boss.", attacker.0)
                };
                self.push_toast(
                    if killed {
                        ToastKind::Success
                    } else {
                        ToastKind::Info
                    },
                    "Boss Strike",
                    msg,
                );
                Ok(())
            }
            ScreensAction::RaidAttackPlayer {
                attacker,
                target,
                damage,
            } => {
                let raid = self
                    .raid_session
                    .as_mut()
                    .ok_or(ScreensError::NoRaidSession)?;
                let elim = raid.attack_player(attacker, target, damage)?;
                let msg = if elim {
                    format!("Seat {} eliminated Seat {}!", attacker.0, target.0)
                } else {
                    format!("Seat {} hit Seat {} for {damage}.", attacker.0, target.0)
                };
                self.push_toast(ToastKind::Warning, "PvP Strike", msg);
                Ok(())
            }
            ScreensAction::OpenBetrayalConfirm => {
                let viewer = self.raid_viewer;
                let raid = self
                    .raid_session
                    .as_ref()
                    .ok_or(ScreensError::NoRaidSession)?;
                match raid.check_betrayal_eligibility(viewer) {
                    Ok(()) => {
                        self.betrayal_confirm_open = true;
                        self.active_screen = ActiveScreen::RaccoonRaidHud;
                        Ok(())
                    }
                    Err(err) => {
                        self.betrayal_confirm_open = false;
                        self.push_toast(ToastKind::Warning, "Betrayal Locked", err.to_string());
                        Err(ScreensError::Raid(err))
                    }
                }
            }
            ScreensAction::CancelBetrayalConfirm => {
                self.betrayal_confirm_open = false;
                Ok(())
            }
            ScreensAction::ConfirmBetrayal => {
                if !self.betrayal_confirm_open {
                    return Err(ScreensError::ConfirmModalClosed);
                }
                let viewer = self.raid_viewer;
                let raid = self
                    .raid_session
                    .as_mut()
                    .ok_or(ScreensError::NoRaidSession)?;
                let window = raid.trigger_betrayal(viewer)?;
                self.betrayal_confirm_open = false;
                self.active_screen = ActiveScreen::RaccoonRaidHud;
                self.push_toast(ToastKind::Warning, "BETRAYAL ALERT!", window.warning_banner);
                Ok(())
            }
            ScreensAction::RespondToBetrayal { seat, response } => {
                let raid = self
                    .raid_session
                    .as_mut()
                    .ok_or(ScreensError::NoRaidSession)?;
                raid.respond_to_betrayal(seat, response)?;
                self.push_toast(
                    ToastKind::Info,
                    "Response Logged",
                    format!("Seat {} chose {response:?}.", seat.0),
                );
                Ok(())
            }
            ScreensAction::FinalizeBetrayalWindow => {
                let raid = self
                    .raid_session
                    .as_mut()
                    .ok_or(ScreensError::NoRaidSession)?;
                let res = raid.finalize_betrayal_window()?;
                self.push_toast(
                    ToastKind::Warning,
                    "Alliance Fractured!",
                    format!(
                        "Seat {} stole {} frags; Bounty Escrow: {} frags.",
                        res.traitor.0, res.heist_fragments, res.bounty_fragments
                    ),
                );
                Ok(())
            }
            ScreensAction::ChaosFlip { traitor } => {
                let raid = self
                    .raid_session
                    .as_mut()
                    .ok_or(ScreensError::NoRaidSession)?;
                raid.chaos_flip(traitor)?;
                self.push_toast(
                    ToastKind::Warning,
                    "Chaos Escalation!",
                    "Free-For-All PvPvE initiated!",
                );
                Ok(())
            }
            ScreensAction::AttemptTraitorEscape { traitor } => {
                let raid = self
                    .raid_session
                    .as_mut()
                    .ok_or(ScreensError::NoRaidSession)?;
                raid.attempt_traitor_escape(traitor)?;
                self.push_toast(
                    ToastKind::Success,
                    "Extraction Complete!",
                    format!("Arch-Traitor Seat {} escaped with the loot!", traitor.0),
                );
                Ok(())
            }
            ScreensAction::ClearToasts => {
                self.toasts.clear();
                Ok(())
            }
        }
    }

    /// Computes a deterministic 64-bit FNV-1a digest over screen state, run digest, raid digest, and modals.
    #[must_use]
    pub fn state_digest(&self) -> u64 {
        let raid_digest = self
            .raid_session
            .as_ref()
            .map_or_else(|| "none".to_owned(), RaccoonRaidSession::replay_digest);
        let latest_toast = self.toasts.last().map_or("", |t| t.title.as_str());
        let buf = format!(
            "screen={:?}|actor={}|viewer={}|draft_dismissed={}|confirm_open={}|run={:016x}|raid={raid_digest}|toasts={}|last_toast={latest_toast}",
            self.active_screen,
            self.run_actor.0,
            self.raid_viewer.0,
            self.blessing_draft_dismissed,
            self.betrayal_confirm_open,
            self.run_session.replay_digest(),
            self.toasts.len(),
        );
        digest_bytes(buf.as_bytes())
    }

    /// Returns the hex-formatted FNV-1a state digest.
    #[must_use]
    pub fn state_digest_hex(&self) -> String {
        format!("{:016x}", self.state_digest())
    }

    fn sync_screen_from_run_phase(&mut self) {
        self.active_screen = match self.run_session.phase() {
            RunPhase::MapSelection
            | RunPhase::InCombat { .. }
            | RunPhase::Victory
            | RunPhase::Defeat => ActiveScreen::StarMap,
            RunPhase::BlessingDraft { .. } => {
                if self.blessing_draft_dismissed {
                    ActiveScreen::StarMap
                } else {
                    ActiveScreen::BlessingDraft
                }
            }
            RunPhase::OccurrenceChoice { .. } => ActiveScreen::Occurrence,
            RunPhase::Shop { .. } | RunPhase::Respite { .. } => ActiveScreen::ShopRespite,
            RunPhase::RewardVault { .. } => ActiveScreen::StarMap,
        };
    }

    fn emit_shop_error_toast(&mut self, fallback_title: &str, err: &RunError) {
        let title = if matches!(err, RunError::InsufficientFragments { .. }) {
            "Insufficient Cosmic Fragments"
        } else {
            fallback_title
        };
        self.push_toast(ToastKind::Error, title, err.to_string());
    }

    fn push_toast(&mut self, kind: ToastKind, title: impl Into<String>, detail: impl Into<String>) {
        let id = self.next_toast_id;
        self.next_toast_id = self.next_toast_id.saturating_add(1);
        if self.toasts.len() >= MAX_TOAST_MESSAGES {
            let _ = self.toasts.remove(0);
        }
        self.toasts.push(ToastMessage {
            id,
            kind,
            title: title.into(),
            detail: detail.into(),
        });
    }
}

/// Summary artifact returned by [`showcase_roguelike_bevy_screens`] for MCP/CLI demos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoguelikeScreensShowcase {
    /// Star-Map Act title rendered in the showcase.
    pub act_title: String,
    /// Number of positioned nodes rendered on Act I.
    pub star_map_node_count: usize,
    /// Number of blessing options shown in the 3-card draft modal.
    pub blessing_draft_options: usize,
    /// Sample synergy hint emitted on the draft modal.
    pub sample_synergy_hint: String,
    /// Confirm that Turn-1 betrayal was blocked with a lockout tooltip.
    pub turn_one_lockout_tooltip: String,
    /// Dramatic alert banner emitted when the Arch-Traitor flipped the table.
    pub betrayal_alert_banner: String,
    /// Bounty pool fragments tracked after fracture.
    pub bounty_pool_fragments: u64,
    /// Final alliance badge after FFA escalation.
    pub escalated_alliance_badge: SeatAllianceBadge,
    /// Deterministic FNV-1a digest of the showcase screen state.
    pub state_digest: String,
}

/// Runs a deterministic end-to-end showcase exercising every GUI screen & HUD view-model.
pub fn showcase_roguelike_bevy_screens() -> RoguelikeScreensShowcase {
    let run_cfg = RunConfig::coop(
        0xE11A_2060_u64,
        vec![
            (PlayerId(1), "Stelle".to_owned(), DeckId::BelobogCitadel),
            (PlayerId(2), "March 7th".to_owned(), DeckId::XianzhouLuofu),
        ],
        WalletMode::Individual,
    );
    let run = DivergentRunSession::new(run_cfg).expect("valid showcase run config");

    let setups = vec![
        SeatSetup {
            seat: SeatId(0),
            name: "Stelle".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::BetrayWhenBossBelowHpPct {
                hp_pct_threshold: DEFAULT_BETRAY_HP_THRESHOLD_PCT,
            },
        },
        SeatSetup {
            seat: SeatId(1),
            name: "March 7th".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::SurviveAsLoyalTrailblazer,
        },
        SeatSetup {
            seat: SeatId(2),
            name: "Dan Heng".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::DealKillingBlowToBoss,
        },
        SeatSetup {
            seat: SeatId(3),
            name: "Silver Wolf".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::HoardCurios { target: 2 },
        },
    ];
    let raid = RaccoonRaidSession::new(
        "screens-showcase-raid",
        setups,
        "Lordly Trashcan Prime",
        100,
        0,
        BetrayalGuard::default(),
    )
    .expect("valid showcase raid session");

    let mut state = RoguelikeScreensState::new(run, Some(raid));
    let star_map = state.star_map_view();
    let act_title = star_map.act_title.clone();
    let star_map_node_count = star_map.nodes.len();

    // Advance onto a combat node if reachable, otherwise first reachable node.
    if let Some(target) = star_map
        .nodes
        .iter()
        .find(|n| n.clickable && matches!(n.kind, ef_divergent_roguelike_session::NodeKind::Combat))
        .or_else(|| star_map.nodes.iter().find(|n| n.clickable))
        .map(|n| n.id)
    {
        let _ = state.apply(ScreensAction::TravelToNode { node: target });
        if matches!(state.run_session.phase(), RunPhase::InCombat { .. }) {
            let _ = state.apply(ScreensAction::ResolveCurrentDuel {
                max_bot_steps: DEFAULT_MAX_DUEL_BOT_STEPS,
            });
        }
    }

    let (blessing_draft_options, sample_synergy_hint) = state
        .blessing_draft_modal()
        .map(|m| {
            let hint = m
                .cards
                .first()
                .and_then(|c| c.synergy_hints.first().cloned())
                .unwrap_or_default();
            (m.cards.len(), hint)
        })
        .unwrap_or((0, String::new()));

    // Verify Turn-1 betrayal lockout tooltip.
    let turn_one_lockout_tooltip = state
        .raccoon_raid_hud()
        .and_then(|h| h.betray_button.lockout_tooltip)
        .unwrap_or_default();

    // Drive raid to Turn-2 betrayal -> Alert Banner -> Loyalist response -> 1v3 Bounty -> FFA escalation.
    let _ = state.apply(ScreensAction::RaidDepositLoot {
        fragments: 100,
        curio: Some(("Golden Trash Lid".to_owned(), "Stellar".to_owned())),
    });
    let _ = state.apply(ScreensAction::RaidAdvanceTurn);
    let _ = state.apply(ScreensAction::RaidAttackBoss {
        attacker: SeatId(1),
        damage: 65,
    });
    let _ = state.apply(ScreensAction::OpenBetrayalConfirm);
    let _ = state.apply(ScreensAction::ConfirmBetrayal);
    let betrayal_alert_banner = state
        .raccoon_raid_hud()
        .and_then(|h| h.alert_banner.map(|b| b.headline))
        .unwrap_or_default();

    let _ = state.apply(ScreensAction::RespondToBetrayal {
        seat: SeatId(1),
        response: BetrayalResponse::FortifyStash,
    });
    let _ = state.apply(ScreensAction::RespondToBetrayal {
        seat: SeatId(2),
        response: BetrayalResponse::BraceForCounterattack,
    });
    let _ = state.apply(ScreensAction::RespondToBetrayal {
        seat: SeatId(3),
        response: BetrayalResponse::Pass,
    });
    let _ = state.apply(ScreensAction::FinalizeBetrayalWindow);
    let bounty_pool_fragments = state
        .raccoon_raid_hud()
        .map_or(0, |h| h.bounty_tracker.total_bounty_fragments);

    let _ = state.apply(ScreensAction::ChaosFlip { traitor: SeatId(0) });
    let escalated_alliance_badge = state
        .raccoon_raid_hud()
        .and_then(|h| h.seats.first().map(|s| s.alliance_badge))
        .unwrap_or(SeatAllianceBadge::LoyalRaider);

    RoguelikeScreensShowcase {
        act_title,
        star_map_node_count,
        blessing_draft_options,
        sample_synergy_hint,
        turn_one_lockout_tooltip,
        betrayal_alert_banner,
        bounty_pool_fragments,
        escalated_alliance_badge,
        state_digest: state.state_digest_hex(),
    }
}
