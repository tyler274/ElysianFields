//! Hardened HTTP/1.1 request parser, static WASM bundle resolver, security headers,
//! and `/healthz` JSON response helpers.

use std::collections::BTreeMap;
use std::fs;
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

/// Maximum permitted HTTP request header block size (16 KiB).
pub const MAX_HTTP_HEADER_BYTES: usize = 16 * 1024;

/// Required Cross-Origin-Opener-Policy header for WASM shared memory / isolation.
pub const COOP_HEADER: &str = "same-origin";

/// Required Cross-Origin-Embedder-Policy header for WASM shared memory / isolation.
pub const COEP_HEADER: &str = "require-corp";

/// Required MIME sniffing protection header.
pub const NOSNIFF_HEADER: &str = "nosniff";

/// Strict Content-Security-Policy allowing `'self'`, `'wasm-unsafe-eval'`, and `ws:`/`wss:`.
pub const GATEWAY_CSP_HEADER: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; connect-src 'self' ws: wss:; frame-ancestors 'none'";

/// Parsed HTTP/1.1 request head (without body).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    /// Uppercase HTTP method (e.g. `"GET"`, `"HEAD"`).
    pub method: String,
    /// Raw request target including optional query string.
    pub target: String,
    /// HTTP version string (e.g. `"HTTP/1.1"`).
    pub version: String,
    /// Lowercase header map.
    pub headers: BTreeMap<String, String>,
}

impl HttpRequest {
    /// Returns the path portion of `target` before any `?` query or `#` fragment.
    #[must_use]
    pub fn path_without_query(&self) -> &str {
        let without_frag = self
            .target
            .split('#')
            .next()
            .unwrap_or(self.target.as_str());
        without_frag.split('?').next().unwrap_or(without_frag)
    }

    /// Looks up a header value by ASCII case-insensitive name.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }

    /// Checks whether a header equals `expected` ASCII case-insensitively.
    #[must_use]
    pub fn header_equals_ignore_ascii_case(&self, name: &str, expected: &str) -> bool {
        self.header(name)
            .is_some_and(|v| v.trim().eq_ignore_ascii_case(expected))
    }

    /// Checks whether a comma-separated header contains `token` ASCII case-insensitively.
    #[must_use]
    pub fn header_contains_token_ignore_ascii_case(&self, name: &str, token: &str) -> bool {
        self.header(name).is_some_and(|v| {
            v.split(',')
                .any(|part| part.trim().eq_ignore_ascii_case(token))
        })
    }
}

/// Parses an HTTP/1.1 request head from `buf` if `\r\n\r\n` has arrived.
///
/// Returns `Ok(None)` when more bytes are needed. Rejects oversized or malformed heads.
pub fn parse_http_request(
    buf: &mut Vec<u8>,
    max_header_bytes: usize,
) -> Result<Option<(HttpRequest, Vec<u8>)>, &'static str> {
    let header_end = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|pos| pos + 4);

    let Some(end_idx) = header_end else {
        if buf.len() > max_header_bytes {
            return Err("http headers exceed limit");
        }
        return Ok(None);
    };

    if end_idx > max_header_bytes {
        return Err("http headers exceed limit");
    }

    let head_bytes = &buf[..end_idx - 4];
    if head_bytes
        .iter()
        .any(|&b| (b < 0x20 && b != b'\r' && b != b'\n' && b != b'\t') || b == 0x7F)
    {
        return Err("control character in http headers");
    }
    let head_str = std::str::from_utf8(head_bytes).map_err(|_utf8| "invalid utf-8 in headers")?;
    let mut lines = head_str.split("\r\n");

    let request_line = lines.next().ok_or("empty http request")?;
    if request_line.contains(['\r', '\n']) {
        return Err("crlf in http request line");
    }
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or("missing http method")?
        .to_ascii_uppercase();
    let target = parts.next().ok_or("missing http target")?.to_string();
    let version = parts.next().ok_or("missing http version")?.to_string();
    if parts.next().is_some() {
        return Err("malformed http request line");
    }
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err("unsupported http version");
    }

    let mut headers = BTreeMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (name, value) = line.split_once(':').ok_or("malformed http header")?;
        if name.contains(['\r', '\n']) || value.contains(['\r', '\n']) {
            return Err("crlf in http header");
        }
        let key = name.trim().to_ascii_lowercase();
        if key.is_empty() {
            return Err("empty header name");
        }
        let val = value.trim().to_string();
        headers
            .entry(key)
            .and_modify(|existing: &mut String| {
                existing.push_str(", ");
                existing.push_str(&val);
            })
            .or_insert(val);
    }

    let remainder = buf[end_idx..].to_vec();
    buf.clear();

    Ok(Some((
        HttpRequest {
            method,
            target,
            version,
            headers,
        },
        remainder,
    )))
}

