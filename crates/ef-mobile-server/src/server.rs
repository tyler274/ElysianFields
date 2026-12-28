//! Native HTTP/1.1 TCP server hosting [`MobileService`].

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ef_core::{
    AccessLogRingBuffer, DEFAULT_ACCESS_LOG_CAPACITY, HttpRequestId, REQUEST_ID_HEADER,
    ShutdownSignal, ZeroPhiAccessEvent, ZeroPhiRouteTemplate,
};

use crate::http::{MOBILE_MAX_BODY_BYTES, MobileHttpMethod, MobileHttpRequest, MobileHttpResponse};
use crate::service::MobileService;

pub struct TcpMobileServer {
    addr: SocketAddr,
    shutdown: ShutdownSignal,
    service: Arc<Mutex<MobileService>>,
    access_logs: AccessLogRingBuffer,
    accept_thread: Option<JoinHandle<()>>,
}

impl TcpMobileServer {
    pub fn bind(bind_addr: &str, service: MobileService) -> std::io::Result<Self> {
        Self::bind_with_shutdown(bind_addr, service, ShutdownSignal::new())
    }

    /// Binds a real TCP listener on `bind_addr` controlled by a caller-supplied [`ShutdownSignal`].
    pub fn bind_with_shutdown(
        bind_addr: &str,
        service: MobileService,
        shutdown: ShutdownSignal,
    ) -> std::io::Result<Self> {
        let listener = TcpListener::bind(bind_addr)?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let shared = Arc::new(Mutex::new(service));
        let access_logs = AccessLogRingBuffer::from_env(DEFAULT_ACCESS_LOG_CAPACITY);

        let flag = shutdown.clone();
        let svc = Arc::clone(&shared);
        let logs = access_logs.clone();
        let accept_thread = thread::spawn(move || {
            while !flag.is_triggered() {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        if flag.is_triggered() {
                            break;
                        }
                        handle_conn(stream, &svc, &logs);
                    }
                    Err(err) if err.kind() == ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => {
                        thread::sleep(Duration::from_millis(5));
                    }
                }
            }
        });

        Ok(Self {
            addr,
            shutdown,
            service: shared,
            access_logs,
            accept_thread: Some(accept_thread),
        })
    }

    #[must_use]
    pub const fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    #[must_use]
    pub fn service(&self) -> Arc<Mutex<MobileService>> {
        Arc::clone(&self.service)
    }

    /// Returns a cloneable [`ShutdownSignal`] that gracefully stops this server's accept loop.
    #[must_use]
    pub fn shutdown_signal(&self) -> ShutdownSignal {
        self.shutdown.clone()
    }

    /// Returns a snapshot of recorded zero-PHI structured JSON access events.
    #[must_use]
    pub fn access_logs(&self) -> Vec<ZeroPhiAccessEvent> {
        self.access_logs.snapshot()
    }

    /// Returns `true` while the accept thread is still running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.accept_thread
            .as_ref()
            .is_some_and(|handle| !handle.is_finished())
    }

    pub fn shutdown(mut self) {
        self.shutdown.trigger();
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for TcpMobileServer {
    fn drop(&mut self) {
        self.shutdown.trigger();
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
    }
}

fn handle_conn(
    mut stream: TcpStream,
    service: &Arc<Mutex<MobileService>>,
    access_logs: &AccessLogRingBuffer,
) {
    let started = Instant::now();
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let mut resp = match parse_request(&stream) {
        Ok(Some(req)) => {
            let incoming_id = req.header(REQUEST_ID_HEADER).map(str::to_owned);
            let method_label = req.method.as_str().to_owned();
            let raw_target = req.target.clone();
            let mut resp = match service.lock() {
                Ok(mut guard) => guard.handle_request(&req),
                Err(_) => {
                    MobileHttpResponse::json(500, &serde_json::json!({ "error": "lock_poisoned" }))
                }
            };
            let request_id = resp
                .header(REQUEST_ID_HEADER)
                .and_then(HttpRequestId::parse)
                .unwrap_or_else(|| {
                    let id = HttpRequestId::parse_or_generate(incoming_id.as_deref(), "mobile");
                    resp.set_header(REQUEST_ID_HEADER, id.as_str());
                    id
                });
            let status = resp.status;
            let timestamp_secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let latency_us = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
            access_logs.record(ZeroPhiAccessEvent {
                timestamp_secs,
                service: "ef-mobile-server".to_owned(),
                request_id,
                method: method_label,
                route_template: ZeroPhiRouteTemplate::from_target(&raw_target),
                status,
                latency_us,
            });
            resp
        }
        Ok(None) => return,
        Err(err_resp) => err_resp,
    };
    if resp.header(REQUEST_ID_HEADER).is_none() {
        let id = HttpRequestId::parse_or_generate(None, "mobile");
        resp.set_header(REQUEST_ID_HEADER, id.as_str());
    }

    let _ = stream.write_all(&resp.to_http1_bytes());
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Write);
}

