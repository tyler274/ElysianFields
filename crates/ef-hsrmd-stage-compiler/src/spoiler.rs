//! Strict Chapter-Indexed Spoiler Firewall enforcing zero late-v4.x alias leaks in
//! Books `1`-`4B` (`n1-*`-`n4-*`, `nc*`) prose, front-matter, and stage captions, fail-closed.

pub use ef_hsr_story_campaign_complete::LATE_V4_FORBIDDEN_ALIAS_HASH;
use ef_hsr_story_campaign_complete::{contains_forbidden_token_hash, fnv1a_lower_str};
use ef_stage3d_core::{Stage3dAct, check_spoiler_firewall};
use ef_stage3d_theater_player::volume_book_ordinal;
use serde::{Deserialize, Serialize};

use crate::error::HsrmdCompilerError;
use crate::parser::HsrmdDocument;

/// Byte length of the restricted late-v4.x frame-narrator alias guarded in Books 1-4B.
const RESTRICTED_ALIAS_BYTE_LEN: usize = 7;

/// Highest book ordinal governed by the strict early-volume Spoiler Firewall (`book-01`..`book-04b`).
pub const EARLY_FIREWALL_MAX_BOOK_ORDINAL: u32 = 4;

/// Audit outcome returned by [`audit_document_spoiler_firewall`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpoilerScanReport {
    /// Volume identifier audited.
    pub volume_id: String,
    /// Resolved 1-based book ordinal (`1..=5+`).
    pub book_ordinal: u32,
    /// `true` when strict early-volume alias blocking (`book_ordinal <= 4`) applied.
    pub firewall_active: bool,
    /// Count of reader-facing prose, front-matter, and caption fields inspected.
    pub fields_scanned: usize,
    /// Number of violations detected (`0` on clean audit).
    pub violations: usize,
    /// `true` iff the document cleared the Spoiler Firewall with zero leaks.
    pub passed: bool,
}

/// Resolves a volume ID onto a 1-based book ordinal, failing closed on unknown volumes.
///
/// # Errors
/// Returns [`HsrmdCompilerError::UnknownVolume`] when `volume_id` cannot be mapped.
pub fn classify_volume_book_ordinal(volume_id: &str) -> Result<u32, HsrmdCompilerError> {
    let ordinal = volume_book_ordinal(volume_id);
    if ordinal == u32::MAX {
        return Err(HsrmdCompilerError::UnknownVolume {
            volume_id: volume_id.to_owned(),
        });
    }
    Ok(ordinal)
}

/// Returns `true` when `volume_id` falls inside the early-volume Spoiler Firewall band
/// (`book-01`..`book-04b`, `n1-*`..`n4-*`, `nc*`), failing closed on unknown volumes.
///
/// # Errors
/// Returns [`HsrmdCompilerError::UnknownVolume`] when `volume_id` cannot be mapped.
pub fn is_early_spoiler_firewalled_volume(volume_id: &str) -> Result<bool, HsrmdCompilerError> {
    Ok(classify_volume_book_ordinal(volume_id)? <= EARLY_FIREWALL_MAX_BOOK_ORDINAL)
}

