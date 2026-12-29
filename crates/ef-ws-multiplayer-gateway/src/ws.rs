//! RFC 6455 WebSocket upgrade validation and safe streaming frame codec.

use std::io::Write;

use thiserror::Error;

use crate::crypto::compute_websocket_accept;
use crate::http::HttpRequest;

/// Hard ceiling for any single WebSocket frame or reassembled message (1 MiB).
pub const MAX_WS_FRAME_BYTES: usize = 1024 * 1024;

/// RFC 6455 maximum payload length for control frames (`Ping`, `Pong`, `Close`).
pub const MAX_CONTROL_PAYLOAD_BYTES: usize = 125;

/// Standard RFC 6455 close status codes.
pub const WS_CLOSE_NORMAL: u16 = 1000;
/// Endpoint going away (e.g. server shutdown).
pub const WS_CLOSE_GOING_AWAY: u16 = 1001;
/// Framing or protocol violation.
pub const WS_CLOSE_PROTOCOL_ERROR: u16 = 1002;
/// Payload exceeded configured maximum frame size.
pub const WS_CLOSE_MESSAGE_TOO_BIG: u16 = 1009;

/// RFC 6455 frame opcodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum WsOpcode {
    /// Continuation fragment of a prior data frame.
    Continuation = 0x0,
    /// UTF-8 text payload frame.
    Text = 0x1,
    /// Arbitrary binary payload frame.
    Binary = 0x2,
    /// Connection close control frame.
    Close = 0x8,
    /// Keepalive ping control frame.
    Ping = 0x9,
    /// Keepalive pong control frame.
    Pong = 0xA,
}

impl WsOpcode {
    /// Parses a 4-bit wire opcode, rejecting reserved values.
    pub fn from_u8(value: u8) -> Result<Self, WsFrameError> {
        match value {
            0x0 => Ok(Self::Continuation),
            0x1 => Ok(Self::Text),
            0x2 => Ok(Self::Binary),
            0x8 => Ok(Self::Close),
            0x9 => Ok(Self::Ping),
            0xA => Ok(Self::Pong),
            other => Err(WsFrameError::InvalidOpcode { opcode: other }),
        }
    }

    /// Returns `true` for control opcodes (`Close`, `Ping`, `Pong`).
    #[must_use]
    pub const fn is_control(self) -> bool {
        matches!(self, Self::Close | Self::Ping | Self::Pong)
    }
}

/// Decoded RFC 6455 WebSocket frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsFrame {
    /// Whether this frame completes a message.
    pub fin: bool,
    /// Frame opcode.
    pub opcode: WsOpcode,
    /// Unmasked frame payload bytes.
    pub payload: Vec<u8>,
}

/// Fail-closed errors returned by WebSocket frame parsing.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum WsFrameError {
    /// Non-zero reserved bits (`RSV1`-`RSV3`) without negotiated extensions.
    #[error("reserved frame bits set: {rsv:#x}")]
    ReservedBitsSet {
        /// Raw RSV bits from byte 0 (`(b0 & 0x70) >> 4`).
        rsv: u8,
    },
    /// Reserved or unrecognized opcode.
    #[error("invalid websocket opcode: {opcode:#x}")]
    InvalidOpcode {
        /// Raw 4-bit opcode.
        opcode: u8,
    },
    /// Client/server masking rule violated per RFC 6455 section 5.1.
    #[error("invalid masking flag: expected masked={expected}, got masked={actual}")]
    MaskingViolation {
        /// Required masking state.
        expected: bool,
        /// Observed masking state.
        actual: bool,
    },
    /// Control frame was fragmented (`FIN == 0`).
    #[error("control frame must not be fragmented")]
    FragmentedControlFrame,
    /// Control frame payload exceeded 125 bytes.
    #[error("control frame payload too large: {actual} bytes (max {MAX_CONTROL_PAYLOAD_BYTES})")]
    ControlPayloadTooLarge {
        /// Declared payload byte length.
        actual: usize,
    },
    /// Payload length exceeded configured maximum frame limit.
    #[error("websocket frame payload too large: {actual} bytes exceeds max {max}")]
    PayloadTooLarge {
        /// Declared payload byte length.
        actual: u64,
        /// Configured ceiling.
        max: usize,
    },
    /// Non-minimal extended length or high bit set in 64-bit length field.
    #[error("invalid extended payload length encoding")]
    InvalidLengthEncoding,
    /// Frame payload failed UTF-8 validation where required.
    #[error("invalid utf-8 in text frame")]
    InvalidUtf8,
}

