# G140 Replicon Commander Sync Audit

Hardening audit for `crates/ef-replicon-commander-sync/src/`:

## Findings & Fixes
1. **Tier-2 guard & target-visibility blind spot (`validation.rs`)**: Added `PrivateOwnerDecklist` and `PrivateHiddenDealTerms` to both `Tier2PrivateComponents` (checked by `check_source_ownership` / `check_target_visibility`) and `audit_tier2_filter_guard` so missing `SeatVisibilityFilter` or unauthorized targeting of decklist/deal entities fails closed.
2. **Non-atomic delta bundle tick advance (`delta_fow_and_escrow_sync.rs`)**: `build_replicated_pod_delta_bundle` now checks seat range and tick freshness without mutating `DeltaSyncGuard`, projects and verifies escrow safety across all 4 seats, and only then commits `guard.accept_tick(seat, tick)`.
3. **Wire-audit shift overflow (`wire_audit.rs`)**: Guarded `1_u8 << idx` in `audit_wire_matrix` with `idx < 8` so out-of-range seat indices (`>= 8`) neither panic in debug nor wrap onto seat `0..8` in release.
4. **Saturating/checked integer conversions (`privacy_autopass_ante_sync.rs`, `tiers.rs`)**: Replaced `as u32` casts on `protected_card_count`, `protected_deck_count`, and `referenced_item_count` with `u32::try_from(...).unwrap_or(u32::MAX)`, and switched `commander_tax` summing in `project_redacted_snapshot_to_public` to `fold(0_u32, u32::saturating_add)`.
5. **Duplicate `audit_tier2_filter_guard` registration (`privacy_autopass_ante_sync.rs`)**: Removed the redundant second `.add_systems(PostUpdate, audit_tier2_filter_guard.before(ServerSystems::Send))` in `PrivacyAutoPassAnteSyncPlugin` (already registered by `CommanderRepliconSyncPlugin`), eliminating duplicate `Tier2MissingFilterViolation` audit events for a single quarantined entity.
6. **Pure-ASCII source hygiene (`plugin.rs`, `tiers.rs`)**: Replaced `U+2014` em-dashes in comments with ASCII `-`.
7. **Regression tests (`tests/g140_replicon_commander_sync_audit_tests.rs`)**: 4 tests covering atomic escrow-violation rejection, out-of-range seat indices in `audit_wire_matrix`, Tier-2 quarantine for `PrivateOwnerDecklist`/`PrivateHiddenDealTerms` (exactly 2 audit events), and unauthorized `PublicEntity` target peeks.
