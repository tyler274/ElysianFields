//! Pure-integer concurrent worktree lease cap clamping, exact lease accounting
//! conservation, and fail-closed relative path sanitation for `ef-swarm-worktree`.
//!
//! Crate-root `#![forbid(unsafe_code)]` applies. Zero floats, zero unordered maps,
//! zero clocks, zero randomness, zero local hash helpers, and `wasm32`-clean.
//! Reuses `crate::manifest::{DEFAULT_FORBIDDEN_PREFIXES, is_forbidden_path}`.

use thiserror::Error;

use crate::manifest::{DEFAULT_FORBIDDEN_PREFIXES, is_forbidden_path};

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const SWARM_WORKTREE_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Minimum allowed concurrent worktree lease ceiling.
pub const MIN_CONCURRENT_LEASES: u32 = 1;
/// Default concurrent worktree lease ceiling.
pub const DEFAULT_MAX_CONCURRENT_LEASES: u32 = 16;
/// Hard upper bound on concurrent worktree lease ceiling.
pub const MAX_CONCURRENT_LEASES: u32 = 64;

/// Hard upper bound on sanitized relative repository path byte length.
pub const MAX_RELATIVE_PATH_BYTES: usize = 512;

/// Fail-closed validation errors for worktree lease accounting and relative paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum WorktreeBoundsError {
    #[error("active worktree leases {active} exceed cap {max_leases}")]
    LeaseCapExceeded { active: u64, max_leases: u32 },
    #[error("cannot release worktree lease when active count is zero")]
    NoActiveLeaseToRelease,
    #[error(
        "worktree lease conservation mismatch: active={active} + released={released} != total={total}"
    )]
    LeaseConservationMismatch {
        active: u64,
        released: u64,
        total: u64,
    },
    #[error("worktree lease counter overflowed u64")]
    LeaseCounterOverflow,
    #[error("relative repository path must not be empty")]
    EmptyPath,
    #[error("relative repository path length {len} exceeds max {max_len}")]
    PathTooLong { len: usize, max_len: usize },
    #[error("absolute repository path is forbidden")]
    AbsolutePathForbidden,
    #[error("backslash path separator is forbidden")]
    BackslashForbidden,
    #[error("NUL byte in path is forbidden")]
    NulByteForbidden,
    #[error("parent traversal segment '..' is forbidden")]
    ParentTraversalForbidden,
    #[error("path matches a forbidden repository prefix")]
    ForbiddenPrefixMatched,
}

/// Conserved worktree lease accounting ledger (`active + released == total`, `active <= max_leases`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorktreeLeaseLedger {
    pub active: u64,
    pub released: u64,
    pub total: u64,
    pub max_leases: u32,
}

impl Default for WorktreeLeaseLedger {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_CONCURRENT_LEASES)
    }
}

impl WorktreeLeaseLedger {
    /// Creates an empty ledger with clamped `max_leases`.
    #[must_use]
    pub const fn new(requested_max_leases: u32) -> Self {
        Self {
            active: 0,
            released: 0,
            total: 0,
            max_leases: clamp_max_leases(requested_max_leases),
        }
    }

