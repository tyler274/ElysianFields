#![forbid(unsafe_code)]
//! Browser WASM HUD adapters for zero-restart live settings (`reduced_motion`,
//! `0 ms` transition skip, headphone binaural HRTF toggle, VRAM warning tier),
//! Rule-0 `DecklistVisibility` privacy lock indicator, and smart auto-pass chip
//! with stack-interrupt override state.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, and strictly ASCII.

use crate::card_ui::{BrowserKeywordInspectorView, HandHoverPreview, InspectedCardView};
use ef_arena_deckbuilder_ui::fnv1a_64;
use ef_format_ruleset_engine::DecklistVisibility;
use serde::{Deserialize, Serialize};

/// Default transition animation duration when `reduced_motion` is disabled (ms).
pub const DEFAULT_TRANSITION_MS: u16 = 220;

/// Maximum permitted VRAM budget percentage (BPS) for the `Safe` green tier (`75.00%`).
pub const VRAM_SAFE_CEILING_BPS: u32 = 7_500;

/// Maximum permitted VRAM budget percentage (BPS) for the `Amber` warning tier (`90.00%`).
pub const VRAM_AMBER_CEILING_BPS: u32 = 9_000;

/// Spatial audio output mode exposed in the browser WASM settings drawer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserListeningMode {
    /// Headphone binaural HRTF spatialization enabled.
    #[default]
    HeadphonesBinauralHrtf,
    /// Standard stereo speaker mix.
    SpeakersStereo,
}

impl BrowserListeningMode {
    /// Total mapping from `u8` (used in tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(value: u8) -> Self {
        if value.is_multiple_of(2) {
            Self::HeadphonesBinauralHrtf
        } else {
            Self::SpeakersStereo
        }
    }

    /// Short display badge for the browser top bar.
    #[must_use]
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::HeadphonesBinauralHrtf => "HRTF HEADPHONES",
            Self::SpeakersStereo => "STEREO SPEAKERS",
        }
    }
}

/// Real-time VRAM budget warning tier surfaced in the browser settings HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserVramTier {
    /// Usage `<= 75%` of budget.
    #[default]
    Safe,
    /// Usage `> 75%` and `<= 90%` of budget.
    Amber,
    /// Usage `> 90%` of budget (or budget == 0 with nonzero estimate).
    Critical,
}

/// Computes the deterministic [`BrowserVramTier`] from integer MB readings.
#[must_use]
pub const fn classify_browser_vram_tier(estimated_mb: u32, budget_mb: u32) -> BrowserVramTier {
    if budget_mb == 0 {
        return if estimated_mb == 0 {
            BrowserVramTier::Safe
        } else {
            BrowserVramTier::Critical
        };
    }
    let ratio_bps = (estimated_mb as u64).saturating_mul(10_000) / (budget_mb as u64);
    if ratio_bps <= (VRAM_SAFE_CEILING_BPS as u64) {
        BrowserVramTier::Safe
    } else if ratio_bps <= (VRAM_AMBER_CEILING_BPS as u64) {
        BrowserVramTier::Amber
    } else {
        BrowserVramTier::Critical
    }
}

/// Live settings update payload applied instantaneously without restarting the WASM app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserLiveSettingsUpdate {
    /// Accessibility reduced-motion toggle.
    pub reduced_motion: bool,
    /// Requested transition skip duration in ms (forced to `0` when `reduced_motion == true`).
    pub requested_transition_ms: u16,
    /// Active audio listening mode (HRTF headphones vs stereo speakers).
    pub listening_mode: BrowserListeningMode,
    /// Estimated VRAM footprint in MiB.
    pub estimated_vram_mb: u32,
    /// Available browser/device VRAM budget in MiB.
    pub vram_budget_mb: u32,
}

/// Card-art style preference surfaced in the browser WASM settings modal.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum BrowserCardArtStyle {
    /// Clean-room HSR AI-generated card artwork only.
    HsrGenerated,
    /// Cached reference artwork for personal local play only.
    CachedReference,
    /// Prefer HSR AI-generated art with fallback to cached reference or procedural art.
    #[default]
    HybridHsrWithFallback,
    /// Fully offline procedural card artwork.
    ProceduralOffline,
}

