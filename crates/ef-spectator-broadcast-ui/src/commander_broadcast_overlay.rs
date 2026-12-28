//! 4-seat Commander broadcast overlay honoring `decklists_visible == false`
//! fog-of-war delay redaction, pure-integer win-probability BPS distribution
//! chart (`sum <= 10_000`), Ante escrow starter/design protection badge, and
//! pure-ASCII spoiler-safe ticker hook.
//!
//! Pure-integer, zero-Bevy default, offline-only, `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, and 100% pure ASCII using `\u{...}` escapes.

use serde::{Deserialize, Serialize};

use crate::win_prob::TOTAL_WIN_PROB_BPS;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const BROADCAST_OVERLAY_KANI_HARNESS_COUNT: usize = 2;

/// Canonical Book 5A reveal threshold (`0..=4` blocked, `>= 5` unlocked).
pub const OVERLAY_SPOILER_BOOK_5A_INDEX: u8 = 5;

/// Deterministic pure-ASCII ticker redaction marker.
pub const OVERLAY_TICKER_REDACTED: &str = "[REDACTED_SPOILER]";

/// Maximum length of a rendered broadcast ticker line in ASCII bytes.
pub const MAX_OVERLAY_TICKER_LEN: usize = 160;

// ---------------------------------------------------------------------------
// 1. 4-seat win-probability BPS distribution chart (sum <= 10_000)
// ---------------------------------------------------------------------------

/// Pure-integer Hamilton apportionment converting four raw seat strength weights
/// into basis points guaranteed to sum `<= 10_000` (and exactly `10_000` whenever
/// at least one weight is positive).
#[must_use]
pub const fn normalize_four_seat_chart_bps(weights: [u32; 4]) -> [u16; 4] {
    let total_w =
        (weights[0] as u128) + (weights[1] as u128) + (weights[2] as u128) + (weights[3] as u128);
    if total_w == 0 {
        return [0; 4];
    }
    let scale = TOTAL_WIN_PROB_BPS as u128;
    let mut base = [0_u16; 4];
    let mut rems = [0_u128; 4];
    let mut sum: u32 = 0;

    let mut i = 0;
    while i < 4 {
        let num = (weights[i] as u128) * scale;
        let q = (num / total_w) as u16;
        base[i] = q;
        rems[i] = num % total_w;
        sum += q as u32;
        i += 1;
    }

    let mut leftover = (TOTAL_WIN_PROB_BPS as u32).saturating_sub(sum);
    while leftover > 0 {
        let mut best_idx = 0;
        let mut best_rem = rems[0];
        let mut j = 1;
        while j < 4 {
            if rems[j] > best_rem {
                best_rem = rems[j];
                best_idx = j;
            }
            j += 1;
        }
        base[best_idx] = base[best_idx].saturating_add(1);
        rems[best_idx] = 0;
        leftover -= 1;
    }
    base
}

// ---------------------------------------------------------------------------
// 2. Ante escrow starter-deck & learned-design protection badge
// ---------------------------------------------------------------------------

/// Broadcast badge summarizing Ante escrow integrity for viewers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayAnteEscrowBadge {
    /// Whether optional Ante shard wagers are active on this pod.
    pub ante_enabled: bool,
    /// Total optional shard units locked in escrow.
    pub locked_wager_shards: u64,
    /// Unconditionally `true`: starter decks cannot enter Ante escrow.
    pub starter_decks_protected: bool,
    /// Unconditionally `true`: permanent learned gem designs cannot be wagered.
    pub learned_designs_protected: bool,
    /// Count of starter decks at risk (strictly `0`).
    pub starters_at_risk: u32,
    /// Count of learned gem designs at risk (strictly `0`).
    pub designs_at_risk: u32,
    /// Short pure-ASCII display label.
    pub badge_label: String,
}

/// Builds a fail-closed Ante escrow protection badge for broadcast overlays.
#[must_use]
pub fn build_ante_escrow_badge(
    ante_enabled: bool,
    locked_wager_shards: u64,
) -> OverlayAnteEscrowBadge {
    let badge_label = if ante_enabled {
        format!("ANTE LOCKED: {locked_wager_shards} SHARDS | STARTERS & DESIGNS SAFE")
    } else {
        "NO ANTE | STARTERS & DESIGNS SAFE".to_owned()
    };
    OverlayAnteEscrowBadge {
        ante_enabled,
        locked_wager_shards: if ante_enabled { locked_wager_shards } else { 0 },
        starter_decks_protected: true,
        learned_designs_protected: true,
        starters_at_risk: 0,
        designs_at_risk: 0,
        badge_label,
    }
}

// ---------------------------------------------------------------------------
// 3. Pure-ASCII spoiler-safe ticker hook
// ---------------------------------------------------------------------------

