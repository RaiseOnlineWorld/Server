#!/usr/bin/env bash
# Starts ro-server. The binary reads secrets (RO_DB_URL, RO_ADMIN_TOKEN) from .env itself.
# Usage: scripts/start.sh [development|production] [--debug]
#   development (default) uses config/development.toml, production uses config/production.toml.
#   --debug runs the debug build instead of the release build.
set -euo pipefail
cd "$(dirname "$0")/.."

mode="development"
profile="release"
for arg in "$@"; do
  case "$arg" in
    development|production) mode="$arg" ;;
    --debug) profile="debug" ;;
    *) echo "unknown argument: $arg" >&2; exit 2 ;;
  esac
done

bin="target/$profile/ro-server"
[[ -x "$bin" || -x "$bin.exe" ]] || { echo "missing $bin: run scripts/build.sh first" >&2; exit 1; }
[[ -x "$bin" ]] || bin="$bin.exe"

exec "$bin" --config "config/$mode.toml"
