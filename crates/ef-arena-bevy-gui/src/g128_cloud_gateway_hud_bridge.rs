//! Headless Bevy `0.20.1` HUD bridge for Cloud Run gateway `/healthz` + `/readyz`
//! telemetry, the 5-platform downloads catalog, zero-restart AI backend switching,
//! Book 1-4B spoiler firewall enforcement, and Commercial narrator UUID fallback.
//!
//! Pure ASCII, `#![forbid(unsafe_code)]`, `wasm32`-clean, zero `Cargo.toml` edits,
//! zero local FNV-1a helpers (reuses `ef_arena_deckbuilder_ui::fnv1a_64`).

use bevy::app::{App, Plugin, Update};
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Res, ResMut};
use serde::{Deserialize, Serialize};

use crate::g115_unified_mount::G115UnifiedGuiState;
use ef_arena_deckbuilder_ui::fnv1a_64;

/// Canonical Commercial-safe narrator fallback UUID enforced on fail-closed routes.
pub const G128_COMMERCIAL_FALLBACK_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";
/// Chapter threshold unlocking restricted Book 5A+ names (Books 1-4B stay gated).
pub const G128_SPOILER_BOOK_5A_CHAPTER: u16 = 5;
/// Canonical count of desktop/web/mobile download catalog entries.
pub const G128_DOWNLOAD_PLATFORM_COUNT: usize = 5;

/// Cloud Run gateway probe endpoints surfaced in HUD diagnostics.
pub const GATEWAY_HEALTHZ_PATH: &str = "/healthz";
pub const GATEWAY_READYZ_PATH: &str = "/readyz";

/// Zero-restart AI inference backend options selectable live from the HUD.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum CloudAiBackendKind {
    /// Local deterministic offline engine (zero external calls, always available).
    #[default]
    Offline,
    /// Managed free-tier Gemini API proxy (requires host opt-in and API key).
    GeminiFreeTier,
    /// Scale-to-zero Cloud Run GPU L4 inference endpoint.
    GpuL4ScaleToZero,
}

impl CloudAiBackendKind {
    /// Canonical kebab-case identifier matching the gateway configuration contract.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Offline => "offline",
            Self::GeminiFreeTier => "gemini-free-tier",
            Self::GpuL4ScaleToZero => "gpu-l4-scale-to-zero",
        }
    }

    /// Parses a backend slug case-insensitively.
    #[must_use]
    pub fn from_slug(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "offline" => Some(Self::Offline),
            "gemini-free-tier" => Some(Self::GeminiFreeTier),
            "gpu-l4-scale-to-zero" => Some(Self::GpuL4ScaleToZero),
            _ => None,
        }
    }
}

/// Snapshot of Cloud Run gateway `/healthz` and `/readyz` readiness probes.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatewayProbeStatus {
    /// True when `/healthz` returned healthy.
    pub healthz_ok: bool,
    /// True when `/readyz` returned ready for traffic and new pods.
    pub readyz_ok: bool,
    /// True when the gateway is performing graceful `SIGTERM` drain.
    pub draining: bool,
    /// Count of active game pods reported by the gateway.
    pub active_pods: u32,
    /// Monotonic tick of the latest probe update.
    pub last_probe_tick: u64,
}

/// Single entry in the 5-platform downloads catalog displayed in the hub UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatewayDownloadEntry {
    /// Canonical platform key (`windows-x86_64`, `macos-arm64`, `linux-x86_64`, `wasm-web`, `android-apk`).
    pub platform_id: String,
    /// Human-readable display label.
    pub label: String,
    /// Artifact filename served by the gateway.
    pub artifact_name: String,
    /// Relative download path served under the gateway origin.
    pub relative_path: String,
    /// Estimated package size in MiB.
    pub size_mib: u32,
    /// True when an accompanying SHA-256 digest artifact is declared.
    pub has_sha256: bool,
}

