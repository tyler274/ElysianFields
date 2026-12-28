//! Pure-integer modal panel mutual-exclusion (`<= 1` active overlay),
//! focus-stack push/pop symmetry, and toast-queue cap clamping for
//! `ef-game-shell`.
//!
//! All helpers avoid floating-point math, unordered collections, clocks,
//! randomness, and heap allocations so they remain deterministic and
//! `wasm32`-clean.

#![forbid(unsafe_code)]

/// Bitmask covering all five valid shell modal overlay slots.
pub const ALL_PANELS_MASK: u8 = 0b0001_1111;

/// Hard maximum focus-stack nesting depth allowed by the shell.
pub const MAX_SHELL_FOCUS_DEPTH: usize = 32;

/// Default focus-stack nesting cap.
pub const DEFAULT_SHELL_FOCUS_CAP: usize = 16;

/// Hard maximum buffered toast notifications allowed in the shell queue.
pub const MAX_SHELL_TOAST_QUEUE_CAP: usize = 64;

/// Default toast-queue capacity.
pub const DEFAULT_SHELL_TOAST_QUEUE_CAP: usize = 8;

/// Exact count of unconditional zero-escape Kani harnesses in this module.
pub const SHELL_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Modal overlay panel slots managed under mutual exclusion by the game shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellPanelSlot {
    /// Audio, accessibility, and graphics settings overlay.
    Settings,
    /// Match pause menu overlay.
    Pause,
    /// Inline keyword and rules glossary overlay.
    Glossary,
    /// Social and pod invitation overlay.
    Social,
    /// End-of-match or roguelike reward summary overlay.
    RewardSummary,
}

impl ShellPanelSlot {
    /// Returns the single-bit mask associated with this panel slot.
    #[must_use]
    pub const fn bit(self) -> u8 {
        match self {
            Self::Settings => 1 << 0,
            Self::Pause => 1 << 1,
            Self::Glossary => 1 << 2,
            Self::Social => 1 << 3,
            Self::RewardSummary => 1 << 4,
        }
    }
}

/// Validation failures returned by shell panel, focus, and toast bound checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellBoundsError {
    /// Mask contained bits outside [`ALL_PANELS_MASK`].
    UnknownPanelBit { mask: u8 },
    /// Mask activated more than one modal overlay simultaneously.
    MultiplePanelsOpen { mask: u8 },
    /// Attempted to push onto a focus stack already at capacity.
    FocusStackFull { depth: usize, cap: usize },
    /// Attempted to pop from an empty focus stack.
    FocusStackEmpty,
}

/// Pure-integer modal overlay bitmask enforcing `<= 1` active panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShellOverlayState {
    /// Bitmask of open overlay panels (`0` = all closed).
    pub active_mask: u8,
}

impl ShellOverlayState {
    /// Returns the number of valid panel bits currently set.
    #[must_use]
    pub const fn open_count(self) -> u32 {
        (self.active_mask & ALL_PANELS_MASK).count_ones()
    }

    /// Returns `true` iff no unknown bits are set and at most one panel is open.
    #[must_use]
    pub const fn is_mutually_exclusive(self) -> bool {
        (self.active_mask & !ALL_PANELS_MASK) == 0 && self.active_mask.count_ones() <= 1
    }

    /// Opens `panel` exclusively, closing any previously active panel.
    #[must_use]
    pub const fn open_only_pure(panel: ShellPanelSlot) -> Self {
        Self {
            active_mask: panel.bit(),
        }
    }

    /// Closes all active modal overlay panels.
    #[must_use]
    pub const fn close_all_pure() -> Self {
        Self { active_mask: 0 }
    }

    /// Toggles `panel`: closes it if it is the sole active panel, otherwise
    /// opens it exclusively.
    #[must_use]
    pub const fn toggle_panel_pure(self, panel: ShellPanelSlot) -> Self {
        let bit = panel.bit();
        if self.active_mask == bit {
            Self::close_all_pure()
        } else {
            Self { active_mask: bit }
        }
    }
}

/// Strictly validates that `mask` uses only valid panel bits and opens at most
/// one modal overlay panel.
pub const fn validate_panel_mask_pure(mask: u8) -> Result<u8, ShellBoundsError> {
    if (mask & !ALL_PANELS_MASK) != 0 {
        return Err(ShellBoundsError::UnknownPanelBit { mask });
    }
    if mask.count_ones() > 1 {
        return Err(ShellBoundsError::MultiplePanelsOpen { mask });
    }
    Ok(mask)
}

/// Pure-integer bounded focus stack depth state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FocusStackState {
    /// Current focus depth (`0..=cap`).
    pub depth: usize,
    /// Clamped focus-stack capacity (`1..=MAX_SHELL_FOCUS_DEPTH`).
    pub cap: usize,
}

impl FocusStackState {
    /// Creates an empty focus stack with `cap` clamped into `1..=MAX_SHELL_FOCUS_DEPTH`.
    #[must_use]
    pub const fn new(requested_cap: usize) -> Self {
        Self {
            depth: 0,
            cap: clamp_focus_cap_pure(requested_cap),
        }
    }

    /// Pushes one focus frame, failing closed when `depth >= cap`.
    pub const fn push_pure(self) -> Result<Self, ShellBoundsError> {
        if self.depth >= self.cap {
            return Err(ShellBoundsError::FocusStackFull {
                depth: self.depth,
                cap: self.cap,
            });
        }
        Ok(Self {
            depth: self.depth + 1,
            cap: self.cap,
        })
    }

