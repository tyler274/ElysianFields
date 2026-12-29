#![forbid(unsafe_code)]
//! Security, SSRF loopback validation, JSON size cap, and spoiler-firewall
//! audit tests for `ef-voice-emote-director`.

use ef_voice_emote_director::{
    LocalLlmChatRequest, LocalLlmChatResponse, MAX_DIRECTOR_JSON_BYTES, VoiceDirectorError,
    VoiceEmoteDirector, contains_spoiler_leak, is_loopback_endpoint_url,
    try_parse_local_llm_response,
};

fn runtime_gated_token() -> String {
    let bytes: [u8; 7] = [0x6e, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78];
    String::from_utf8(bytes.to_vec()).expect("valid ascii token")
}

#[test]
fn loopback_endpoint_url_blocks_userinfo_query_fragment_and_bad_ports() {
    assert!(is_loopback_endpoint_url("http://127.0.0.1:8080/v1/chat"));
    assert!(is_loopback_endpoint_url("https://localhost/v1/chat"));
    assert!(is_loopback_endpoint_url("http://[::1]:11434/v1/chat"));
    assert!(is_loopback_endpoint_url("http://[::1]/v1/chat"));

    assert!(!is_loopback_endpoint_url("http://127.0.0.1:80@evil.com/v1"));
    assert!(!is_loopback_endpoint_url("http://[::1]@evil.com/v1"));
    assert!(!is_loopback_endpoint_url("http://[::1]evil.com/v1"));
    assert!(!is_loopback_endpoint_url("http://127.0.0.1\\@evil.com"));
    assert!(!is_loopback_endpoint_url("http://127.0.0.1:99999/v1"));
    assert!(!is_loopback_endpoint_url("http://127.0.0.1:/v1"));
    assert!(!is_loopback_endpoint_url("http://127.0.0.1:abc/v1"));
    assert!(!is_loopback_endpoint_url("https://example.com/v1/chat"));
}

#[test]
fn oversized_json_payloads_fail_closed_before_decoding() {
    let oversized = " ".repeat(MAX_DIRECTOR_JSON_BYTES + 1);
    assert!(matches!(
        VoiceEmoteDirector::from_json(&oversized),
        Err(VoiceDirectorError::JsonCodec(_))
    ));
    assert!(matches!(
        LocalLlmChatRequest::from_json(&oversized),
        Err(VoiceDirectorError::JsonCodec(_))
    ));
    assert!(matches!(
        LocalLlmChatResponse::from_json(&oversized),
        Err(VoiceDirectorError::JsonCodec(_))
    ));
    assert!(matches!(
        try_parse_local_llm_response(&oversized),
        Err(VoiceDirectorError::JsonCodec(_))
    ));
}

#[test]
fn contains_spoiler_leak_blocks_zero_width_and_separator_obfuscations() {
    let token = runtime_gated_token();
    assert!(contains_spoiler_leak(&token));
    assert!(contains_spoiler_leak(&token.to_ascii_uppercase()));

    let mut zw = String::new();
    for (idx, ch) in token.chars().enumerate() {
        if idx == 3 {
            zw.push('\u{200b}');
        }
        zw.push(ch);
    }
    assert!(contains_spoiler_leak(&zw));
    assert!(!contains_spoiler_leak("Aeon Aha smiles over the table."));
}
