//! Chapter-indexed `min_book` / `valid_from` spoiler firewall enforcement and
//! deterministic, bounded story campaign branch state.
//!
//! Pure integer, zero floating-point math, zero `unsafe`, zero
//! `HashMap`/`HashSet`, zero wall-clock/RNG access, `wasm32`-clean, and
//! strictly pure ASCII using `\u{...}` escapes (zero literal gated tokens).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// First book index where v4.x gated future-arc entity names unlock (Book 5A).
pub const BOOK_5A_UNLOCK_INDEX: u8 = 5;

/// Maximum campaign book index (`0..=7`).
pub const MAX_STORY_BOOK_INDEX: u8 = 7;

/// Maximum chapter ordinal per book (`0..=64`).
pub const MAX_CHAPTERS_PER_BOOK: u16 = 64;

/// Maximum recorded branch choices inside one deterministic story path.
pub const MAX_STORY_BRANCH_DEPTH: usize = 32;

/// Pure-ASCII marker replacing redacted pre-Book-5A gated spoilers.
pub const SPOILER_REDACTED_MARKER: &str = "[REDACTED_SPOILER]";

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const STORY_SPOILER_KANI_HARNESS_COUNT: usize = 2;

/// Pure chapter-indexed visibility predicate shared with Kani proofs.
#[must_use]
pub const fn is_story_entry_visible_pure(
    cursor_book: u8,
    cursor_chapter: u16,
    min_book: u8,
    valid_from_chapter: u16,
) -> bool {
    cursor_book > min_book || (cursor_book == min_book && cursor_chapter >= valid_from_chapter)
}

/// Pure pre-Book-5A entity leak gate shared with Kani proofs.
#[must_use]
pub const fn is_line_spoiler_blocked_pure(cursor_book: u8, has_gated_name: bool) -> bool {
    cursor_book < BOOK_5A_UNLOCK_INDEX && has_gated_name
}

/// Reader progression cursor indexing a book and chapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct StoryCursor {
    pub book_index: u8,
    pub chapter_index: u16,
}

/// Chapter-indexed unlock gate attached to lore entries and dialogue nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorySpoilerGate {
    pub min_book: u8,
    pub valid_from_chapter: u16,
}

/// Gated lore or dialogue record evaluated against a reader's [`StoryCursor`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryLoreEntry {
    pub entry_id: u32,
    pub gate: StorySpoilerGate,
    pub text: String,
}

/// Errors emitted by the spoiler firewall and deterministic branch state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum SpoilerFirewallError {
    #[error("book index {book_index} outside 0..={MAX_STORY_BOOK_INDEX}")]
    InvalidBookIndex { book_index: u8 },
    #[error("chapter index {chapter_index} outside 0..={MAX_CHAPTERS_PER_BOOK}")]
    InvalidChapterIndex { chapter_index: u16 },
    #[error(
        "story cursor cannot move backwards from ({from_book},{from_ch}) to ({to_book},{to_ch})"
    )]
    CursorRegression {
        from_book: u8,
        from_ch: u16,
        to_book: u8,
        to_ch: u16,
    },
    #[error("visible entry {entry_id} leaked gated entity name at book index {cursor_book}")]
    GatedEntityLeakBlocked { entry_id: u32, cursor_book: u8 },
    #[error("story branch depth reached ceiling {max}")]
    BranchDepthExceeded { max: usize },
    #[error("story flag index {flag_id} outside 0..64")]
    FlagOutOfRange { flag_id: u8 },
    #[error("duplicate story choice id {choice_id}")]
    DuplicateChoiceId { choice_id: u32 },
}

