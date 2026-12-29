//! Multi-pod directory host with deterministic FNV-1a audit digest.

use std::collections::BTreeMap;

use ef_commander_lobby::RoomPhase;
use serde::{Deserialize, Serialize};

use crate::error::PodServerError;
use crate::pod::{PodConfig, PodServer, PodSummary, fnv1a_64_bytes};

/// Authoritative multi-pod directory host managing concurrent 4-6p Commander pods.
#[derive(Debug, Clone)]
pub struct PodDirectoryHost {
    host_id: String,
    pods: BTreeMap<String, PodServer>,
}

/// Compact host-level snapshot summarizing all hosted pods and directory digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectorySnapshot {
    /// Host identifier.
    pub host_id: String,
    /// Total hosted pods.
    pub pod_count: usize,
    /// Pods currently in `RoomPhase::InMatch`.
    pub active_matches: usize,
    /// Total seated players across all pods.
    pub total_seated_players: usize,
    /// Sorted pod summaries.
    pub pods: Vec<PodSummary>,
    /// Deterministic FNV-1a 64-bit directory audit digest.
    pub directory_audit_digest: u64,
}

impl PodDirectoryHost {
    /// Creates an empty directory host identified by `host_id`.
    #[must_use]
    pub fn new(host_id: impl Into<String>) -> Self {
        Self {
            host_id: host_id.into(),
            pods: BTreeMap::new(),
        }
    }

    /// Returns the host identifier.
    #[must_use]
    pub fn host_id(&self) -> &str {
        &self.host_id
    }

    /// Creates and registers a new pod under `config`.
    pub fn create_pod(&mut self, config: PodConfig) -> Result<&mut PodServer, PodServerError> {
        let pod_id = config.pod_id.clone();
        if self.pods.contains_key(&pod_id) {
            return Err(PodServerError::DuplicatePodId { pod_id });
        }
        let pod = PodServer::new(config)?;
        let _ = self.pods.insert(pod_id.clone(), pod);
        self.pods
            .get_mut(&pod_id)
            .ok_or(PodServerError::PodNotFound { pod_id })
    }

    /// Returns an immutable reference to the named pod.
    pub fn pod(&self, pod_id: &str) -> Result<&PodServer, PodServerError> {
        self.pods
            .get(pod_id)
            .ok_or_else(|| PodServerError::PodNotFound {
                pod_id: pod_id.to_owned(),
            })
    }

    /// Returns a mutable reference to the named pod.
    pub fn pod_mut(&mut self, pod_id: &str) -> Result<&mut PodServer, PodServerError> {
        self.pods
            .get_mut(pod_id)
            .ok_or_else(|| PodServerError::PodNotFound {
                pod_id: pod_id.to_owned(),
            })
    }

    /// Removes and returns the named pod.
    pub fn remove_pod(&mut self, pod_id: &str) -> Result<PodServer, PodServerError> {
        self.pods
            .remove(pod_id)
            .ok_or_else(|| PodServerError::PodNotFound {
                pod_id: pod_id.to_owned(),
            })
    }

    /// Returns the number of hosted pods.
    #[must_use]
    pub fn pod_count(&self) -> usize {
        self.pods.len()
    }

    /// Returns the count of pods currently in `RoomPhase::InMatch`.
    #[must_use]
    pub fn active_match_count(&self) -> usize {
        self.pods
            .values()
            .filter(|pod| pod.phase() == RoomPhase::InMatch)
            .count()
    }

    /// Returns total seated players across all hosted pods.
    #[must_use]
    pub fn total_seated_players(&self) -> usize {
        self.pods
            .values()
            .map(|pod| pod.summary().seated_count)
            .fold(0_usize, usize::saturating_add)
    }

    /// Lists pod summaries in deterministic `pod_id` order.
    #[must_use]
    pub fn list_pods(&self) -> Vec<PodSummary> {
        self.pods.values().map(PodServer::summary).collect()
    }

    /// Produces a serializable snapshot of the host directory.
    #[must_use]
    pub fn snapshot(&self) -> DirectorySnapshot {
        DirectorySnapshot {
            host_id: self.host_id.clone(),
            pod_count: self.pod_count(),
            active_matches: self.active_match_count(),
            total_seated_players: self.total_seated_players(),
            pods: self.list_pods(),
            directory_audit_digest: self.directory_audit_digest(),
        }
    }

    /// Computes a deterministic 64-bit FNV-1a audit digest across `host_id` and every hosted pod.
    #[must_use]
    pub fn directory_audit_digest(&self) -> u64 {
        let mut buf = Vec::with_capacity(128 + self.pods.len() * 64);
        buf.extend_from_slice(self.host_id.as_bytes());
        buf.push(0x1f);
        buf.extend_from_slice(&(self.pods.len() as u64).to_le_bytes());
        for (pod_id, pod) in &self.pods {
            buf.extend_from_slice(pod_id.as_bytes());
            buf.push(0x1e);
            buf.extend_from_slice(&pod.audit_digest().to_le_bytes());
        }
        fnv1a_64_bytes(&buf)
    }
}