/// Returns the canonical 5-platform offline/gateway download catalog entries.
#[must_use]
pub fn default_gateway_downloads_catalog() -> Vec<GatewayDownloadEntry> {
    vec![
        GatewayDownloadEntry {
            platform_id: "windows-x86_64".to_owned(),
            label: "Windows x86_64".to_owned(),
            artifact_name: "elysian-fields-windows-x86_64.zip".to_owned(),
            relative_path: "/downloads/windows-x86_64".to_owned(),
            size_mib: 148,
            has_sha256: true,
        },
        GatewayDownloadEntry {
            platform_id: "macos-arm64".to_owned(),
            label: "macOS Apple Silicon".to_owned(),
            artifact_name: "elysian-fields-macos-arm64.tar.gz".to_owned(),
            relative_path: "/downloads/macos-arm64".to_owned(),
            size_mib: 142,
            has_sha256: true,
        },
        GatewayDownloadEntry {
            platform_id: "linux-x86_64".to_owned(),
            label: "Linux x86_64".to_owned(),
            artifact_name: "elysian-fields-linux-x86_64.tar.gz".to_owned(),
            relative_path: "/downloads/linux-x86_64".to_owned(),
            size_mib: 136,
            has_sha256: true,
        },
        GatewayDownloadEntry {
            platform_id: "wasm-web".to_owned(),
            label: "Browser WebAssembly".to_owned(),
            artifact_name: "elysian-fields-wasm-web.zip".to_owned(),
            relative_path: "/downloads/wasm-web".to_owned(),
            size_mib: 12,
            has_sha256: true,
        },
        GatewayDownloadEntry {
            platform_id: "android-apk".to_owned(),
            label: "Android APK".to_owned(),
            artifact_name: "elysian-fields-android.apk".to_owned(),
            relative_path: "/downloads/android-apk".to_owned(),
            size_mib: 68,
            has_sha256: true,
        },
    ]
}

/// Validates canonical lowercase/uppercase `8-4-4-4-12` hexadecimal UUID syntax.
#[must_use]
pub fn is_valid_narrator_uuid(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (i, &b) in bytes.iter().enumerate() {
        let is_dash = i == 8 || i == 13 || i == 18 || i == 23;
        if is_dash {
            if b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

/// Resolves a voice UUID under the Commercial narrator fallback guard.
///
/// Under `commercial_profile == true`, any empty, malformed, or non-commercial-cloned
/// voice ID fails closed to [`G128_COMMERCIAL_FALLBACK_NARRATOR_UUID`].
#[must_use]
pub fn resolve_gateway_narrator_uuid(
    requested_uuid: &str,
    non_commercial_clone: bool,
    commercial_profile: bool,
) -> (String, bool) {
    if commercial_profile && (non_commercial_clone || !is_valid_narrator_uuid(requested_uuid)) {
        return (G128_COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned(), true);
    }
    if requested_uuid.trim().is_empty() {
        return (G128_COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned(), true);
    }
    (requested_uuid.to_owned(), false)
}

/// Ordered system sets executed by [`G128CloudGatewayHudBridgePlugin`] during `Update`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum G128CloudGatewayHudSystems {
    /// Applies live `UpdateCloudGatewayHudCommand` messages without restarting.
    ApplyGatewayCommands,
    /// Mirrors chapter spoiler gate from `G115UnifiedGuiState`, guards UUID, and digests.
    SyncFirewallAndDigest,
}

/// Bevy `0.20.1` `Message` carrying zero-restart updates to the gateway HUD bridge.
#[derive(Message, Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateCloudGatewayHudCommand {
    /// Optional probe status update from `/healthz` and `/readyz` polling.
    pub probe_status: Option<GatewayProbeStatus>,
    /// Optional live AI backend selection (`offline`, `gemini-free-tier`, `gpu-l4-scale-to-zero`).
    pub ai_backend: Option<CloudAiBackendKind>,
    /// Optional flag confirming whether upstream cloud AI endpoints are configured.
    pub upstream_ai_configured: Option<bool>,
    /// Optional story chapter index override for Book 1-4B spoiler-firewall gating.
    pub current_chapter: Option<u16>,
    /// Optional narrator voice UUID request checked against Commercial fallback rules.
    pub requested_narrator_uuid: Option<String>,
    /// Optional flag marking the requested narrator voice as a non-commercial clone.
    pub requested_non_commercial_clone: Option<bool>,
    /// Optional Commercial distribution mode toggle (defaults `true`).
    pub commercial_profile: Option<bool>,
}

/// Policy and fallback guard state separated to keep struct fields crisp and readable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatewayPolicyGuard {
    /// True when Books 1-4B spoiler firewall redaction is enforced.
    pub spoiler_firewall_active: bool,
    /// True when strict Commercial voice licensing is enforced.
    pub commercial_profile: bool,
    /// True when the latest narrator route fell back to the canonical Commercial UUID.
    pub used_narrator_fallback: bool,
}