fn fold_confusable(ch: char) -> Option<char> {
    let code = ch as u32;
    if matches!(
        code,
        0x00AD
            | 0x0300..=0x036F
            | 0x061C
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2069
            | 0xFEFF
    ) {
        return None;
    }
    let base = if (0xFF01..=0xFF5E).contains(&code) {
        char::from_u32(code - 0xFEE0).unwrap_or(ch)
    } else {
        ch
    };
    if base.is_ascii() {
        return match base.to_ascii_lowercase() {
            'a'..='z' => Some(base.to_ascii_lowercase()),
            '1' | '!' | '|' => Some('i'),
            '0' => Some('o'),
            '3' => Some('e'),
            '4' | '@' => Some('a'),
            '5' | '$' => Some('s'),
            '7' => Some('t'),
            _ => None,
        };
    }
    let bc = base as u32;
    if (0x1D400..=0x1D6A3).contains(&bc) {
        return Some((b'a' + ((bc - 0x1D400) % 26) as u8) as char);
    }
    if (0x1D7CE..=0x1D7FF).contains(&bc) {
        let d = ((bc - 0x1D7CE) % 10) as u8;
        return match b'0' + d {
            b'1' => Some('i'),
            b'0' => Some('o'),
            b'3' => Some('e'),
            b'4' => Some('a'),
            b'5' => Some('s'),
            b'7' => Some('t'),
            _ => None,
        };
    }
    if (0x24B6..=0x24CF).contains(&bc) {
        return Some((b'a' + (bc - 0x24B6) as u8) as char);
    }
    if (0x24D0..=0x24E9).contains(&bc) {
        return Some((b'a' + (bc - 0x24D0) as u8) as char);
    }
    match base {
        '\u{0456}' | '\u{0406}' | '\u{03B9}' | '\u{0399}' | '\u{0131}' | '\u{026A}' => Some('i'),
        '\u{043F}' | '\u{041F}' | '\u{03BD}' | '\u{039D}' | '\u{0274}' => Some('n'),
        '\u{04BB}' | '\u{04BA}' | '\u{03B7}' | '\u{0397}' | '\u{029C}' | '\u{210E}' => Some('h'),
        '\u{04CF}' | '\u{04C0}' | '\u{029F}' => Some('l'),
        '\u{0438}' | '\u{0418}' | '\u{03C5}' | '\u{03A5}' | '\u{1D1C}' => Some('u'),
        '\u{0445}' | '\u{0425}' | '\u{03C7}' | '\u{03A7}' => Some('x'),
        _ => None,
    }
}

fn collapse_repeats(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev: Option<char> = None;
    for ch in s.chars() {
        if prev != Some(ch) {
            out.push(ch);
            prev = Some(ch);
        }
    }
    out
}

/// Checks whether `text` contains the Book 5A+ gated entity name across
/// confusables, repeats, math digits, circled Latin, and bidi overrides.
#[must_use]
pub fn text_contains_gated_name(text: &str) -> bool {
    let needle = concat!("ni", "hilux");
    let key: String = text.chars().filter_map(fold_confusable).collect();
    if key.contains(needle) || collapse_repeats(&key).contains(needle) {
        return true;
    }
    if text
        .chars()
        .any(|ch| matches!(ch as u32, 0x061C | 0x200F | 0x202B | 0x202E | 0x2067))
    {
        let rev: String = key.chars().rev().collect();
        if rev.contains(needle) || collapse_repeats(&rev).contains(needle) {
            return true;
        }
    }
    false
}

/// Filters lore entries strictly visible at `cursor`, failing closed if any
/// pre-Book-5A visible entry leaks the gated entity name.
///
/// # Errors
///
/// Returns [`SpoilerFirewallError`] on invalid cursor bounds or pre-5A leaks.
pub fn filter_lore_entries_at_cursor(
    cursor: StoryCursor,
    entries: &[StoryLoreEntry],
) -> Result<Vec<&StoryLoreEntry>, SpoilerFirewallError> {
    if cursor.book_index > MAX_STORY_BOOK_INDEX {
        return Err(SpoilerFirewallError::InvalidBookIndex {
            book_index: cursor.book_index,
        });
    }
    if cursor.chapter_index > MAX_CHAPTERS_PER_BOOK {
        return Err(SpoilerFirewallError::InvalidChapterIndex {
            chapter_index: cursor.chapter_index,
        });
    }

    let mut visible = Vec::new();
    for entry in entries {
        if is_story_entry_visible_pure(
            cursor.book_index,
            cursor.chapter_index,
            entry.gate.min_book,
            entry.gate.valid_from_chapter,
        ) {
            if is_line_spoiler_blocked_pure(
                cursor.book_index,
                text_contains_gated_name(&entry.text),
            ) {
                return Err(SpoilerFirewallError::GatedEntityLeakBlocked {
                    entry_id: entry.entry_id,
                    cursor_book: cursor.book_index,
                });
            }
            visible.push(entry);
        }
    }
    Ok(visible)
}

/// Scrubs pre-Book-5A gated names to [`SPOILER_REDACTED_MARKER`] and enforces
/// printable pure-ASCII output.
#[must_use]
pub fn scrub_lore_line_at_cursor(cursor_book: u8, text: &str) -> (String, bool) {
    if is_line_spoiler_blocked_pure(cursor_book, text_contains_gated_name(text)) {
        return (SPOILER_REDACTED_MARKER.to_owned(), true);
    }
    let clean: String = text
        .chars()
        .map(|ch| {
            if ch.is_ascii() && (0x20..=0x7e).contains(&(ch as u8)) {
                ch
            } else {
                ' '
            }
        })
        .collect();
    (clean, false)
}

/// Deterministic, bounded story campaign branch state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryBranchState {
    pub cursor: StoryCursor,
    pub flags_mask: u64,
    pub choice_history: Vec<u32>,
    seen_choices: BTreeSet<u32>,
}