/// Outbound HTTP/1.1 response builder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    /// Numeric HTTP status code (e.g. `200`, `403`, `404`).
    pub status: u16,
    /// HTTP reason phrase.
    pub reason: &'static str,
    /// Ordered `(name, value)` headers.
    pub headers: Vec<(String, String)>,
    /// Response body bytes (omitted on wire when `head_only` is true).
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// Builds a response pre-populated with all mandatory web-delivery security headers.
    #[must_use]
    pub fn with_security_headers(
        status: u16,
        reason: &'static str,
        content_type: &str,
        body: Vec<u8>,
    ) -> Self {
        let mut headers = security_headers();
        headers.push(("Content-Type".to_string(), content_type.to_string()));
        headers.push(("Content-Length".to_string(), body.len().to_string()));
        headers.push(("Connection".to_string(), "close".to_string()));
        Self {
            status,
            reason,
            headers,
            body,
        }
    }

    /// Serializes this response to HTTP/1.1 wire bytes.
    #[must_use]
    pub fn to_bytes(&self, head_only: bool) -> Vec<u8> {
        let mut out = Vec::with_capacity(256 + if head_only { 0 } else { self.body.len() });
        let status_line = format!("HTTP/1.1 {} {}\r\n", self.status, self.reason);
        out.extend_from_slice(status_line.as_bytes());
        for (name, value) in &self.headers {
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(b": ");
            out.extend_from_slice(value.as_bytes());
            out.extend_from_slice(b"\r\n");
        }
        out.extend_from_slice(b"\r\n");
        if !head_only {
            out.extend_from_slice(&self.body);
        }
        out
    }
}

/// Returns the mandatory security headers for static WASM and health responses.
#[must_use]
pub fn security_headers() -> Vec<(String, String)> {
    vec![
        (
            "Cross-Origin-Opener-Policy".to_string(),
            COOP_HEADER.to_string(),
        ),
        (
            "Cross-Origin-Embedder-Policy".to_string(),
            COEP_HEADER.to_string(),
        ),
        (
            "X-Content-Type-Options".to_string(),
            NOSNIFF_HEADER.to_string(),
        ),
        (
            "Content-Security-Policy".to_string(),
            GATEWAY_CSP_HEADER.to_string(),
        ),
    ]
}

/// Maps supported static web extensions to exact MIME types.
#[must_use]
pub fn content_type_for_extension(ext: &str) -> Option<&'static str> {
    match ext.to_ascii_lowercase().as_str() {
        "html" | "htm" => Some("text/html; charset=utf-8"),
        "js" | "mjs" => Some("application/javascript; charset=utf-8"),
        "wasm" => Some("application/wasm"),
        "css" => Some("text/css; charset=utf-8"),
        "json" => Some("application/json; charset=utf-8"),
        "svg" => Some("image/svg+xml"),
        "png" => Some("image/png"),
        _ => None,
    }
}

/// Validated static file ready to read and serve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedStaticFile {
    /// Canonical filesystem path proven to reside inside `web_root` without symlinks.
    pub path: PathBuf,
    /// Exact MIME type header value.
    pub content_type: &'static str,
}

/// Failure modes for static asset path validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticResolveError {
    /// Path attempted directory traversal, symlink escape, or invalid encoding.
    Forbidden,
    /// Target file does not exist or has an unsupported extension.
    NotFound,
}

/// Default relative base URL used when `EF_DOWNLOADS_BASE_URL` is unset or invalid.
pub const DEFAULT_DOWNLOADS_BASE_URL: &str = "/downloads/files";

/// Single platform release artifact exposed by `/api/downloads/manifest.json` and `/downloads`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DownloadArtifact {
    pub platform: &'static str,
    pub label: &'static str,
    pub file_name: &'static str,
    pub url: String,
    pub sha256_placeholder: &'static str,
}

/// Multi-platform release catalog payload for Cloud Run / GCS download delivery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DownloadsManifest {
    pub schema_version: &'static str,
    pub base_url: String,
    pub artifacts: Vec<DownloadArtifact>,
}

#[derive(Serialize)]
struct HealthPayload {
    status: &'static str,
    upstream_tcp: String,
    active_ws_clients: usize,
}

#[derive(Serialize)]
struct ReadyPayload {
    status: &'static str,
    ready: bool,
    upstream_tcp: String,
    active_ws_clients: usize,
}

