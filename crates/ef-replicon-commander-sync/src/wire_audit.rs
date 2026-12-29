#![forbid(unsafe_code)]
//! Raw outbound wire-byte capture and adversarial canary zero-leak scanners.

use std::collections::BTreeMap;

use bevy::prelude::*;
use bevy_replicon::shared::backend::server_messages::ServerMessages;

use crate::error::SyncError;

/// Captures raw outbound `ServerMessages` byte buffers per connected client entity across ticks.
#[derive(Debug, Default, Clone)]
pub struct ServerWireCapture {
    /// Concatenated raw outbound bytes sent to each client entity across all captured ticks.
    pub bytes_by_client: BTreeMap<Entity, Vec<u8>>,
    /// Individual framed message chunks sent to each client entity: `(channel_id, bytes)`.
    pub messages_by_client: BTreeMap<Entity, Vec<(usize, Vec<u8>)>>,
}

impl ServerWireCapture {
    /// Creates an empty wire capture buffer.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            bytes_by_client: BTreeMap::new(),
            messages_by_client: BTreeMap::new(),
        }
    }

    /// Snapshots all currently queued outbound messages from `ServerMessages` **without** draining them.
    pub fn snapshot_server_messages(&mut self, server_app: &App) -> usize {
        let server_messages = server_app.world().resource::<ServerMessages>();
        let mut count = 0usize;
        for (client, channel_id, payload) in server_messages.iter_sent() {
            self.bytes_by_client
                .entry(client)
                .or_default()
                .extend_from_slice(payload);
            self.messages_by_client
                .entry(client)
                .or_default()
                .push((channel_id, payload.to_vec()));
            count += 1;
        }
        count
    }

    /// Drains all currently queued outbound messages from `ServerMessages` into this capture buffer.
    pub fn drain_server_messages(&mut self, server_app: &mut App) -> usize {
        let mut server_messages = server_app.world_mut().resource_mut::<ServerMessages>();
        let mut count = 0usize;
        for (client, channel_id, payload) in server_messages.drain_sent() {
            self.bytes_by_client
                .entry(client)
                .or_default()
                .extend_from_slice(&payload);
            self.messages_by_client
                .entry(client)
                .or_default()
                .push((channel_id, payload.to_vec()));
            count += 1;
        }
        count
    }

    /// Returns the concatenated raw outbound bytes captured for `client`.
    #[must_use]
    pub fn bytes_for(&self, client: Entity) -> &[u8] {
        self.bytes_by_client
            .get(&client)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Returns total bytes captured across all clients.
    #[must_use]
    pub fn total_bytes(&self) -> usize {
        self.bytes_by_client.values().map(Vec::len).sum()
    }
}

/// Finds the first byte offset where `needle` occurs inside `haystack`.
#[must_use]
pub fn find_canary_leak(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Verifies that **0 bytes** of `canary` appear anywhere in `wire_bytes`.
pub fn assert_zero_byte_leak(
    wire_bytes: &[u8],
    canary: &[u8],
    label: &str,
    viewer: &str,
) -> Result<(), SyncError> {
    if let Some(offset) = find_canary_leak(wire_bytes, canary) {
        return Err(SyncError::CanaryLeak {
            label: label.to_owned(),
            viewer: viewer.to_owned(),
            offset,
            byte_len: canary.len(),
        });
    }
    Ok(())
}

/// Single secret canary assertion descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretCanary {
    /// Human-readable label for failure diagnostics.
    pub label: String,
    /// Exact raw bytes that must appear in authorized streams only (or nowhere for Tier-3).
    pub bytes: Vec<u8>,
    /// Bitmask of seated clients (`1 << seat_index`) authorized to see this canary.
    /// `0` means Tier-3 server-only (authorized for ZERO clients and ZERO spectators).
    pub authorized_seat_mask: u8,
}

/// Summary produced by auditing captured outbound bytes against a full canary matrix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireAuditReport {
    /// Total `(viewer, canary)` unauthorized pairs checked.
    pub unauthorized_pairs_checked: usize,
    /// Total `(viewer, canary)` authorized pairs confirmed present on wire.
    pub authorized_hits_verified: usize,
    /// Total outbound bytes inspected.
    pub total_bytes_scanned: usize,
}

/// Audits raw outbound wire buffers for all clients against `canaries`.
///
/// - For every unauthorized `(client, canary)` pair, asserts **0 bytes** leaked.
/// - When `require_authorized_delivery` is `true`, verifies every authorized seat actually
///   received its own canary bytes (preventing vacuous false-pass tests on empty streams).
pub fn audit_wire_matrix(
    clients: &[(String, Option<u8>, &[u8])],
    canaries: &[SecretCanary],
    require_authorized_delivery: bool,
) -> Result<WireAuditReport, SyncError> {
    let mut unauthorized_pairs_checked = 0usize;
    let mut authorized_hits_verified = 0usize;
    let mut total_bytes_scanned = 0usize;

    for (viewer_name, seat_idx_opt, wire) in clients {
        total_bytes_scanned = total_bytes_scanned.saturating_add(wire.len());
        for canary in canaries {
            let is_authorized = seat_idx_opt
                .is_some_and(|idx| idx < 8 && (canary.authorized_seat_mask & (1_u8 << idx)) != 0);
            if is_authorized {
                if require_authorized_delivery {
                    if find_canary_leak(wire, &canary.bytes).is_some() {
                        authorized_hits_verified += 1;
                    } else {
                        return Err(SyncError::CanaryLeak {
                            label: format!("MISSING_AUTHORIZED:{}", canary.label),
                            viewer: viewer_name.clone(),
                            offset: 0,
                            byte_len: canary.bytes.len(),
                        });
                    }
                }
            } else {
                unauthorized_pairs_checked += 1;
                assert_zero_byte_leak(wire, &canary.bytes, &canary.label, viewer_name)?;
            }
        }
    }

    Ok(WireAuditReport {
        unauthorized_pairs_checked,
        authorized_hits_verified,
        total_bytes_scanned,
    })
}