impl WsFrameError {
    /// Maps this framing error to the appropriate RFC 6455 close status code.
    #[must_use]
    pub const fn close_code(&self) -> u16 {
        match self {
            Self::PayloadTooLarge { .. } => WS_CLOSE_MESSAGE_TOO_BIG,
            _ => WS_CLOSE_PROTOCOL_ERROR,
        }
    }
}

/// Fail-closed error returned by WebSocket upgrade validation.
#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum WsUpgradeError {
    /// Request violated HTTP/1.1 or RFC 6455 upgrade requirements (`HTTP 400`).
    #[error("{0}")]
    BadRequest(&'static str),
    /// Request `Origin` header was rejected by [`WsOriginPolicy`] (`HTTP 403`).
    #[error("{0}")]
    Forbidden(&'static str),
}

impl WsUpgradeError {
    /// Returns the HTTP status code and reason phrase for this upgrade failure.
    #[must_use]
    pub const fn http_status(self) -> (u16, &'static str) {
        match self {
            Self::BadRequest(_) => (400, "Bad Request"),
            Self::Forbidden(_) => (403, "Forbidden"),
        }
    }
}

/// Configurable WebSocket `Origin` header allowlist policy for CSWSH protection.
///
/// Semantics:
/// - If `Origin` is **absent**: allowed only when `allow_missing_origin == true`
///   (default `true` for native desktop/CLI clients and non-browser tests).
/// - If `Origin` is **present**:
///   - Must parse as a single normalized `<http|https>://<host>[:<port>]` origin
///     (rejects `null`, wildcards, paths, queries, fragments, userinfo, CRLF, and
///     comma-merged duplicate `Origin` headers).
///   - When `allowed_origins` is non-empty: fails closed unless the normalized origin
///     matches an entry in `allowed_origins`.
///   - When `allowed_origins` is empty: fails closed unless the normalized origin
///     authority matches the request `Host` header (same-origin check).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsOriginPolicy {
    /// Normalized allowlisted origins (`http://host[:port]` or `https://host[:port]`).
    /// Empty means enforce same-origin matching against the HTTP `Host` header.
    pub allowed_origins: Vec<String>,
    /// Whether upgrades without an `Origin` header are accepted (non-browser clients).
    pub allow_missing_origin: bool,
}

impl Default for WsOriginPolicy {
    fn default() -> Self {
        Self {
            allowed_origins: Vec::new(),
            allow_missing_origin: true,
        }
    }
}

impl WsOriginPolicy {
    /// Creates a policy with explicit allowlisted origins, failing closed on any other origin.
    ///
    /// Invalid entries are preserved as-is so [`Self::validate`] rejects them explicitly
    /// instead of silently dropping misconfigurations.
    #[must_use]
    pub fn from_origins<I, S>(origins: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let allowed_origins = origins
            .into_iter()
            .map(|entry| {
                let raw = entry.as_ref().trim();
                normalize_origin(raw).unwrap_or_else(|| raw.to_owned())
            })
            .collect();
        Self {
            allowed_origins,
            allow_missing_origin: true,
        }
    }

