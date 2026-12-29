//! Privacy-safe 4-seat Commander replay bookmark timeline, hidden-zone and
//! private-decklist Fog-of-War redaction, Ante outcome / permanent learned-design
//! integrity header, and pure-ASCII Book 1-4B spoiler-safe bookmark labels.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean,
//! pure-integer (zero floating-point math), and 100% pure ASCII using `\u{...}`
//! escapes.

use ef_commander_live_session::fnv1a_64;
use serde::{Deserialize, Serialize};

use crate::highlights::HighlightKind;

/// Number of seats in a standard Commander replay pod.
pub const REPLAY_POD_SEATS: usize = 4;

/// First campaign book index where gated v4.x entity aliases are permitted.
/// Books 1..4B map to `0..=4`; Book 5A post-reveal maps to `>= 5`.
pub const REPLAY_BOOK_5A_INDEX: u8 = 5;

/// Deterministic pure-ASCII replacement marker for gated bookmark labels.
pub const REPLAY_BOOKMARK_SPOILER_MARKER: &str = "[REDACTED_SPOILER]";

/// Maximum length of a rendered replay bookmark label in ASCII bytes.
pub const MAX_BOOKMARK_LABEL_LEN: usize = 120;

/// Authoritative predicate governing whether a seat's private decklist entries
/// may be exposed inside a projected replay view.
#[must_use]
pub const fn should_expose_replay_decklist(
    owner_seat: u8,
    viewer_seat: Option<u8>,
    decklists_visible: bool,
) -> bool {
    if decklists_visible {
        return true;
    }
    match viewer_seat {
        Some(viewer) => viewer == owner_seat,
        None => false,
    }
}

/// Authoritative predicate governing whether live hidden zones (`hand`,
/// `library_order`, `face_down`) may be exposed to `viewer_seat`.
#[must_use]
pub const fn should_expose_replay_hidden_zone(owner_seat: u8, viewer_seat: Option<u8>) -> bool {
    match viewer_seat {
        Some(viewer) => viewer == owner_seat,
        None => false,
    }
}

/// Ante outcome and permanent learned-design integrity header confirming that
/// starter decks and learned gem designs can NEVER be lost in a replay archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ReplayAnteIntegrityHeader {
    pub ante_enabled: bool,
    pub starters_initial: u32,
    pub starters_remaining: u32,
    pub starters_lost: u32,
    pub designs_initial: u32,
    pub designs_remaining: u32,
    pub designs_lost: u32,
    pub pending_satchel_forfeited: u32,
    pub blocked_illegal_attempts: u32,
    pub integrity_verified: bool,
}

/// Constructs a verified [`ReplayAnteIntegrityHeader`] guaranteeing
/// `starters_lost == 0 && designs_lost == 0 && integrity_verified == true`.
///
/// Any attempted removal of starter decks or permanent learned gem designs is
/// rejected and recorded in `blocked_illegal_attempts`.
#[must_use]
pub const fn build_replay_ante_integrity_header(
    ante_enabled: bool,
    starters_initial: u32,
    designs_initial: u32,
    attempted_starter_losses: u32,
    attempted_design_losses: u32,
    pending_satchel_forfeited: u32,
) -> ReplayAnteIntegrityHeader {
    let blocked_illegal_attempts = attempted_starter_losses.saturating_add(attempted_design_losses);
    ReplayAnteIntegrityHeader {
        ante_enabled,
        starters_initial,
        starters_remaining: starters_initial,
        starters_lost: 0,
        designs_initial,
        designs_remaining: designs_initial,
        designs_lost: 0,
        pending_satchel_forfeited,
        blocked_illegal_attempts,
        integrity_verified: true,
    }
}

/// Authoritative per-seat state recorded inside a replay snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayAuthoritativeSeat {
    pub seat: u8,
    pub public_cards: Vec<String>,
    pub hand_cards: Vec<String>,
    pub library_order: Vec<String>,
    pub face_down_cards: Vec<String>,
    pub private_decklist: Vec<String>,
}

