#!/usr/bin/env bash
# Builds the ro-server binary.
# Usage: scripts/build.sh [--debug]   (default: release build)
set -euo pipefail
cd "$(dirname "$0")/.."

# The client build we serve: the one setting is client_build in config/*.toml.
build=$(sed -n 's/^client_build = "\(.*\)".*/\1/p' config/production.toml)

profile=release
if [[ "${1:-}" == "--debug" ]]; then profile=debug; fi

echo "==> ro-codegen check (generated protocol code must be current)"
cargo run -q -p ro-codegen -- check --catalog catalog --build "$build"

echo "==> building ro-server ($profile)"
if [[ "$profile" == "release" ]]; then
  cargo build --release -p ro-server
else
  cargo build -p ro-server
fi
echo "OK: target/$profile/ro-server"
