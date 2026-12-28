#![forbid(unsafe_code)]

use ef_core::digest::{
    FNV1A_OFFSET_BASIS_64, Sha256, fnv1a_64, fnv1a_64_str, fnv1a_64_update, sha256, sha256_hex,
};
use ef_core::pcm::{WAV_HEADER_BYTES, encode_wav_pcm_s16le, parse_wav_header};
use ef_core::prng::SplitMix64;

#[test]
fn fips_sha_vectors_chunk_splits_and_clone_finalize_isolation() {
    // Official FIPS 180-4 / NIST test vectors.
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );

    // 1,000,000 'a' bytes NIST vector streamed in 64 KiB chunks.
    let chunk_a = [b'a'; 1000];
    let mut million = Sha256::new();
    for _ in 0..1000 {
        million.update(&chunk_a);
    }
    assert_eq!(
        million.finalize_hex(),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );

    // Pathological chunk splits across padding/block boundaries including 0-byte updates.
    for len in [0usize, 1, 55, 56, 63, 64, 65, 119, 120, 127, 128, 129, 257] {
        let data: Vec<u8> = (0..len).map(|i| ((i * 73) ^ 0x5a) as u8).collect();
        let expected = sha256(&data);

        for chunk_size in [1usize, 2, 7, 55, 56, 63, 64, 65] {
            let mut h = Sha256::new();
            h.update(b"");
            for chunk in data.chunks(chunk_size) {
                h.update(chunk);
                h.update(b"");
            }
            // Clone-finalize idempotency and isolation from ongoing updates.
            let snap_a = h.clone().finalize();
            let snap_b = h.clone().finalize();
            assert_eq!(snap_a, expected, "len={len} chunk={chunk_size}");
            assert_eq!(snap_b, expected, "len={len} chunk={chunk_size}");

            let mut extended = h;
            extended.update(b"!tail");
            let mut full = data.clone();
            full.extend_from_slice(b"!tail");
            assert_eq!(extended.finalize(), sha256(&full));
        }
    }
}

#[test]
fn ietf_fnv_1a_vectors_and_multi_chunk_associativity() {
    assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
    assert_eq!(fnv1a_64_str("foobar"), 0x8594_4171_f739_67e8);

    // Associativity across empty, odd, and multi-KB slices.
    let payload: Vec<u8> = (0..4_099).map(|i| (i * 19 + 3) as u8).collect();
    let expected = fnv1a_64(&payload);

    assert_eq!(fnv1a_64_update(FNV1A_OFFSET_BASIS_64, b""), fnv1a_64(b""));
    for step in [1usize, 3, 7, 17, 64, 513, 4_099] {
        let mut h = FNV1A_OFFSET_BASIS_64;
        h = fnv1a_64_update(h, b"");
        for chunk in payload.chunks(step) {
            h = fnv1a_64_update(h, chunk);
            h = fnv1a_64_update(h, b"");
        }
        assert_eq!(h, expected, "FNV-1a mismatch for step={step}");
    }
}

#[test]
fn splitmix64_determinism_divergence_and_unit_f64_bounds() {
    let mut a = SplitMix64::new(0x0123_4567_89ab_cdef);
    let mut b = SplitMix64::new(0x0123_4567_89ab_cdef);
    let mut c = SplitMix64::new(0x0123_4567_89ab_cde0);

    let seq_a: Vec<u64> = (0..256).map(|_| a.next_u64()).collect();
    let seq_b: Vec<u64> = (0..256).map(|_| b.next_u64()).collect();
    let seq_c: Vec<u64> = (0..256).map(|_| c.next_u64()).collect();

    assert_eq!(seq_a, seq_b);
    assert_eq!(a.state(), b.state());
    assert_ne!(seq_a, seq_c);

    let mut rng = SplitMix64::new(0xdead_beef_cafe_babe);
    let mut seen_nonzero = false;
    for _ in 0..10_000 {
        let v = rng.next_f64_unit();
        assert!(v.is_finite(), "non-finite SplitMix64 sample: {v}");
        assert!(
            (0.0_f64..1.0_f64).contains(&v),
            "out-of-range SplitMix64 sample: {v}"
        );
        if v > 0.0 {
            seen_nonzero = true;
        }
    }
    assert!(seen_nonzero);
}

#[test]
fn pcm_s16le_wav_clamping_empty_and_header_invariants() {
    // Empty input emits exact 44-byte canonical RIFF/WAVE PCM header with data_bytes == 0.
    let empty = encode_wav_pcm_s16le(48_000, 2, &[]);
    assert_eq!(empty.len(), WAV_HEADER_BYTES);
    let empty_hdr = parse_wav_header(&empty).expect("valid empty wav header");
    assert_eq!(empty_hdr.sample_rate_hz, 48_000);
    assert_eq!(empty_hdr.channels, 2);
    assert_eq!(empty_hdr.bits_per_sample, 16);
    assert_eq!(empty_hdr.block_align, 4);
    assert_eq!(empty_hdr.byte_rate, 192_000);
    assert_eq!(empty_hdr.data_bytes, 0);

    // Pathological amplitudes: NaN, +Inf, -Inf, +1000.0, -1000.0, 0.0, -0.0.
    let samples = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        1_000.0_f32,
        -1_000.0_f32,
        0.0_f32,
        -0.0_f32,
    ];
    let wav = encode_wav_pcm_s16le(44_100, 1, &samples);
    assert_eq!(wav.len(), WAV_HEADER_BYTES + samples.len() * 2);
    let hdr = parse_wav_header(&wav).expect("valid wav header");
    assert_eq!(hdr.sample_rate_hz, 44_100);
    assert_eq!(hdr.channels, 1);
    assert_eq!(hdr.block_align, 2);
    assert_eq!(hdr.byte_rate, 88_200);
    assert_eq!(hdr.data_bytes, (samples.len() * 2) as u32);

    let at = |idx: usize| -> i16 {
        let off = WAV_HEADER_BYTES + idx * 2;
        i16::from_le_bytes([wav[off], wav[off + 1]])
    };
    assert_eq!(at(0), 0); // NaN
    assert_eq!(at(1), i16::MAX); // +Inf
    assert_eq!(at(2), -i16::MAX); // -Inf
    assert_eq!(at(3), i16::MAX); // +1000.0
    assert_eq!(at(4), -i16::MAX); // -1000.0
    assert_eq!(at(5), 0); // +0.0
    assert_eq!(at(6), 0); // -0.0
}
