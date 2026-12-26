//! Deterministic 64-bit FNV-1a hasher and Triad differential report types.

use serde::{Deserialize, Serialize};

use crate::gameplay_domain::GameplayDomainReport;
use crate::gui_domain::GuiDomainReport;
use crate::render_domain::RenderDomainReport;

/// Stable JSON schema version emitted by [`TriadDiffReport`].
pub const TRIAD_REPORT_SCHEMA_VERSION: u32 = 1;

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Deterministic 64-bit FNV-1a digest builder matching workspace conventions.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fnv1a64 {
    state: u64,
}

impl Fnv1a64 {
    /// Creates a new FNV-1a hasher initialized with the standard 64-bit offset basis.
    pub(crate) const fn new() -> Self {
        Self {
            state: FNV_OFFSET_BASIS,
        }
    }

    pub(crate) fn write_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.state ^= u64::from(byte);
            self.state = self.state.wrapping_mul(FNV_PRIME);
        }
    }

    pub(crate) fn write_str(&mut self, text: &str) {
        self.write_u64(text.len() as u64);
        self.write_bytes(text.as_bytes());
    }

    pub(crate) fn write_u8(&mut self, value: u8) {
        self.write_bytes(&[value]);
    }

    pub(crate) fn write_bool(&mut self, value: bool) {
        self.write_u8(u8::from(value));
    }

    pub(crate) fn write_u32(&mut self, value: u32) {
        self.write_bytes(&value.to_le_bytes());
    }

    pub(crate) fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    pub(crate) fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    pub(crate) const fn finish(self) -> u64 {
        self.state
    }
}

/// Identifier for each of the three differential verification domains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriadDomainKind {
    /// Rendering PSNR/SSIM/OKLab+Sobel, golden heatmap, HDR finiteness, and VRAM arena leak checks.
    Render,
    /// XMage/Forge/MTGO parity, RFC 6901 JSON diff, SplitMix64 fuzz replay, and CR 104.4b loop guard.
    Gameplay,
    /// Headless AccessKit parity, 5-profile WCAG AA/AAA, 1,024-token clarity collapse, and 0 ms skip.
    GuiA11y,
}

impl TriadDomainKind {
    /// Canonical stable snake_case identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Render => "render",
            Self::Gameplay => "gameplay",
            Self::GuiA11y => "gui_a11y",
        }
    }
}

/// Pass/fail verdict for a single differential domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DomainStatus {
    /// Every invariant in this domain passed with zero regressions.
    Passed,
    /// One or more invariants failed or detected a regression delta.
    Failed,
}

impl DomainStatus {
    /// Returns `true` strictly when the status is [`Self::Passed`].
    #[must_use]
    pub const fn is_passed(self) -> bool {
        matches!(self, Self::Passed)
    }

    /// Derives a fail-closed status from pass predicate and regression delta count.
    #[must_use]
    pub const fn from_outcome(checks_ok: bool, regression_delta_count: usize) -> Self {
        if checks_ok && regression_delta_count == 0 {
            Self::Passed
        } else {
            Self::Failed
        }
    }
}

/// Uniform per-domain status roll-up carried in [`TriadDiffReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriadDomainSummary {
    /// Domain identifier.
    pub domain: TriadDomainKind,
    /// Fail-closed verdict for the domain.
    pub status: DomainStatus,
    /// Number of sub-checks passed in this domain.
    pub checks_passed: usize,
    /// Total sub-checks evaluated in this domain.
    pub checks_total: usize,
    /// Count of regression deltas detected (must be `0` to pass).
    pub regression_delta_count: usize,
    /// Deterministic FNV-1a digest covering this domain's report.
    pub domain_digest: u64,
    /// Ordered human-readable failure diagnostics (empty on pass).
    pub failure_reasons: Vec<String>,
}

/// Unified deterministic JSON diff report spanning render, gameplay, and GUI/AccessKit domains.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TriadDiffReport {
    /// Report schema version (`TRIAD_REPORT_SCHEMA_VERSION`).
    pub schema_version: u32,
    /// Strictly fail-closed aggregate gate (`true` iff all 3 domains passed with 0 deltas).
    pub all_domains_passed: bool,
    /// Sum of `regression_delta_count` across all three domains.
    pub total_regression_deltas: usize,
    /// Ordered domain summaries (`render`, `gameplay`, `gui_a11y`).
    pub domains: Vec<TriadDomainSummary>,
    /// Detailed render domain report.
    pub render: RenderDomainReport,
    /// Detailed gameplay/rules domain report.
    pub gameplay: GameplayDomainReport,
    /// Detailed GUI/AccessKit domain report.
    pub gui: GuiDomainReport,
    /// Deterministic 64-bit FNV-1a digest over schema version, summaries, and verdicts.
    pub triad_digest: u64,
}

/// Assembles a fail-closed [`TriadDiffReport`] from the three domain reports.
#[must_use]
pub fn assemble_triad_report(
    render: RenderDomainReport,
    gameplay: GameplayDomainReport,
    gui: GuiDomainReport,
) -> TriadDiffReport {
    let domains = vec![render.summary(), gameplay.summary(), gui.summary()];

    let total_regression_deltas: usize = domains
        .iter()
        .map(|d| d.regression_delta_count)
        .fold(0usize, usize::saturating_add);

    let all_domains_passed = domains.len() == 3
        && domains.iter().all(|d| {
            d.status.is_passed()
                && d.regression_delta_count == 0
                && d.checks_passed == d.checks_total
                && d.failure_reasons.is_empty()
        })
        && total_regression_deltas == 0;

    let mut hasher = Fnv1a64::new();
    hasher.write_u32(TRIAD_REPORT_SCHEMA_VERSION);
    hasher.write_bool(all_domains_passed);
    hasher.write_usize(total_regression_deltas);
    for summary in &domains {
        hasher.write_str(summary.domain.as_str());
        hasher.write_bool(summary.status.is_passed());
        hasher.write_usize(summary.checks_passed);
        hasher.write_usize(summary.checks_total);
        hasher.write_usize(summary.regression_delta_count);
        hasher.write_u64(summary.domain_digest);
        hasher.write_usize(summary.failure_reasons.len());
        for reason in &summary.failure_reasons {
            hasher.write_str(reason);
        }
    }

    TriadDiffReport {
        schema_version: TRIAD_REPORT_SCHEMA_VERSION,
        all_domains_passed,
        total_regression_deltas,
        domains,
        render,
        gameplay,
        gui,
        triad_digest: hasher.finish(),
    }
}
