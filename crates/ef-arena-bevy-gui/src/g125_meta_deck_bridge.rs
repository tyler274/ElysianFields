//! Bevy `0.20.1` ECS bridge wiring six G125 meta, search, library, upgrade,
//! matchmaker, privacy-share, and Bo3/wishboard modules into `ArenaBevyGuiPlugin`:
//! - `ef_card_search_filter::commander_lapidary_facets` (Commander CI, gem-socket, intaglio, Rule-0 facet search)
//! - `ef_library_scry_tutor_ux::commander_library_fow_and_tutor` (Scry/Surveil/Brainstorm queue and FoW tutor search)
//! - `ef_deck_upgrade_advisor::lapidary_and_ante_advisor` (Lapidary upgrade queue, mana fixing, Ante risk)
//! - `ef_commander_matchmaker::rule0_pod_matcher` (Rule-0 banlist hash, visibility, bracket Swiss 4-pod seating)
//! - `ef_deck_share_diff_ux::privacy_and_lapidary_export` (`EFPRIV1:` privacy-safe deck export/decode)
//! - `ef_sideboard_bo3_ux::tournament_clock_and_wishboard` (Bo3 chess clock, slow-play tracker, 10-card wishboard)

use bevy::app::{App, Plugin, Update};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Res, ResMut};
use serde::{Deserialize, Serialize};

use crate::g115_unified_mount::G115UnifiedGuiState;
use ef_arena_deckbuilder_ui::fnv1a_64;
use ef_card_search_filter::commander_lapidary_facets::{
    CommanderFacetResult, CommanderLapidaryFacetQuery, FacetedCommanderCard, GemFacetFilter,
    Rule0LegalityFilter, StarterProtectionFilter, search_commander_lapidary_facets,
};
use ef_commander_matchmaker::rule0_pod_matcher::{
    Rule0MatchConfig, Rule0PodCandidate, Rule0RoundSeating, seat_swiss_4pods,
};
use ef_deck_share_diff_ux::DeckSnapshot;
use ef_deck_share_diff_ux::privacy_and_lapidary_export::{
    DeckSharePrivacyMode, PrivacySafeDeckExport, PrivacyShareError, decode_privacy_share_code,
    encode_privacy_share_code,
};
use ef_deck_upgrade_advisor::lapidary_and_ante_advisor::{
    CardSlotAsset, ColorPipDemand, LapidaryAndAnteReport, advise_lapidary_and_ante,
};
use ef_library_scry_tutor_ux::commander_library_fow_and_tutor::{
    CommanderTutorChips, CommanderTutorEntry, CommanderTutorSearchResult, LibraryPartitionQueue,
    search_commander_tutor,
};
use ef_sideboard_bo3_ux::tournament_clock_and_wishboard::{
    AntiSlowPlayTracker, Bo3MatchClock, CommanderWishboard, DEFAULT_PLAYER_CHESS_CLOCK_MS,
    DEFAULT_ROUND_CLOCK_MS, DEFAULT_SLOW_PLAY_THRESHOLD_MS, WishboardMode,
};

/// Ordered system sets executed by [`G125MetaDeckBridgePlugin`] during `Update`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum G125MetaDeckSystems {
    /// Refreshes Commander lapidary facet search and FoW library tutor results.
    SyncSearchAndLibrary,
    /// Recomputes Lapidary/Ante upgrade advice and Rule-0 Swiss 4-pod seating.
    SyncUpgradeAndMatchmaker,
    /// Refreshes privacy-safe share export, clock snapshot, and deterministic FNV-1a digest.
    SyncShareClockAndDigest,
}

/// Maximum byte length retained for scrubbed ASCII export diagnostics.
pub const MAX_EXPORT_ERROR_BYTES: usize = 256;

/// Scrubs a diagnostic string to printable ASCII (`0x20..=0x7E`), replacing
/// non-ASCII and control characters with `?` and clamping to [`MAX_EXPORT_ERROR_BYTES`].
#[must_use]
pub fn sanitize_ascii_diagnostic(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(MAX_EXPORT_ERROR_BYTES));
    for ch in raw.trim().chars() {
        if out.len() >= MAX_EXPORT_ERROR_BYTES {
            break;
        }
        if ch.is_ascii() && !ch.is_ascii_control() {
            out.push(ch);
        } else {
            out.push('?');
        }
    }
    out
}

