# ef-hoyo-import CLI and MCP Reference

Standalone pure-Rust PMX/MMD importer library, declarative `clap 4.6` CLI, and
newline-delimited JSON-RPC 2.0 stdio MCP server built on
`ef-hoyo-model-catalog`.

## Safety and Offline Guarantees

- Strictly offline: never performs HTTP requests or network fetches.
- `#![forbid(unsafe_code)]` across library and binary sources.
- Pure-ASCII documentation and CLI `text` output. Non-ASCII code points in
  model metadata are escaped deterministically as `\u{XXXX}` in `text` mode;
  `json` mode emits lossless UTF-8 JSON strings.
- Third-party binary hygiene: `export-bevy` writes only JSON blueprints and
  SHA-256 manifests. It never copies `.pmx`, `.png`, or other third-party
  binary assets into output directories.
- Fail-closed mirror audits: `scan`, `verify-mirror`, and slug lookups fail
  with a non-zero exit status if `--mirror-root` does not exist or contains no
  Phoshco catalog JSON manifests.

## CLI Subcommands

Default `--mirror-root` for all subcommands is:

```text
/home/luluco/code/hoyoverse-model-mirror
```

### 1. `scan`

Scan the offline Phoshco mirror and report catalog entry counts, present/missing
PMX and portrait assets, and missing catalog manifests.

```text
ef-hoyo-import scan [--mirror-root <path>] [--game hsr|gi|zzz|hna|all] [--format text|json]
```

Options:

- `--mirror-root <path>`: Offline mirror root directory.
- `--game <hsr|gi|zzz|hna|all>`: Filter by game (default: `all`).
- `--format <text|json>`: Output format (default: `text`).

### 2. `inspect`

Parse a `.pmx` binary directly or resolve a viewer slug in `--mirror-root`.
Reports vertex, triangle, texture, material, bone, morph, display-frame,
rigid-body, and 6-DOF spring joint counts, CJK/EN semantic classification counts
(`HosieryStockings`, `GarterStrap`, `LaceTrim`, `SkindentationZone`,
`SoftTissueJiggle`, `HairChain`, `SkirtCloth`, `AbyssalVoid`, `FaceStencil`,
`EyeHighlight`, `StandardBody`), and `RigPhysicsExtraction`.

```text
ef-hoyo-import inspect <slug-or-pmx> [--mirror-root <path>] [--format text|json]
```

Arguments and options:

- `<slug-or-pmx>`: Direct path to a `.pmx` file (checked first; does not
  require `--mirror-root` to exist) or normalized Phoshco viewer slug.
- `--mirror-root <path>`: Offline mirror root used for slug resolution.
- `--format <text|json>`: Output format (default: `text`).

### 3. `export-bevy`

Convert a PMX model into deterministic pure-data Bevy rig artifacts inside
`--out`:

- `bevy_rig_blueprint.json` (`BevyRigBlueprint`)
- `physics_extraction.json` (`RigPhysicsExtraction`)
- `manifest.sha256` (sorted `sha256sum`-compatible lowercase hex digests, LF)

```text
ef-hoyo-import export-bevy <slug-or-pmx> --out <dir> [--mirror-root <path>] [--handedness bevy-rh|pmx-lh] [--format text|json]
```

Options:

- `--out <dir>`: Output directory (created if missing). Never receives copied
  `.pmx` or `.png` binaries.
- `--handedness <bevy-rh|pmx-lh>`: Target coordinate frame (default:
  `bevy-rh`, which negates Z and reverses triangle winding).
- `--format <text|json>`: Summary output format (default: `text`).

### 4. `verify-mirror`

Run an offline SHA-256 integrity audit across mirrored catalog entries, with
optional batch PMX parsing. Exits non-zero if `--mirror-root` is missing, no
catalog JSON files are found, any audited PMX file is missing/empty/unreadable,
or `--parse-pmx` encounters a parse failure.

```text
ef-hoyo-import verify-mirror [--mirror-root <path>] [--limit <n>] [--parse-pmx] [--format text|json]
```

