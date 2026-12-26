//! Cross-platform asynchronous page I/O backend abstraction and deterministic
//! models covering Linux NVMe io_uring, Windows DirectStorage + GPU decompression,
//! Apple Metal Fast Resource Loading, Browser HTTP Range Fetch + OPFS cache,
//! and an in-memory checksum-verified `OfflinePackArchive`.

use std::collections::{BTreeMap, VecDeque};

use ef_render_viewport_plan::PlatformRenderTarget;
use serde::{Deserialize, Serialize};

use crate::StreamingError;
use crate::virtual_texture::PageKey;

/// Supported cross-platform asynchronous page streaming I/O backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum IoBackendKind {
    /// Linux NVMe asynchronous submission/completion queue (`io_uring`).
    NvmeIoUring,
    /// Windows DirectStorage with hardware/compute GPU decompression.
    DirectStorageGpuDecomp,
    /// Apple Metal Fast Resource Loading direct storage-to-texture queue.
    MetalFastResourceLoad,
    /// Browser HTTP byte-range fetch backed by Origin Private File System (OPFS) cache.
    WebFetchRangeOpfs,
    /// Deterministic air-gapped local pack archive used by CI and offline dev builds.
    OfflinePackArchive,
}

impl IoBackendKind {
    /// Ordered list of all 5 supported I/O backends.
    pub const ALL: [Self; 5] = [
        Self::NvmeIoUring,
        Self::DirectStorageGpuDecomp,
        Self::MetalFastResourceLoad,
        Self::WebFetchRangeOpfs,
        Self::OfflinePackArchive,
    ];

    /// Stable lowercase identifier for deterministic digests and reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::NvmeIoUring => "nvme_io_uring",
            Self::DirectStorageGpuDecomp => "direct_storage_gpu_decomp",
            Self::MetalFastResourceLoad => "metal_fast_resource_load",
            Self::WebFetchRangeOpfs => "web_fetch_range_opfs",
            Self::OfflinePackArchive => "offline_pack_archive",
        }
    }

    /// Target OS or runtime family label.
    #[must_use]
    pub const fn platform_family(self) -> &'static str {
        match self {
            Self::NvmeIoUring => "linux",
            Self::DirectStorageGpuDecomp => "windows",
            Self::MetalFastResourceLoad => "apple",
            Self::WebFetchRangeOpfs => "browser_wasm",
            Self::OfflinePackArchive => "cross_platform_ci",
        }
    }

    /// Canonical backend descriptor describing capabilities and queue envelopes.
    #[must_use]
    pub fn descriptor(self) -> IoBackendDescriptor {
        let (
            max_queue_depth,
            alignment_bytes,
            supports_gpu_decompression,
            supports_http_range_fetch,
            offline_capable,
            estimated_bandwidth_mb_s,
        ) = match self {
            Self::NvmeIoUring => (256, 4096, false, false, true, 5500),
            Self::DirectStorageGpuDecomp => (512, 4096, true, false, true, 7000),
            Self::MetalFastResourceLoad => (256, 4096, true, false, true, 5000),
            Self::WebFetchRangeOpfs => (32, 256, false, true, false, 120),
            Self::OfflinePackArchive => (128, 16, false, false, true, 3200),
        };
        IoBackendDescriptor {
            kind: self,
            platform_family: self.platform_family().to_owned(),
            max_queue_depth,
            alignment_bytes,
            supports_gpu_decompression,
            supports_http_range_fetch,
            offline_capable,
            estimated_bandwidth_mb_s,
        }
    }
}

/// Static capability descriptor for a streaming I/O backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IoBackendDescriptor {
    /// Backend variant identifier.
    pub kind: IoBackendKind,
    /// Target OS or runtime family label.
    pub platform_family: String,
    /// Maximum concurrent in-flight page read requests.
    pub max_queue_depth: usize,
    /// Required byte offset alignment for zero-copy reads.
    pub alignment_bytes: u64,
    /// Whether the backend supports hardware or shader-accelerated decompression.
    pub supports_gpu_decompression: bool,
    /// Whether the backend fetches missing pages via HTTP byte ranges.
    pub supports_http_range_fetch: bool,
    /// Whether the backend operates completely air-gapped with zero network I/O.
    pub offline_capable: bool,
    /// Nominal throughput class in MiB/s for planner budgeting.
    pub estimated_bandwidth_mb_s: u32,
}

