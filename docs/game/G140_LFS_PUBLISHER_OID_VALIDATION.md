# G140 LFS Publisher OID Validation

## Background
`build_cdn_pack_index` in `crates/ef-lfs-publisher/src/pack_index.rs` copies
`entry.sha256_hex` verbatim from `LfsAuditReport`, while strict lowercase
64-character hex OID validation lives in `lfs_pointer_oid_and_size_bounds`.
Because three downstream workspace crates (`ef-set-ingest-cli`, `ef-engine-mcp`,
and `ef-game-app`) call `build_cdn_pack_index` expecting an infallible
`CdnPackIndex` return, changing its signature would break external callers.

## Change
- Added `LfsPublishError::InvalidOid { path, reason }` in
  `crates/ef-lfs-publisher/src/lib.rs`, matching the existing
  `InvalidSetSlug`, `InvalidPath`, and `InvalidGitRef` error conventions.
- Added `try_build_cdn_pack_index(&LfsAuditReport, &str) -> Result<CdnPackIndex, LfsPublishError>`
  in `crates/ef-lfs-publisher/src/pack_index.rs` and re-exported it from
  `src/lib.rs`. It validates every entry via `validate_lfs_oid_hex_pure` and
  delegates to `build_cdn_pack_index` on success so sorting, saturation, and
  `index_hash` are guaranteed identical.
- Kept `build_cdn_pack_index` unchanged for backwards compatibility.

## Verification
- Extended `crates/ef-lfs-publisher/tests/g140_lfs_publisher_qa_tests.rs` to
  confirm:
  1. Valid reports produce identical `CdnPackIndex` output from
     `try_build_cdn_pack_index` and `build_cdn_pack_index`.
  2. Wrong-length (`63`, `65`), uppercase (`A`-`F`), non-hex (`g`), and
     whitespace-padded OIDs fail closed with
     `LfsPublishError::InvalidOid { path, .. }`.
- Updated `docs/game/G140_LFS_PUBLISHER_QA.md`.
