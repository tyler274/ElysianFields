//! Deterministic Git-LFS pointer, `.gitattributes`, and deduplicated asset pack manifest generator.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::mirror::{AssetKind, LocalMirrorManifest};

/// Standard Git-LFS pointer specification URL.
pub const GIT_LFS_POINTER_VERSION: &str = "https://git-lfs.github.com/spec/v1";

/// Schema version for [`GitLfsManifest`].
pub const GIT_LFS_MANIFEST_SCHEMA_VERSION: u32 = 1;

/// Single Git-LFS v1 pointer entry bound to a repo-relative asset path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLfsPointer {
    /// Git-LFS pointer spec version URL.
    pub version: String,
    /// Content-addressed SHA-256 object ID (`64` lowercase hex chars).
    pub oid_sha256: String,
    /// Payload size in bytes.
    pub size_bytes: u64,
    /// Repo-relative asset path tracked by LFS.
    pub repo_path: String,
    /// Deduplicated pack ID containing this object.
    pub pack_id: String,
}

impl GitLfsPointer {
    /// Formats a standard LF-terminated Git-LFS pointer file body.
    #[must_use]
    pub fn format_pointer_file(&self) -> String {
        format!(
            "version {}\noid sha256:{}\nsize {}\n",
            self.version, self.oid_sha256, self.size_bytes
        )
    }
}

/// Deduplicated Git-LFS upload pack grouped by [`AssetKind`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLfsPack {
    /// Stable pack identifier (e.g. `pack.ost-stems`).
    pub pack_id: String,
    /// Asset category represented by this pack.
    pub asset_kind: AssetKind,
    /// Number of unique SHA-256 objects assigned to this pack.
    pub unique_object_count: usize,
    /// Sum of unique object byte lengths in this pack.
    pub total_bytes: u64,
    /// Sorted list of distinct SHA-256 OIDs in this pack.
    pub member_oids: Vec<String>,
}

/// Complete deterministic Git-LFS manifest including `.gitattributes` rules, pointers, and packs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLfsManifest {
    /// Manifest format version.
    pub schema_version: u32,
    /// Minimum payload byte threshold included in LFS tracking.
    pub size_threshold_bytes: u64,
    /// Sorted `.gitattributes` rules enforcing LFS filter attributes.
    pub gitattributes_rules: Vec<String>,
    /// Sorted list of pointer records (by `repo_path`, then `oid_sha256`).
    pub pointers: Vec<GitLfsPointer>,
    /// Sorted list of deduplicated upload packs (by `pack_id`).
    pub packs: Vec<GitLfsPack>,
    /// Count of distinct SHA-256 objects across all packs.
    pub unique_object_count: usize,
    /// Sum of bytes across all pointer references before deduplication.
    pub total_raw_bytes: u64,
    /// Sum of unique object bytes after SHA-256 deduplication.
    pub total_deduplicated_bytes: u64,
    /// Bytes saved via content-addressed deduplication.
    pub saved_bytes: u64,
}

impl GitLfsManifest {
    /// Renders deterministic LF-terminated `.gitattributes` contents.
    #[must_use]
    pub fn render_gitattributes(&self) -> String {
        let mut out = String::from("# Generated offline Git-LFS tracking rules\n");
        for rule in &self.gitattributes_rules {
            out.push_str(rule);
            out.push('\n');
        }
        out
    }
}

/// Generates a deterministic [`GitLfsManifest`] from `mirror`, including entries with
/// `byte_len >= size_threshold_bytes` and deduplicating identical SHA-256 payloads.
#[must_use]
pub fn generate_git_lfs_manifest(
    mirror: &LocalMirrorManifest,
    size_threshold_bytes: u64,
) -> GitLfsManifest {
    let mut glob_set = BTreeSet::new();
    let mut seen_oid_bytes: BTreeMap<String, u64> = BTreeMap::new();
    let mut pack_oids: BTreeMap<AssetKind, BTreeSet<String>> = BTreeMap::new();
    let mut oid_owner_pack: BTreeMap<String, String> = BTreeMap::new();
    let mut pointers = Vec::new();
    let mut total_raw_bytes = 0u64;

    // `mirror.entries` is a BTreeMap keyed by asset_id, so iteration order is already deterministic.
    for entry in mirror.entries.values() {
        if entry.byte_len < size_threshold_bytes {
            continue;
        }
        glob_set.insert(format!(
            "{} filter=lfs diff=lfs merge=lfs -text",
            entry.kind.lfs_glob()
        ));
        total_raw_bytes = total_raw_bytes.saturating_add(entry.byte_len);

        let pack_id = oid_owner_pack
            .entry(entry.sha256.clone())
            .or_insert_with(|| {
                pack_oids
                    .entry(entry.kind)
                    .or_default()
                    .insert(entry.sha256.clone());
                seen_oid_bytes.insert(entry.sha256.clone(), entry.byte_len);
                format!("pack.{}", entry.kind.pack_slug())
            })
            .clone();

        pointers.push(GitLfsPointer {
            version: GIT_LFS_POINTER_VERSION.to_owned(),
            oid_sha256: entry.sha256.clone(),
            size_bytes: entry.byte_len,
            repo_path: entry.logical_path.clone(),
            pack_id,
        });
    }

    pointers.sort_by(|a, b| {
        a.repo_path
            .cmp(&b.repo_path)
            .then_with(|| a.oid_sha256.cmp(&b.oid_sha256))
    });

    let mut packs = Vec::new();
    for (kind, oids) in pack_oids {
        let member_oids: Vec<String> = oids.into_iter().collect();
        let total_bytes = member_oids
            .iter()
            .filter_map(|oid| seen_oid_bytes.get(oid))
            .copied()
            .fold(0_u64, u64::saturating_add);
        packs.push(GitLfsPack {
            pack_id: format!("pack.{}", kind.pack_slug()),
            asset_kind: kind,
            unique_object_count: member_oids.len(),
            total_bytes,
            member_oids,
        });
    }
    packs.sort_by(|a, b| a.pack_id.cmp(&b.pack_id));

    let unique_object_count = seen_oid_bytes.len();
    let total_deduplicated_bytes: u64 = seen_oid_bytes
        .values()
        .copied()
        .fold(0_u64, u64::saturating_add);
    let saved_bytes = total_raw_bytes.saturating_sub(total_deduplicated_bytes);

    GitLfsManifest {
        schema_version: GIT_LFS_MANIFEST_SCHEMA_VERSION,
        size_threshold_bytes,
        gitattributes_rules: glob_set.into_iter().collect(),
        pointers,
        packs,
        unique_object_count,
        total_raw_bytes,
        total_deduplicated_bytes,
        saved_bytes,
    }
}
