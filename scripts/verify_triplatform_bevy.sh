#!/usr/bin/env bash
set -euo pipefail

# Offline tri-platform Bevy shipping verification gate (G86.3).
# Checks:
#   1. cargo test --offline -p ef-mobile-touch-shell (default features)
#   2. cargo test --offline -p ef-mobile-touch-shell --features bevy-plugin (when defined)
#   3. cargo check --offline --target wasm32-unknown-unknown -p ef-bevy-web-app
#   4. ASCII-only HUD string literal scan across both crates (zero tofu boxes)

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${REPO_ROOT}"

echo "==> [1/4] Testing ef-mobile-touch-shell (default features)..."
cargo test --offline -p ef-mobile-touch-shell

if grep -Eq '^[[:space:]]*bevy-plugin[[:space:]]*=' crates/ef-mobile-touch-shell/Cargo.toml; then
  echo "==> [2/4] Testing ef-mobile-touch-shell (--features bevy-plugin)..."
  cargo test --offline -p ef-mobile-touch-shell --features bevy-plugin
else
  echo "==> [2/4] Skipping bevy-plugin (not declared in ef-mobile-touch-shell/Cargo.toml)"
fi

echo "==> [3/4] Checking ef-bevy-web-app for wasm32-unknown-unknown..."
cargo check --offline --target wasm32-unknown-unknown -p ef-bevy-web-app

echo "==> [4/4] Scanning Rust string literals for non-ASCII characters (HUD tofu gate)..."
NON_ASCII_HITS="$(
  perl -ne '
    my $line = $_;
    # Strip line comments outside strings conservatively.
    if ($line =~ m{^\s*//}) { next; }
    while ($line =~ /"((?:\\.|[^"\\])*)"/g) {
      my $lit = $1;
      if ($lit =~ /[^\x00-\x7F]/) {
        print "$ARGV:$.: \"$lit\"\n";
      }
    }
  ' crates/ef-mobile-touch-shell/src/*.rs crates/ef-bevy-web-app/src/*.rs
)"

if [[ -n "${NON_ASCII_HITS}" ]]; then
  echo "error: non-ASCII characters found in string literals:" >&2
  echo "${NON_ASCII_HITS}" >&2
  exit 1
fi

echo "PASS: tri-platform Bevy shipping gate succeeded."