/// Validates a downloads base URL, allowing only `https://` or relative `/...` paths
/// and rejecting traversal (`..`), percent-encoded traversal/NUL/double-encoding,
/// backslashes, null bytes, authority userinfo/delimiters, and dangerous schemes.
pub fn validate_download_base_url(raw: &str) -> Result<String, &'static str> {
    if raw.bytes().any(|b| b < 0x20 || b == 0x7F || !b.is_ascii()) {
        return Err("downloads base URL contains forbidden sequence");
    }
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("downloads base URL is empty");
    }
    if trimmed
        .bytes()
        .any(|b| b <= 0x20 || b == 0x7F || !b.is_ascii())
        || trimmed.contains('\\')
        || trimmed.contains("..")
    {
        return Err("downloads base URL contains forbidden sequence");
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
        || lower.contains("%00")
        || lower.contains("%25")
        || lower.contains("%3a")
        || lower.contains("%40")
    {
        return Err("downloads base URL contains forbidden percent-encoding");
    }
    if lower.starts_with("javascript:")
        || lower.starts_with("data:")
        || lower.starts_with("file:")
        || lower.starts_with("vbscript:")
    {
        return Err("downloads base URL scheme is forbidden");
    }
    if lower.starts_with("https://") {
        let after = &trimmed["https://".len()..];
        let authority = after.split('/').next().unwrap_or(after);
        if authority.is_empty() || authority.contains(['@', '?', '#']) {
            return Err("downloads base URL has invalid authority");
        }
        return Ok(trimmed.to_owned());
    }
    if trimmed.starts_with('/') && !trimmed.starts_with("//") {
        return Ok(trimmed.to_owned());
    }
    Err("downloads base URL must be https:// or single-slash relative path")
}

/// Formats the JSON payload returned by `GET /healthz`.
#[must_use]
pub fn build_health_json(upstream_tcp: SocketAddr, active_ws_clients: usize) -> String {
    let payload = HealthPayload {
        status: "ok",
        upstream_tcp: upstream_tcp.to_string(),
        active_ws_clients,
    };
    serde_json::to_string(&payload).unwrap_or_else(|_err| {
        r#"{"status":"ok","upstream_tcp":"","active_ws_clients":0}"#.to_string()
    })
}

/// Formats the JSON payload returned by `GET /readyz`.
#[must_use]
pub fn build_ready_json(upstream_tcp: SocketAddr, active_ws_clients: usize) -> String {
    let payload = ReadyPayload {
        status: "ready",
        ready: true,
        upstream_tcp: upstream_tcp.to_string(),
        active_ws_clients,
    };
    serde_json::to_string(&payload).unwrap_or_else(|_err| {
        r#"{"status":"ready","ready":true,"upstream_tcp":"","active_ws_clients":0}"#.to_string()
    })
}

