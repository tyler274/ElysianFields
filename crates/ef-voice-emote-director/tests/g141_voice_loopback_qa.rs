#![forbid(unsafe_code)]

use ef_voice_emote_director::is_loopback_endpoint_url;

#[test]
fn loopback_accepts_case_insensitive_localhost_and_valid_loopback_literals() {
    for url in [
        "http://localhost/v1/chat",
        "https://localhost/v1/chat",
        "http://LOCALHOST/v1/chat",
        "https://LOCALHOST:8443/v1/chat",
        "http://LocalHost:11434/v1/chat",
        "http://lOcAlHoSt:8080",
        "  http://LocalHost:8080/v1/chat  ",
        "http://127.0.0.1/v1/chat",
        "https://127.0.0.1:443/v1/chat",
        "http://127.0.0.1:65535/v1/chat",
        "http://[::1]/v1/chat",
        "https://[::1]:11434/v1/chat",
        "http://localhost?foo=bar",
        "http://localhost#frag",
    ] {
        assert!(
            is_loopback_endpoint_url(url),
            "expected valid loopback URL to be accepted: {url}"
        );
    }
}

#[test]
fn loopback_rejects_spoofed_hosts_userinfo_bad_ports_and_unbracketed_ipv6() {
    for url in [
        // Prefix/suffix spoofing around localhost (including mixed case).
        "http://localhost.evil.test/v1/chat",
        "http://LOCALHOST.evil.test:8080/v1/chat",
        "http://notlocalhost/v1/chat",
        "http://evil.localhost/v1/chat",
        "http://LocalHost123/v1/chat",
        "http://127.0.0.1.evil.test/v1/chat",
        "http://[::1]evil.test/v1/chat",
        // Userinfo / backslash confusion attacks.
        "http://localhost@evil.test/v1/chat",
        "http://LOCALHOST:8080@evil.test/v1/chat",
        "http://user:pass@localhost:8080/v1/chat",
        "http://127.0.0.1@evil.test/v1/chat",
        "http://[::1]@evil.test/v1/chat",
        "http://localhost\\@evil.test/v1/chat",
        // Invalid, signed, empty, multi-colon, or overflowing ports.
        "http://localhost:/v1/chat",
        "http://localhost:+80/v1/chat",
        "http://127.0.0.1:+8080/v1/chat",
        "http://[::1]:+11434/v1/chat",
        "http://localhost:65536/v1/chat",
        "http://localhost:99999/v1/chat",
        "http://localhost:abc/v1/chat",
        "http://localhost:80:80/v1/chat",
        // Unbracketed or malformed IPv6 literals.
        "http://::1/v1/chat",
        "http://::1:8080/v1/chat",
        "http://[::1/v1/chat",
        "http://[::1:8080]/v1/chat",
        "http://[::2]:8080/v1/chat",
        "http://[0:0:0:0:0:0:0:1]:8080/v1/chat",
        // Non-loopback hosts, empty authority, and non-HTTP(S) schemes.
        "",
        "http:///v1/chat",
        "https://example.com/v1/chat",
        "http://0.0.0.0:8080/v1/chat",
        "http://169.254.169.254/latest/meta-data",
        "ftp://localhost:8080/v1/chat",
        "ws://localhost:8080/v1/chat",
        "file:///etc/passwd",
        "localhost:8080/v1/chat",
    ] {
        assert!(
            !is_loopback_endpoint_url(url),
            "expected unsafe or non-loopback URL to be rejected: {url}"
        );
    }
}

#[test]
fn loopback_rejects_trailing_dot_and_alternate_ipv4_loopback_variants() {
    for url in [
        "http://localhost./v1/chat",
        "http://LOCALHOST.:8080/v1/chat",
        "http://127.0.0.2:8080/v1/chat",
        "http://127.1:8080/v1/chat",
        "http://2130706433:8080/v1/chat",
        "HTTP://localhost:8080/v1/chat",
        "HTTPS://localhost:8443/v1/chat",
    ] {
        assert!(
            !is_loopback_endpoint_url(url),
            "expected strict canonical loopback allowlist to reject: {url}"
        );
    }
}