    /// Returns `true` when `active + released == total` without overflow and `active <= max_leases`.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        let cap = clamp_max_leases(self.max_leases) as u64;
        if self.active > cap {
            return false;
        }
        match self.active.checked_add(self.released) {
            Some(sum) => sum == self.total,
            None => false,
        }
    }

    /// Acquires one worktree lease, failing closed if already at `max_leases` or on overflow.
    pub const fn acquire(self) -> Result<Self, WorktreeBoundsError> {
        let valid = match validate_lease_accounting(
            self.active,
            self.released,
            self.total,
            self.max_leases,
        ) {
            Ok(l) => l,
            Err(err) => return Err(err),
        };
        let next_active = match valid.active.checked_add(1) {
            Some(v) => v,
            None => return Err(WorktreeBoundsError::LeaseCounterOverflow),
        };
        if next_active > valid.max_leases as u64 {
            return Err(WorktreeBoundsError::LeaseCapExceeded {
                active: next_active,
                max_leases: valid.max_leases,
            });
        }
        let next_total = match valid.total.checked_add(1) {
            Some(v) => v,
            None => return Err(WorktreeBoundsError::LeaseCounterOverflow),
        };
        Ok(Self {
            active: next_active,
            released: valid.released,
            total: next_total,
            max_leases: valid.max_leases,
        })
    }

    /// Releases one active worktree lease, failing closed if `active == 0` or on overflow.
    pub const fn release(self) -> Result<Self, WorktreeBoundsError> {
        let valid = match validate_lease_accounting(
            self.active,
            self.released,
            self.total,
            self.max_leases,
        ) {
            Ok(l) => l,
            Err(err) => return Err(err),
        };
        if valid.active == 0 {
            return Err(WorktreeBoundsError::NoActiveLeaseToRelease);
        }
        let next_released = match valid.released.checked_add(1) {
            Some(v) => v,
            None => return Err(WorktreeBoundsError::LeaseCounterOverflow),
        };
        Ok(Self {
            active: valid.active - 1,
            released: next_released,
            total: valid.total,
            max_leases: valid.max_leases,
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

/// Clamps a requested concurrent worktree lease ceiling into `[MIN_CONCURRENT_LEASES, MAX_CONCURRENT_LEASES]`.
#[must_use]
pub const fn clamp_max_leases(requested: u32) -> u32 {
    clamp_u32(requested, MIN_CONCURRENT_LEASES, MAX_CONCURRENT_LEASES)
}

/// Validates exact conservation `active + released == total` and enforces `active <= clamped_max_leases`.
pub const fn validate_lease_accounting(
    active: u64,
    released: u64,
    total: u64,
    requested_max_leases: u32,
) -> Result<WorktreeLeaseLedger, WorktreeBoundsError> {
    let max_leases = clamp_max_leases(requested_max_leases);
    if active > max_leases as u64 {
        return Err(WorktreeBoundsError::LeaseCapExceeded { active, max_leases });
    }
    let sum = match active.checked_add(released) {
        Some(s) => s,
        None => return Err(WorktreeBoundsError::LeaseCounterOverflow),
    };
    if sum != total {
        return Err(WorktreeBoundsError::LeaseConservationMismatch {
            active,
            released,
            total,
        });
    }
    Ok(WorktreeLeaseLedger {
        active,
        released,
        total,
        max_leases,
    })
}

/// Pure `const fn` relative path validator rejecting empty, oversized, absolute,
/// Windows drive-prefixed, NUL, backslash, and `..` traversal paths fail-closed.
pub const fn validate_relative_path_bytes(bytes: &[u8]) -> Result<(), WorktreeBoundsError> {
    if bytes.is_empty() {
        return Err(WorktreeBoundsError::EmptyPath);
    }
    if bytes.len() > MAX_RELATIVE_PATH_BYTES {
        return Err(WorktreeBoundsError::PathTooLong {
            len: bytes.len(),
            max_len: MAX_RELATIVE_PATH_BYTES,
        });
    }
    if bytes[0] == b'/' {
        return Err(WorktreeBoundsError::AbsolutePathForbidden);
    }
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return Err(WorktreeBoundsError::AbsolutePathForbidden);
    }

    let mut i = 0;
    let mut seg_start = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == 0 {
            return Err(WorktreeBoundsError::NulByteForbidden);
        }
        if b == b'\\' {
            return Err(WorktreeBoundsError::BackslashForbidden);
        }
        if b == b'/' {
            if i - seg_start == 2 && bytes[seg_start] == b'.' && bytes[seg_start + 1] == b'.' {
                return Err(WorktreeBoundsError::ParentTraversalForbidden);
            }
            seg_start = i + 1;
        }
        i += 1;
    }
    if bytes.len() - seg_start == 2 && bytes[seg_start] == b'.' && bytes[seg_start + 1] == b'.' {
        return Err(WorktreeBoundsError::ParentTraversalForbidden);
    }

    Ok(())
}

/// Validates a relative UTF-8 repository path fail-closed.
pub const fn validate_relative_repo_path(path: &str) -> Result<&str, WorktreeBoundsError> {
    match validate_relative_path_bytes(path.as_bytes()) {
        Ok(()) => Ok(path),
        Err(err) => Err(err),
    }
}

/// Validates a relative repository path and rejects matches against `DEFAULT_FORBIDDEN_PREFIXES`.
pub fn validate_allowed_repo_path(path: &str) -> Result<&str, WorktreeBoundsError> {
    let clean = validate_relative_repo_path(path)?;
    let forbidden: Vec<String> = DEFAULT_FORBIDDEN_PREFIXES
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    if is_forbidden_path(clean, &forbidden) {
        return Err(WorktreeBoundsError::ForbiddenPrefixMatched);
    }
    Ok(clean)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_worktree_lease_cap_and_exact_conservation() {
        let active: u64 = kani::any();
        let released: u64 = kani::any();
        let total: u64 = kani::any();
        let raw_cap: u32 = kani::any();

        let eff_cap = clamp_max_leases(raw_cap);
        assert!(eff_cap >= MIN_CONCURRENT_LEASES && eff_cap <= MAX_CONCURRENT_LEASES);
        assert!(clamp_max_leases(eff_cap) == eff_cap);

        let sum_opt = active.checked_add(released);
        match validate_lease_accounting(active, released, total, raw_cap) {
            Ok(ledger) => {
                assert!(ledger.is_conserved());
                assert!(ledger.active <= eff_cap as u64);
                assert!(sum_opt == Some(total));
                if let Ok(acq) = ledger.acquire() {
                    assert!(acq.is_conserved());
                    assert!(acq.active == ledger.active + 1);
                    assert!(acq.active <= eff_cap as u64);
                    assert!(acq.released == ledger.released);
                    assert!(acq.total == ledger.total + 1);
                }
                if let Ok(rel) = ledger.release() {
                    assert!(rel.is_conserved());
                    assert!(rel.active == ledger.active - 1);
                    assert!(rel.released == ledger.released + 1);
                    assert!(rel.total == ledger.total);
                }
            }
            Err(WorktreeBoundsError::LeaseCapExceeded {
                active: err_active,
                max_leases,
            }) => {
                assert!(err_active == active && max_leases == eff_cap);
                assert!(active > eff_cap as u64);
            }
            Err(WorktreeBoundsError::LeaseCounterOverflow) => {
                assert!(sum_opt.is_none());
            }
            Err(WorktreeBoundsError::LeaseConservationMismatch { .. }) => {
                assert!(sum_opt.is_some() && sum_opt != Some(total));
            }
            Err(_) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_relative_path_sanitation_fail_closed() {
        let buf: [u8; 4] = kani::any();
        let raw_len: usize = kani::any();
        let len = raw_len % 5;
        let slice = &buf[..len];

        if validate_relative_path_bytes(slice).is_ok() {
            assert!(len >= 1 && len <= MAX_RELATIVE_PATH_BYTES);
            assert!(slice[0] != b'/');
            if len >= 2 && slice[1] == b':' {
                assert!(!slice[0].is_ascii_alphabetic());
            }
            let mut idx = 0;
            while idx < len {
                assert!(slice[idx] != 0);
                assert!(slice[idx] != b'\\');
                idx += 1;
            }
            assert!(slice != b"..");
            if len >= 3 {
                assert!(&slice[..3] != b"../");
                assert!(&slice[len - 3..] != b"/..");
            }
        }
    }
}
