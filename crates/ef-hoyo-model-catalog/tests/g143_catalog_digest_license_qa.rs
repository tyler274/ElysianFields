#![forbid(unsafe_code)]

use std::fs;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use ef_hoyo_model_catalog::{
    CharacterRigArchetype, PmxDistributionProfile, pmx_allows_selection,
    resolve_pmx_archetype_license, sha256_bytes, sha256_file,
};

#[test]
fn streaming_file_digest_matches_core_across_chunk_boundary() {
    // 140 KiB spans multiple 64 KiB streaming read buffers inside sha256_file.
    let data: Vec<u8> = (0..(140 * 1024))
        .map(|i| ((i * 31 + 17) & 0xff) as u8)
        .collect();
    let expected = ef_core::digest::sha256_hex(&data);
    assert_eq!(sha256_bytes(&data), expected);

    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let path = std::env::temp_dir().join(format!(
        "ef_hoyo_catalog_digest_{}_{}.bin",
        std::process::id(),
        unique
    ));
    {
        let mut f = fs::File::create(&path).expect("create temp payload");
        f.write_all(&data).expect("write temp payload");
    }

    let got = sha256_file(&path).expect("stream hash file");
    let _ = fs::remove_file(&path);
    assert_eq!(got, expected);
}

#[test]
fn all_nine_pmx_archetypes_block_commercial_and_produce_deterministic_digests() {
    assert!(!pmx_allows_selection(
        PmxDistributionProfile::Commercial,
        true,
        false,
        true
    ));
    assert!(!pmx_allows_selection(
        PmxDistributionProfile::Commercial,
        false,
        true,
        true
    ));
    assert!(pmx_allows_selection(
        PmxDistributionProfile::Commercial,
        false,
        false,
        true
    ));

    for archetype in CharacterRigArchetype::ALL {
        let comm_a =
            resolve_pmx_archetype_license(archetype, PmxDistributionProfile::Commercial, true);
        let comm_b =
            resolve_pmx_archetype_license(archetype, PmxDistributionProfile::Commercial, true);
        assert_eq!(comm_a, comm_b);
        assert!(comm_a.non_commercial_only);
        assert!(!comm_a.pmx_allowed);
        assert!(comm_a.blocked_awaiting_swap);
        assert!(!comm_a.replacement_prompt_key.is_empty());
        assert_eq!(comm_a.resolution_digest_hex.len(), 16);

        let nc =
            resolve_pmx_archetype_license(archetype, PmxDistributionProfile::NonCommercial, false);
        assert!(nc.pmx_allowed);
        assert!(!nc.blocked_awaiting_swap);
        assert_ne!(comm_a.resolution_digest_hex, nc.resolution_digest_hex);
    }
}