/// Consolidated Bevy ECS resource uniting all six G125 meta, deck, matchmaker, and clock modules.
#[derive(Resource, Debug, Clone)]
pub struct G125MetaDeckBridgeState {
    /// Catalog cards queried by `ef_card_search_filter::commander_lapidary_facets`.
    pub search_catalog: Vec<FacetedCommanderCard>,
    /// Active Commander + lapidary facet search query.
    pub search_query: CommanderLapidaryFacetQuery,
    /// Latest deterministic search result.
    pub search_result: Option<CommanderFacetResult>,
    /// Library entries queried by `ef_library_scry_tutor_ux::commander_library_fow_and_tutor`.
    pub tutor_entries: Vec<CommanderTutorEntry>,
    /// Active tutor filter chips.
    pub tutor_chips: CommanderTutorChips,
    /// Latest deterministic tutor search result.
    pub tutor_result: Option<CommanderTutorSearchResult>,
    /// Optional active Scry/Surveil/Brainstorm multiset-conserving partition queue.
    pub active_partition_queue: Option<LibraryPartitionQueue>,
    /// Owned card slots assessed by the lapidary/Ante upgrade advisor.
    pub advisor_slots: Vec<CardSlotAsset>,
    /// Deck mana pip demand vs source counts for fixing diagnostics.
    pub mana_demands: Vec<ColorPipDemand>,
    /// Owned gem shards available for lapidary upgrades.
    pub owned_gem_shards: u32,
    /// Extraction run heat in basis points (`0..=10_000`).
    pub extraction_heat_bps: u16,
    /// Bitmask of `RISK_FLAG_*` flags driving Ante exposure scoring.
    pub advisor_risk_flags: u8,
    /// Latest deterministic lapidary upgrade + mana fixing + Ante risk report.
    pub advisor_report: Option<LapidaryAndAnteReport>,
    /// Current Swiss tournament round number.
    pub matchmaker_round: u32,
    /// Candidate pool for Rule-0 compatible 4-seat Commander pods.
    pub pod_candidates: Vec<Rule0PodCandidate>,
    /// Rule-0 pod matching configuration.
    pub match_config: Rule0MatchConfig,
    /// Latest deterministic Rule-0 Swiss 4-pod round seating.
    pub pod_seating: Option<Rule0RoundSeating>,
    /// Active deck snapshot prepared for privacy-safe `EFPRIV1:` export.
    pub export_deck: Option<DeckSnapshot>,
    /// Active privacy mode governing share-code projection.
    pub export_privacy_mode: DeckSharePrivacyMode,
    /// Most recently encoded `EFPRIV1:` privacy-safe share code.
    pub last_share_code: Option<String>,
    /// Decoded projection verifying round-trip privacy invariants.
    pub last_decoded_export: Option<PrivacySafeDeckExport>,
    /// Most recent scrubbed ASCII export error, cleared on every refresh or deck switch.
    pub last_export_error: Option<String>,
    /// Active Best-of-3 match chess clock and round timer.
    pub bo3_clock: Bo3MatchClock,
    /// Active anti-slow-play idle tracker.
    pub slow_play_tracker: AntiSlowPlayTracker,
    /// Active Commander wishboard (Rule-0 opt-in 10-card singleton).
    pub wishboard: CommanderWishboard,
    /// Latest observed story chapter from `G115UnifiedGuiState`.
    pub observed_chapter: u16,
    /// Dirty flag triggering recomputation on the next update tick.
    pub dirty: bool,
    /// Total completed bridge update ticks.
    pub tick_count: u64,
    /// Deterministic FNV-1a 64-bit snapshot digest across all six wired modules.
    pub snapshot_digest: u64,
}

impl Default for G125MetaDeckBridgeState {
    fn default() -> Self {
        let mut state = Self {
            search_catalog: Vec::new(),
            search_query: CommanderLapidaryFacetQuery {
                commander_ci_limit: None,
                name_substring: String::new(),
                gem_filter: GemFacetFilter::default(),
                legality_filter: Rule0LegalityFilter::Any,
                starter_filter: StarterProtectionFilter::Any,
                required_mechanic_tags: Vec::new(),
                commander_eligible_only: false,
            },
            search_result: None,
            tutor_entries: Vec::new(),
            tutor_chips: CommanderTutorChips {
                text_query: String::new(),
                card_type: None,
                min_cmc: None,
                max_cmc: None,
                color_identity_subset_mask: None,
                gem_socketed_only: false,
                intaglio_only: false,
                min_cut_tier_rank: None,
            },
            tutor_result: None,
            active_partition_queue: None,
            advisor_slots: Vec::new(),
            mana_demands: Vec::new(),
            owned_gem_shards: 0,
            extraction_heat_bps: 0,
            advisor_risk_flags: 0,
            advisor_report: None,
            matchmaker_round: 1,
            pod_candidates: Vec::new(),
            match_config: Rule0MatchConfig {
                max_bracket_spread: 1,
                require_exact_banlist_hash: true,
                require_matching_visibility: true,
            },
            pod_seating: None,
            export_deck: None,
            export_privacy_mode: DeckSharePrivacyMode::HostValidationOnly,
            last_share_code: None,
            last_decoded_export: None,
            last_export_error: None,
            bo3_clock: Bo3MatchClock::new(DEFAULT_PLAYER_CHESS_CLOCK_MS, DEFAULT_ROUND_CLOCK_MS),
            slow_play_tracker: AntiSlowPlayTracker::new(DEFAULT_SLOW_PLAY_THRESHOLD_MS),
            wishboard: CommanderWishboard {
                mode: WishboardMode::Rule0TenCardWishboard,
                commander_color_identity_mask: 0,
                cards: std::collections::BTreeMap::new(),
                companion: None,
            },
            observed_chapter: 1,
            dirty: true,
            tick_count: 0,
            snapshot_digest: 0,
        };
        let _ = state.recompute_digest();
        state
    }
}