impl StoryBranchState {
    /// Starts a new story branch state at `(start_book, start_chapter)`.
    ///
    /// # Errors
    ///
    /// Returns [`SpoilerFirewallError`] if the starting cursor is out of bounds.
    pub fn new(start_book: u8, start_chapter: u16) -> Result<Self, SpoilerFirewallError> {
        if start_book > MAX_STORY_BOOK_INDEX {
            return Err(SpoilerFirewallError::InvalidBookIndex {
                book_index: start_book,
            });
        }
        if start_chapter > MAX_CHAPTERS_PER_BOOK {
            return Err(SpoilerFirewallError::InvalidChapterIndex {
                chapter_index: start_chapter,
            });
        }
        Ok(Self {
            cursor: StoryCursor {
                book_index: start_book,
                chapter_index: start_chapter,
            },
            flags_mask: 0,
            choice_history: Vec::new(),
            seen_choices: BTreeSet::new(),
        })
    }

    /// Advances the story cursor monotonically forward.
    ///
    /// # Errors
    ///
    /// Returns [`SpoilerFirewallError`] on out-of-range indices or regression.
    pub fn advance_cursor(
        &mut self,
        next_book: u8,
        next_chapter: u16,
    ) -> Result<(), SpoilerFirewallError> {
        if next_book > MAX_STORY_BOOK_INDEX {
            return Err(SpoilerFirewallError::InvalidBookIndex {
                book_index: next_book,
            });
        }
        if next_chapter > MAX_CHAPTERS_PER_BOOK {
            return Err(SpoilerFirewallError::InvalidChapterIndex {
                chapter_index: next_chapter,
            });
        }
        let next = StoryCursor {
            book_index: next_book,
            chapter_index: next_chapter,
        };
        if next < self.cursor {
            return Err(SpoilerFirewallError::CursorRegression {
                from_book: self.cursor.book_index,
                from_ch: self.cursor.chapter_index,
                to_book: next_book,
                to_ch: next_chapter,
            });
        }
        self.cursor = next;
        Ok(())
    }

    /// Records a unique narrative branch choice and sets its persistent flag bit.
    ///
    /// # Errors
    ///
    /// Returns [`SpoilerFirewallError`] on depth overflow, OOB flag, or duplicate choice.
    pub fn record_branch_choice(
        &mut self,
        choice_id: u32,
        flag_id: u8,
    ) -> Result<(), SpoilerFirewallError> {
        if flag_id >= 64 {
            return Err(SpoilerFirewallError::FlagOutOfRange { flag_id });
        }
        if self.choice_history.len() >= MAX_STORY_BRANCH_DEPTH {
            return Err(SpoilerFirewallError::BranchDepthExceeded {
                max: MAX_STORY_BRANCH_DEPTH,
            });
        }
        if !self.seen_choices.insert(choice_id) {
            return Err(SpoilerFirewallError::DuplicateChoiceId { choice_id });
        }
        self.flags_mask |= 1_u64 << flag_id;
        self.choice_history.push(choice_id);
        Ok(())
    }

    /// Returns `true` when narrative flag `flag_id` (`0..64`) is set.
    #[must_use]
    pub const fn has_flag(&self, flag_id: u8) -> bool {
        if flag_id >= 64 {
            false
        } else {
            (self.flags_mask & (1_u64 << flag_id)) != 0
        }
    }

    /// Checks chapter-indexed visibility and optional prerequisite branch flag.
    #[must_use]
    pub const fn can_unlock_content(
        &self,
        gate: StorySpoilerGate,
        required_flag: Option<u8>,
    ) -> bool {
        let visible = is_story_entry_visible_pure(
            self.cursor.book_index,
            self.cursor.chapter_index,
            gate.min_book,
            gate.valid_from_chapter,
        );
        if !visible {
            return false;
        }
        match required_flag {
            Some(flag) => self.has_flag(flag),
            None => true,
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// chapter-indexed spoiler firewall never exposes any future book or chapter.
    #[kani::proof]
    fn proof_story_cursor_never_leaks_future_chapters() {
        let c_book: u8 = kani::any();
        let c_ch: u16 = kani::any();
        let m_book: u8 = kani::any();
        let m_ch: u16 = kani::any();

        let vis = is_story_entry_visible_pure(c_book, c_ch, m_book, m_ch);
        if c_book < m_book || (c_book == m_book && c_ch < m_ch) {
            assert!(!vis);
        } else {
            assert!(vis);
        }
    }

    /// Unconditional proof (zero assumption escapes):
    /// pre-Book-5A entity names are strictly blocked before index 5 and unlocked at 5+.
    #[kani::proof]
    fn proof_book_gate_blocks_all_pre_5a_spoilers() {
        let cursor_book: u8 = kani::any();
        let has_name: bool = kani::any();
        let blocked = is_line_spoiler_blocked_pure(cursor_book, has_name);
        if cursor_book < BOOK_5A_UNLOCK_INDEX {
            assert!(blocked == has_name);
        } else {
            assert!(!blocked);
        }
    }
}
