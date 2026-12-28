# G140 Audit Report: `ef-mobile-domain`

## Scope
- Crate: `crates/ef-mobile-domain`
- Base commit: `74a9c69f`
- Files modified:
  - `crates/ef-mobile-domain/src/account.rs`
  - `crates/ef-mobile-domain/src/for_my_doctor.rs`
  - `crates/ef-mobile-domain/src/health.rs`
  - `crates/ef-mobile-domain/src/privacy.rs`
  - `crates/ef-mobile-domain/src/records.rs`
  - `crates/ef-mobile-domain/src/lib.rs`
  - `crates/ef-mobile-domain/tests/g140_mobile_domain_audit_tests.rs`
  - `docs/game/G140_MOBILE_DOMAIN_AUDIT.md`
- Unchanged: `Cargo.toml`, `Cargo.lock`, rules corpus, `src/touch_viewport_and_battery_tier_bounds.rs`.

## Findings & Fixes

### 1. SSRF bypasses & unbounded URI length in SMART Health Links (`src/records.rs`, `src/lib.rs`)
- **Severity**: High (SSRF / OOM)
- `validate_public_https_url` blocked only literal `127.0.0.1` / `::1` / `10.` / `192.168.` / `*.local`, allowing `127.0.0.2`, `169.254.169.254` (IMDS), `172.16.0.0/12`, `100.64.0.0/10`, `0.0.0.0`, bracketed/mapped IPv6 (`[::1]`, `[::ffff:127.0.0.1]`, `fd00::1`, `fe80::1`), `*.localhost`, URL userinfo (`@`), backslashes, and control/whitespace characters.
- `SmartHealthLinkPayload::parse_uri` had no input length cap prior to base64url decoding and JSON parsing.
- **Fix**: Exported/re-exported `MAX_SHL_URI_BYTES = 16_384`; rejected control/whitespace/userinfo/backslash/bracket mismatches and parsed IP literals via `std::net::IpAddr` rejecting all loopback, private, link-local, unspecified, multicast, broadcast, CGNAT, ULA, and IPv4-mapped non-public addresses.

### 2. Weak email validation (`src/account.rs`)
- **Severity**: Low-Medium (input validation)
- `MobileEmail::parse` only checked `contains('@')`, accepting `@domain`, `user@`, and `a@b@c`.
- **Fix**: Required non-empty local and domain parts with exactly one `@`.

### 3. Control-char validation & symlink safety in privacy journal/export (`src/privacy.rs`)
- **Severity**: Medium (injection / journal hygiene)
- `PrivacyReceipt::validate` did not reject control chars in `event_id`, `occurred_at`, or deserialized `account_id`.
- `PortablePatientExport::render_doctor_visit_pdf` interpolated `self.account_id` without stripping control chars (deserialized IDs bypass `MobileAccountId::new`).
- `FileReceiptJournal::inventory` did not skip non-regular files matching `*.json`.
- **Fix**: Enforced control-free non-empty `event_id`/`account_id`/`occurred_at` in `PrivacyReceipt::validate`, stripped control chars when rendering the PDF comment line, and checked `entry.file_type()?.is_file()` in `FileReceiptJournal::inventory`.

### 4. Non-ASCII section symbols in `crates/` (`src/{account,for_my_doctor,health,records}.rs`)
- **Severity**: Clean-room hygiene
- Replaced doc-comment `U+00A7` symbols with `Sec.` and escaped the `U+00A7` inside `ForMyDoctorError::Part2CounselingNotesConsentRequired`'s format string as `\u{00A7}` (bit-identical runtime error text; all 7 `src/*.rs` files now strictly pure ASCII).

## Invariants & Non-Findings
- `#![forbid(unsafe_code)]` enforced at crate root `src/lib.rs` and new audit test file.
- Zero production `.unwrap()`, `.expect()`, or `panic!` across all `src/*.rs`.
- `src/touch_viewport_and_battery_tier_bounds.rs`: pure-integer, 2 intact zero-escape `#[cfg(kani)]` harnesses (`MOBILE_BOUNDS_KANI_HARNESS_COUNT = 2`).
- Zero machine-local absolute paths, zero `DAB-` tokens in `crates/`, zero literal gated v4.x tokens.

## Verification
Run offline inside `nix develop`:
- `cargo fmt -p ef-mobile-domain -- --check`
- `CARGO_BUILD_JOBS=2 cargo clippy -j 2 -p ef-mobile-domain --lib --tests --offline --locked -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test -j 2 -p ef-mobile-domain --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room ASCII and hygiene scan on all touched files.