impl G125MetaDeckBridgeState {
    /// Clears all cached derived outputs and transient diagnostics when switching decks.
    ///
    /// Recomputes `snapshot_digest` immediately so stale hashes cannot leak, then
    /// leaves `dirty = true` so the next update tick rebuilds from the new inputs.
    pub fn reset_for_deck_switch(&mut self) {
        self.search_result = None;
        self.tutor_result = None;
        self.active_partition_queue = None;
        self.advisor_report = None;
        self.pod_seating = None;
        self.last_share_code = None;
        self.last_decoded_export = None;
        self.last_export_error = None;
        let _ = self.recompute_digest();
        self.dirty = true;
    }

    /// Encodes and immediately decodes `export_deck` under `export_privacy_mode`,
    /// preserving strict privacy redaction invariants on the round trip.
    ///
    /// Fails closed by clearing previous share outputs and diagnostics before
    /// validating, and returns `Ok(None)` when `export_deck` is absent or empty.
    pub fn refresh_privacy_share_export(&mut self) -> Result<Option<String>, PrivacyShareError> {
        self.last_share_code = None;
        self.last_decoded_export = None;
        self.last_export_error = None;

        let Some(ref deck) = self.export_deck else {
            return Ok(None);
        };
        if deck.cards.is_empty() {
            return Ok(None);
        }
        let code = match encode_privacy_share_code(deck, self.export_privacy_mode) {
            Ok(code) => code,
            Err(err) => {
                self.last_export_error = Some(sanitize_ascii_diagnostic(&err.to_string()));
                return Err(err);
            }
        };
        let decoded = match decode_privacy_share_code(&code) {
            Ok(decoded) => decoded,
            Err(err) => {
                self.last_export_error = Some(sanitize_ascii_diagnostic(&err.to_string()));
                return Err(err);
            }
        };
        self.last_share_code = Some(code.clone());
        self.last_decoded_export = Some(decoded);
        Ok(Some(code))
    }

    /// Computes and stores a deterministic FNV-1a 64-bit snapshot digest across all six modules
    /// by reusing `ef_arena_deckbuilder_ui::fnv1a_64` (`ef_core::digest::fnv1a_64`).
    pub fn recompute_digest(&mut self) -> u64 {
        let mut buf = Vec::with_capacity(256);
        if let Some(ref res) = self.search_result {
            buf.extend_from_slice(&res.digest_fnv1a.to_le_bytes());
            buf.extend_from_slice(&(res.total_matches as u64).to_le_bytes());
        }
        if let Some(ref tutor) = self.tutor_result {
            buf.extend_from_slice(tutor.digest_hex.as_bytes());
        }
        if let Some(ref adv) = self.advisor_report {
            buf.extend_from_slice(&adv.digest.to_le_bytes());
            buf.extend_from_slice(&(adv.ante_risk.protected_count as u64).to_le_bytes());
            buf.extend_from_slice(&(adv.ante_risk.at_risk_count as u64).to_le_bytes());
        }
        if let Some(ref seating) = self.pod_seating {
            buf.extend_from_slice(seating.round_digest_hex.as_bytes());
            buf.extend_from_slice(&(seating.pods.len() as u64).to_le_bytes());
        }
        if let Some(ref code) = self.last_share_code {
            buf.extend_from_slice(code.as_bytes());
        }
        buf.extend_from_slice(&self.bo3_clock.remaining_ms[0].to_le_bytes());
        buf.extend_from_slice(&self.bo3_clock.remaining_ms[1].to_le_bytes());
        buf.extend_from_slice(&self.bo3_clock.round_remaining_ms.to_le_bytes());
        buf.extend_from_slice(&(self.wishboard.cards.len() as u64).to_le_bytes());
        buf.extend_from_slice(&self.observed_chapter.to_le_bytes());
        let digest = fnv1a_64(&buf);
        self.snapshot_digest = digest;
        self.dirty = false;
        digest
    }

