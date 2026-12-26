//! Strict per-frame streaming upload budgets with checked arithmetic and
//! deterministic priority scheduling across Desktop, Mobile, and WebGPU tiers.

use ef_gpu_arena_verifier::{BYTES_PER_MIB, high_water_ratio_bps};
use ef_render_viewport_plan::PlatformRenderTarget;
use serde::{Deserialize, Serialize};

use crate::StreamingError;
use crate::virtual_texture::PageKey;

/// Strict desktop per-frame host-to-device upload budget (`4 MiB/frame`).
pub const DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME: u64 = 4 * BYTES_PER_MIB;

/// Strict mobile and browser WebGPU per-frame upload budget (`1.5 MiB/frame`).
pub const MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME: u64 = 1536 * 1024;

/// Return the strict per-frame upload budget cap for a platform render target.
#[must_use]
pub const fn max_upload_bytes_for_target(target: PlatformRenderTarget) -> u64 {
    match target {
        PlatformRenderTarget::DesktopHardwareRt => DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME,
        PlatformRenderTarget::MobileHybridRt | PlatformRenderTarget::BrowserWebGpuPbr => {
            MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME
        }
    }
}

/// Checked per-frame upload byte budget ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameUploadBudget {
    limit_bytes: u64,
    uploaded_bytes: u64,
    frame_index: u64,
    peak_uploaded_bytes: u64,
    deferred_requests: u64,
}

impl FrameUploadBudget {
    /// Construct a new upload budget with an explicit non-zero byte cap.
    pub fn new(limit_bytes: u64) -> Result<Self, StreamingError> {
        if limit_bytes == 0 {
            return Err(StreamingError::InvalidTextureConfig {
                reason: "upload budget limit_bytes must be non-zero".to_owned(),
            });
        }
        Ok(Self {
            limit_bytes,
            uploaded_bytes: 0,
            frame_index: 0,
            peak_uploaded_bytes: 0,
            deferred_requests: 0,
        })
    }

    /// Construct the canonical upload budget for a [`PlatformRenderTarget`].
    #[must_use]
    pub const fn for_target(target: PlatformRenderTarget) -> Self {
        Self {
            limit_bytes: max_upload_bytes_for_target(target),
            uploaded_bytes: 0,
            frame_index: 0,
            peak_uploaded_bytes: 0,
            deferred_requests: 0,
        }
    }

    /// Configured hard byte cap per frame.
    #[must_use]
    pub const fn limit_bytes(&self) -> u64 {
        self.limit_bytes
    }

    /// Bytes committed to uploads in the current frame.
    #[must_use]
    pub const fn uploaded_bytes(&self) -> u64 {
        self.uploaded_bytes
    }

    /// Remaining upload byte allowance in the current frame.
    #[must_use]
    pub const fn remaining_bytes(&self) -> u64 {
        self.limit_bytes.saturating_sub(self.uploaded_bytes)
    }

    /// Current frame index tracked by this ledger.
    #[must_use]
    pub const fn frame_index(&self) -> u64 {
        self.frame_index
    }

    /// Peak single-frame upload bytes observed across frames.
    #[must_use]
    pub const fn peak_uploaded_bytes(&self) -> u64 {
        self.peak_uploaded_bytes
    }

    /// Cumulative count of deferred requests that did not fit the active frame budget.
    #[must_use]
    pub const fn deferred_requests(&self) -> u64 {
        self.deferred_requests
    }

    /// Utilization of the current frame budget in basis points (`0..=10_000`).
    #[must_use]
    pub fn utilization_bps(&self) -> u32 {
        high_water_ratio_bps(self.uploaded_bytes, self.limit_bytes)
    }

    /// Reserve `bytes` inside the active frame budget using checked arithmetic.
    /// Fails closed without mutating state if the reservation would overflow or exceed the cap.
    pub fn try_reserve(&mut self, bytes: u64) -> Result<(), StreamingError> {
        let next = self.uploaded_bytes.checked_add(bytes).ok_or_else(|| {
            StreamingError::ArithmeticOverflow {
                context: "frame upload byte sum".to_owned(),
            }
        })?;
        if next > self.limit_bytes {
            self.deferred_requests = self.deferred_requests.saturating_add(1);
            return Err(StreamingError::UploadBudgetExceeded {
                requested_bytes: bytes,
                remaining_bytes: self.remaining_bytes(),
                limit_bytes: self.limit_bytes,
            });
        }
        self.uploaded_bytes = next;
        self.peak_uploaded_bytes = self.peak_uploaded_bytes.max(next);
        Ok(())
    }

    /// Advance to the next frame and reset the per-frame byte counter to zero.
    pub fn advance_frame(&mut self) {
        self.frame_index = self.frame_index.saturating_add(1);
        self.uploaded_bytes = 0;
    }

