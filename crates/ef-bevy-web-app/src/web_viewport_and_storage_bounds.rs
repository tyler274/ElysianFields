//! Pure-integer web viewport dimension clamping, local-storage quota ceiling clamping,
//! and exact used/free conservation bounds for `ef-bevy-web-app`.
//!
//! Crate-root `#![forbid(unsafe_code)]` applies. Zero floats, zero unordered maps,
//! zero clocks, zero randomness, zero local hash helpers, and `wasm32`-clean.
//! Reuses `crate::config::MIN_CANVAS_WIDTH`.

use thiserror::Error;

use crate::config::MIN_CANVAS_WIDTH;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const BEVY_WEB_APP_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Minimum allowed web viewport dimension in pixels, reused from `crate::config`.
pub const MIN_WEB_VIEWPORT_DIM: u32 = MIN_CANVAS_WIDTH;
/// Maximum allowed web viewport dimension in pixels.
pub const MAX_WEB_VIEWPORT_DIM: u32 = 7_680;

/// Default local-storage quota byte ceiling (`5 MiB`).
pub const DEFAULT_STORAGE_QUOTA_BYTES: u64 = 5_242_880;
/// Hard upper bound on local-storage quota byte ceiling (`50 MiB`).
pub const MAX_STORAGE_QUOTA_BYTES: u64 = 52_428_800;

/// Fail-closed validation errors for web viewport dimensions and storage quotas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum WebViewportStorageError {
    #[error(
        "web viewport {width}x{height} outside {MIN_WEB_VIEWPORT_DIM}..={MAX_WEB_VIEWPORT_DIM}"
    )]
    ViewportDimensionOutOfRange { width: u32, height: u32 },
    #[error("storage quota {requested_bytes} B exceeds ceiling {max_quota_bytes} B")]
    StorageQuotaExceeded {
        requested_bytes: u64,
        max_quota_bytes: u64,
    },
    #[error("storage usage accounting overflowed u64")]
    StorageUsageOverflow,
    #[error(
        "storage conservation mismatch: used={used_bytes} + free={free_bytes} != quota={quota_bytes}"
    )]
    StorageConservationMismatch {
        used_bytes: u64,
        free_bytes: u64,
        quota_bytes: u64,
    },
    #[error("insufficient storage space: requested={requested_bytes} B, free={free_bytes} B")]
    StorageInsufficientSpace {
        requested_bytes: u64,
        free_bytes: u64,
    },
    #[error("storage release underflow: release={release_bytes} B, used={used_bytes} B")]
    StorageReleaseUnderflow { release_bytes: u64, used_bytes: u64 },
}

/// Bounded logical web viewport dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WebViewportDims {
    pub width: u32,
    pub height: u32,
}

impl WebViewportDims {
    /// Clamps both axes into `[MIN_WEB_VIEWPORT_DIM, MAX_WEB_VIEWPORT_DIM]`.
    #[must_use]
    pub const fn clamped(width: u32, height: u32) -> Self {
        Self {
            width: clamp_web_viewport_dim(width),
            height: clamp_web_viewport_dim(height),
        }
    }

    /// Validates both axes fail-closed against `[MIN_WEB_VIEWPORT_DIM, MAX_WEB_VIEWPORT_DIM]`.
    pub const fn validate(width: u32, height: u32) -> Result<Self, WebViewportStorageError> {
        if width < MIN_WEB_VIEWPORT_DIM
            || width > MAX_WEB_VIEWPORT_DIM
            || height < MIN_WEB_VIEWPORT_DIM
            || height > MAX_WEB_VIEWPORT_DIM
        {
            return Err(WebViewportStorageError::ViewportDimensionOutOfRange { width, height });
        }
        Ok(Self { width, height })
    }

    /// Computes exact total pixel count in `u64` without overflow.
    #[must_use]
    pub const fn pixel_count_u64(self) -> u64 {
        (self.width as u64) * (self.height as u64)
    }
}

/// Conserved local-storage quota ledger (`used_bytes + free_bytes == quota_bytes <= MAX_STORAGE_QUOTA_BYTES`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WebStorageQuotaLedger {
    pub used_bytes: u64,
    pub free_bytes: u64,
    pub quota_bytes: u64,
}