/// Return descriptors for all 5 supported streaming I/O backends.
#[must_use]
pub fn all_backend_descriptors() -> Vec<IoBackendDescriptor> {
    IoBackendKind::ALL
        .into_iter()
        .map(IoBackendKind::descriptor)
        .collect()
}

/// Select the canonical primary I/O backend for a platform render target.
#[must_use]
pub const fn default_backend_for_target(target: PlatformRenderTarget) -> IoBackendKind {
    match target {
        PlatformRenderTarget::DesktopHardwareRt => IoBackendKind::DirectStorageGpuDecomp,
        PlatformRenderTarget::MobileHybridRt => IoBackendKind::MetalFastResourceLoad,
        PlatformRenderTarget::BrowserWebGpuPbr => IoBackendKind::WebFetchRangeOpfs,
    }
}

/// Deterministic FNV-1a 64-bit checksum used for archive and completion verification.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3_u64);
    }
    hash
}

/// Asynchronous page read request submitted to an [`AsyncPageIoBackend`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageIoRequest {
    /// Caller-assigned or backend-assigned correlation identifier.
    pub request_id: u64,
    /// Virtual page being fetched.
    pub page: PageKey,
    /// Byte offset inside the page payload or archive entry.
    pub byte_offset: u64,
    /// Exact number of bytes to read.
    pub byte_len: u32,
    /// Optional expected FNV-1a 64-bit checksum (`None` skips checksum check).
    pub expected_checksum: Option<u64>,
    /// Priority hint (higher values represent more urgent requests).
    pub priority: u32,
}

/// Completed page read emitted by an [`AsyncPageIoBackend`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageIoCompletion {
    /// Correlation identifier returned by [`AsyncPageIoBackend::submit`].
    pub request_id: u64,
    /// Virtual page corresponding to this payload.
    pub page: PageKey,
    /// Verified payload bytes.
    pub data: Vec<u8>,
    /// Computed FNV-1a 64-bit checksum over `data`.
    pub checksum: u64,
    /// Backend that fulfilled the request.
    pub backend: IoBackendKind,
}

/// Cross-platform abstraction over asynchronous page streaming I/O backends.
pub trait AsyncPageIoBackend {
    /// Return the static descriptor describing this backend's capabilities.
    fn descriptor(&self) -> IoBackendDescriptor;

    /// Enqueue a page read request and return its assigned correlation ID.
    fn submit(&mut self, request: PageIoRequest) -> Result<u64, StreamingError>;

    /// Poll up to `max_completions` ready page reads in deterministic order.
    fn poll_completed(
        &mut self,
        max_completions: usize,
    ) -> Result<Vec<PageIoCompletion>, StreamingError>;

    /// Number of currently pending in-flight requests.
    fn pending_count(&self) -> usize;

    /// Cancel a pending request by ID, returning `true` if it was removed.
    fn cancel(&mut self, request_id: u64) -> bool;
}

/// Entry stored inside [`OfflinePackArchive`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct PackEntry {
    data: Vec<u8>,
    checksum: u64,
}

/// Deterministic air-gapped in-memory pack archive implementing [`AsyncPageIoBackend`]
/// with strict byte-range bounds and FNV-1a 64-bit checksum verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflinePackArchive {
    max_queue_depth: usize,
    next_request_id: u64,
    entries: BTreeMap<PageKey, PackEntry>,
    pending: VecDeque<PageIoRequest>,
    completed_count: u64,
    bytes_served: u64,
}

impl OfflinePackArchive {
    /// Create an empty offline pack archive using the canonical queue depth.
    #[must_use]
    pub fn new() -> Self {
        Self::with_queue_depth(
            IoBackendKind::OfflinePackArchive
                .descriptor()
                .max_queue_depth,
        )
    }

    /// Create an offline pack archive with a custom bounded queue depth.
    #[must_use]
    pub fn with_queue_depth(max_queue_depth: usize) -> Self {
        Self {
            max_queue_depth,
            next_request_id: 1,
            entries: BTreeMap::new(),
            pending: VecDeque::new(),
            completed_count: 0,
            bytes_served: 0,
        }
    }

    /// Insert or replace a page payload inside the archive and return its checksum.
    pub fn insert_page(&mut self, page: PageKey, data: Vec<u8>) -> u64 {
        let checksum = fnv1a_64(&data);
        let _ = self.entries.insert(page, PackEntry { data, checksum });
        checksum
    }

