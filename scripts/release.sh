#!/usr/bin/env bash
# Builds one release for the server machine: a folder and its archive under release/, with a checksum of
# every file. Run it on a Linux machine whose glibc is not newer than the server's (best: the same
# distribution), never on the server itself: a build takes every core from the players.
#
#   scripts/release.sh [--allow-dirty] [--without-navmesh]
#
# The snapshot of the client data (data/builds/<build>) must lie in the checkout. It belongs to the game's
# publisher and is in no repository: a release is copied to our own machine and published nowhere.
# The navigation meshes (data/navmesh/<build>, `ro-uexport navmesh`) travel with it, checked against their
# manifest; when levels of the build have a navmesh and the folder is missing, the release fails unless
# --without-navmesh says it is to carry none (tools/release-navmesh/check.py, docs/tools/deployment.md).
set -Eeuo pipefail
cd "$(dirname "$0")/.."
. scripts/ops/lib.sh

allow_dirty=0
without_navmesh=0
for arg in "$@"; do
    case "$arg" in
        --allow-dirty) allow_dirty=1 ;;
        --without-navmesh) without_navmesh=1 ;;
        *) sed -n '2,14p' "$0"; exit 2 ;;
    esac
done
[ "$(uname -s)" = Linux ] || fail "a release for Linux is built on Linux"
need_tools cargo git sha256sum tar zstd python3

step "source"
dirty="$(git status --porcelain -- . ':(exclude)graphify-out')"
if [ -n "$dirty" ] && [ "$allow_dirty" = 0 ]; then
    printf '%s\n' "$dirty" | head -5
    fail "the checkout has changes that are in no commit: nobody could say later what runs"
fi
commit="$(git rev-parse HEAD)"
build="$(sed -n 's/^client_build = "\(.*\)"$/\1/p' config/production.toml)"
[[ "$build" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] || fail "config/production.toml names no client build"
[ "$(find "data/builds/$build" -type f | wc -l)" -gt 1 ] || fail "data/builds/$build holds no snapshot, only its manifest"
# Before the build: every navmesh file as its manifest names it, and the levels those of the ground heights.
nav_args=(--build "$build" --zones "data/zones/$build" --navmesh "data/navmesh/$build")
[ "$without_navmesh" = 0 ] || nav_args+=(--allow-missing)
navmesh="$(python3 tools/release-navmesh/check.py "${nav_args[@]}")" || fail "the navigation meshes are not fit to ship (above)"
[ "$navmesh" != missing ] || warn "--without-navmesh: data/navmesh/$build is missing, the release carries no navmesh"
id="$(date -u '+%Y%m%d-%H%M')-${commit:0:8}"
[ -z "$dirty" ] || id="$id-dirty"
say "commit $commit, client build $build, release $id, navmesh: $navmesh"

step "build"
export SQLX_OFFLINE=true
cargo build --release --locked -p ro-server -p ro-import
# Reads every mapping and checks that each file it names is in the snapshot's manifest.
target="${CARGO_TARGET_DIR:-target}/release"
"$target/ro-import" check-mappings --build "$build"

step "collect"
out="release/$id"
[ ! -e "$out" ] || fail "$out exists"
mkdir -p "$out/bin" "$out/config" "$out/docs/data" "$out/data/builds" "$out/data/zones" "$out/data/navmesh" "$out/scripts"
cp "$target/ro-server" "$target/ro-import" "$out/bin/"
cp config/production.toml "$out/config/"
cp -r docs/data/mapping "$out/docs/data/mapping"
cp -r "data/builds/$build" "$out/data/builds/$build"
cp -r "data/zones/$build" "$out/data/zones/$build"
[ ! -d "data/navmesh/$build" ] || cp -r "data/navmesh/$build" "$out/data/navmesh/$build"
[ ! -d data/quest-map ] || cp -r data/quest-map "$out/data/quest-map"
cp -r scripts/deploy.sh scripts/ops scripts/db "$out/scripts/"
cp -r ops "$out/ops"
chmod 0755 "$out"/bin/* "$out/scripts/deploy.sh" "$out/scripts/ops/firewall.sh" "$out"/scripts/db/*.sh
{
    echo "ID=$id"
    echo "COMMIT=$commit"
    echo "CLIENT_BUILD=$build"
    echo "NAVMESH=$navmesh"
    echo "BUILT_AT=$(date -u '+%Y-%m-%dT%H:%M:%SZ')"
    echo "GLIBC=$(getconf GNU_LIBC_VERSION | cut -d' ' -f2)"
} > "$out/RELEASE"
# No secret and no key may travel in a release.
if find "$out" \( -name '*.env' -o -name '*.pem' -o -name '*.key' \) | grep .; then fail "the release holds files that may be secrets"; fi
(cd "$out" && find . -type f ! -name SHA256SUMS -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > SHA256SUMS)
tar -C release -cf - "$id" | zstd -T0 -q > "release/$id.tar.zst"
(cd release && sha256sum "$id.tar.zst" > "$id.tar.zst.sha256")
say "done: release/$id.tar.zst ($(du -h "release/$id.tar.zst" | cut -f1))"
say "next: docs/tools/deployment.md, \"A deployment\". Deploy only a commit whose CI run (scope all) was green"