/// Folds a Unicode character to its canonical lowercase ASCII scan symbol, or returns `None`
/// for zero-width formatters, bidi controls, combining marks, punctuation, and separators.
fn fold_alias_char(ch: char) -> Option<char> {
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
        let lower = base.to_ascii_lowercase();
        return match lower {
            'a'..='z' | '2' | '6' | '8' | '9' => Some(lower),
            '!' | '|' | '1' => Some('i'),
            '$' | '5' => Some('s'),
            '@' | '4' => Some('a'),
            '0' => Some('o'),
            '3' => Some('e'),
            '7' => Some('t'),
            _ => None,
        };
    }

    match base {
        '\u{0430}' | '\u{0410}' | '\u{03B1}' | '\u{0391}' => Some('a'),
        '\u{0435}' | '\u{0415}' | '\u{03B5}' | '\u{0395}' => Some('e'),
        '\u{0456}' | '\u{0406}' | '\u{03B9}' | '\u{0399}' | '\u{0131}' | '\u{026A}'
        | '\u{00ED}' | '\u{00EC}' | '\u{00EE}' | '\u{00EF}' | '\u{00CD}' | '\u{00CC}'
        | '\u{00CE}' | '\u{00CF}' => Some('i'),
        '\u{043E}' | '\u{041E}' | '\u{03BF}' | '\u{039F}' => Some('o'),
        '\u{0445}' | '\u{0425}' | '\u{03C7}' | '\u{03A7}' | '\u{2169}' | '\u{2179}' => Some('x'),
        '\u{04BB}' | '\u{04BA}' | '\u{03B7}' | '\u{0397}' | '\u{029C}' | '\u{210E}' => Some('h'),
        '\u{04CF}' | '\u{04C0}' | '\u{013A}' | '\u{0139}' | '\u{0142}' | '\u{0141}'
        | '\u{029F}' => Some('l'),
        '\u{043F}' | '\u{041F}' | '\u{03BD}' | '\u{039D}' | '\u{0144}' | '\u{0143}'
        | '\u{00F1}' | '\u{00D1}' | '\u{0274}' => Some('n'),
        '\u{0438}' | '\u{0418}' | '\u{03C5}' | '\u{03A5}' | '\u{00FA}' | '\u{00F9}'
        | '\u{00FB}' | '\u{00FC}' | '\u{00DA}' | '\u{00D9}' | '\u{00DB}' | '\u{00DC}'
        | '\u{1D1C}' => Some('u'),
        _ => None,
    }
}

fn normalize_alias_key(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if let Some(folded) = fold_alias_char(ch) {
            out.push(folded);
        }
    }
    out
}

fn collapse_consecutive_chars(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev: Option<char> = None;
    for ch in text.chars() {
        if prev != Some(ch) {
            out.push(ch);
            prev = Some(ch);
        }
    }
    out
}

fn has_rtl_bidi_control(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch as u32, 0x061C | 0x200F | 0x202B | 0x202E | 0x2067))
}

fn window_matches_restricted_hash(ascii_key: &str) -> bool {
    let bytes = ascii_key.as_bytes();
    if bytes.len() < RESTRICTED_ALIAS_BYTE_LEN {
        return false;
    }
    for start in 0..=(bytes.len() - RESTRICTED_ALIAS_BYTE_LEN) {
        if let Ok(candidate) = std::str::from_utf8(&bytes[start..start + RESTRICTED_ALIAS_BYTE_LEN])
            && fnv1a_lower_str(candidate) == LATE_V4_FORBIDDEN_ALIAS_HASH
        {
            return true;
        }
    }
    false
}

/// Scans `text` case-insensitively for the restricted late-v4.x alias hash across exact,
/// mixed-case, possessive, underscored, hyphenated, embedded, homoglyph, fullwidth,
/// leetspeak, zero-width-split, stretched, and bidi RLE/RLO/RLI-reversed occurrences, plus
/// any caller-supplied extra forbidden token hashes.
#[must_use]
pub fn contains_restricted_alias(text: &str, extra_forbidden_hashes: &[u64]) -> bool {
    if window_matches_restricted_hash(text)
        || contains_forbidden_token_hash(text, &[LATE_V4_FORBIDDEN_ALIAS_HASH])
        || contains_forbidden_token_hash(text, extra_forbidden_hashes)
    {
        return true;
    }

    let normalized = normalize_alias_key(text);
    if window_matches_restricted_hash(&normalized)
        || contains_forbidden_token_hash(&normalized, extra_forbidden_hashes)
    {
        return true;
    }

    let collapsed = collapse_consecutive_chars(&normalized);
    if window_matches_restricted_hash(&collapsed) {
        return true;
    }

    if has_rtl_bidi_control(text) {
        let reversed: String = normalized.chars().rev().collect();
        if window_matches_restricted_hash(&reversed)
            || contains_forbidden_token_hash(&reversed, extra_forbidden_hashes)
        {
            return true;
        }
        let rev_collapsed = collapse_consecutive_chars(&reversed);
        if window_matches_restricted_hash(&rev_collapsed) {
            return true;
        }
    }

    false
}