    /// Parses a comma-separated origin allowlist (ignoring empty entries).
    #[must_use]
    pub fn from_csv(raw_csv: &str) -> Self {
        let entries = raw_csv
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty());
        Self::from_origins(entries)
    }

    /// Sets whether upgrades lacking an `Origin` header are permitted.
    #[must_use]
    pub const fn with_allow_missing_origin(mut self, allow: bool) -> Self {
        self.allow_missing_origin = allow;
        self
    }

    /// Validates that every configured entry in `allowed_origins` is a valid origin
    /// (rejects wildcards, paths, `null`, and non-HTTP(S) schemes).
    pub fn validate(&self) -> Result<(), String> {
        for entry in &self.allowed_origins {
            if normalize_origin(entry).is_none() {
                return Err(format!("invalid allowed websocket origin: {entry:?}"));
            }
        }
        Ok(())
    }

    /// Validates an HTTP upgrade request's `Origin` header against this policy.
    pub fn check_request(&self, req: &HttpRequest) -> Result<(), &'static str> {
        let Some(raw_origin) = req.header("origin") else {
            return if self.allow_missing_origin {
                Ok(())
            } else {
                Err("missing Origin header")
            };
        };
        let Some(normalized) = normalize_origin(raw_origin) else {
            return Err("invalid Origin header");
        };
        if !self.allowed_origins.is_empty() {
            let matched = self.allowed_origins.iter().any(|allowed| {
                normalize_origin(allowed)
                    .as_deref()
                    .is_some_and(|norm| norm == normalized)
            });
            return if matched {
                Ok(())
            } else {
                Err("websocket origin not allowed")
            };
        }
        // Empty explicit allowlist: require strict same-origin authority vs HTTP Host.
        let Some(raw_host) = req.header("host") else {
            return Err("missing Host header for Origin validation");
        };
        let Some(expected_host) = normalize_origin_host_for_scheme(&normalized, raw_host) else {
            return Err("websocket origin does not match Host header");
        };
        if origin_authority(&normalized) == Some(expected_host.as_str()) {
            Ok(())
        } else {
            Err("websocket origin does not match Host header")
        }
    }
}

/// Validates and normalizes an HTTP(S) origin string (`scheme://host[:port]`).
///
/// Rejects `null`, wildcards (`*`), paths, queries, fragments, userinfo, non-HTTP(S)
/// schemes, invalid ports, control bytes, commas, and internal whitespace. Strips
/// default ports (`:80` for `http`, `:443` for `https`).
#[must_use]
pub fn normalize_origin(raw: &str) -> Option<String> {
    if raw.bytes().any(|b| b < 0x20 || b == 0x7F || !b.is_ascii()) {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("null")
        || trimmed == "*"
        || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7F || b == b',')
    {
        return None;
    }
    let (scheme_raw, rest) = trimmed.split_once("://")?;
    let scheme = scheme_raw.to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "http" => 80u16,
        "https" => 443u16,
        _ => return None,
    };
    if rest.is_empty() || rest.contains(['/', '?', '#', '@', '\\']) {
        return None;
    }
    let (host, port) = split_and_validate_authority(rest)?;
    if let Some(p) = port
        && p != default_port
    {
        Some(format!("{scheme}://{host}:{p}"))
    } else {
        Some(format!("{scheme}://{host}"))
    }
}

fn origin_authority(normalized_origin: &str) -> Option<&str> {
    normalized_origin.split_once("://").map(|(_, auth)| auth)
}

fn normalize_origin_host_for_scheme(normalized_origin: &str, raw_host: &str) -> Option<String> {
    let (scheme, _) = normalized_origin.split_once("://")?;
    let default_port = match scheme {
        "http" => 80u16,
        "https" => 443u16,
        _ => return None,
    };
    if raw_host
        .bytes()
        .any(|b| b < 0x20 || b == 0x7F || !b.is_ascii())
    {
        return None;
    }
    let trimmed = raw_host.trim();
    if trimmed.is_empty()
        || trimmed.bytes().any(|b| {
            b <= 0x20
                || b == 0x7F
                || b == b','
                || b == b'/'
                || b == b'@'
                || b == b'?'
                || b == b'#'
                || b == b'\\'
        })
    {
        return None;
    }
    let (host, port) = split_and_validate_authority(trimmed)?;
    if let Some(p) = port
        && p != default_port
    {
        Some(format!("{host}:{p}"))
    } else {
        Some(host)
    }
}

fn split_and_validate_authority(authority: &str) -> Option<(String, Option<u16>)> {
    if authority.starts_with('[') {
        let close = authority.find(']')?;
        let host = &authority[..=close];
        let inner = &authority[1..close];
        if inner.is_empty()
            || !inner
                .bytes()
                .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
        {
            return None;
        }
        let tail = &authority[close + 1..];
        let port = if tail.is_empty() {
            None
        } else {
            let port_str = tail.strip_prefix(':')?;
            Some(parse_nonzero_port(port_str)?)
        };
        return Some((host.to_ascii_lowercase(), port));
    }

    let (host, port_opt) = match authority.split_once(':') {
        Some((h, p)) => {
            if p.contains(':') {
                return None;
            }
            (h, Some(parse_nonzero_port(p)?))
        }
        None => (authority, None),
    };
    if host.is_empty()
        || host.contains('*')
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains("..")
    {
        return None;
    }
    Some((host.to_ascii_lowercase(), port_opt))
}