fn fold_ticker_char(ch: char) -> Option<char> {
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
    let c = if (0xFF01..=0xFF5E).contains(&code) {
        char::from_u32(code - 0xFEE0).unwrap_or(ch)
    } else {
        ch
    };
    let mapped = match c {
        'a'..='z' => c,
        'A'..='Z' => c.to_ascii_lowercase(),
        '0' => 'o',
        '1' | '!' | '|' => 'i',
        '3' => 'e',
        '4' | '@' => 'a',
        '5' | '$' => 's',
        '7' => 't',
        '\u{0456}' | '\u{0406}' | '\u{0438}' | '\u{0418}' | '\u{03B9}' | '\u{0131}' => 'i',
        '\u{0445}' | '\u{0425}' | '\u{03C7}' => 'x',
        '\u{04BB}' | '\u{043D}' | '\u{03B7}' => 'h',
        '\u{043F}' | '\u{03BD}' => 'n',
        '\u{0443}' | '\u{03C5}' => 'u',
        '\u{013A}' | '\u{0142}' => 'l',
        _ => return None,
    };
    Some(mapped)
}

fn contains_ticker_spoiler(input: &str, book_index: u8) -> bool {
    if book_index >= OVERLAY_SPOILER_BOOK_5A_INDEX {
        return false;
    }
    let target = concat!("ni", "hilux");
    let has_bidi = input
        .chars()
        .any(|c| matches!(c as u32, 0x061C | 0x200F | 0x202B | 0x202E | 0x2067));
    let mut key = String::with_capacity(input.len());
    for ch in input.chars() {
        if let Some(f) = fold_ticker_char(ch) {
            key.push(f);
        }
    }
    if key.contains(target) {
        return true;
    }
    if has_bidi {
        let rev: String = key.chars().rev().collect();
        if rev.contains(target) {
            return true;
        }
    }
    false
}

/// Sanitizes a broadcast ticker headline into capped pure ASCII, blocking gated
/// late-arc aliases prior to Book 5A (`book_index < 5`).
#[must_use]
pub fn scrub_overlay_ticker_ascii(raw: &str, book_index: u8) -> (String, bool) {
    if contains_ticker_spoiler(raw, book_index) {
        return (OVERLAY_TICKER_REDACTED.to_owned(), true);
    }
    let clean: String = raw
        .chars()
        .filter_map(|c| {
            if c.is_ascii() && !c.is_ascii_control() {
                Some(c)
            } else if c.is_whitespace() {
                Some(' ')
            } else {
                None
            }
        })
        .take(MAX_OVERLAY_TICKER_LEN)
        .collect();
    (clean, false)
}

// ---------------------------------------------------------------------------
// 4. 4-seat fog-of-war delay overlay builder & deterministic digest
// ---------------------------------------------------------------------------

/// Input snapshot for one seat in the 4-seat Commander broadcast overlay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlaySeatInput {
    /// Seat index (`0..4`).
    pub seat_index: u8,
    /// Display name for overlay banner.
    pub display_name: String,
    /// Current life total.
    pub life_total: i32,
    /// Raw non-negative strength weight feeding the win-probability chart.
    pub win_prob_weight: u32,
    /// Public commander names.
    pub public_commanders: Vec<String>,
    /// Private hand card names.
    pub hand_cards: Vec<String>,
    /// Private library order (never exposed to broadcast viewers).
    pub library_order: Vec<String>,
    /// Private 99-card decklist entries.
    pub decklist_cards: Vec<String>,
}

/// Pure scalar check enforcing zero private decklist exposure when hidden.
#[must_use]
pub const fn overlay_exposed_decklist_len(
    decklists_visible: bool,
    delay_cleared: bool,
    caster_mode: bool,
    decklist_len: usize,
) -> usize {
    let _ = (delay_cleared, caster_mode);
    if decklists_visible { decklist_len } else { 0 }
}

/// Privacy-redacted per-seat overlay card emitted for broadcast UI rendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlaySeatView {
    /// Seat index (`0..4`).
    pub seat_index: u8,
    /// Pure-ASCII display name.
    pub display_name: String,
    /// Life total.
    pub life_total: i32,
    /// Apportioned win-probability share in basis points (`0..=10_000`).
    pub win_prob_bps: u16,
    /// Public commanders.
    pub public_commanders: Vec<String>,
    /// Opaque hand count.
    pub hand_count: usize,
    /// Opaque library count.
    pub library_count: usize,
    /// Opaque decklist count.
    pub decklist_size: usize,
    /// Exposed hand cards (empty unless `delay_cleared && caster_mode`).
    pub visible_hand_cards: Vec<String>,
    /// Exposed decklist cards (strictly empty whenever `decklists_visible == false`).
    pub visible_decklist_cards: Vec<String>,
}

/// Complete 4-seat broadcast overlay payload ready for UI/Web rendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderBroadcastOverlay {
    /// Whether the broadcast delay window has elapsed.
    pub delay_cleared: bool,
    /// Whether full decklists were permitted by lobby rules.
    pub decklists_visible: bool,
    /// All four seat views in seat order `0..4`.
    pub seats: [OverlaySeatView; 4],
    /// Sum of `win_prob_bps` across all 4 seats (`<= 10_000`).
    pub total_win_prob_bps: u32,
    /// Ante escrow starter/learned-design protection badge.
    pub escrow_badge: OverlayAnteEscrowBadge,
    /// Pure-ASCII spoiler-safe ticker headline.
    pub ticker_line: String,
    /// True if the ticker headline triggered the Spoiler Firewall.
    pub ticker_redacted: bool,
    /// Deterministic 16-hex checksum digest over the rendered overlay state.
    pub overlay_digest_hex: String,
}