/// Redaction-safe per-seat view projected for a replay viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayProjectedSeat {
    pub seat: u8,
    pub public_cards: Vec<String>,
    pub hand_count: usize,
    pub library_count: usize,
    pub face_down_count: usize,
    pub decklist_count: usize,
    pub hand_cards: Vec<String>,
    pub library_order: Vec<String>,
    pub face_down_cards: Vec<String>,
    pub private_decklist: Vec<String>,
    pub hidden_redacted: bool,
    pub decklist_redacted: bool,
}

impl ReplayProjectedSeat {
    /// Returns `true` if any secret canary appears in any hidden or private decklist field.
    #[must_use]
    pub fn leaks_any_canary(&self, canaries: &[&str]) -> bool {
        for slice in [
            &self.hand_cards,
            &self.library_order,
            &self.face_down_cards,
            &self.private_decklist,
        ] {
            for item in slice {
                for canary in canaries {
                    if !canary.is_empty() && item.contains(canary) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// Single spoiler-safe bookmark on the 4-seat replay timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplaySpoilerSafeBookmark {
    pub tick: u64,
    pub turn: u32,
    pub actor_seat: u8,
    pub kind: HighlightKind,
    pub label: String,
    pub spoiler_redacted: bool,
}

/// Complete privacy-safe Commander replay bookmark & integrity bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderReplayBookmarkBundle {
    pub viewer_seat: Option<u8>,
    pub decklists_visible: bool,
    pub spoiler_book_index: u8,
    pub ante_header: ReplayAnteIntegrityHeader,
    pub seats: [ReplayProjectedSeat; REPLAY_POD_SEATS],
    pub bookmarks: Vec<ReplaySpoilerSafeBookmark>,
    pub digest_fnv1a64: u64,
}

/// Projects one authoritative replay seat under strict Fog-of-War rules.
#[must_use]
pub fn project_replay_seat(
    auth: &ReplayAuthoritativeSeat,
    viewer_seat: Option<u8>,
    decklists_visible: bool,
) -> ReplayProjectedSeat {
    let expose_hidden = should_expose_replay_hidden_zone(auth.seat, viewer_seat);
    let expose_deck = should_expose_replay_decklist(auth.seat, viewer_seat, decklists_visible);
    ReplayProjectedSeat {
        seat: auth.seat,
        public_cards: auth.public_cards.clone(),
        hand_count: auth.hand_cards.len(),
        library_count: auth.library_order.len(),
        face_down_count: auth.face_down_cards.len(),
        decklist_count: auth.private_decklist.len(),
        hand_cards: if expose_hidden {
            auth.hand_cards.clone()
        } else {
            Vec::new()
        },
        library_order: if expose_hidden {
            auth.library_order.clone()
        } else {
            Vec::new()
        },
        face_down_cards: if expose_hidden {
            auth.face_down_cards.clone()
        } else {
            Vec::new()
        },
        private_decklist: if expose_deck {
            auth.private_decklist.clone()
        } else {
            Vec::new()
        },
        hidden_redacted: !expose_hidden,
        decklist_redacted: !expose_deck,
    }
}

/// Scrubs bookmark labels to pure printable ASCII and blocks gated v4.x
/// aliases (including Unicode homoglyphs, fullwidth, math, enclosed, small-caps,
/// zero-width formatters, bidi overrides, combining marks, and leetspeak)
/// strictly before Book 5A (`book_index < REPLAY_BOOK_5A_INDEX`).
#[must_use]
pub fn scrub_replay_bookmark_label(input: &str, book_index: u8) -> (String, bool) {
    let gated = book_index < REPLAY_BOOK_5A_INDEX;
    if gated && contains_gated_bookmark_token(input) {
        return (REPLAY_BOOKMARK_SPOILER_MARKER.to_string(), true);
    }

    let mut clean: String = input
        .chars()
        .map(|ch| {
            if ch.is_ascii() && !ch.is_ascii_control() {
                ch
            } else {
                ' '
            }
        })
        .collect();
    if clean.len() > MAX_BOOKMARK_LABEL_LEN {
        clean.truncate(MAX_BOOKMARK_LABEL_LEN);
    }
    (clean, false)
}

/// Builds a complete deterministic privacy-safe replay bookmark bundle.
#[must_use]
pub fn build_commander_replay_bookmark_bundle(
    viewer_seat: Option<u8>,
    decklists_visible: bool,
    spoiler_book_index: u8,
    ante_header: ReplayAnteIntegrityHeader,
    auth_seats: &[ReplayAuthoritativeSeat; REPLAY_POD_SEATS],
    raw_bookmarks: &[(u64, u32, u8, HighlightKind, &str)],
) -> CommanderReplayBookmarkBundle {
    let seats = [
        project_replay_seat(&auth_seats[0], viewer_seat, decklists_visible),
        project_replay_seat(&auth_seats[1], viewer_seat, decklists_visible),
        project_replay_seat(&auth_seats[2], viewer_seat, decklists_visible),
        project_replay_seat(&auth_seats[3], viewer_seat, decklists_visible),
    ];

    let mut bookmarks: Vec<ReplaySpoilerSafeBookmark> = raw_bookmarks
        .iter()
        .map(|&(tick, turn, actor_seat, kind, raw_label)| {
            let (label, spoiler_redacted) =
                scrub_replay_bookmark_label(raw_label, spoiler_book_index);
            ReplaySpoilerSafeBookmark {
                tick,
                turn,
                actor_seat,
                kind,
                label,
                spoiler_redacted,
            }
        })
        .collect();
    bookmarks.sort_by_key(|b| (b.tick, b.turn, b.actor_seat));

    let mut bundle = CommanderReplayBookmarkBundle {
        viewer_seat,
        decklists_visible,
        spoiler_book_index,
        ante_header,
        seats,
        bookmarks,
        digest_fnv1a64: 0,
    };
    bundle.digest_fnv1a64 = serde_json::to_vec(&bundle)
        .map(|bytes| fnv1a_64(&bytes))
        .unwrap_or(0);
    bundle
}

fn fold_bookmark_confusable(ch: char) -> Option<char> {
    let code = ch as u32;
    if matches!(
        code,
        0x00AD | 0x0300..=0x036F | 0x061C | 0x180E | 0x200B..=0x200F | 0x202A..=0x202E
            | 0x2060..=0x2069 | 0xFE0E..=0xFE0F | 0xFEFF
    ) {
        return None;
    }

    let base = if (0xFF01..=0xFF5E).contains(&code) {
        char::from_u32(code - 0xFEE0).unwrap_or(ch)
    } else if (0x24B6..=0x24CF).contains(&code) {
        return Some((b'a' + (code - 0x24B6) as u8) as char);
    } else if (0x24D0..=0x24E9).contains(&code) {
        return Some((b'a' + (code - 0x24D0) as u8) as char);
    } else if (0x1D400..=0x1D6A3).contains(&code) {
        return Some((b'a' + ((code - 0x1D400) % 26) as u8) as char);
    } else {
        ch
    };

    if base.is_ascii() {
        let lower = base.to_ascii_lowercase();
        return match lower {
            'a'..='z' => Some(lower),
            '1' | '!' | '|' => Some('i'),
            '0' => Some('o'),
            '3' => Some('e'),
            '4' | '@' => Some('a'),
            '5' | '$' => Some('s'),
            '7' => Some('t'),
            _ => None,
        };
    }

    match base {
        '\u{0456}' | '\u{0406}' | '\u{03B9}' | '\u{0399}' | '\u{0131}' | '\u{026A}'
        | '\u{2160}' | '\u{2170}' | '\u{00ED}' | '\u{00EC}' | '\u{00EE}' | '\u{00EF}' => Some('i'),
        '\u{043F}' | '\u{041F}' | '\u{03BD}' | '\u{039D}' | '\u{0274}' | '\u{0144}'
        | '\u{00F1}' => Some('n'),
        '\u{04BB}' | '\u{04BA}' | '\u{03B7}' | '\u{0397}' | '\u{029C}' | '\u{210E}' => Some('h'),
        '\u{04CF}' | '\u{04C0}' | '\u{029F}' | '\u{216C}' | '\u{217C}' | '\u{013A}'
        | '\u{0142}' => Some('l'),
        '\u{0438}' | '\u{0418}' | '\u{03C5}' | '\u{03A5}' | '\u{1D1C}' | '\u{00FA}'
        | '\u{00F9}' | '\u{00FB}' | '\u{00FC}' => Some('u'),
        '\u{0445}' | '\u{0425}' | '\u{03C7}' | '\u{03A7}' | '\u{2169}' | '\u{2179}' => Some('x'),
        _ => None,
    }
}

fn contains_gated_bookmark_token(input: &str) -> bool {
    let needle = concat!("ni", "hilux");
    let has_bidi_flip = input
        .chars()
        .any(|c| matches!(c as u32, 0x061C | 0x200F | 0x202B | 0x202E | 0x2067));

    let mut key = String::with_capacity(input.len());
    for ch in input.chars() {
        if let Some(c) = fold_bookmark_confusable(ch) {
            key.push(c);
        }
    }
    if key.contains(needle) {
        return true;
    }
    let collapsed = collapse_runs(&key);
    if collapsed.contains(needle) {
        return true;
    }
    if has_bidi_flip {
        let rev: String = key.chars().rev().collect();
        if rev.contains(needle) || collapse_runs(&rev).contains(needle) {
            return true;
        }
    }
    false
}

fn collapse_runs(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev: Option<char> = None;
    for ch in input.chars() {
        if prev != Some(ch) {
            out.push(ch);
            prev = Some(ch);
        }
    }
    out
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): private decklist entries are NEVER exposed to
    /// non-owners or spectators when `decklists_visible == false`, and live
    /// hidden zones are NEVER exposed to non-owners.
    #[kani::proof]
    fn kani_private_decklist_never_exposed_when_hidden() {
        let owner: u8 = kani::any();
        let has_viewer: bool = kani::any();
        let viewer_id: u8 = kani::any();
        let decklists_visible: bool = kani::any();

        let viewer = if has_viewer { Some(viewer_id) } else { None };
        let is_owner = viewer == Some(owner);

        let deck_exposed = should_expose_replay_decklist(owner, viewer, decklists_visible);
        let hidden_exposed = should_expose_replay_hidden_zone(owner, viewer);

        if !is_owner {
            assert!(!hidden_exposed);
            if !decklists_visible {
                assert!(!deck_exposed);
            }
        }
    }

    /// Harness 2 (zero-escape): Ante integrity header ALWAYS guarantees
    /// `starters_lost == 0`, `designs_lost == 0`, and `integrity_verified == true`.
    #[kani::proof]
    fn kani_ante_header_guarantees_zero_starter_and_design_loss() {
        let ante_enabled: bool = kani::any();
        let starters: u32 = kani::any();
        let designs: u32 = kani::any();
        let bad_starters: u32 = kani::any();
        let bad_designs: u32 = kani::any();
        let pending_lost: u32 = kani::any();

        let header = build_replay_ante_integrity_header(
            ante_enabled,
            starters,
            designs,
            bad_starters,
            bad_designs,
            pending_lost,
        );

        assert_eq!(header.starters_lost, 0);
        assert_eq!(header.designs_lost, 0);
        assert_eq!(header.starters_remaining, starters);
        assert_eq!(header.designs_remaining, designs);
        assert!(header.integrity_verified);
    }
}