    /// Corrupt a stored page byte without updating its stored checksum (for verification tests).
    pub fn corrupt_page_byte_for_test(&mut self, page: PageKey, byte_index: usize) -> bool {
        if let Some(entry) = self.entries.get_mut(&page)
            && let Some(b) = entry.data.get_mut(byte_index)
        {
            *b ^= 0xff;
            return true;
        }
        false
    }

    /// Return the stored checksum for `page`, if present.
    #[must_use]
    pub fn stored_checksum(&self, page: PageKey) -> Option<u64> {
        self.entries.get(&page).map(|e| e.checksum)
    }

    /// Number of packed pages currently stored in the archive.
    #[must_use]
    pub fn page_count(&self) -> usize {
        self.entries.len()
    }

    /// Total completions processed since creation.
    #[must_use]
    pub const fn completed_count(&self) -> u64 {
        self.completed_count
    }

    /// Total bytes served across completed reads.
    #[must_use]
    pub const fn bytes_served(&self) -> u64 {
        self.bytes_served
    }
}

impl Default for OfflinePackArchive {
    fn default() -> Self {
        Self::new()
    }
}

impl AsyncPageIoBackend for OfflinePackArchive {
    fn descriptor(&self) -> IoBackendDescriptor {
        let mut desc = IoBackendKind::OfflinePackArchive.descriptor();
        desc.max_queue_depth = self.max_queue_depth;
        desc
    }

    fn submit(&mut self, mut request: PageIoRequest) -> Result<u64, StreamingError> {
        if self.pending.len() >= self.max_queue_depth {
            return Err(StreamingError::IoQueueFull {
                backend: IoBackendKind::OfflinePackArchive,
                capacity: self.max_queue_depth,
            });
        }
        let id = self.next_request_id;
        self.next_request_id = self.next_request_id.checked_add(1).ok_or_else(|| {
            StreamingError::ArithmeticOverflow {
                context: "offline archive request_id".to_owned(),
            }
        })?;
        request.request_id = id;
        self.pending.push_back(request);
        Ok(id)
    }

    fn poll_completed(
        &mut self,
        max_completions: usize,
    ) -> Result<Vec<PageIoCompletion>, StreamingError> {
        let mut out = Vec::with_capacity(max_completions.min(self.pending.len()));
        for _ in 0..max_completions {
            let Some(req) = self.pending.pop_front() else {
                break;
            };
            let entry = self
                .entries
                .get(&req.page)
                .ok_or(StreamingError::IoPageNotFound {
                    backend: IoBackendKind::OfflinePackArchive,
                    page: req.page,
                })?;

            // Always verify stored full-page integrity first.
            let full_checksum = fnv1a_64(&entry.data);
            if full_checksum != entry.checksum {
                return Err(StreamingError::ChecksumMismatch {
                    backend: IoBackendKind::OfflinePackArchive,
                    page: req.page,
                    expected: entry.checksum,
                    actual: full_checksum,
                });
            }

            let available = entry.data.len() as u64;
            let end = req
                .byte_offset
                .checked_add(u64::from(req.byte_len))
                .ok_or_else(|| StreamingError::ArithmeticOverflow {
                    context: "archive read range end".to_owned(),
                })?;
            if end > available {
                return Err(StreamingError::IoRangeOutOfBounds {
                    backend: IoBackendKind::OfflinePackArchive,
                    page: req.page,
                    offset: req.byte_offset,
                    len: req.byte_len,
                    available,
                });
            }

            let start_idx = usize::try_from(req.byte_offset).map_err(|_err| {
                StreamingError::ArithmeticOverflow {
                    context: "archive offset exceeds usize".to_owned(),
                }
            })?;
            let end_idx =
                usize::try_from(end).map_err(|_err| StreamingError::ArithmeticOverflow {
                    context: "archive end exceeds usize".to_owned(),
                })?;
            let slice = entry.data[start_idx..end_idx].to_vec();
            let slice_checksum = fnv1a_64(&slice);

            if let Some(expected) = req.expected_checksum
                && slice_checksum != expected
            {
                return Err(StreamingError::ChecksumMismatch {
                    backend: IoBackendKind::OfflinePackArchive,
                    page: req.page,
                    expected,
                    actual: slice_checksum,
                });
            }

            self.completed_count = self.completed_count.saturating_add(1);
            self.bytes_served = self.bytes_served.saturating_add(slice.len() as u64);
            out.push(PageIoCompletion {
                request_id: req.request_id,
                page: req.page,
                data: slice,
                checksum: slice_checksum,
                backend: IoBackendKind::OfflinePackArchive,
            });
        }
        Ok(out)
    }