impl BrowserCardArtStyle {
    /// Canonical ordered list of all style modes.
    pub const ALL: [Self; 4] = [
        Self::HsrGenerated,
        Self::CachedReference,
        Self::HybridHsrWithFallback,
        Self::ProceduralOffline,
    ];

    /// Stable pure-ASCII snake_case slug.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HsrGenerated => "hsr_generated",
            Self::CachedReference => "cached_reference",
            Self::HybridHsrWithFallback => "hybrid_hsr_with_fallback",
            Self::ProceduralOffline => "procedural_offline",
        }
    }

    /// Short display label for the browser settings modal.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::HsrGenerated => "HSR Generated",
            Self::CachedReference => "Cached Reference",
            Self::HybridHsrWithFallback => "Hybrid",
            Self::ProceduralOffline => "Procedural",
        }
    }
}

/// Preferred card-art resolution tier surfaced in the browser WASM settings modal.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum BrowserCardArtResolution {
    /// Compact thumbnail art (`146x204`).
    Small,
    /// Standard card art (`488x680`).
    #[default]
    Normal,
    /// High-resolution card art (`672x936`).
    Large,
    /// Borderless art crop (`626x457`).
    ArtCrop,
}

impl BrowserCardArtResolution {
    /// Canonical ordered list of all resolution tiers.
    pub const ALL: [Self; 4] = [Self::Small, Self::Normal, Self::Large, Self::ArtCrop];

    /// Stable pure-ASCII snake_case slug.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Normal => "normal",
            Self::Large => "large",
            Self::ArtCrop => "art_crop",
        }
    }

    /// Short display label for the browser settings modal.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Small => "Small",
            Self::Normal => "Normal",
            Self::Large => "Large",
            Self::ArtCrop => "Art Crop",
        }
    }
}

/// Zero-restart browser live settings adapter state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserLiveSettingsAdapter {
    /// Active reduced-motion flag.
    pub reduced_motion: bool,
    /// Effective transition duration in ms (`0` strictly whenever `reduced_motion == true`).
    pub transition_skip_ms: u16,
    /// Active spatial audio output profile.
    pub listening_mode: BrowserListeningMode,
    /// Estimated VRAM footprint in MiB.
    pub estimated_vram_mb: u32,
    /// Configured VRAM budget in MiB.
    pub vram_budget_mb: u32,
    /// Derived Green/Amber/Critical VRAM warning tier.
    pub vram_warning_tier: BrowserVramTier,
    /// Always `0`: all browser settings hot-swap live with zero app restarts.
    pub restarts_required: u8,
    /// Monotonic counter incremented on every live settings swap.
    pub hot_swap_count: u64,
    /// Active card-art style preference (zero restart).
    #[serde(default)]
    pub card_art_style: BrowserCardArtStyle,
    /// Active card-art resolution preference (zero restart).
    #[serde(default)]
    pub card_art_resolution: BrowserCardArtResolution,
    /// Current local card-art cache coverage percentage (`0..=100`).
    #[serde(default)]
    pub card_art_cache_coverage_pct: u8,
}

impl Default for BrowserLiveSettingsAdapter {
    fn default() -> Self {
        Self {
            reduced_motion: false,
            transition_skip_ms: DEFAULT_TRANSITION_MS,
            listening_mode: BrowserListeningMode::HeadphonesBinauralHrtf,
            estimated_vram_mb: 512,
            vram_budget_mb: 1_848,
            vram_warning_tier: BrowserVramTier::Safe,
            restarts_required: 0,
            hot_swap_count: 0,
            card_art_style: BrowserCardArtStyle::default(),
            card_art_resolution: BrowserCardArtResolution::default(),
            card_art_cache_coverage_pct: 0,
        }
    }
}

