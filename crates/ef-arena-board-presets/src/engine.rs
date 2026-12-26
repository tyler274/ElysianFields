//! Unified [`BoardPresetsEngine`] coordinating camera/zone presets, zone browsing,
//! token-stack grouping, JSON snapshot persistence, and FNV-1a digesting.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::digest::{json_digest, json_digest_u64};
use crate::error::BoardPresetsError;
use crate::layout::{BoardLayoutPlan, CameraPreset, compute_layout_plan};
use crate::tokens::{
    GroupedTokenStack, TokenCard, TokenRenderEntry, group_tokens, render_token_entries,
};
use crate::zones::{ZoneBrowserState, ZoneBrowserView};

/// Deterministic engine managing Arena board presets, zone browser state, and token stacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardPresetsEngine {
    preset: CameraPreset,
    seat_count: u8,
    viewer_seat: u8,
    zone_browser: ZoneBrowserState,
    tokens: Vec<TokenCard>,
    expanded_token_groups: BTreeSet<String>,
}

impl BoardPresetsEngine {
    /// Creates a new engine validated against the requested preset, seat count, and viewer seat.
    pub fn new(
        preset: CameraPreset,
        seat_count: u8,
        viewer_seat: u8,
    ) -> Result<Self, BoardPresetsError> {
        let _plan = compute_layout_plan(preset, seat_count, viewer_seat)?;
        Ok(Self {
            preset,
            seat_count,
            viewer_seat,
            zone_browser: ZoneBrowserState::new(),
            tokens: Vec::new(),
            expanded_token_groups: BTreeSet::new(),
        })
    }

    /// Returns the active camera preset.
    #[must_use]
    pub const fn preset(&self) -> CameraPreset {
        self.preset
    }

    /// Returns the active match seat count.
    #[must_use]
    pub const fn seat_count(&self) -> u8 {
        self.seat_count
    }

    /// Returns the active perspective viewer seat.
    #[must_use]
    pub const fn viewer_seat(&self) -> u8 {
        self.viewer_seat
    }

    /// Switches to a new camera preset and seat count, clamping viewer seat if rejected.
    pub fn set_preset(
        &mut self,
        preset: CameraPreset,
        seat_count: u8,
    ) -> Result<(), BoardPresetsError> {
        let _plan = compute_layout_plan(preset, seat_count, self.viewer_seat)?;
        self.preset = preset;
        self.seat_count = seat_count;
        Ok(())
    }

    /// Rotates the board perspective to `viewer_seat`.
    pub fn rotate_viewer(&mut self, viewer_seat: u8) -> Result<(), BoardPresetsError> {
        if viewer_seat >= self.seat_count {
            return Err(BoardPresetsError::InvalidViewerSeat {
                viewer_seat,
                seat_count: self.seat_count,
            });
        }
        self.viewer_seat = viewer_seat;
        Ok(())
    }

    /// Computes the validated non-overlapping layout plan for the active state.
    pub fn layout_plan(&self) -> Result<BoardLayoutPlan, BoardPresetsError> {
        compute_layout_plan(self.preset, self.seat_count, self.viewer_seat)
    }

    /// Immutable reference to the zone browser state.
    #[must_use]
    pub const fn zone_browser(&self) -> &ZoneBrowserState {
        &self.zone_browser
    }

    /// Mutable reference to the zone browser state.
    pub const fn zone_browser_mut(&mut self) -> &mut ZoneBrowserState {
        &mut self.zone_browser
    }

    /// Returns the strictly redacted zone browser view for the active viewer seat.
    #[must_use]
    pub fn zone_view(&self) -> ZoneBrowserView {
        self.zone_browser
            .view_for_seat(self.viewer_seat, self.seat_count)
    }

    /// Adds a token card to the tracked battlefield token list.
    pub fn add_token(&mut self, token: TokenCard) {
        self.tokens.push(token);
    }

