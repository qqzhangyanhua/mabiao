#!/usr/bin/env sh
set -eu

cd "$(dirname "$0")/.."

echo "Root frontend: lint, test, build"
./scripts/check-frontend.sh

echo "Desktop Rust: format, clippy, test (includes display identity snapshot)"
./scripts/check-desktop.sh

echo "Root checks passed. For changed shared crates, server or server/web, also run AGENTS.md Commands."
