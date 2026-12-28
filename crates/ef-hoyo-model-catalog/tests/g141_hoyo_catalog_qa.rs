//! G141 integration QA tests for `ef-hoyo-model-catalog` covering streaming
//! `sha256_file` parity with `sha256_bytes`, `non_commercial_only` licensing
//! gates, archetype replacement prompt keys, and garter/spring boundary rules.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use ef_hoyo_model_catalog::{
    CharacterRigArchetype, CommercialReplacementSpec, GarterRigViolation, MAX_SPRING_DAMPING_BPS,
    MIN_COMMERCIAL_PROMPT_LEN, PmxDistributionProfile, archetype_preset,
    audit_skindentation_and_garter_rig, pmx_allows_selection, resolve_pmx_archetype_license,
    sha256_bytes, sha256_file, step_damped_spring_energy_bps,
};

static FILE_COUNTER: AtomicUsize = AtomicUsize::new(0);

struct ScopedTempFile {
    path: PathBuf,
}

impl ScopedTempFile {
    fn write(tag: &str, bytes: &[u8]) -> Self {
        let id = FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ef_g141_hoyo_sha_{tag}_{pid}_{id}.bin"));
        fs::write(&path, bytes).expect("write temp file");
        Self { path }
    }
}

impl Drop for ScopedTempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[test]
fn digest_sha_file_matches_bytes_across_empty_nist_and_multi_chunk_payloads() {
    let empty_file = ScopedTempFile::write("empty", b"");
    assert_eq!(
        sha256_file(&empty_file.path).expect("hash empty file"),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_file(&empty_file.path).expect("hash empty"),
        sha256_bytes(b"")
    );

    let abc_file = ScopedTempFile::write("abc", b"abc");
    assert_eq!(
        sha256_file(&abc_file.path).expect("hash abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    // 140_000 bytes spans 3 x 64 KiB streaming reads inside sha256_file.
    let large_payload: Vec<u8> = (0..140_000_usize)
        .map(|i| ((i * 37 + 13) & 0xff) as u8)
        .collect();
    let large_file = ScopedTempFile::write("large", &large_payload);
    let streamed = sha256_file(&large_file.path).expect("stream hash large file");
    let mem = sha256_bytes(&large_payload);
    assert_eq!(streamed.len(), 64);
    assert!(
        streamed
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    assert_eq!(streamed, mem);
}

#[test]
fn pmx_commercial_gate_blocks_third_party_archetypes_even_if_swapped_flag_set() {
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
    assert!(!pmx_allows_selection(
        PmxDistributionProfile::Commercial,
        false,
        false,
        false
    ));
    assert!(pmx_allows_selection(
        PmxDistributionProfile::Commercial,
        false,
        false,
        true
    ));
    assert!(pmx_allows_selection(
        PmxDistributionProfile::NonCommercial,
        true,
        true,
        false
    ));

    let mut seen_keys = BTreeSet::new();
    for arch in CharacterRigArchetype::ALL {
        let preset = archetype_preset(arch);
        assert!(preset.non_commercial_only);
        assert!(preset.replacement_prompt_key.is_ascii());
        assert!(seen_keys.insert(preset.replacement_prompt_key));

        let comm_swapped =
            resolve_pmx_archetype_license(arch, PmxDistributionProfile::Commercial, true);
        assert!(!comm_swapped.pmx_allowed);
        assert!(comm_swapped.blocked_awaiting_swap);
        assert_eq!(comm_swapped.rig_capabilities, preset.rig_capabilities);

        let nc = resolve_pmx_archetype_license(arch, PmxDistributionProfile::NonCommercial, false);
        assert!(nc.pmx_allowed);
        assert_ne!(comm_swapped.resolution_digest_hex, nc.resolution_digest_hex);
    }
    assert_eq!(seen_keys.len(), CharacterRigArchetype::ALL.len());
}

#[test]
fn garter_rig_audit_prompt_len_boundaries_and_spring_damping_saturation() {
    let empty_nc = CommercialReplacementSpec {
        profile: PmxDistributionProfile::NonCommercial,
        has_replacement_prompt: false,
        replacement_prompt_len: 0,
        uses_original_ip_mesh: true,
    };
    let report_nc = audit_skindentation_and_garter_rig(&[], &[], &empty_nc);
    assert!(report_nc.is_clean);
    assert!(report_nc.commercial_parity_ok);
    assert_eq!(report_nc.min_observed_damping_bps, MAX_SPRING_DAMPING_BPS);

    let short_comm = CommercialReplacementSpec {
        profile: PmxDistributionProfile::Commercial,
        has_replacement_prompt: true,
        replacement_prompt_len: MIN_COMMERCIAL_PROMPT_LEN - 1,
        uses_original_ip_mesh: false,
    };
    let report_short = audit_skindentation_and_garter_rig(&[], &[], &short_comm);
    assert!(!report_short.is_clean);
    assert!(
        report_short
            .violations
            .contains(&GarterRigViolation::CommercialReplacementParityFailed)
    );

    let exact_comm = CommercialReplacementSpec {
        replacement_prompt_len: MIN_COMMERCIAL_PROMPT_LEN,
        ..short_comm
    };
    let report_exact = audit_skindentation_and_garter_rig(&[], &[], &exact_comm);
    assert!(report_exact.is_clean);

    assert_eq!(step_damped_spring_energy_bps(9_000, 0), 9_000);
    assert_eq!(
        step_damped_spring_energy_bps(9_000, MAX_SPRING_DAMPING_BPS),
        0
    );
    assert_eq!(step_damped_spring_energy_bps(9_000, u32::MAX), 0);
}