impl Default for WebStorageQuotaLedger {
    fn default() -> Self {
        Self::new(DEFAULT_STORAGE_QUOTA_BYTES)
    }
}

impl WebStorageQuotaLedger {
    /// Constructs an empty ledger with quota clamped into `[0, MAX_STORAGE_QUOTA_BYTES]`.
    #[must_use]
    pub const fn new(requested_quota_bytes: u64) -> Self {
        let quota_bytes = clamp_storage_quota_bytes(requested_quota_bytes);
        Self {
            used_bytes: 0,
            free_bytes: quota_bytes,
            quota_bytes,
        }
    }

    /// Returns `true` when `quota_bytes <= MAX_STORAGE_QUOTA_BYTES` and `used + free == quota`.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        if self.quota_bytes > MAX_STORAGE_QUOTA_BYTES {
            return false;
        }
        match self.used_bytes.checked_add(self.free_bytes) {
            Some(sum) => sum == self.quota_bytes,
            None => false,
        }
    }

    /// Reserves `amount` bytes from `free_bytes` into `used_bytes`, failing closed if insufficient.
    pub const fn write_bytes(self, amount: u64) -> Result<Self, WebViewportStorageError> {
        let valid =
            match validate_storage_ledger(self.used_bytes, self.free_bytes, self.quota_bytes) {
                Ok(l) => l,
                Err(err) => return Err(err),
            };
        if amount > valid.free_bytes {
            return Err(WebViewportStorageError::StorageInsufficientSpace {
                requested_bytes: amount,
                free_bytes: valid.free_bytes,
            });
        }
        Ok(Self {
            used_bytes: valid.used_bytes + amount,
            free_bytes: valid.free_bytes - amount,
            quota_bytes: valid.quota_bytes,
        })
    }

    /// Releases `amount` bytes from `used_bytes` back to `free_bytes`, failing closed on underflow.
    pub const fn free_bytes_checked(self, amount: u64) -> Result<Self, WebViewportStorageError> {
        let valid =
            match validate_storage_ledger(self.used_bytes, self.free_bytes, self.quota_bytes) {
                Ok(l) => l,
                Err(err) => return Err(err),
            };
        if amount > valid.used_bytes {
            return Err(WebViewportStorageError::StorageReleaseUnderflow {
                release_bytes: amount,
                used_bytes: valid.used_bytes,
            });
        }
        Ok(Self {
            used_bytes: valid.used_bytes - amount,
            free_bytes: valid.free_bytes + amount,
            quota_bytes: valid.quota_bytes,
        })
    }
}

/// Pure `const fn` clamp for `u32`.
#[must_use]
pub const fn clamp_u32(value: u32, lo: u32, hi: u32) -> u32 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Pure `const fn` clamp for `u64`.
#[must_use]
pub const fn clamp_u64(value: u64, lo: u64, hi: u64) -> u64 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Clamps a web viewport dimension into `[MIN_WEB_VIEWPORT_DIM, MAX_WEB_VIEWPORT_DIM]`.
#[must_use]
pub const fn clamp_web_viewport_dim(dim: u32) -> u32 {
    clamp_u32(dim, MIN_WEB_VIEWPORT_DIM, MAX_WEB_VIEWPORT_DIM)
}

/// Clamps a local-storage quota byte ceiling into `[0, MAX_STORAGE_QUOTA_BYTES]`.
#[must_use]
pub const fn clamp_storage_quota_bytes(requested_bytes: u64) -> u64 {
    clamp_u64(requested_bytes, 0, MAX_STORAGE_QUOTA_BYTES)
}

