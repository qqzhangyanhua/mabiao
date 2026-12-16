#!/usr/bin/env sh
set -eu

cd "$(dirname "$0")/.."

# ADR 0028: compare the committed snapshot, never regenerate it in a check.
if [ "${MABIAO_UPDATE_DISPLAY_IDENTITY+x}" = x ]; then
  echo "ERROR: unset MABIAO_UPDATE_DISPLAY_IDENTITY before running checks" >&2
  exit 1
fi
if [ "${MABIAO_UPDATE_MODEL_FAMILY+x}" = x ]; then
  echo "ERROR: unset MABIAO_UPDATE_MODEL_FAMILY before running checks" >&2
  exit 1
fi

cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