const MAX_HEADER_LINE_BYTES: usize = 16 * 1024;
const MAX_HEADER_COUNT: usize = 128;

fn read_bounded_line<R: BufRead>(reader: &mut R, max_bytes: usize) -> Option<Result<String, ()>> {
    let mut line = String::new();
    let mut handle = reader.by_ref().take((max_bytes + 1) as u64);
    let n = handle.read_line(&mut line).ok()?;
    if n == 0 {
        return None;
    }
    if line.len() > max_bytes {
        return Some(Err(()));
    }
    Some(Ok(line))
}

fn parse_request(stream: &TcpStream) -> Result<Option<MobileHttpRequest>, MobileHttpResponse> {
    let cloned = match stream.try_clone() {
        Ok(c) => c,
        Err(_) => return Ok(None),
    };
    let mut reader = BufReader::new(cloned);
    let line = match read_bounded_line(&mut reader, MAX_HEADER_LINE_BYTES) {
        Some(Ok(l)) => l,
        Some(Err(())) => {
            return Err(MobileHttpResponse::bad_request("request line too large"));
        }
        None => return Ok(None),
    };
    let mut parts = line.trim_end_matches(['\r', '\n']).split_whitespace();
    let Some(method_raw) = parts.next() else {
        return Ok(None);
    };
    let Some(method) = MobileHttpMethod::parse(method_raw) else {
        return Err(MobileHttpResponse::method_not_allowed());
    };
    let Some(target) = parts.next().map(str::to_owned) else {
        return Err(MobileHttpResponse::bad_request("missing request target"));
    };

    let mut headers = BTreeMap::new();
    let mut content_length: Option<usize> = None;
    loop {
        let h = match read_bounded_line(&mut reader, MAX_HEADER_LINE_BYTES) {
            Some(Ok(l)) => l,
            Some(Err(())) => {
                return Err(MobileHttpResponse::bad_request("header line too large"));
            }
            None => break,
        };
        let trimmed = h.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if headers.len() >= MAX_HEADER_COUNT {
            return Err(MobileHttpResponse::bad_request("too many headers"));
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_owned();
            if key == "content-length" {
                if val.is_empty() || !val.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(MobileHttpResponse::bad_request("invalid content-length"));
                }
                let parsed = match val.parse::<usize>() {
                    Ok(n) => n,
                    Err(err) => {
                        return Err(MobileHttpResponse::bad_request(format!(
                            "invalid content-length: {err}"
                        )));
                    }
                };
                if let Some(prev) = content_length
                    && prev != parsed
                {
                    return Err(MobileHttpResponse::bad_request(
                        "conflicting content-length",
                    ));
                }
                content_length = Some(parsed);
            }
            headers.insert(key, val);
        }
    }

    let len = content_length.unwrap_or(0);
    if len > MOBILE_MAX_BODY_BYTES {
        return Err(MobileHttpResponse::json(
            413,
            &serde_json::json!({
                "error": "payload_too_large",
                "max_bytes": MOBILE_MAX_BODY_BYTES,
            }),
        ));
    }
    let mut body = vec![0u8; len];
    if len > 0 && reader.read_exact(&mut body).is_err() {
        return Err(MobileHttpResponse::bad_request("incomplete request body"));
    }

    Ok(Some(MobileHttpRequest {
        method,
        target,
        headers,
        body,
    }))
}