    /// Replaces the tracked battlefield token list and prunes stale expanded group IDs.
    pub fn set_tokens(&mut self, tokens: Vec<TokenCard>) {
        self.tokens = tokens;
        let active_ids: BTreeSet<String> = self
            .tokens
            .iter()
            .map(|t| t.group_key().group_id())
            .collect();
        self.expanded_token_groups
            .retain(|gid| active_ids.contains(gid));
    }

    /// Removes a token by `instance_id`, returning `true` when found.
    pub fn remove_token(&mut self, instance_id: &str) -> bool {
        let before = self.tokens.len();
        self.tokens.retain(|t| t.instance_id != instance_id);
        let removed = self.tokens.len() != before;
        if removed {
            let active_ids: BTreeSet<String> = self
                .tokens
                .iter()
                .map(|t| t.group_key().group_id())
                .collect();
            self.expanded_token_groups
                .retain(|gid| active_ids.contains(gid));
        }
        removed
    }

    /// Returns all tracked token instances.
    #[must_use]
    pub fn tokens(&self) -> &[TokenCard] {
        &self.tokens
    }

    /// Returns all collapsed/expanded grouped token stacks.
    #[must_use]
    pub fn grouped_tokens(&self) -> Vec<GroupedTokenStack> {
        group_tokens(&self.tokens, &self.expanded_token_groups)
    }

    /// Returns the flattened render entries honoring expand/collapse toggles.
    #[must_use]
    pub fn rendered_token_entries(&self) -> Vec<TokenRenderEntry> {
        let stacks = self.grouped_tokens();
        render_token_entries(&stacks)
    }

    /// Toggles expand/collapse state for an existing token group. Returns the new `expanded` flag.
    pub fn toggle_token_group(&mut self, group_id: &str) -> Result<bool, BoardPresetsError> {
        let exists = self
            .tokens
            .iter()
            .any(|t| t.group_key().group_id() == group_id);
        if !exists {
            return Err(BoardPresetsError::UnknownTokenGroup {
                group_id: group_id.to_owned(),
            });
        }
        if self.expanded_token_groups.contains(group_id) {
            self.expanded_token_groups.remove(group_id);
            Ok(false)
        } else {
            self.expanded_token_groups.insert(group_id.to_owned());
            Ok(true)
        }
    }

    /// Explicitly sets expand/collapse state for an existing token group.
    pub fn set_group_expanded(
        &mut self,
        group_id: &str,
        expanded: bool,
    ) -> Result<(), BoardPresetsError> {
        let exists = self
            .tokens
            .iter()
            .any(|t| t.group_key().group_id() == group_id);
        if !exists {
            return Err(BoardPresetsError::UnknownTokenGroup {
                group_id: group_id.to_owned(),
            });
        }
        if expanded {
            self.expanded_token_groups.insert(group_id.to_owned());
        } else {
            self.expanded_token_groups.remove(group_id);
        }
        Ok(())
    }

    /// Collapses every expanded token stack.
    pub fn collapse_all_groups(&mut self) {
        self.expanded_token_groups.clear();
    }

    /// Serializes the full engine state to lossless deterministic JSON.
    pub fn to_json(&self) -> Result<String, BoardPresetsError> {
        serde_json::to_string_pretty(self).map_err(|err| BoardPresetsError::Json(err.to_string()))
    }

    /// Deserializes an engine snapshot and validates its active layout bounds.
    pub fn from_json(json: &str) -> Result<Self, BoardPresetsError> {
        let engine: Self =
            serde_json::from_str(json).map_err(|err| BoardPresetsError::Json(err.to_string()))?;
        let _plan = engine.layout_plan()?;
        Ok(engine)
    }

    /// Computes a lowercase 16-hex-character FNV-1a 64-bit digest of the engine state.
    #[must_use]
    pub fn digest(&self) -> String {
        json_digest(self)
    }

    /// Computes the raw 64-bit FNV-1a digest of the engine state.
    #[must_use]
    pub fn digest_u64(&self) -> u64 {
        json_digest_u64(self)
    }
}