/// Pure zero-restart live settings computation helper used by both runtime and formal proofs.
#[must_use]
pub const fn apply_live_settings_pure(
    prev_hot_swap_count: u64,
    update: BrowserLiveSettingsUpdate,
) -> BrowserLiveSettingsAdapter {
    let transition_skip_ms = if update.reduced_motion {
        0
    } else if update.requested_transition_ms > 1_000 {
        1_000
    } else {
        update.requested_transition_ms
    };
    let vram_warning_tier =
        classify_browser_vram_tier(update.estimated_vram_mb, update.vram_budget_mb);

    BrowserLiveSettingsAdapter {
        reduced_motion: update.reduced_motion,
        transition_skip_ms,
        listening_mode: update.listening_mode,
        estimated_vram_mb: update.estimated_vram_mb,
        vram_budget_mb: update.vram_budget_mb,
        vram_warning_tier,
        restarts_required: 0,
        hot_swap_count: prev_hot_swap_count.saturating_add(1),
        card_art_style: BrowserCardArtStyle::HybridHsrWithFallback,
        card_art_resolution: BrowserCardArtResolution::Normal,
        card_art_cache_coverage_pct: 0,
    }
}

impl BrowserLiveSettingsAdapter {
    /// Applies `update` immediately with `restarts_required == 0`, preserving
    /// live card-art cache preferences.
    pub fn apply_update(&mut self, update: &BrowserLiveSettingsUpdate) {
        let style = self.card_art_style;
        let res = self.card_art_resolution;
        let cov = self.card_art_cache_coverage_pct;
        *self = apply_live_settings_pure(self.hot_swap_count, *update);
        self.card_art_style = style;
        self.card_art_resolution = res;
        self.card_art_cache_coverage_pct = cov;
    }

    /// Switches the active card-art style preference live with zero restarts.
    pub fn set_card_art_style(&mut self, style: BrowserCardArtStyle) {
        self.card_art_style = style;
        self.restarts_required = 0;
        self.hot_swap_count = self.hot_swap_count.saturating_add(1);
    }

    /// Switches the preferred cached card-art resolution live with zero restarts.
    pub fn set_card_art_resolution(&mut self, resolution: BrowserCardArtResolution) {
        self.card_art_resolution = resolution;
        self.restarts_required = 0;
        self.hot_swap_count = self.hot_swap_count.saturating_add(1);
    }

    /// Toggles headphone binaural HRTF vs stereo speakers live.
    pub fn toggle_listening_mode(&mut self) {
        let next = match self.listening_mode {
            BrowserListeningMode::HeadphonesBinauralHrtf => BrowserListeningMode::SpeakersStereo,
            BrowserListeningMode::SpeakersStereo => BrowserListeningMode::HeadphonesBinauralHrtf,
        };
        self.apply_update(&BrowserLiveSettingsUpdate {
            reduced_motion: self.reduced_motion,
            requested_transition_ms: self.transition_skip_ms,
            listening_mode: next,
            estimated_vram_mb: self.estimated_vram_mb,
            vram_budget_mb: self.vram_budget_mb,
        });
    }
}

/// Opponent inspection scope under the active Rule-0 `DecklistVisibility`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpponentViewScope {
    /// Host validates only; opponents see neither commanders nor main deck.
    #[default]
    Hidden,
    /// Opponents see designated commanders only (99 cards remain hidden).
    CommandersOnly,
    /// Open decklists: opponents may inspect full validated decklists.
    FullDecklist,
}

/// Rule-0 `DecklistVisibility` privacy lock indicator rendered in the browser HUD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserPrivacyLockIndicator {
    /// Authoritative `ef_format_ruleset_engine::DecklistVisibility` SSOT value.
    pub visibility: DecklistVisibility,
    /// Scope visible to opponents under the current visibility policy.
    pub opponent_scope: OpponentViewScope,
    /// True when the decklist is locked/redacted against opponents.
    pub is_locked: bool,
    /// Always `true`: host server retains full validation visibility.
    pub host_can_validate: bool,
    /// Short ASCII badge label.
    pub badge_label: String,
    /// Plain-English tooltip copy.
    pub tooltip_text: String,
}