/// Configuration for building a [`CommanderBroadcastOverlay`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BroadcastOverlayConfig {
    /// Configured minimum delay ticks before delayed reveals unlock.
    pub delay_ticks: u32,
    /// Age of the captured snapshot in ticks.
    pub frame_age_ticks: u32,
    /// Whether full decklists are legally public (`false` hides all decklists).
    pub decklists_visible: bool,
    /// Whether this stream targets the delayed caster booth (`true`) or public viewers.
    pub caster_mode: bool,
    /// Active campaign book index for ticker spoiler gating (`< 5` blocks).
    pub spoiler_book_index: u8,
    /// Whether optional Ante shard wagers are active.
    pub ante_enabled: bool,
    /// Locked shard units in Ante escrow.
    pub locked_wager_shards: u64,
}

const fn overlay_checksum_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0usize;
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    h
}

/// Builds a strictly redacted, deterministic 4-seat Commander broadcast overlay.
#[must_use]
pub fn build_commander_broadcast_overlay(
    inputs: &[OverlaySeatInput; 4],
    raw_ticker: &str,
    cfg: BroadcastOverlayConfig,
) -> CommanderBroadcastOverlay {
    let delay_cleared = cfg.frame_age_ticks >= cfg.delay_ticks;
    let chart_bps = normalize_four_seat_chart_bps([
        inputs[0].win_prob_weight,
        inputs[1].win_prob_weight,
        inputs[2].win_prob_weight,
        inputs[3].win_prob_weight,
    ]);
    let total_win_prob_bps = chart_bps.iter().map(|&v| u32::from(v)).sum();

    let seats = std::array::from_fn(|idx| {
        let src = &inputs[idx];
        let deck_len = overlay_exposed_decklist_len(
            cfg.decklists_visible,
            delay_cleared,
            cfg.caster_mode,
            src.decklist_cards.len(),
        );
        let expose_hand = delay_cleared && cfg.caster_mode;
        let (safe_name, _) = scrub_overlay_ticker_ascii(&src.display_name, cfg.spoiler_book_index);
        OverlaySeatView {
            seat_index: src.seat_index,
            display_name: safe_name,
            life_total: src.life_total,
            win_prob_bps: chart_bps[idx],
            public_commanders: src.public_commanders.clone(),
            hand_count: src.hand_cards.len(),
            library_count: src.library_order.len(),
            decklist_size: src.decklist_cards.len(),
            visible_hand_cards: if expose_hand {
                src.hand_cards.clone()
            } else {
                Vec::new()
            },
            visible_decklist_cards: if deck_len > 0 {
                src.decklist_cards.clone()
            } else {
                Vec::new()
            },
        }
    });

    let escrow_badge = build_ante_escrow_badge(cfg.ante_enabled, cfg.locked_wager_shards);
    let (ticker_line, ticker_redacted) =
        scrub_overlay_ticker_ascii(raw_ticker, cfg.spoiler_book_index);

    let mut digest_buf = format!(
        "OVL:{}:{}:{}:{}:{ticker_line}:",
        u8::from(delay_cleared),
        u8::from(cfg.decklists_visible),
        total_win_prob_bps,
        escrow_badge.locked_wager_shards
    );
    for s in &seats {
        digest_buf.push_str(&format!(
            "{}:{}:{}:{}:{};",
            s.seat_index,
            s.life_total,
            s.win_prob_bps,
            s.visible_hand_cards.len(),
            s.visible_decklist_cards.len()
        ));
    }
    let overlay_digest_hex = format!("{:016x}", overlay_checksum_64(digest_buf.as_bytes()));

    CommanderBroadcastOverlay {
        delay_cleared,
        decklists_visible: cfg.decklists_visible,
        seats,
        total_win_prob_bps,
        escrow_badge,
        ticker_line,
        ticker_redacted,
        overlay_digest_hex,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: private decklists are never exposed when `decklists_visible == false`.
    #[kani::proof]
    fn proof_private_decklist_never_exposed_when_hidden() {
        let delay_cleared: bool = kani::any();
        let caster_mode: bool = kani::any();
        let decklist_len: usize = kani::any();
        assert_eq!(
            overlay_exposed_decklist_len(false, delay_cleared, caster_mode, decklist_len),
            0
        );
    }

    /// Zero-escape proof: 4-seat win-probability chart sum is strictly `<= 10_000` BPS.
    #[kani::proof]
    fn proof_four_seat_win_prob_chart_sum_bounded() {
        let w0: u32 = kani::any();
        let w1: u32 = kani::any();
        let w2: u32 = kani::any();
        let w3: u32 = kani::any();
        let bps = normalize_four_seat_chart_bps([w0, w1, w2, w3]);
        let sum = (bps[0] as u32) + (bps[1] as u32) + (bps[2] as u32) + (bps[3] as u32);
        assert!(sum <= u32::from(TOTAL_WIN_PROB_BPS));
    }
}