fn parse_nonzero_port(raw: &str) -> Option<u16> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let port: u16 = raw.parse().ok()?;
    (port != 0).then_some(port)
}

/// Validates an HTTP/1.1 WebSocket upgrade request against both RFC 6455 and the
/// default [`WsOriginPolicy`], returning `Sec-WebSocket-Accept`.
pub fn validate_ws_upgrade(req: &HttpRequest) -> Result<String, &'static str> {
    validate_ws_upgrade_with_policy(req, &WsOriginPolicy::default()).map_err(|err| match err {
        WsUpgradeError::BadRequest(msg) | WsUpgradeError::Forbidden(msg) => msg,
    })
}

/// Validates an HTTP/1.1 WebSocket upgrade request with an explicit [`WsOriginPolicy`],
/// returning `Sec-WebSocket-Accept` or a status-tagged [`WsUpgradeError`].
pub fn validate_ws_upgrade_with_policy(
    req: &HttpRequest,
    origin_policy: &WsOriginPolicy,
) -> Result<String, WsUpgradeError> {
    if req.method != "GET" {
        return Err(WsUpgradeError::BadRequest(
            "websocket upgrade requires GET method",
        ));
    }
    if req.path_without_query() != "/ws" {
        return Err(WsUpgradeError::BadRequest("websocket endpoint not found"));
    }
    if !req.header_equals_ignore_ascii_case("upgrade", "websocket") {
        return Err(WsUpgradeError::BadRequest(
            "missing or invalid Upgrade: websocket header",
        ));
    }
    if !req.header_contains_token_ignore_ascii_case("connection", "upgrade") {
        return Err(WsUpgradeError::BadRequest(
            "missing Connection: Upgrade token",
        ));
    }
    if !req.header_equals_ignore_ascii_case("sec-websocket-version", "13") {
        return Err(WsUpgradeError::BadRequest(
            "unsupported Sec-WebSocket-Version; expected 13",
        ));
    }
    let Some(key) = req.header("sec-websocket-key") else {
        return Err(WsUpgradeError::BadRequest(
            "missing Sec-WebSocket-Key header",
        ));
    };
    let trimmed = key.trim();
    if trimmed.is_empty() || trimmed.len() > 128 || trimmed.contains(['\r', '\n']) {
        return Err(WsUpgradeError::BadRequest(
            "invalid Sec-WebSocket-Key header",
        ));
    }
    origin_policy
        .check_request(req)
        .map_err(WsUpgradeError::Forbidden)?;
    Ok(compute_websocket_accept(trimmed))
}