/// Runs the strict Chapter-Indexed Spoiler Firewall across all reader-facing prose,
/// front-matter, scene titles, boss-phase labels, sound details, and stage captions in `doc`.
///
/// Volumes in Books `1`-`4B` (ordinals `1..=4`) fail closed on any restricted alias leak.
/// Volumes at book ordinal `>= 5` (`book-05a`, `book-05b`, `n5-*`, etc.) permit late-v4.x reveals.
///
/// Note: Internal machine attribution `frontmatter.narrator_persona` is excluded from scanning
/// per `staged-3d-play-spec.md` section 1.3 (matching `ef-stage3d-core::check_spoiler_firewall`).
///
/// # Errors
/// Returns [`HsrmdCompilerError::UnknownVolume`] or [`HsrmdCompilerError::SpoilerFirewallViolation`].
pub fn audit_document_spoiler_firewall(
    doc: &HsrmdDocument,
    extra_forbidden_hashes: &[u64],
) -> Result<SpoilerScanReport, HsrmdCompilerError> {
    let volume_id = doc.frontmatter.volume_id.as_str();
    let book_ordinal = classify_volume_book_ordinal(volume_id)?;
    let firewall_active = book_ordinal <= EARLY_FIREWALL_MAX_BOOK_ORDINAL;
    let mut fields_scanned = 0_usize;

    let check =
        |location: &str, value: &str, scanned: &mut usize| -> Result<(), HsrmdCompilerError> {
            *scanned += 1;
            if firewall_active && contains_restricted_alias(value, extra_forbidden_hashes) {
                return Err(HsrmdCompilerError::SpoilerFirewallViolation {
                    volume_id: volume_id.to_owned(),
                    book_ordinal,
                    location: location.to_owned(),
                    reason:
                        "restricted late-v4.x alias leaked into early-volume reader-facing field"
                            .to_owned(),
                });
            }
            Ok(())
        };

    // Front-matter checks (narrator_persona is intentionally excluded as internal attribution).
    if let Some(book_title) = &doc.frontmatter.book_title {
        check("frontmatter.book_title", book_title, &mut fields_scanned)?;
    }
    check(
        "frontmatter.chapter_id",
        &doc.frontmatter.chapter_id,
        &mut fields_scanned,
    )?;
    check(
        "frontmatter.act_title",
        &doc.frontmatter.act_title,
        &mut fields_scanned,
    )?;
    check("frontmatter.pov", &doc.frontmatter.pov, &mut fields_scanned)?;
    check(
        "frontmatter.location",
        &doc.frontmatter.location,
        &mut fields_scanned,
    )?;
    if let Some(epigraph) = &doc.frontmatter.epigraph {
        check("frontmatter.epigraph", epigraph, &mut fields_scanned)?;
    }
    if let Some(note) = &doc.frontmatter.dramatis_personae_note {
        check(
            "frontmatter.dramatis_personae_note",
            note,
            &mut fields_scanned,
        )?;
    }

    // Scene checks.
    for scene in &doc.scenes {
        check(
            &format!("scene[{}].title", scene.scene_id),
            &scene.title,
            &mut fields_scanned,
        )?;
        check(
            &format!("scene[{}].pov", scene.scene_id),
            &scene.pov,
            &mut fields_scanned,
        )?;
        check(
            &format!("scene[{}].location", scene.scene_id),
            &scene.location,
            &mut fields_scanned,
        )?;
    }

    // Turn prose, speaker, OmniVoice text, boss phase markers, sound directives, and stage captions.
    for turn in &doc.turns {
        check(
            &format!("turn[{}].speaker", turn.audio_cue_id),
            &turn.speaker,
            &mut fields_scanned,
        )?;
        check(
            &format!("turn[{}].raw_text", turn.audio_cue_id),
            &turn.raw_text,
            &mut fields_scanned,
        )?;
        check(
            &format!("turn[{}].clean_text", turn.audio_cue_id),
            &turn.clean_text,
            &mut fields_scanned,
        )?;
        check(
            &format!("turn[{}].omnivoice_text", turn.audio_cue_id),
            &turn.omnivoice_text,
            &mut fields_scanned,
        )?;
        if let Some(caption) = &turn.stage_caption {
            check(
                &format!("turn[{}].stage_caption", turn.audio_cue_id),
                caption,
                &mut fields_scanned,
            )?;
        }
        if let Some(boss) = &turn.boss_phase {
            if let Some(name) = &boss.boss_name {
                check(
                    &format!("turn[{}].boss_phase.boss_name", turn.audio_cue_id),
                    name,
                    &mut fields_scanned,
                )?;
            }
            if let Some(track) = &boss.track_id {
                check(
                    &format!("turn[{}].boss_phase.track_id", turn.audio_cue_id),
                    track,
                    &mut fields_scanned,
                )?;
            }
            if let Some(detail) = &boss.detail {
                check(
                    &format!("turn[{}].boss_phase.detail", turn.audio_cue_id),
                    detail,
                    &mut fields_scanned,
                )?;
            }
        }
        for (i, sound) in turn.sound_directives.iter().enumerate() {
            if let Some(track) = &sound.track_id {
                check(
                    &format!("turn[{}].sound[{i}].track_id", turn.audio_cue_id),
                    track,
                    &mut fields_scanned,
                )?;
            }
            if let Some(detail) = &sound.detail {
                check(
                    &format!("turn[{}].sound[{i}].detail", turn.audio_cue_id),
                    detail,
                    &mut fields_scanned,
                )?;
            }
        }
    }

    Ok(SpoilerScanReport {
        volume_id: volume_id.to_owned(),
        book_ordinal,
        firewall_active,
        fields_scanned,
        violations: 0,
        passed: true,
    })
}

