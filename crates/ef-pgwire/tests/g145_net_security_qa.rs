#![forbid(unsafe_code)]

use ef_pgwire::PgConnectionConfig;
use ef_pgwire::crypto::ScramSha256Client;

#[test]
fn pgwire_scram_rejects_mandatory_ext_and_out_of_bounds_params() {
    let mut c1 = ScramSha256Client::new("user", "pencil", "fyko+d2lbbFgONRv9qkxdawL".to_owned());
    let _first = c1.client_first_message();
    assert!(
        c1.process_server_first("m=ext,r=fyko+d2lbbFgONRv9qkxdawLext,s=QSXCR+Q6sek8bf92,i=4096")
            .is_err()
    );

    let mut c2 = ScramSha256Client::new("user", "pencil", "fyko+d2lbbFgONRv9qkxdawL".to_owned());
    let _ = c2.client_first_message();
    assert!(
        c2.process_server_first("r=fyko+d2lbbFgONRv9qkxdawLext,s=QSXCR+Q6sek8bf92,i=0")
            .is_err()
    );

    let mut c3 = ScramSha256Client::new("user", "pencil", "fyko+d2lbbFgONRv9qkxdawL".to_owned());
    let _ = c3.client_first_message();
    assert!(
        c3.process_server_first("r=fyko+d2lbbFgONRv9qkxdawLext,s=QSXCR+Q6sek8bf92,i=1000001")
            .is_err()
    );

    let mut c4 = ScramSha256Client::new("user", "pencil", "fyko+d2lbbFgONRv9qkxdawL".to_owned());
    let _ = c4.client_first_message();
    assert!(
        c4.process_server_first("r=wrongprefixext,s=QSXCR+Q6sek8bf92,i=4096")
            .is_err()
    );
}

#[test]
fn pgwire_url_parser_rejects_control_chars_and_zero_port() {
    assert!(PgConnectionConfig::parse_url("postgres://u:p@127.0.0.1:5432/db").is_ok());
    assert!(PgConnectionConfig::parse_url("postgres://u:p@127.0.0.1:0/db").is_err());
    assert!(PgConnectionConfig::parse_url("postgres://u%00:p@127.0.0.1:5432/db").is_err());
    assert!(PgConnectionConfig::parse_url("postgres://u:p@127.0.0.1:5432/db%00").is_err());
    assert!(PgConnectionConfig::parse_url("postgres://u:p@127.0.0.1\u{0085}:5432/db").is_err());
}