impl BrowserPrivacyLockIndicator {
    /// Builds the privacy lock badge from the Rule-0 SSOT `DecklistVisibility`.
    #[must_use]
    pub fn from_visibility(visibility: DecklistVisibility, reveal_commanders_only: bool) -> Self {
        match visibility {
            DecklistVisibility::Closed if reveal_commanders_only => Self {
                visibility,
                opponent_scope: OpponentViewScope::CommandersOnly,
                is_locked: true,
                host_can_validate: true,
                badge_label: "LOCKED: COMMANDERS ONLY".to_owned(),
                tooltip_text:
                    "Host validates full decklist; opponents see commanders only (99 cards hidden)."
                        .to_owned(),
            },
            DecklistVisibility::Closed => Self {
                visibility,
                opponent_scope: OpponentViewScope::Hidden,
                is_locked: true,
                host_can_validate: true,
                badge_label: "LOCKED: HOST VALIDATION ONLY".to_owned(),
                tooltip_text:
                    "Host validates format legality; decklists and commanders stay private."
                        .to_owned(),
            },
            DecklistVisibility::Open => Self {
                visibility,
                opponent_scope: OpponentViewScope::FullDecklist,
                is_locked: false,
                host_can_validate: true,
                badge_label: "OPEN DECKLISTS".to_owned(),
                tooltip_text: "All validated decklists are open for peer inspection.".to_owned(),
            },
        }
    }

    /// True when opponents can inspect the designated commanders.
    #[must_use]
    pub const fn opponents_can_view_commanders(&self) -> bool {
        matches!(
            self.opponent_scope,
            OpponentViewScope::CommandersOnly | OpponentViewScope::FullDecklist
        )
    }

    /// True when opponents can inspect the full 99-card main deck.
    #[must_use]
    pub const fn opponents_can_view_main_deck(&self) -> bool {
        matches!(self.opponent_scope, OpponentViewScope::FullDecklist)
    }
}

/// Active mode of the smart auto-pass HUD chip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserAutoPassState {
    /// Auto-pass turned off; every priority window pauses.
    Disabled,
    /// Smart auto-pass skips windows with zero legal moves.
    #[default]
    SmartAutoPassActive,
    /// Yielding until end of turn unless interrupted by stack activity.
    YieldUntilEndOfTurn,
    /// Auto-pass was interrupted by a new spell/ability on the stack.
    StackInterrupted,
    /// Full Control pinned; holds every priority window.
    HoldFullControl,
}

/// Browser smart auto-pass chip with explicit stack-interrupt override state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserAutoPassChip {
    pub state: BrowserAutoPassState,
    pub interrupt_source: Option<String>,
    pub can_resume: bool,
    pub chip_label: String,
}

impl Default for BrowserAutoPassChip {
    fn default() -> Self {
        Self {
            state: BrowserAutoPassState::SmartAutoPassActive,
            interrupt_source: None,
            can_resume: false,
            chip_label: "AUTO-PASS: SMART".to_owned(),
        }
    }
}

impl BrowserAutoPassChip {
    /// Interrupts active auto-pass or yield when a new stack item allows a legal response.
    pub fn on_stack_item(&mut self, source_label: impl Into<String>, has_legal_response: bool) {
        if has_legal_response
            && matches!(
                self.state,
                BrowserAutoPassState::SmartAutoPassActive
                    | BrowserAutoPassState::YieldUntilEndOfTurn
            )
        {
            let source = source_label.into();
            self.state = BrowserAutoPassState::StackInterrupted;
            self.chip_label = format!("INTERRUPT: {source}");
            self.interrupt_source = Some(source);
            self.can_resume = true;
        }
    }

    /// Resumes smart auto-passing after inspecting an interrupt.
    pub fn resume_smart_auto_pass(&mut self) {
        self.state = BrowserAutoPassState::SmartAutoPassActive;
        self.interrupt_source = None;
        self.can_resume = false;
        self.chip_label = "AUTO-PASS: SMART".to_owned();
    }

    /// Pins Hold Full Control override.
    pub fn hold_full_control(&mut self) {
        self.state = BrowserAutoPassState::HoldFullControl;
        self.interrupt_source = None;
        self.can_resume = true;
        self.chip_label = "HOLD FULL CONTROL".to_owned();
    }