/// Runs both `ef-stage3d-core`'s act Spoiler Firewall and the normalized sliding-window
/// restricted alias scan against a synthesized [`Stage3dAct`].
///
/// # Errors
/// Returns [`HsrmdCompilerError::UnknownVolume`] or [`HsrmdCompilerError::SpoilerFirewallViolation`].
pub fn audit_compiled_act_spoiler_firewall(
    act: &Stage3dAct,
    extra_forbidden_hashes: &[u64],
) -> Result<(), HsrmdCompilerError> {
    let book_ordinal = classify_volume_book_ordinal(&act.volume_id)?;
    if let Err(errors) = check_spoiler_firewall(act) {
        let joined = errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        return Err(HsrmdCompilerError::SpoilerFirewallViolation {
            volume_id: act.volume_id.clone(),
            book_ordinal,
            location: "stage3d_act".to_owned(),
            reason: joined,
        });
    }

    if book_ordinal <= EARLY_FIREWALL_MAX_BOOK_ORDINAL {
        for beat in &act.beats {
            if contains_restricted_alias(&beat.speaker, extra_forbidden_hashes) {
                return Err(HsrmdCompilerError::SpoilerFirewallViolation {
                    volume_id: act.volume_id.clone(),
                    book_ordinal,
                    location: format!("beat[{}].speaker", beat.audio_cue_id),
                    reason: "restricted late-v4.x alias leaked into compiled beat speaker"
                        .to_owned(),
                });
            }
            if contains_restricted_alias(&beat.text, extra_forbidden_hashes) {
                return Err(HsrmdCompilerError::SpoilerFirewallViolation {
                    volume_id: act.volume_id.clone(),
                    book_ordinal,
                    location: format!("beat[{}].text", beat.audio_cue_id),
                    reason: "restricted late-v4.x alias leaked into compiled beat text".to_owned(),
                });
            }
            if let Some(omni) = &beat.omnivoice_performance_text
                && contains_restricted_alias(omni, extra_forbidden_hashes)
            {
                return Err(HsrmdCompilerError::SpoilerFirewallViolation {
                    volume_id: act.volume_id.clone(),
                    book_ordinal,
                    location: format!("beat[{}].omnivoice_performance_text", beat.audio_cue_id),
                    reason:
                        "restricted late-v4.x alias leaked into compiled omnivoice performance text"
                            .to_owned(),
                });
            }
            if let Some(qwen) = &beat.qwen_performance_text
                && contains_restricted_alias(qwen, extra_forbidden_hashes)
            {
                return Err(HsrmdCompilerError::SpoilerFirewallViolation {
                    volume_id: act.volume_id.clone(),
                    book_ordinal,
                    location: format!("beat[{}].qwen_performance_text", beat.audio_cue_id),
                    reason: "restricted late-v4.x alias leaked into compiled qwen performance text"
                        .to_owned(),
                });
            }
        }
    }

    Ok(())
}
