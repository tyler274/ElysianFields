# Art Asset Git-LFS Replacement Pipeline

Pure-Rust Git-LFS SHA-256 content-addressed manifest, `Dev` vs fail-closed
`Commercial` distribution gate, declarative CLI (`ef-asset-manifest-cli`), and
stdio JSON-RPC 2.0 MCP server implemented in
`crates/ef-art-pipeline-manifest/`.

## 1. Zero-Committed-Binaries Policy

All binary artwork, rigged 3D meshes, hair groom atlases, gemstone reliefs,
UI plates, weather lookup textures, voice stems, and music stems stay outside
Git history behind environment-configured offline mirrors:

| Environment Variable | Offline Contents | Allowed Profile |
| --- | --- | --- |
| `$HOYOVERSE_MODEL_MIRROR` | Local PMX/MMD meshes, skeletons, rigging references | `dev` only |
| `$GEMOLOGY_DESIGN_MIRROR` | Faceting diagrams, optical IOR/dispersion references | `dev` calibration |
| `$HSR_REPO` | Read-only reference corpus and audio index manifests | Offline lookup only |
| `$VOICE_MIRROR` | Local `.ogg` / 24 kHz WAV references and cloned voice datasets | `dev` only |

Rules:

- Never commit `.pmx`, `.glb`, `.gltf`, `.vrm`, `.png`, `.webp`, `.ktx2`,
  `.exr`, `.ogg`, `.wav`, `.flac`, or `.mp3` blobs into Git.
- Never embed user-specific absolute paths in manifests, source code, or docs.
- All hashing and pointer verification run offline using pure-Rust FIPS 180-4
  SHA-256 (`#![forbid(unsafe_code)]`, `wasm32`-clean `--lib`).

## 2. Git-LFS Onboarding Workflow

1. Generate deterministic `.gitattributes` track rules covering all eight asset
   slot kinds:

   ```sh
   ef-asset-manifest-cli generate-gitattributes --dry-run
   ```

2. Hash each local offline artifact and emit a canonical Git-LFS v1 pointer:

   ```sh
   ef-asset-manifest-cli format-pointer --file path/to/asset.glb --json
   ```

   Canonical pointer format (LF endings only, lowercase 64-char SHA-256 hex):

   ```text
   version https://git-lfs.github.com/spec/v1
   oid sha256:<64-lowercase-hex-chars>
   size <byte-length>
   ```

3. Record the entry in an `LfsManifestV1` JSON file with `slot_id`, `kind`,
   `lfs_object_sha256`, `size_bytes`, `license_tier`, `lfs_pointer_text`,
   `commercial_fallback_id`, and `prompt_ref_id`.

4. Validate pointer integrity, duplicate slot IDs, SHA-256 size consistency,
   and mandatory `voice_stem` fallback UUIDs offline:

   ```sh
   ef-asset-manifest-cli validate --manifest manifest.json --json
   ef-asset-manifest-cli stats --manifest manifest.json --json
   ```

5. Gate distribution builds:

   ```sh
   # Local development: allows placeholders/clones with itemized replacement report
   ef-asset-manifest-cli gate --manifest manifest.json --profile dev --json

   # Commercial release: fails closed (exit 1) on unswapped assets or tampering
   ef-asset-manifest-cli gate --manifest manifest.json --profile commercial --json
   ```

## 3. `Dev` -> `Commercial` Swap Readiness Matrix

| `AssetSlotKind` | Default LFS Track Patterns | `DevPlaceholderOnly` / `NonCommercialClone` in `dev` | `Commercial` Requirement |
| --- | --- | --- | --- |
| `card_art_2d` | `assets/art/cards/**/*.{png,webp}` | Allowed, itemized | `clean_room_original` or `commercial_fallback_id` -> matching `clean_room_original` slot |
| `character_rig_3d` | `assets/models/**/*.{glb,gltf,pmx,vrm}` | Allowed, itemized | `clean_room_original` or matching `clean_room_original` replacement |
| `hair_groom_atlas` | `assets/hair/**/*.{ktx2,png}` | Allowed, itemized | `clean_room_original` or matching `clean_room_original` replacement |
| `gem_intaglio_relief` | `assets/gems/**/*.{exr,gembin,png}` | Allowed, itemized | `clean_room_original` or matching `clean_room_original` replacement |
| `kinetic_ui_plate` | `assets/ui/plates/**/*.{ktx2,png}` | Allowed, itemized | `clean_room_original` or matching `clean_room_original` replacement |
| `weather_texture` | `assets/weather/**/*.{exr,ktx2}` | Allowed, itemized | `clean_room_original` or matching `clean_room_original` replacement |
| `voice_stem` | `assets/audio/voice/**/*.{flac,ogg,wav}` | Allowed, itemized | Mandatory locked fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e` |
| `music_stem` | `assets/audio/music/**/*.{flac,ogg,wav}` | Allowed, itemized | `clean_room_original` or matching `clean_room_original` replacement |

Integrity errors (invalid SHA-256 hex, CRLF or tampered LFS pointer text,
duplicate `slot_id`, conflicting byte lengths for the same SHA-256 digest, or
missing `voice_stem` fallback UUID) always fail closed under both `dev` and
`commercial` profiles.

## 4. CLI Exit Codes

| Code | Meaning |
| --- | --- |
| `0` | Success (manifest valid, gate allowed, or output generated) |
| `1` | Policy failure (manifest validation issues or fail-closed gate blocker) |
| `2` | Operational error (missing local file, invalid JSON, or bad arguments) |

## 5. Stdio JSON-RPC 2.0 MCP Server

Launch with:

```sh
ef-asset-manifest-cli mcp
```

Protocol revision: `2024-11-05`. Reads newline-delimited JSON-RPC 2.0 requests
from `stdin` and writes single-line responses exclusively to `stdout`. Maximum
serialized tool payload size is `262144` bytes.

| Tool Name | Request DTO | Response DTO | Error Behavior |
| --- | --- | --- | --- |
| `lfs_manifest_stats` | `{ "manifest": LfsManifestV1 }` | `ManifestStats` | `-32602` on schema mismatch |
| `lfs_manifest_validate` | `{ "manifest": LfsManifestV1 }` | `ValidationReport` | `isError: true` when `valid == false` |
| `lfs_distribution_gate` | `{ "manifest": LfsManifestV1, "profile": "dev" \| "commercial" }` | `DistributionGateReport` | `isError: true` when `allowed == false` |
| `lfs_format_pointer` | `{ "sha256": string, "size_bytes": u64 }` | `FormatPointerResponse` | `-32602` on invalid SHA-256 |

Standard JSON-RPC error codes returned without crashing the server loop:

- `-32700`: Parse error (malformed JSON line)
- `-32600`: Invalid request (`jsonrpc` != `"2.0"`)
- `-32601`: Unknown method or tool name
- `-32602`: Invalid parameters or failed argument validation
- `-32603`: Internal serialization or payload size cap error
