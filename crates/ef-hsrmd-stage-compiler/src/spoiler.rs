//! Strict Chapter-Indexed Spoiler Firewall enforcing zero late-v4.x alias leaks in
//! Books `1`–`4B` (`n1-*`–`n4-*`, `nc*`) prose, front-matter, and stage captions, fail-closed.

pub use ef_hsr_story_campaign_complete::LATE_V4_FORBIDDEN_ALIAS_HASH;
use ef_hsr_story_campaign_complete::{contains_forbidden_token_hash, fnv1a_lower_str};
use ef_stage3d_core::{Stage3dAct, check_spoiler_firewall};
use ef_stage3d_theater_player::volume_book_ordinal;
use serde::{Deserialize, Serialize};

use crate::error::HsrmdCompilerError;
use crate::parser::HsrmdDocument;

/// Byte length of the restricted late-v4.x frame-narrator alias guarded in Books 1–4B.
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

/// Scans `text` case-insensitively for the restricted late-v4.x alias hash (catching exact,
/// mixed-case, possessive, underscored, hyphenated, and embedded substring occurrences) plus
/// any caller-supplied extra forbidden token hashes.
#[must_use]
pub fn contains_restricted_alias(text: &str, extra_forbidden_hashes: &[u64]) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() >= RESTRICTED_ALIAS_BYTE_LEN {
        for start in 0..=(bytes.len() - RESTRICTED_ALIAS_BYTE_LEN) {
            let slice = &bytes[start..start + RESTRICTED_ALIAS_BYTE_LEN];
            if let Ok(candidate) = std::str::from_utf8(slice)
                && fnv1a_lower_str(candidate) == LATE_V4_FORBIDDEN_ALIAS_HASH
            {
                return true;
            }
        }
    }
    contains_forbidden_token_hash(text, extra_forbidden_hashes)
}

/// Runs the strict Chapter-Indexed Spoiler Firewall across all reader-facing prose,
/// front-matter, scene titles, boss-phase labels, sound details, and stage captions in `doc`.
///
/// Volumes in Books `1`–`4B` (ordinals `1..=4`) fail closed on any restricted alias leak.
/// Volumes at book ordinal `>= 5` (`book-05a`, `book-05b`, `n5-*`, etc.) permit late-v4.x reveals.
///
/// Note: Internal machine attribution `frontmatter.narrator_persona` is excluded from scanning
/// per `staged-3d-play-spec.md` §1.3 (matching `ef-stage3d-core::check_spoiler_firewall`).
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

    // Front-matter checks.
    if let Some(book_title) = &doc.frontmatter.book_title {
        check("frontmatter.book_title", book_title, &mut fields_scanned)?;
    }
    check(
        "frontmatter.act_title",
        &doc.frontmatter.act_title,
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
            &format!("scene[{}].location", scene.scene_id),
            &scene.location,
            &mut fields_scanned,
        )?;
    }

    // Turn prose, OmniVoice text, boss phase markers, sound details, and stage captions.
    for turn in &doc.turns {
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
            if let Some(detail) = &boss.detail {
                check(
                    &format!("turn[{}].boss_phase.detail", turn.audio_cue_id),
                    detail,
                    &mut fields_scanned,
                )?;
            }
        }
        for (i, sound) in turn.sound_directives.iter().enumerate() {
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

/// Runs both `ef-stage3d-core`'s act Spoiler Firewall and the sliding-window restricted alias scan
/// against a synthesized [`Stage3dAct`].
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
            if contains_restricted_alias(&beat.text, extra_forbidden_hashes) {
                return Err(HsrmdCompilerError::SpoilerFirewallViolation {
                    volume_id: act.volume_id.clone(),
                    book_ordinal,
                    location: format!("beat[{}].text", beat.audio_cue_id),
                    reason: "restricted late-v4.x alias leaked into compiled beat text".to_owned(),
                });
            }
        }
    }

    Ok(())
}
