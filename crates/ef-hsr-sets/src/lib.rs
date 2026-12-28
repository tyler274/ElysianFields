//! Headless HSR extended MTG mechanics and playable planetary card sets.
//!
//! Couples strictly to `ef-mtg-rules` with zero rendering or windowing dependencies.

#![forbid(unsafe_code)]

use std::borrow::Cow;

pub mod catalog_integrity_and_spoiler_audit;
pub mod hss;
pub mod jvi;
pub mod mechanics;
pub mod penacony_draft;
pub mod penacony_full;
pub mod penacony_set2;
pub mod planar_catalogs;
pub mod sets;

pub use catalog_integrity_and_spoiler_audit::{
    CardVoiceFallbackCheck, HSR_SETS_COMMERCIAL_NARRATOR_UUID, HSR_SETS_SPOILER_BOOK_5A_INDEX,
    HSR_SETS_WUBRG_MASK_ALL, HsrSetAuditIssue, HsrSetsAuditReport, MAX_AUDITED_MV,
    MAX_AUDITED_PT_ABS, audit_all_hsr_sets, is_mv_within_bounds, is_pt_within_bounds,
    is_valid_wubrg_mask, resolve_card_narrator_fallback, validate_card_voice_fallback,
};
pub use hss::{HERTA_SPACE_STATION_SET_SIZE, herta_space_station_set};
pub use jvi::{JARILO_VI_SET_SIZE, jarilo_vi_set};
pub use mechanics::{
    BossPhaseSaga, BossPhaseSpec, BreakOutcome, BreakState, CardRarity, CardRole,
    DEFAULT_BREAK_STUN_TURNS, ElementalType, HsrMechanicError, HsrSetCode, PathIdentity,
    ToughnessBar, UltimateGauge,
};
pub use penacony_draft::{
    DraftConfig, DraftError, DraftPodReport, DraftSeatResult, PENACONY_DRAFT_DECK_SIZE,
    PENACONY_DRAFT_LEFTOVER_CARDS, PENACONY_DRAFT_PACK_COUNT, PENACONY_DRAFT_PACK_SIZE,
    PENACONY_DRAFT_PICKS_PER_TURN, PENACONY_DRAFT_SEAT_COUNT, simulate_penacony_draft,
    simulate_penacony_draft_with_config,
};
pub use penacony_full::{
    CardAssetDescriptor, CardFrameTheme, PENACONY_FACE_COUNT, PENACONY_SET_SIZE,
    PenaconyCardRecord, PenaconySetStats, RarityColorBreakdown, Summon3dArchetype,
    penacony_full_set, penacony_set_stats,
};
pub use penacony_set2::{
    PENACONY_SET2_SIZE, PlanarSetId, penacony_set2, penacony_set2_designated_commanders,
};
pub use planar_catalogs::{
    ALL_HSR_RECORDS_SIZE, AMPHOREUS_SET_SIZE, PLANAR_EXPANSION_SIZE, PlanarExpansionStats,
    XIANZHOU_LUOFU_SET_SIZE, all_hsr_card_records, all_planar_expansion_records, amphoreus_set,
    planar_expansion_stats, records_for_planar_set, xianzhou_luofu_set,
};
pub use sets::{HsrCardSpec, full_catalog, hss_set, jarilo_set, penacony_designated_commanders};

/// Normalizes typographic Unicode glyphs (middle dot, bullet, em/en dashes, curly quotes,
/// multiplication sign, arrows) to clean ASCII and strips control/invisible/bidi characters
/// (preserving `\n` and `\t`) so Bevy's default embedded font renders zero tofu boxes
/// while allowing canonical card lookup keys to remain unchanged.
#[must_use]
pub fn ascii_safe_display_text(text: &str) -> Cow<'_, str> {
    if text
        .bytes()
        .all(|b| b == b'\n' || b == b'\t' || (0x20..0x7F).contains(&b))
    {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\n' | '\t' => out.push(ch),
            c if ef_core::spoiler_norm::is_control_or_invisible_char(c) => {}
            c if c.is_ascii() => out.push(c),
            '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' => out.push('\''),
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' => out.push('"'),
            '\u{2013}' | '\u{2014}' | '\u{2015}' | '\u{2212}' => out.push('-'),
            '\u{00B7}' | '\u{2022}' | '\u{2027}' => out.push('|'),
            '\u{00D7}' => out.push('x'),
            '\u{2192}' => out.push_str("->"),
            '\u{2190}' => out.push_str("<-"),
            '\u{2026}' => out.push_str("..."),
            '\u{00A0}' => out.push(' '),
            _ => out.push('?'),
        }
    }
    Cow::Owned(out)
}
