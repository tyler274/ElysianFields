//! Verus inductive specification for per-seat network redaction non-interference,
//! bounded client command queues, and bounded UI history FSM invariants.

use vstd::prelude::*;

verus! {

pub enum ZoneVisibility {
    Public,
    OwnerOnly { owner_seat: nat },
    Hidden,
}

pub struct CardSlot {
    pub visibility: ZoneVisibility,
    pub face_id: nat,
    pub is_revealed: bool,
}

pub open spec fn seat_authorized(slot: CardSlot, viewer_seat: nat) -> bool {
    if slot.is_revealed {
        true
    } else {
        match slot.visibility {
            ZoneVisibility::Public => true,
            ZoneVisibility::OwnerOnly { owner_seat } => owner_seat == viewer_seat,
            ZoneVisibility::Hidden => false,
        }
    }
}

pub open spec fn redact_for_seat(slot: CardSlot, viewer_seat: nat) -> Option<nat> {
    if seat_authorized(slot, viewer_seat) {
        Option::Some(slot.face_id)
    } else {
        Option::None
    }
}

pub proof fn lemma_redaction_non_interference(
    slot_a: CardSlot,
    slot_b: CardSlot,
    viewer_seat: nat,
)
    requires
        slot_a.visibility == slot_b.visibility,
        slot_a.is_revealed == slot_b.is_revealed,
        !seat_authorized(slot_a, viewer_seat),
    ensures
        redact_for_seat(slot_a, viewer_seat) == redact_for_seat(slot_b, viewer_seat),
        redact_for_seat(slot_a, viewer_seat) == Option::<nat>::None,
{
}

pub proof fn lemma_redaction_authorized_exact(slot: CardSlot, viewer_seat: nat)
    requires
        seat_authorized(slot, viewer_seat),
    ensures
        redact_for_seat(slot, viewer_seat) == Option::Some(slot.face_id),
{
}

pub struct ClientQueueSpec {
    pub len: nat,
    pub cap: nat,
}

pub open spec fn queue_inv(q: ClientQueueSpec) -> bool {
    q.len <= q.cap
}

pub open spec fn queue_enqueue(q: ClientQueueSpec) -> ClientQueueSpec {
    if q.len < q.cap {
        ClientQueueSpec { len: q.len + 1, cap: q.cap }
    } else {
        q
    }
}

pub open spec fn queue_dequeue(q: ClientQueueSpec) -> ClientQueueSpec {
    if q.len > 0 {
        ClientQueueSpec { len: (q.len - 1) as nat, cap: q.cap }
    } else {
        q
    }
}

pub proof fn lemma_client_queue_bounded(q: ClientQueueSpec)
    requires
        queue_inv(q),
    ensures
        queue_inv(queue_enqueue(q)),
        queue_inv(queue_dequeue(q)),
{
}

pub enum UiScreen {
    Title,
    Lobby,
    DeckSelect,
    MatchActive,
    StackInspect,
    PostMatch,
}

pub open spec fn valid_ui_transition(from: UiScreen, to: UiScreen) -> bool {
    match (from, to) {
        (UiScreen::Title, UiScreen::Lobby) => true,
        (UiScreen::Lobby, UiScreen::DeckSelect) => true,
        (UiScreen::Lobby, UiScreen::Title) => true,
        (UiScreen::DeckSelect, UiScreen::MatchActive) => true,
        (UiScreen::DeckSelect, UiScreen::Lobby) => true,
        (UiScreen::MatchActive, UiScreen::StackInspect) => true,
        (UiScreen::MatchActive, UiScreen::PostMatch) => true,
        (UiScreen::MatchActive, UiScreen::Lobby) => true,
        (UiScreen::StackInspect, UiScreen::MatchActive) => true,
        (UiScreen::PostMatch, UiScreen::Lobby) => true,
        (UiScreen::PostMatch, UiScreen::Title) => true,
        _ => false,
    }
}

pub struct UiHistorySpec {
    pub current: UiScreen,
    pub depth: nat,
    pub max_depth: nat,
}

pub open spec fn ui_history_inv(h: UiHistorySpec) -> bool {
    h.depth <= h.max_depth
}

pub open spec fn ui_push(h: UiHistorySpec, next: UiScreen) -> UiHistorySpec {
    if valid_ui_transition(h.current, next) {
        let next_depth = if h.depth < h.max_depth {
            h.depth + 1
        } else {
            h.max_depth
        };
        UiHistorySpec {
            current: next,
            depth: next_depth,
            max_depth: h.max_depth,
        }
    } else {
        h
    }
}

pub proof fn lemma_ui_history_bounded(h: UiHistorySpec, next: UiScreen)
    requires
        ui_history_inv(h),
    ensures
        ui_history_inv(ui_push(h, next)),
        ui_push(h, next).current != h.current ==> valid_ui_transition(h.current, next),
{
}

} // verus!