    fn pending_count(&self) -> usize {
        self.pending.len()
    }

    fn cancel(&mut self, request_id: u64) -> bool {
        if let Some(pos) = self.pending.iter().position(|r| r.request_id == request_id) {
            let _ = self.pending.remove(pos);
            true
        } else {
            false
        }
    }
}

/// Deterministic model queue shared by platform-specific backend facades
/// (`NvmeIoUring`, `DirectStorageGpuDecomp`, `MetalFastResourceLoad`, `WebFetchRangeOpfs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeterministicPlatformIoModel {
    kind: IoBackendKind,
    next_request_id: u64,
    pending: VecDeque<PageIoRequest>,
    opfs_cache_hits: u64,
}

impl DeterministicPlatformIoModel {
    /// Construct a deterministic model for one of the platform I/O backend kinds.
    #[must_use]
    pub const fn new(kind: IoBackendKind) -> Self {
        Self {
            kind,
            next_request_id: 1,
            pending: VecDeque::new(),
            opfs_cache_hits: 0,
        }
    }

    /// Deterministic payload synthesizer for offline backend simulation.
    fn synthesize_payload(kind: IoBackendKind, req: PageIoRequest) -> Vec<u8> {
        let len = req.byte_len as usize;
        let mut seed = fnv1a_64(kind.label().as_bytes())
            ^ u64::from(req.page.texture_id).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ (u64::from(req.page.mip) << 32)
            ^ (u64::from(req.page.tile_x) << 16)
            ^ u64::from(req.page.tile_y)
            ^ req.byte_offset;
        let mut buf = Vec::with_capacity(len);
        for _ in 0..len {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            buf.push((seed >> 56) as u8);
        }
        buf
    }

    /// Number of simulated OPFS cache hits (only incremented for `WebFetchRangeOpfs`).
    #[must_use]
    pub const fn opfs_cache_hits(&self) -> u64 {
        self.opfs_cache_hits
    }
}

impl AsyncPageIoBackend for DeterministicPlatformIoModel {
    fn descriptor(&self) -> IoBackendDescriptor {
        self.kind.descriptor()
    }

    fn submit(&mut self, mut request: PageIoRequest) -> Result<u64, StreamingError> {
        let desc = self.kind.descriptor();
        if self.pending.len() >= desc.max_queue_depth {
            return Err(StreamingError::IoQueueFull {
                backend: self.kind,
                capacity: desc.max_queue_depth,
            });
        }
        if !request.byte_offset.is_multiple_of(desc.alignment_bytes) {
            return Err(StreamingError::IoRangeOutOfBounds {
                backend: self.kind,
                page: request.page,
                offset: request.byte_offset,
                len: request.byte_len,
                available: 0,
            });
        }
        let id = self.next_request_id;
        self.next_request_id = self.next_request_id.checked_add(1).ok_or_else(|| {
            StreamingError::ArithmeticOverflow {
                context: "platform model request_id".to_owned(),
            }
        })?;
        request.request_id = id;
        self.pending.push_back(request);
        Ok(id)
    }

    fn poll_completed(
        &mut self,
        max_completions: usize,
    ) -> Result<Vec<PageIoCompletion>, StreamingError> {
        let mut out = Vec::with_capacity(max_completions.min(self.pending.len()));
        for _ in 0..max_completions {
            let Some(req) = self.pending.pop_front() else {
                break;
            };
            let data = Self::synthesize_payload(self.kind, req);
            let checksum = fnv1a_64(&data);
            if let Some(expected) = req.expected_checksum
                && checksum != expected
            {
                return Err(StreamingError::ChecksumMismatch {
                    backend: self.kind,
                    page: req.page,
                    expected,
                    actual: checksum,
                });
            }
            if self.kind == IoBackendKind::WebFetchRangeOpfs && req.page.mip >= 2 {
                self.opfs_cache_hits = self.opfs_cache_hits.saturating_add(1);
            }
            out.push(PageIoCompletion {
                request_id: req.request_id,
                page: req.page,
                data,
                checksum,
                backend: self.kind,
            });
        }
        Ok(out)
    }

    fn pending_count(&self) -> usize {
        self.pending.len()
    }

    fn cancel(&mut self, request_id: u64) -> bool {
        if let Some(pos) = self.pending.iter().position(|r| r.request_id == request_id) {
            let _ = self.pending.remove(pos);
            true
        } else {
            false
        }
    }
}