impl Default for GatewayPolicyGuard {
    fn default() -> Self {
        Self {
            spoiler_firewall_active: true,
            commercial_profile: true,
            used_narrator_fallback: false,
        }
    }
}

/// Consolidated Bevy ECS resource for Cloud Run gateway HUD status and controls.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct G128CloudGatewayHudState {
    /// Latest `/healthz` and `/readyz` gateway probe snapshot.
    pub probe: GatewayProbeStatus,
    /// Canonical 5-platform download catalog.
    pub downloads: Vec<GatewayDownloadEntry>,
    /// Active zero-restart AI backend selection (falls back to `Offline` if unconfigured).
    pub active_ai_backend: CloudAiBackendKind,
    /// Whether non-offline cloud AI endpoints are configured on the host.
    pub upstream_ai_configured: bool,
    /// Active story chapter driving Book 1-4B spoiler firewall gating.
    pub current_chapter: u16,
    /// Spoiler-firewall and Commercial licensing guard flags.
    pub policy: GatewayPolicyGuard,
    /// Verified narrator voice UUID after fail-closed Commercial fallback checks.
    pub active_narrator_uuid: String,
    /// Count of restarts required for AI backend switches (strictly `0`).
    pub restarts_required: u32,
    /// Total completed HUD bridge update ticks.
    pub tick_count: u64,
    /// Deterministic FNV-1a 64-bit snapshot digest reusing `ef_arena_deckbuilder_ui::fnv1a_64`.
    pub snapshot_digest: u64,
}

impl Default for G128CloudGatewayHudState {
    fn default() -> Self {
        let mut state = Self {
            probe: GatewayProbeStatus::default(),
            downloads: default_gateway_downloads_catalog(),
            active_ai_backend: CloudAiBackendKind::Offline,
            upstream_ai_configured: false,
            current_chapter: 1,
            policy: GatewayPolicyGuard::default(),
            active_narrator_uuid: G128_COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned(),
            restarts_required: 0,
            tick_count: 0,
            snapshot_digest: 0,
        };
        let _ = state.recompute_digest();
        state
    }
}

impl G128CloudGatewayHudState {
    /// Resets live probe status and cloud backend state cleanly on disconnect,
    /// failing closed to `CloudAiBackendKind::Offline` while preserving the
    /// download catalog, active chapter spoiler gate, and Commercial policy.
    pub fn reset_on_disconnect(&mut self) {
        self.probe = GatewayProbeStatus::default();
        self.active_ai_backend = CloudAiBackendKind::Offline;
        self.upstream_ai_configured = false;
        self.enforce_invariants();
        let _ = self.recompute_digest();
    }

    /// Applies a single live command without restarting.
    pub fn apply_command(&mut self, cmd: &UpdateCloudGatewayHudCommand) {
        if let Some(ref probe) = cmd.probe_status {
            self.probe = probe.clone();
        }
        if let Some(configured) = cmd.upstream_ai_configured {
            self.upstream_ai_configured = configured;
        }
        if let Some(backend) = cmd.ai_backend {
            self.active_ai_backend =
                if backend != CloudAiBackendKind::Offline && !self.upstream_ai_configured {
                    CloudAiBackendKind::Offline
                } else {
                    backend
                };
        } else if !self.upstream_ai_configured {
            self.active_ai_backend = CloudAiBackendKind::Offline;
        }
        if let Some(chapter) = cmd.current_chapter {
            self.current_chapter = chapter;
        }
        if let Some(commercial) = cmd.commercial_profile {
            self.policy.commercial_profile = commercial;
        }
        if let Some(ref req_uuid) = cmd.requested_narrator_uuid {
            let is_clone = cmd.requested_non_commercial_clone.unwrap_or(false);
            let (resolved, fell_back) =
                resolve_gateway_narrator_uuid(req_uuid, is_clone, self.policy.commercial_profile);
            self.active_narrator_uuid = resolved;
            self.policy.used_narrator_fallback = fell_back;
        }
        self.enforce_invariants();
    }