    /// Verify conservation invariant: `uploaded_bytes <= limit_bytes` and exact complement sum.
    pub fn check_conservation(&self) -> Result<(), StreamingError> {
        let sum = self
            .uploaded_bytes
            .checked_add(self.remaining_bytes())
            .ok_or_else(|| StreamingError::ArithmeticOverflow {
                context: "budget conservation sum".to_owned(),
            })?;
        if self.uploaded_bytes > self.limit_bytes || sum != self.limit_bytes {
            return Err(StreamingError::InvariantViolation {
                detail: format!(
                    "upload budget conservation violated: uploaded={} remaining={} limit={}",
                    self.uploaded_bytes,
                    self.remaining_bytes(),
                    self.limit_bytes
                ),
            });
        }
        Ok(())
    }
}

/// Upload scheduling request queued inside [`UploadPriorityQueue`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadRequest {
    /// Virtual page awaiting upload.
    pub page: PageKey,
    /// Exact padded tile upload size in bytes.
    pub byte_len: u64,
    /// Projected screen-space coverage in pixels (higher is higher priority).
    pub screen_coverage_px: u32,
    /// Explicit mip urgency score (higher is more urgent).
    pub mip_urgency: u16,
    /// Frame index when this request first entered the queue (older breaks ties first).
    pub requested_frame: u64,
    /// Monotonic insertion sequence number for deterministic FIFO tie-breaking.
    pub sequence: u64,
}

/// Result emitted when draining [`UploadPriorityQueue`] against a [`FrameUploadBudget`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetDrainResult {
    /// Requests admitted inside this frame's upload budget in deterministic priority order.
    pub scheduled: Vec<UploadRequest>,
    /// Total bytes reserved by `scheduled`.
    pub scheduled_bytes: u64,
    /// Number of valid requests left queued for subsequent frames.
    pub deferred_count: usize,
    /// Requests permanently rejected because a single page exceeded `budget.limit_bytes()`.
    pub oversized_rejected: Vec<UploadRequest>,
}

/// Deterministic priority queue for pending GPU page uploads.
///
/// Sort order (highest priority first):
/// 1. `mip_urgency` descending
/// 2. `screen_coverage_px` descending
/// 3. `requested_frame` ascending (oldest request wins ties)
/// 4. `sequence` ascending (deterministic FIFO)
/// 5. `page` ascending (canonical key tie-break)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadPriorityQueue {
    items: Vec<UploadRequest>,
    next_sequence: u64,
}

impl UploadPriorityQueue {
    /// Create an empty priority queue.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Push a new upload request and assign a monotonic sequence number.
    pub fn push(
        &mut self,
        page: PageKey,
        byte_len: u64,
        screen_coverage_px: u32,
        mip_urgency: u16,
        requested_frame: u64,
    ) -> Result<u64, StreamingError> {
        let seq = self.next_sequence;
        self.next_sequence = self.next_sequence.checked_add(1).ok_or_else(|| {
            StreamingError::ArithmeticOverflow {
                context: "upload queue sequence".to_owned(),
            }
        })?;
        self.items.push(UploadRequest {
            page,
            byte_len,
            screen_coverage_px,
            mip_urgency,
            requested_frame,
            sequence: seq,
        });
        Ok(seq)
    }

    /// Number of requests currently waiting in the queue.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Return whether no requests remain queued.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Drain as many highest-priority requests as strictly fit inside `budget`.
    ///
    /// Oversized requests (`byte_len > budget.limit_bytes()`) are isolated into
    /// `oversized_rejected` so they can never head-of-line block smaller pages.
    /// Smaller requests that fit after a larger deferred request are allowed to
    /// backfill deterministically without ever exceeding `budget.limit_bytes()`.
    pub fn drain_within_budget(&mut self, budget: &mut FrameUploadBudget) -> BudgetDrainResult {
        self.items.sort_by(|a, b| {
            b.mip_urgency
                .cmp(&a.mip_urgency)
                .then_with(|| b.screen_coverage_px.cmp(&a.screen_coverage_px))
                .then_with(|| a.requested_frame.cmp(&b.requested_frame))
                .then_with(|| a.sequence.cmp(&b.sequence))
                .then_with(|| a.page.cmp(&b.page))
        });

        let mut scheduled = Vec::new();
        let mut scheduled_bytes = 0_u64;
        let mut oversized_rejected = Vec::new();
        let mut deferred = Vec::new();

        for req in self.items.drain(..) {
            if req.byte_len > budget.limit_bytes() {
                oversized_rejected.push(req);
                continue;
            }
            if budget.try_reserve(req.byte_len).is_ok() {
                scheduled_bytes = scheduled_bytes.saturating_add(req.byte_len);
                scheduled.push(req);
            } else {
                deferred.push(req);
            }
        }

        let deferred_count = deferred.len();
        self.items = deferred;

        BudgetDrainResult {
            scheduled,
            scheduled_bytes,
            deferred_count,
            oversized_rejected,
        }
    }
}