/// Validates exact storage conservation `used_bytes + free_bytes == quota_bytes <= MAX_STORAGE_QUOTA_BYTES`.
pub const fn validate_storage_ledger(
    used_bytes: u64,
    free_bytes: u64,
    quota_bytes: u64,
) -> Result<WebStorageQuotaLedger, WebViewportStorageError> {
    if quota_bytes > MAX_STORAGE_QUOTA_BYTES {
        return Err(WebViewportStorageError::StorageQuotaExceeded {
            requested_bytes: quota_bytes,
            max_quota_bytes: MAX_STORAGE_QUOTA_BYTES,
        });
    }
    let sum = match used_bytes.checked_add(free_bytes) {
        Some(s) => s,
        None => return Err(WebViewportStorageError::StorageUsageOverflow),
    };
    if sum != quota_bytes {
        return Err(WebViewportStorageError::StorageConservationMismatch {
            used_bytes,
            free_bytes,
            quota_bytes,
        });
    }
    Ok(WebStorageQuotaLedger {
        used_bytes,
        free_bytes,
        quota_bytes,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_web_viewport_dim_clamping_and_pixel_bounds() {
        let w: u32 = kani::any();
        let h: u32 = kani::any();

        let clamped = WebViewportDims::clamped(w, h);
        assert!(clamped.width >= MIN_WEB_VIEWPORT_DIM && clamped.width <= MAX_WEB_VIEWPORT_DIM);
        assert!(clamped.height >= MIN_WEB_VIEWPORT_DIM && clamped.height <= MAX_WEB_VIEWPORT_DIM);
        assert!(WebViewportDims::clamped(clamped.width, clamped.height) == clamped);
        assert!(clamped.pixel_count_u64() == (clamped.width as u64) * (clamped.height as u64));
        assert!(
            clamped.pixel_count_u64()
                <= (MAX_WEB_VIEWPORT_DIM as u64) * (MAX_WEB_VIEWPORT_DIM as u64)
        );

        let valid = WebViewportDims::validate(w, h);
        assert!(
            valid.is_ok()
                == (w >= MIN_WEB_VIEWPORT_DIM
                    && w <= MAX_WEB_VIEWPORT_DIM
                    && h >= MIN_WEB_VIEWPORT_DIM
                    && h <= MAX_WEB_VIEWPORT_DIM)
        );
    }

    #[kani::proof]
    fn kani_storage_quota_clamping_and_used_free_conservation() {
        let used: u64 = kani::any();
        let free: u64 = kani::any();
        let quota: u64 = kani::any();
        let delta: u64 = kani::any();

        let clamped_q = clamp_storage_quota_bytes(quota);
        assert!(clamped_q <= MAX_STORAGE_QUOTA_BYTES);
        assert!(clamp_storage_quota_bytes(clamped_q) == clamped_q);

        let sum_opt = used.checked_add(free);
        match validate_storage_ledger(used, free, quota) {
            Ok(ledger) => {
                assert!(ledger.is_conserved());
                assert!(ledger.quota_bytes <= MAX_STORAGE_QUOTA_BYTES);
                assert!(sum_opt == Some(quota));

                match ledger.write_bytes(delta) {
                    Ok(after) => {
                        assert!(after.is_conserved());
                        assert!(after.used_bytes == used + delta);
                        assert!(after.free_bytes == free - delta);
                        assert!(after.quota_bytes == quota);
                    }
                    Err(WebViewportStorageError::StorageInsufficientSpace { .. }) => {
                        assert!(delta > free);
                    }
                    Err(_) => unreachable!(),
                }

                match ledger.free_bytes_checked(delta) {
                    Ok(after) => {
                        assert!(after.is_conserved());
                        assert!(after.used_bytes == used - delta);
                        assert!(after.free_bytes == free + delta);
                        assert!(after.quota_bytes == quota);
                    }
                    Err(WebViewportStorageError::StorageReleaseUnderflow { .. }) => {
                        assert!(delta > used);
                    }
                    Err(_) => unreachable!(),
                }
            }
            Err(WebViewportStorageError::StorageQuotaExceeded { .. }) => {
                assert!(quota > MAX_STORAGE_QUOTA_BYTES);
            }
            Err(WebViewportStorageError::StorageUsageOverflow) => {
                assert!(quota <= MAX_STORAGE_QUOTA_BYTES && sum_opt.is_none());
            }
            Err(WebViewportStorageError::StorageConservationMismatch { .. }) => {
                assert!(
                    quota <= MAX_STORAGE_QUOTA_BYTES && sum_opt.is_some() && sum_opt != Some(quota)
                );
            }
            Err(_) => unreachable!(),
        }
    }
}
