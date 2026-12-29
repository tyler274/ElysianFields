//! CLI smoke tests for `--serve-web` and `--web-root` backed by `WsMultiplayerGateway`.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ef-game-app"))
}

#[test]
fn serve_web_rejects_web_root_without_serve_web() {
    let output = bin()
        .args(["--web-root", "/tmp"])
        .output()
        .expect("run ef-game-app");
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn serve_web_rejects_invalid_socket_addr() {
    let output = bin()
        .args(["--serve-web", "not-an-addr"])
        .output()
        .expect("run ef-game-app");
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn serve_web_serves_coop_coep_csp_headers_and_health() {
    let temp_dir: PathBuf =
        std::env::temp_dir().join(format!("ef_g65_web_root_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).expect("create temp web root");
    fs::write(
        temp_dir.join("index.html"),
        "<!doctype html><title>EF WASM</title>",
    )
    .expect("write index.html");

    let mut child = bin()
        .args([
            "--serve-web",
            "127.0.0.1:0",
            "--web-root",
            temp_dir.to_str().expect("utf8 path"),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn --serve-web");

    let stdout = child.stdout.take().expect("stdout");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    reader.read_line(&mut line).expect("read startup line");
    assert!(
        line.contains("serving WASM web bundle"),
        "unexpected startup line: {line}"
    );

    // Extract bound addr after "on " and before " ->"
    let addr = line
        .split(" on ")
        .nth(1)
        .and_then(|s| s.split(" ->").next())
        .expect("extract gateway addr")
        .trim();

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut response = String::new();
    while Instant::now() < deadline {
        if let Ok(mut stream) = TcpStream::connect(addr) {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = stream.write_all(
                b"GET /index.html HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
            );
            let _ = stream.read_to_string(&mut response);
            if !response.is_empty() {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(25));
    }

    let _ = child.kill();
    let _ = child.wait();
    let _ = fs::remove_dir_all(&temp_dir);

    let lower = response.to_ascii_lowercase();
    assert!(lower.contains("200 ok"), "unexpected response: {response}");
    assert!(lower.contains("cross-origin-opener-policy: same-origin"));
    assert!(lower.contains("cross-origin-embedder-policy: require-corp"));
    assert!(lower.contains("content-security-policy:"));
    assert!(response.contains("EF WASM"));
}