    /// Returns a compact serializable summary snapshot of the live bridge state.
    #[must_use]
    pub fn summary(&self) -> G125MetaDeckSummarySnapshot {
        G125MetaDeckSummarySnapshot {
            search_match_count: self.search_result.as_ref().map_or(0, |r| r.total_matches),
            tutor_match_count: self
                .tutor_result
                .as_ref()
                .map_or(0, |r| r.matched_card_ids.len()),
            protected_slot_count: self
                .advisor_report
                .as_ref()
                .map_or(0, |r| r.ante_risk.protected_count),
            matched_pod_count: self.pod_seating.as_ref().map_or(0, |s| s.pods.len()),
            has_privacy_share_code: self.last_share_code.is_some(),
            wishboard_card_count: self.wishboard.cards.len(),
            snapshot_digest: self.snapshot_digest,
        }
    }
}

/// Pure serializable summary snapshot exported for telemetry and QA assertions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct G125MetaDeckSummarySnapshot {
    pub search_match_count: usize,
    pub tutor_match_count: usize,
    pub protected_slot_count: usize,
    pub matched_pod_count: usize,
    pub has_privacy_share_code: bool,
    pub wishboard_card_count: usize,
    pub snapshot_digest: u64,
}

/// Idempotent Bevy `0.20.1` plugin wiring all six G125 meta, deck, matchmaker, and clock modules.
#[derive(Debug, Clone, Copy, Default)]
pub struct G125MetaDeckBridgePlugin;

impl Plugin for G125MetaDeckBridgePlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<G125MetaDeckBridgeState>() {
            app.init_resource::<G125MetaDeckBridgeState>();
        }

        app.configure_sets(
            Update,
            (
                G125MetaDeckSystems::SyncSearchAndLibrary,
                G125MetaDeckSystems::SyncUpgradeAndMatchmaker,
                G125MetaDeckSystems::SyncShareClockAndDigest,
            )
                .chain(),
        )
        .add_systems(
            Update,
            sync_g125_search_and_library_system.in_set(G125MetaDeckSystems::SyncSearchAndLibrary),
        )
        .add_systems(
            Update,
            sync_g125_upgrade_and_matchmaker_system
                .in_set(G125MetaDeckSystems::SyncUpgradeAndMatchmaker),
        )
        .add_systems(
            Update,
            sync_g125_share_clock_and_digest_system
                .in_set(G125MetaDeckSystems::SyncShareClockAndDigest),
        );
    }
}

/// Recomputes Commander lapidary facet search and FoW tutor results when `dirty` is set.
pub fn sync_g125_search_and_library_system(mut state: ResMut<G125MetaDeckBridgeState>) {
    if !state.dirty {
        return;
    }
    state.search_result = Some(search_commander_lapidary_facets(
        &state.search_catalog,
        &state.search_query,
    ));
    state.tutor_result = Some(search_commander_tutor(
        &state.tutor_entries,
        &state.tutor_chips,
    ));
}

/// Recomputes Lapidary/Ante upgrade advice and Rule-0 Swiss 4-pod seating when `dirty` is set.
pub fn sync_g125_upgrade_and_matchmaker_system(mut state: ResMut<G125MetaDeckBridgeState>) {
    if !state.dirty {
        return;
    }
    state.advisor_report = Some(advise_lapidary_and_ante(
        &state.advisor_slots,
        &state.mana_demands,
        state.owned_gem_shards,
        state.extraction_heat_bps,
        state.advisor_risk_flags,
    ));
    state.pod_seating = Some(seat_swiss_4pods(
        state.matchmaker_round,
        &state.pod_candidates,
        state.match_config,
    ));
}

/// Mirrors active story chapter from `G115UnifiedGuiState`, refreshes `EFPRIV1:` privacy share
/// export, recomputes deterministic FNV-1a digest, and advances `tick_count`.
pub fn sync_g125_share_clock_and_digest_system(
    unified: Option<Res<G115UnifiedGuiState>>,
    mut state: ResMut<G125MetaDeckBridgeState>,
) {
    if let Some(g115) = unified
        && state.observed_chapter != g115.current_chapter
    {
        state.observed_chapter = g115.current_chapter;
        state.dirty = true;
    }
    if state.dirty {
        let _ = state.refresh_privacy_share_export();
        let _ = state.recompute_digest();
    }
    state.tick_count = state.tick_count.wrapping_add(1);
}