    /// Pops one focus frame, failing closed when `depth == 0`.
    pub const fn pop_pure(self) -> Result<Self, ShellBoundsError> {
        if self.depth == 0 {
            return Err(ShellBoundsError::FocusStackEmpty);
        }
        Ok(Self {
            depth: self.depth - 1,
            cap: self.cap,
        })
    }
}

/// Idempotently clamps a focus-stack capacity into `1..=MAX_SHELL_FOCUS_DEPTH`.
#[must_use]
pub const fn clamp_focus_cap_pure(requested: usize) -> usize {
    if requested == 0 {
        1
    } else if requested > MAX_SHELL_FOCUS_DEPTH {
        MAX_SHELL_FOCUS_DEPTH
    } else {
        requested
    }
}

/// Idempotently clamps a toast-queue capacity into `1..=MAX_SHELL_TOAST_QUEUE_CAP`.
#[must_use]
pub const fn clamp_toast_queue_cap_pure(requested: usize) -> usize {
    if requested == 0 {
        1
    } else if requested > MAX_SHELL_TOAST_QUEUE_CAP {
        MAX_SHELL_TOAST_QUEUE_CAP
    } else {
        requested
    }
}

/// Admits incoming toasts into a bounded queue and returns
/// `(new_len, admitted, dropped)` guaranteeing `new_len <= eff_cap` and exact
/// conservation `admitted + dropped == incoming`.
#[must_use]
pub const fn admit_toasts_bounded_pure(
    current_len: usize,
    incoming: usize,
    requested_cap: usize,
) -> (usize, usize, usize) {
    let cap = clamp_toast_queue_cap_pure(requested_cap);
    let clamped_current = if current_len > cap { cap } else { current_len };
    let available = cap - clamped_current;
    let admitted = if incoming > available {
        available
    } else {
        incoming
    };
    let dropped = incoming - admitted;
    let new_len = clamped_current + admitted;
    (new_len, admitted, dropped)
}

#[cfg(kani)]
mod kani_proofs {
    use super::{
        ALL_PANELS_MASK, FocusStackState, MAX_SHELL_FOCUS_DEPTH, MAX_SHELL_TOAST_QUEUE_CAP,
        ShellOverlayState, ShellPanelSlot, admit_toasts_bounded_pure, clamp_focus_cap_pure,
        clamp_toast_queue_cap_pure, validate_panel_mask_pure,
    };

    #[kani::proof]
    fn kani_shell_panel_mutual_exclusion_exact() {
        let mask: u8 = kani::any();
        let panel_idx: u8 = kani::any();

        let valid = validate_panel_mask_pure(mask).is_ok();
        assert_eq!(
            valid,
            (mask & !ALL_PANELS_MASK) == 0 && mask.count_ones() <= 1
        );

        let panel = match panel_idx % 5 {
            0 => ShellPanelSlot::Settings,
            1 => ShellPanelSlot::Pause,
            2 => ShellPanelSlot::Glossary,
            3 => ShellPanelSlot::Social,
            _ => ShellPanelSlot::RewardSummary,
        };
        let opened = ShellOverlayState::open_only_pure(panel);
        assert!(opened.is_mutually_exclusive());
        assert_eq!(opened.open_count(), 1);

        let closed = ShellOverlayState::close_all_pure();
        assert!(closed.is_mutually_exclusive());
        assert_eq!(closed.open_count(), 0);

        let arbitrary = ShellOverlayState { active_mask: mask };
        let toggled = arbitrary.toggle_panel_pure(panel);
        assert!(toggled.is_mutually_exclusive());
        assert!(toggled.open_count() <= 1);
    }

    #[kani::proof]
    fn kani_focus_stack_symmetry_and_toast_cap_conservation() {
        let depth: usize = kani::any();
        let requested_focus_cap: usize = kani::any();
        let current_len: usize = kani::any();
        let incoming: usize = kani::any();
        let requested_toast_cap: usize = kani::any();

        let eff_focus_cap = clamp_focus_cap_pure(requested_focus_cap);
        assert!(eff_focus_cap >= 1 && eff_focus_cap <= MAX_SHELL_FOCUS_DEPTH);
        assert_eq!(clamp_focus_cap_pure(eff_focus_cap), eff_focus_cap);

        let state = FocusStackState {
            depth,
            cap: eff_focus_cap,
        };
        let pushed = state.push_pure();
        assert_eq!(pushed.is_ok(), depth < eff_focus_cap);
        if let Ok(next) = pushed {
            assert!(next.depth <= eff_focus_cap);
            assert_eq!(next.pop_pure(), Ok(state));
        }

        let eff_toast_cap = clamp_toast_queue_cap_pure(requested_toast_cap);
        assert!(eff_toast_cap >= 1 && eff_toast_cap <= MAX_SHELL_TOAST_QUEUE_CAP);
        assert_eq!(clamp_toast_queue_cap_pure(eff_toast_cap), eff_toast_cap);

        let (new_len, admitted, dropped) =
            admit_toasts_bounded_pure(current_len, incoming, requested_toast_cap);
        assert!(new_len <= eff_toast_cap);
        assert_eq!(admitted.checked_add(dropped), Some(incoming));
    }
}