    /// Clears temporary yields/interrupts on turn start.
    pub fn begin_new_turn(&mut self) {
        if matches!(
            self.state,
            BrowserAutoPassState::YieldUntilEndOfTurn | BrowserAutoPassState::StackInterrupted
        ) {
            self.resume_smart_auto_pass();
        }
    }
}

/// Combined browser WASM live HUD adapter snapshot with deterministic FNV-1a digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserLiveHudSnapshot {
    pub settings: BrowserLiveSettingsAdapter,
    pub privacy_lock: BrowserPrivacyLockIndicator,
    pub auto_pass_chip: BrowserAutoPassChip,
    #[serde(default)]
    pub keyword_inspector: BrowserKeywordInspectorView,
    pub digest_fnv1a: u64,
}

impl BrowserLiveHudSnapshot {
    /// Builds a snapshot and stamps its deterministic FNV-1a digest via `ef_arena_deckbuilder_ui::fnv1a_64`.
    #[must_use]
    pub fn build(
        settings: BrowserLiveSettingsAdapter,
        privacy_lock: BrowserPrivacyLockIndicator,
        auto_pass_chip: BrowserAutoPassChip,
    ) -> Self {
        Self::build_with_keyword_inspector(
            settings,
            privacy_lock,
            auto_pass_chip,
            BrowserKeywordInspectorView::default(),
        )
    }

    /// Builds a snapshot including an inspected or hovered card keyword inspector view-model.
    #[must_use]
    pub fn build_with_keyword_inspector(
        settings: BrowserLiveSettingsAdapter,
        privacy_lock: BrowserPrivacyLockIndicator,
        auto_pass_chip: BrowserAutoPassChip,
        keyword_inspector: BrowserKeywordInspectorView,
    ) -> Self {
        let mut snap = Self {
            settings,
            privacy_lock,
            auto_pass_chip,
            keyword_inspector,
            digest_fnv1a: 0,
        };
        snap.recompute_digest();
        snap
    }

    /// Bridges an inspected card's keywords and rules text into this HUD snapshot.
    pub fn with_inspected_card(&mut self, inspected: Option<&InspectedCardView>) {
        match inspected {
            Some(view) => self.keyword_inspector = view.keyword_inspector.clone(),
            None => self.keyword_inspector.clear(),
        }
        self.recompute_digest();
    }

    /// Bridges a hovered hand/command-zone card's keywords and rules text into this HUD snapshot.
    pub fn with_hover_preview(&mut self, hover: Option<&HandHoverPreview>) {
        match hover {
            Some(view) => self.keyword_inspector = view.keyword_inspector.clone(),
            None => self.keyword_inspector.clear(),
        }
        self.recompute_digest();
    }

    fn recompute_digest(&mut self) {
        self.digest_fnv1a = 0;
        self.digest_fnv1a = serde_json::to_vec(self)
            .map(|bytes| fnv1a_64(&bytes))
            .unwrap_or(0);
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn verify_reduced_motion_forces_zero_ms_skip() {
        let update = BrowserLiveSettingsUpdate {
            reduced_motion: true,
            requested_transition_ms: kani::any::<u16>(),
            listening_mode: BrowserListeningMode::from_u8_mod(kani::any::<u8>()),
            estimated_vram_mb: u32::from(kani::any::<u16>()),
            vram_budget_mb: u32::from(kani::any::<u16>()),
        };
        let state = apply_live_settings_pure(u64::from(kani::any::<u16>()), update);
        assert_eq!(state.transition_skip_ms, 0);
        assert!(state.reduced_motion);
    }

    #[kani::proof]
    fn verify_live_settings_hotswap_zero_restarts() {
        let update = BrowserLiveSettingsUpdate {
            reduced_motion: kani::any::<bool>(),
            requested_transition_ms: kani::any::<u16>(),
            listening_mode: BrowserListeningMode::from_u8_mod(kani::any::<u8>()),
            estimated_vram_mb: u32::from(kani::any::<u16>()),
            vram_budget_mb: u32::from(kani::any::<u16>()),
        };
        let state = apply_live_settings_pure(u64::from(kani::any::<u16>()), update);
        assert_eq!(state.restarts_required, 0);
    }
}