/// Attempts to decode and remove the next complete RFC 6455 frame from `buf`.
///
/// Fails closed before waiting for oversized payload bytes so malicious length
/// headers cannot trigger unbounded allocations.
pub fn try_pop_ws_frame(
    buf: &mut Vec<u8>,
    expect_masked: bool,
    max_payload_bytes: usize,
) -> Result<Option<WsFrame>, WsFrameError> {
    if buf.len() < 2 {
        return Ok(None);
    }

    let b0 = buf[0];
    let b1 = buf[1];
    let fin = (b0 & 0x80) != 0;
    let rsv = (b0 & 0x70) >> 4;
    if rsv != 0 {
        return Err(WsFrameError::ReservedBitsSet { rsv });
    }

    let opcode = WsOpcode::from_u8(b0 & 0x0F)?;
    let masked = (b1 & 0x80) != 0;
    if masked != expect_masked {
        return Err(WsFrameError::MaskingViolation {
            expected: expect_masked,
            actual: masked,
        });
    }

    let len_code = b1 & 0x7F;
    if opcode.is_control() {
        if !fin {
            return Err(WsFrameError::FragmentedControlFrame);
        }
        if len_code > 125 {
            return Err(WsFrameError::ControlPayloadTooLarge {
                actual: usize::from(len_code),
            });
        }
    }

    let (payload_len, ext_len_bytes): (u64, usize) = match len_code {
        0..=125 => (u64::from(len_code), 0),
        126 => {
            if buf.len() < 4 {
                return Ok(None);
            }
            let len = u64::from(u16::from_be_bytes([buf[2], buf[3]]));
            if len < 126 {
                return Err(WsFrameError::InvalidLengthEncoding);
            }
            (len, 2)
        }
        127 => {
            if buf.len() < 10 {
                return Ok(None);
            }
            let len = u64::from_be_bytes([
                buf[2], buf[3], buf[4], buf[5], buf[6], buf[7], buf[8], buf[9],
            ]);
            if (len >> 63) != 0 || len <= u64::from(u16::MAX) {
                return Err(WsFrameError::InvalidLengthEncoding);
            }
            (len, 8)
        }
        _ => return Err(WsFrameError::InvalidLengthEncoding),
    };

    let effective_max = max_payload_bytes.min(MAX_WS_FRAME_BYTES);
    if payload_len > effective_max as u64 {
        return Err(WsFrameError::PayloadTooLarge {
            actual: payload_len,
            max: effective_max,
        });
    }

    let mask_bytes = if masked { 4 } else { 0 };
    let header_len = 2 + ext_len_bytes + mask_bytes;
    let payload_len_usize =
        usize::try_from(payload_len).map_err(|_overflow| WsFrameError::PayloadTooLarge {
            actual: payload_len,
            max: effective_max,
        })?;
    let total_len =
        header_len
            .checked_add(payload_len_usize)
            .ok_or(WsFrameError::PayloadTooLarge {
                actual: payload_len,
                max: effective_max,
            })?;

    if buf.len() < total_len {
        return Ok(None);
    }

    let mut payload = buf[header_len..total_len].to_vec();
    if masked {
        let mask_start = 2 + ext_len_bytes;
        let mask_key = [
            buf[mask_start],
            buf[mask_start + 1],
            buf[mask_start + 2],
            buf[mask_start + 3],
        ];
        for (i, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask_key[i & 3];
        }
    }

    let _ = buf.drain(..total_len);
    Ok(Some(WsFrame {
        fin,
        opcode,
        payload,
    }))
}

/// Encodes a single RFC 6455 frame into a byte vector.
///
/// Server-to-client frames MUST pass `mask_key: None`.
/// Client-to-server frames (including tests) pass `mask_key: Some([..])`.
#[must_use]
pub fn encode_ws_frame(opcode: WsOpcode, payload: &[u8], mask_key: Option<[u8; 4]>) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(0x80 | (opcode as u8));

    let mask_bit = if mask_key.is_some() { 0x80 } else { 0x00 };
    let len = payload.len();
    if len <= 125 {
        out.push(mask_bit | (len as u8));
    } else if len <= usize::from(u16::MAX) {
        out.push(mask_bit | 126);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(mask_bit | 127);
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }

    if let Some(key) = mask_key {
        out.extend_from_slice(&key);
        for (i, &byte) in payload.iter().enumerate() {
            out.push(byte ^ key[i & 3]);
        }
    } else {
        out.extend_from_slice(payload);
    }

    out
}

/// Encodes and writes an RFC 6455 frame to `writer`.
pub fn write_ws_frame(
    writer: &mut impl Write,
    opcode: WsOpcode,
    payload: &[u8],
    mask_key: Option<[u8; 4]>,
) -> std::io::Result<()> {
    let frame = encode_ws_frame(opcode, payload, mask_key);
    writer.write_all(&frame)?;
    writer.flush()
}

/// Builds a Close frame payload containing a 2-byte big-endian status code and optional reason.
#[must_use]
pub fn encode_close_payload(code: u16, reason: &str) -> Vec<u8> {
    let max_reason = MAX_CONTROL_PAYLOAD_BYTES - 2;
    let reason_bytes = reason.as_bytes();
    let mut end = reason_bytes.len().min(max_reason);
    while end > 0 && !reason.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = Vec::with_capacity(2 + end);
    out.extend_from_slice(&code.to_be_bytes());
    out.extend_from_slice(&reason_bytes[..end]);
    out
}
