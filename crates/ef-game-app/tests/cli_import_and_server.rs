//! Integration tests for `--import-deck`, `--deck-format`, and `--dedicated-server` CLI modes.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use ef_commander_dedicated_server::{DedicatedServerClient, DedicatedServerMsg};
use serde_json::Value;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ef-game-app"))
}

fn write_temp_deck(name: &str, contents: &str) -> PathBuf {
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let path = std::env::temp_dir().join(format!("ef_g55_cli_{pid}_{seq}_{name}"));
    fs::write(&path, contents).expect("write temp deck file");
    path
}

const MOXFIELD_DECK: &str = "\
Name: Moxfield CLI Test

COMMANDER:
1 Atraxa, Praetors' Voice (CMM) 723 *E* #Commander

DECK:
1 Sol Ring (CMM) 933 #Ramp
1 Arcane Signet (CMM) 924 #Ramp
1 Command Tower (CMM) 990 #Land
1 Rhystic Study (WOT) 25 #Draw
1 Swords to Plowshares (CMM) 63 #Removal
1 Counterspell (CMM) 81 #Interaction
24 Plains (FDN) 272 #Land
24 Island (FDN) 274 #Land
23 Swamp (FDN) 276 #Land
22 Forest (FDN) 280 #Land
";

const ARCHIDEKT_DECK: &str = "\
1x Atraxa, Praetors' Voice (CMM) 723 [Commander{top}]
1x Sol Ring (CMM) 933 [Ramp]
1x Counterspell (CMM) 81 [Interaction]
1x Swords to Plowshares (CMM) 63 [Removal]
24x Plains (FDN) 272 [Land]
24x Island (FDN) 274 [Land]
24x Swamp (FDN) 276 [Land]
24x Forest (FDN) 280 [Land]
";

const MTGA_DECK: &str = "\
Commander
1 Atraxa, Praetors' Voice

Deck
1 Sol Ring
1 Counterspell
1 Swords to Plowshares
24 Plains
24 Island
24 Swamp
24 Forest
";

const EDHREC_DECK: &str = "\
Commander
1 Atraxa, Praetors' Voice

Artifacts (1)
1 Sol Ring

Instants (2)
1 Counterspell
1 Swords to Plowshares

Lands (96)
24 Plains
24 Island
24 Swamp
24 Forest
";

#[test]
fn import_deck_cli_supports_moxfield_archidekt_mtga_and_edhrec() {
    let cases = [
        ("moxfield.txt", "auto", MOXFIELD_DECK, "moxfield_text"),
        (
            "moxfield_hint.txt",
            "moxfield",
            MOXFIELD_DECK,
            "moxfield_text",
        ),
        ("archidekt.txt", "auto", ARCHIDEKT_DECK, "archidekt_text"),
        (
            "archidekt_hint.txt",
            "archidekt",
            ARCHIDEKT_DECK,
            "archidekt_text",
        ),
        ("mtga.txt", "auto", MTGA_DECK, "mtga_text"),
        ("mtga_hint.txt", "mtga", MTGA_DECK, "mtga_text"),
        ("edhrec.txt", "auto", EDHREC_DECK, "edhrec_text"),
        ("edhrec_hint.txt", "edhrec", EDHREC_DECK, "edhrec_text"),
    ];

    for (filename, format_arg, contents, expected_fmt) in cases {
        let path = write_temp_deck(filename, contents);
        let output = bin()
            .args([
                "--import-deck",
                path.to_str().expect("utf8 path"),
                "--deck-format",
                format_arg,
            ])
            .output()
            .expect("ef-game-app --import-deck should execute");
        let _ = fs::remove_file(&path);

        assert!(
            output.status.success(),
            "expected success for {filename} ({format_arg}), stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let json: Value = serde_json::from_slice(&output.stdout).expect("valid JSON summary");
        assert_eq!(json["detected_format"], expected_fmt, "case {filename}");
        assert_eq!(json["total_cards"], 100, "case {filename}");
        assert_eq!(json["commander_count"], 1, "case {filename}");
        assert!(
            json["is_legal"].as_bool().unwrap_or(false),
            "case {filename}: {json}"
        );
        assert_eq!(
            json["mana_curve"].as_array().map(Vec::len),
            Some(8),
            "expected 8-bucket mana curve for {filename}"
        );
        assert!(json["digest"].as_u64().unwrap_or(0) != 0);
    }
}

#[test]
fn import_deck_cli_missing_file_and_conflicts_fail_closed() {
    let missing = bin()
        .args(["--import-deck", "/nonexistent_ef_decklist_file_xyz.txt"])
        .output()
        .expect("execute missing import-deck");
    assert!(!missing.status.success());

    let conflict = bin()
        .args(["--dedicated-server", "127.0.0.1:0", "--arena-e2e"])
        .output()
        .expect("execute conflicting flags");
    assert!(!conflict.status.success());

    let bad_addr = bin()
        .args(["--dedicated-server", "not-a-socket-addr"])
        .output()
        .expect("execute bad dedicated-server addr");
    assert!(!bad_addr.status.success());
}

#[test]
fn dedicated_server_cli_starts_and_responds_to_list_rooms() {
    let mut child = bin()
        .args(["--dedicated-server", "127.0.0.1:0"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn --dedicated-server");

    let stdout = child.stdout.take().expect("piped stdout");
    let mut reader = BufReader::new(stdout);
    let mut first_line = String::new();
    reader
        .read_line(&mut first_line)
        .expect("read server startup line");

    let addr = first_line
        .trim()
        .rsplit(' ')
        .next()
        .expect("bound address token")
        .to_owned();
    assert!(
        addr.starts_with("127.0.0.1:"),
        "unexpected startup line: {first_line}"
    );

    let mut client = DedicatedServerClient::connect(&addr).expect("connect to dedicated server");
    client.list_rooms().expect("send ListRooms");

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut got_room_list = false;
    while Instant::now() < deadline {
        if let Some(msg) = client.poll_event()
            && let DedicatedServerMsg::RoomList { rooms } = msg
        {
            assert!(rooms.is_empty());
            got_room_list = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    let _ = child.kill();
    let _ = child.wait();
    assert!(got_room_list, "expected RoomList response from server");
}