/// Builds the multi-platform downloads manifest using `base_url_override` when valid,
/// falling back safely to [`DEFAULT_DOWNLOADS_BASE_URL`].
#[must_use]
pub fn build_downloads_manifest(base_url_override: Option<&str>) -> DownloadsManifest {
    let base_url = base_url_override
        .and_then(|raw| validate_download_base_url(raw).ok())
        .unwrap_or_else(|| DEFAULT_DOWNLOADS_BASE_URL.to_owned());

    let specs: [(&'static str, &'static str, &'static str); 6] = [
        (
            "wasm-web",
            "Browser WebAssembly Bundle",
            "elysian-fields-wasm-web.tar.gz",
        ),
        (
            "windows-x86_64",
            "Windows (x86_64)",
            "elysian-fields-windows-x86_64.zip",
        ),
        (
            "macos-arm64",
            "macOS (Apple Silicon arm64)",
            "elysian-fields-macos-arm64.tar.gz",
        ),
        (
            "macos-x86_64",
            "macOS (Intel x86_64)",
            "elysian-fields-macos-x86_64.tar.gz",
        ),
        (
            "linux-x86_64",
            "Linux (x86_64)",
            "elysian-fields-linux-x86_64.tar.gz",
        ),
        ("android-apk", "Android (APK)", "elysian-fields-android.apk"),
    ];

    let artifacts = specs
        .into_iter()
        .map(|(platform, label, file_name)| DownloadArtifact {
            platform,
            label,
            file_name,
            url: format!("{base_url}/{file_name}"),
            sha256_placeholder: "0000000000000000000000000000000000000000000000000000000000000000",
        })
        .collect();

    DownloadsManifest {
        schema_version: "1.0",
        base_url,
        artifacts,
    }
}

/// Serializes the multi-platform downloads manifest to JSON.
#[must_use]
pub fn build_downloads_manifest_json(base_url_override: Option<&str>) -> String {
    let manifest = build_downloads_manifest(base_url_override);
    serde_json::to_string(&manifest).unwrap_or_else(|_err| {
        r#"{"schema_version":"1.0","base_url":"/downloads/files","artifacts":[]}"#.to_owned()
    })
}

/// Renders a minimal pure-ASCII HTML release catalog page for `GET /downloads`.
#[must_use]
pub fn build_downloads_html(base_url_override: Option<&str>) -> String {
    let manifest = build_downloads_manifest(base_url_override);
    let mut out = String::new();
    out.push_str("<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\">");
    out.push_str("<title>Elysian Fields Downloads</title></head><body>");
    out.push_str("<h1>Elysian Fields Multi-Platform Downloads</h1>");
    out.push_str("<p>SHA-256 verification manifest: <a href=\"/api/downloads/manifest.json\">manifest.json</a></p><ul>");
    for item in &manifest.artifacts {
        out.push_str("<li><a href=\"");
        out.push_str(&escape_html_attr(&item.url));
        out.push_str("\">");
        out.push_str(item.label);
        out.push_str("</a> (<code>");
        out.push_str(item.file_name);
        out.push_str("</code>)</li>");
    }
    out.push_str("</ul></body></html>");
    out
}

fn escape_html_attr(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// Resolves a request path safely inside `web_root`, rejecting `..`, percent-encoded
/// traversal sequences, backslashes, null bytes, and symlinks anywhere along the path.
pub fn resolve_static_file(
    web_root: &Path,
    raw_path: &str,
) -> Result<ResolvedStaticFile, StaticResolveError> {
    let path_only = raw_path
        .split('#')
        .next()
        .unwrap_or(raw_path)
        .split('?')
        .next()
        .unwrap_or(raw_path);

    if !path_only.starts_with('/') {
        return Err(StaticResolveError::Forbidden);
    }

    let decoded = percent_decode_strict(path_only).ok_or(StaticResolveError::Forbidden)?;
    if decoded.contains('\0')
        || decoded.contains('\\')
        || decoded.chars().any(|c| {
            c.is_control()
                || matches!(
                    c,
                    '\u{00AD}'
                        | '\u{061C}'
                        | '\u{180E}'
                        | '\u{200B}'..='\u{200F}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2060}'..='\u{2069}'
                        | '\u{FEFF}'
                )
        })
    {
        return Err(StaticResolveError::Forbidden);
    }

    let mapped = if decoded == "/" {
        "index.html"
    } else if decoded == "/elysianfields" || decoded == "/elysianfields/" {
        "elysianfields/index.html"
    } else {
        decoded.trim_start_matches('/')
    };

    if mapped.is_empty() || mapped.ends_with('/') {
        return Err(StaticResolveError::Forbidden);
    }

    let rel_path = Path::new(mapped);
    let mut candidate = web_root.to_path_buf();
    for component in rel_path.components() {
        match component {
            Component::Normal(seg) => {
                candidate.push(seg);
                // Reject symlinks on every intermediate directory and the leaf file.
                let meta = match fs::symlink_metadata(&candidate) {
                    Ok(m) => m,
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                        return Err(StaticResolveError::NotFound);
                    }
                    Err(_err) => return Err(StaticResolveError::Forbidden),
                };
                if meta.file_type().is_symlink() {
                    return Err(StaticResolveError::Forbidden);
                }
            }
            Component::ParentDir
            | Component::CurDir
            | Component::RootDir
            | Component::Prefix(_) => {
                return Err(StaticResolveError::Forbidden);
            }
        }
    }

    let canon_root = fs::canonicalize(web_root).map_err(|_err| StaticResolveError::NotFound)?;
    let canon_target = fs::canonicalize(&candidate).map_err(|_err| StaticResolveError::NotFound)?;
    if !canon_target.starts_with(&canon_root) {
        return Err(StaticResolveError::Forbidden);
    }

    let meta = fs::metadata(&canon_target).map_err(|_err| StaticResolveError::NotFound)?;
    if !meta.is_file() {
        return Err(StaticResolveError::NotFound);
    }

    let ext = canon_target
        .extension()
        .and_then(|e| e.to_str())
        .ok_or(StaticResolveError::NotFound)?;
    let content_type = content_type_for_extension(ext).ok_or(StaticResolveError::NotFound)?;

    Ok(ResolvedStaticFile {
        path: canon_target,
        content_type,
    })
}

fn percent_decode_strict(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_value(bytes[i + 1])?;
            let lo = hex_value(bytes[i + 2])?;
            let decoded = (hi << 4) | lo;
            if decoded == 0 || decoded == b'\\' {
                return None;
            }
            out.push(decoded);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

const fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