    /// Re-enforces spoiler firewall gating, Commercial UUID fallback, and zero restarts.
    pub fn enforce_invariants(&mut self) {
        self.policy.spoiler_firewall_active = self.current_chapter < G128_SPOILER_BOOK_5A_CHAPTER;
        self.restarts_required = 0;
        if self.policy.commercial_profile && !is_valid_narrator_uuid(&self.active_narrator_uuid) {
            self.active_narrator_uuid = G128_COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned();
            self.policy.used_narrator_fallback = true;
        }
    }

    /// Computes and stores a deterministic FNV-1a 64-bit snapshot digest reusing
    /// `ef_arena_deckbuilder_ui::fnv1a_64` (`ef_core::digest::fnv1a_64`).
    pub fn recompute_digest(&mut self) -> u64 {
        let mut buf = Vec::with_capacity(192);
        buf.push(u8::from(self.probe.healthz_ok));
        buf.push(u8::from(self.probe.readyz_ok));
        buf.push(u8::from(self.probe.draining));
        buf.extend_from_slice(&self.probe.active_pods.to_le_bytes());
        buf.extend_from_slice(&(self.downloads.len() as u64).to_le_bytes());
        for entry in &self.downloads {
            buf.extend_from_slice(entry.platform_id.as_bytes());
        }
        buf.extend_from_slice(self.active_ai_backend.slug().as_bytes());
        buf.push(u8::from(self.upstream_ai_configured));
        buf.extend_from_slice(&self.current_chapter.to_le_bytes());
        buf.push(u8::from(self.policy.spoiler_firewall_active));
        buf.push(u8::from(self.policy.commercial_profile));
        buf.push(u8::from(self.policy.used_narrator_fallback));
        buf.extend_from_slice(self.active_narrator_uuid.as_bytes());
        buf.extend_from_slice(&self.restarts_required.to_le_bytes());
        let digest = fnv1a_64(&buf);
        self.snapshot_digest = digest;
        digest
    }
}

/// Idempotent Bevy `0.20.1` plugin mounting Cloud Run gateway HUD state and live controls.
#[derive(Debug, Clone, Copy, Default)]
pub struct G128CloudGatewayHudBridgePlugin;

impl Plugin for G128CloudGatewayHudBridgePlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<G128CloudGatewayHudState>() {
            app.init_resource::<G128CloudGatewayHudState>();
        }
        app.add_message::<UpdateCloudGatewayHudCommand>()
            .configure_sets(
                Update,
                (
                    G128CloudGatewayHudSystems::ApplyGatewayCommands,
                    G128CloudGatewayHudSystems::SyncFirewallAndDigest,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                apply_cloud_gateway_hud_commands_system
                    .in_set(G128CloudGatewayHudSystems::ApplyGatewayCommands),
            )
            .add_systems(
                Update,
                sync_cloud_gateway_firewall_and_digest_system
                    .in_set(G128CloudGatewayHudSystems::SyncFirewallAndDigest),
            );
    }
}

/// Consumes live [`UpdateCloudGatewayHudCommand`] messages without restarting.
pub fn apply_cloud_gateway_hud_commands_system(
    mut messages: MessageReader<UpdateCloudGatewayHudCommand>,
    mut state: ResMut<G128CloudGatewayHudState>,
) {
    for msg in messages.read() {
        state.apply_command(msg);
    }
}

/// Mirrors `current_chapter` from `G115UnifiedGuiState`, enforces spoiler/UUID invariants,
/// recomputes deterministic FNV-1a snapshot digest, and advances `tick_count`.
pub fn sync_cloud_gateway_firewall_and_digest_system(
    unified: Option<Res<G115UnifiedGuiState>>,
    mut state: ResMut<G128CloudGatewayHudState>,
) {
    if let Some(g115) = unified
        && state.current_chapter != g115.current_chapter
    {
        state.current_chapter = g115.current_chapter;
    }
    state.enforce_invariants();
    let _ = state.recompute_digest();
    state.tick_count = state.tick_count.wrapping_add(1);
}