Options:

- `--mirror-root <path>`: Offline mirror root directory.
- `--limit <n>`: Audit at most `n` deterministically ordered entries (sorted by
  `game`, `is_skin`, `id`, `slug`, `pmx_file`).
- `--parse-pmx`: Also parse each present `.pmx` binary and report vertex, bone,
  material, rigid-body, and joint counts.
- `--format <text|json>`: Output format (default: `text`).

### 5. `mcp-stdio`

Start the newline-delimited JSON-RPC 2.0 MCP server over `stdin` and `stdout`.

```text
ef-hoyo-import mcp-stdio
```

## MCP Protocol and Tool Schemas

Protocol version: `2024-11-05`
Server info: `name = "ef-hoyo-import"`, `version = CARGO_PKG_VERSION`

Supported methods:

- `initialize`: Advertises `capabilities.tools`.
- `notifications/initialized`: Notification (no response frame).
- `ping`: Returns `{}`.
- `tools/list`: Returns the four tool schemas below.
- `tools/call`: Invokes one tool and returns
  `{ "content": [{ "type": "text", "text": "<json-or-error>" }], "isError": bool }`.

Error codes:

- `-32700`: Parse error.
- `-32600`: Invalid JSON-RPC 2.0 request.
- `-32601`: Method or tool not found.
- `-32602`: Invalid parameters.
- `-32603`: Internal serialization error.

Domain errors (missing mirror root, missing model, corrupt PMX, etc.) return a
JSON-RPC result with `isError: true` and the error string in `content[0].text`.

### Tool: `hoyo_scan_catalog`

```json
{
  "type": "object",
  "properties": {
    "mirror_root": { "type": "string" },
    "game": { "type": "string", "enum": ["hsr", "gi", "zzz", "hna", "all"], "default": "all" }
  },
  "additionalProperties": false
}
```

### Tool: `hoyo_inspect_model`

```json
{
  "type": "object",
  "properties": {
    "target": { "type": "string" },
    "mirror_root": { "type": "string" }
  },
  "required": ["target"],
  "additionalProperties": false
}
```

### Tool: `hoyo_export_bevy_blueprint`

```json
{
  "type": "object",
  "properties": {
    "target": { "type": "string" },
    "out_dir": { "type": "string" },
    "mirror_root": { "type": "string" },
    "handedness": { "type": "string", "enum": ["bevy-rh", "pmx-lh"], "default": "bevy-rh" }
  },
  "required": ["target", "out_dir"],
  "additionalProperties": false
}
```

### Tool: `hoyo_verify_mirror`

```json
{
  "type": "object",
  "properties": {
    "mirror_root": { "type": "string" },
    "limit": { "type": "integer", "minimum": 0 },
    "parse_pmx": { "type": "boolean", "default": false }
  },
  "additionalProperties": false
}
```

## Library Reuse Guide

Other Rust crates and agent tooling can depend on `ef-hoyo-import` directly:

- `ef_hoyo_import::scan_catalog(mirror_root, filter)` -> `Result<ScanReport, ImportError>`
- `ef_hoyo_import::inspect_model(target, mirror_root)` -> `Result<InspectReport, ImportError>`
- `ef_hoyo_import::export_bevy_blueprint(target, out_dir, mirror_root, handedness)` -> `Result<ExportReport, ImportError>`
- `ef_hoyo_import::verify_mirror(mirror_root, limit, parse_pmx)` -> `Result<VerifyMirrorReport, ImportError>`
- `ef_hoyo_import::mcp::handle_jsonrpc_message(line)` -> `Option<String>`
- `ef_hoyo_import::mcp::run_stdio_server()` -> `std::io::Result<()>`

## Verification Commands

Use bounded parallelism (`CARGO_BUILD_JOBS=2` and `-j 2`):

```text
CARGO_BUILD_JOBS=2 cargo fmt -p ef-hoyo-import -- --check
CARGO_BUILD_JOBS=2 cargo clippy --offline -j 2 -p ef-hoyo-import --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p ef-hoyo-import
```
