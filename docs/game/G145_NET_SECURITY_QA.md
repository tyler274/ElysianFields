# G145 Network, Transport, and PGWire Security QA

Scope: `[G145.17] DAB-3201` end-to-end networking and security hardening across:
1. `crates/ef-replicon-transport`
2. `crates/ef-ws-multiplayer-gateway`
3. `crates/ef-commander-tcp-net`
4. `crates/ef-pgwire`

## Concrete Production Defects Fixed (`.trim()` Pre-Check Bypass Class)

Rust's `str::trim()` strips Unicode `White_Space` characters including `U+0085` (C1 NEXT LINE) as well as `\t`, `\r`, `\n`, `\x0B`, and `\x0C`. Calling `.trim()` before checking for control bytes allowed leading/trailing control characters to slip through silently.

1. **`crates/ef-ws-multiplayer-gateway/src/http.rs` (`validate_download_base_url`)**
   - Added raw-input rejection of control/non-ASCII bytes (`b < 0x20 || b == 0x7F || !b.is_ascii()`) before `.trim()`.

2. **`crates/ef-ws-multiplayer-gateway/src/ws.rs` (`normalize_origin`, `normalize_origin_host_for_scheme`)**
   - Added raw-input rejection of control/non-ASCII bytes (`b < 0x20 || b == 0x7F || !b.is_ascii()`) before `.trim()` on both `Origin` and `Host` headers.

3. **`crates/ef-commander-tcp-net/src/codec.rs` (`validate_display_text`)**
   - Moved `is_forbidden_display_char` validation onto `raw` before `.trim()` so leading/trailing `U+0085` and C0/C1/invisible/BiDi controls are rejected fail-closed.

## Additional Audited Surfaces (Clean)

- **`ef-replicon-transport`**: `sanitize_client_label` already strips C0/C1 controls, `U+00AD`, `U+061C`, `U+180E`, `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`, and `U+FEFF`, and truncates safely on UTF-8 boundaries within `MAX_CLIENT_LABEL_BYTES`.
- **`ef-pgwire`**: SCRAM-SHA-256 enforces nonce extension, rejects `m=`, bounds salt (`1..=1024`) and iterations (`1..=1_000_000`), and verifies server signatures with `ct_eq`. URL parsing rejects port `0`, NUL, and control characters.

## New Verification Suites

- `crates/ef-replicon-transport/tests/g145_net_security_qa.rs`
- `crates/ef-ws-multiplayer-gateway/tests/g145_net_security_qa.rs`
- `crates/ef-commander-tcp-net/tests/g145_net_security_qa.rs`
- `crates/ef-pgwire/tests/g145_net_security_qa.rs`
