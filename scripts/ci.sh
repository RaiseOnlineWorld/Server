#!/usr/bin/env bash
# CI gate. Stops at the first failing step.
#
# Usage: ./scripts/ci.sh [--scope <name>[,<name>...]] [--base <git ref>] [--no-dependents] [--dry-run]
#   Scopes (docs/tools/ci.md): quick, db, heavy, golden, codegen, deny, full, parity, build-2026-12-04, ciscripts,
#   all (default), affected.
#   `ciscripts` runs the tests of the `affected` mapping of this script (scripts/tests/test_ci_affected.py,
#   its ci.sh half; ci.ps1 runs both halves).
#   `heavy` (DB tests that import the real build snapshot, K109) runs in `all` and on its own, never in `affected`.
#   `parity` (the pre-registered parity tests that wait for their samples, Phase 3 Task 34) runs only on its own,
#   at a phase acceptance: never in `all`, `affected` or `full`.
#   `build-2026-12-04` (the goldens of the recordings of client build 2026-12-04, K272 (2)) generates the protocol
#   code for 2026-12-04, runs them (with `full`, their ignored tests too) and generates the served build's code
#   again, so the tree is left as committed: never in `all`, `affected` or `full`.
#   --base is the ref `affected` diffs against (default phase-3-combat).
#   --dry-run (with affected): print the mapping and what would run, then stop; builds and tests nothing.
#   --no-dependents (with affected, K315): test only the changed crates, without their reverse dependencies
#   (clippy --workspace --all-targets still compiles them); a change of this script or ci.ps1 then runs
#   `ciscripts` instead of `all`. The rounds of a phase use it; the phase close runs `all` (K314).
# Test categories are nextest profiles in .config/nextest.toml; ci.ps1 implements the same scopes.
# `affected` needs python3 (or python) to read `cargo metadata`.
set -euo pipefail
cd "$(dirname "$0")/.."

# sqlx checked macros (query!, K81) are compiled from the committed `.sqlx/` data, never from a live DB.
# Regenerate it after changing any query! text or migration with scripts/sqlx-prepare.ps1 (Windows, run
# through the test queue; docs/tools/ci.md "sqlx offline data"); there is no Linux equivalent yet. By
# hand: apply the migrations to a scratch DB as ro-db's migrate_all does, set DATABASE_URL to it and run
# `cargo sqlx prepare --workspace -- --all-targets --all-features`, then commit `.sqlx/`.
# cargo-sqlx: `cargo install sqlx-cli --version =0.9.1 --locked --no-default-features
# --features postgres,rustls`.
# DB tests need RO_TEST_DB_URL (environment or .env); copy .env.example to .env if they fail.
unset DATABASE_URL
export SQLX_OFFLINE=true

KNOWN_SCOPES="quick db heavy golden codegen deny full parity build-2026-12-04 ciscripts all affected"
# The category of the goldens of client build 2026-12-04 (K272 (2), docs/tools/switch-build.md section 5): they
# decode with the code generated for that build, so they run only in their own scope, around a generation.
OLDER_BUILD="2026-12-04"
OLDER_BUILD_CATEGORY="build-$OLDER_BUILD"
# Test categories that are nextest profiles; together they must cover every non-ignored test.
TEST_CATEGORIES="quick db heavy golden parity $OLDER_BUILD_CATEGORY"
# Categories that `affected` never runs for the affected crates (K109): `heavy` runs in `all` and `--scope heavy`;
# `parity` only with `--scope parity` (the default profile leaves it out of `all` and `full`); build-2026-12-04
# only with `--scope build-2026-12-04` (the code of the served build cannot decode its recordings).
NOT_AFFECTED_CATEGORIES="heavy parity $OLDER_BUILD_CATEGORY"
# Categories that need the test database; their tests select the `db-tests` test group. build-2026-12-04 holds
# one DB test (ro-game::level_actors_content).
DB_CATEGORIES="db heavy parity $OLDER_BUILD_CATEGORY"
# The full-data tests read the Node prototype checkout named by RO_LEGACY_ROOT, by default
# C:/riseonlinepoc (G-P8-04; tools/ro-codegen/tests/common/mod.rs `legacy_root`). Exported so the
# tests read the same checkout this script checks.
LEGACY_ROOT="${RO_LEGACY_ROOT:-C:/riseonlinepoc}"
export RO_LEGACY_ROOT="$LEGACY_ROOT"
# The chat reproduction test of ro-pcap also reads a kept copy of this server's development wire log
# of 2026-12-10 (tools/ro-pcap/tests/reproduction.rs `wire_log_dir`) from RO_WIRE_LOG_DIR, by default
# .superpowers/inputs/wire of the main checkout (git-ignored, so a worktree has none). Never the live
# logs/: the development server deletes its oldest wire.log* files (max_files). Exported before
# `full` so the test reads the directory checked here.
WIRE_LOG_FILE="wire.log.2026-12-10"

SCOPE_ARG="all"
BASE="phase-3-combat"
DRY_RUN=0
NO_DEPENDENTS=0
while [ $# -gt 0 ]; do
    case "$1" in
        --scope) SCOPE_ARG="${2:?--scope needs a value}"; shift 2 ;;
        --scope=*) SCOPE_ARG="${1#--scope=}"; shift ;;
        --base) BASE="${2:?--base needs a value}"; shift 2 ;;
        --base=*) BASE="${1#--base=}"; shift ;;
        --dry-run) DRY_RUN=1; shift ;;
        --no-dependents) NO_DEPENDENTS=1; shift ;;
        *) echo "unknown argument '$1'; usage: $0 [--scope <name>[,<name>...]] [--base <ref>] [--no-dependents] [--dry-run]"; exit 2 ;;
    esac
done

SCOPES=""
for s in ${SCOPE_ARG//,/ }; do
    s="$(printf '%s' "$s" | tr '[:upper:]' '[:lower:]')"
    case " $KNOWN_SCOPES " in
        *" $s "*) SCOPES="$SCOPES $s" ;;
        *) echo "unknown scope '$s'; known: $KNOWN_SCOPES"; exit 2 ;;
    esac
done
[ -n "$SCOPES" ] || SCOPES=" all"
SCOPE_LABEL="$(echo $SCOPES | tr ' ' ',')"

declare -A WANT=()
for s in $SCOPES; do WANT[$s]=1; done
want() { [ -n "${WANT[$1]:-}" ]; }

CI_START=$SECONDS
SUMMARY=()
TOTAL_TESTS=0
CATEGORIES_RUN=()

add_category() {
    local c
    for c in "${CATEGORIES_RUN[@]+"${CATEGORIES_RUN[@]}"}"; do [ "$c" = "$1" ] && return 0; done
    CATEGORIES_RUN+=("$1")
}

write_summary() {
    local line cats
    echo
    echo "==> CI summary"
    for line in "${SUMMARY[@]+"${SUMMARY[@]}"}"; do echo "    $line"; done
    cats="$(IFS=,; echo "${CATEGORIES_RUN[*]+"${CATEGORIES_RUN[*]}"}")"
    echo "CI $1: scope=$SCOPE_LABEL categories=$cats steps=${#SUMMARY[@]} tests=$TOTAL_TESTS time=$((SECONDS - CI_START))s"
}

# Writes to stderr: it may run inside a command substitution, whose failure set -e then propagates.
stop_ci() {
    { echo "FAILED: $1"; write_summary FAILED; } >&2
    local code="${2:-1}"
    [ "$code" -eq 0 ] && code=1
    exit "$code"
}

add_result() { # step status seconds detail
    SUMMARY+=("$(printf '%-34s %-8s %6ss  %s' "$1" "$2" "$3" "$4")")
}

run_step() { # name command...
    local name="$1" start=$SECONDS code=0
    shift
    echo "==> $name"
    "$@" || code=$?
    if [ "$code" -ne 0 ]; then
        add_result "$name" FAILED $((SECONDS - start)) "exit code $code"
        stop_ci "$name (exit code $code)" "$code"
    fi
    add_result "$name" ok $((SECONDS - start)) ""
}

# Prints the tests a nextest profile selects, one `<binary-id> <test name>` line each.
# Args: profile run-ignored selection...
test_list() {
    local profile="$1" ignored="$2" out code=0
    shift 2
    out="$(cargo nextest list --profile "$profile" --run-ignored "$ignored" -T oneline "$@")" || code=$?
    [ "$code" -eq 0 ] || stop_ci "cargo nextest list --profile $profile (exit code $code)" "$code"
    printf '%s\n' "$out" | sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//' | grep -v '^$' || true
}

# Fails unless RO_TEST_DB_URL is set in the environment or in a .env above the repository root
# (the lookup TestDb does; real environment variables win). The value is never printed (R-SEC-1).
assert_test_db_configured() {
    if [ -n "${RO_TEST_DB_URL:-}" ] && [ -n "$(printf '%s' "$RO_TEST_DB_URL" | tr -d '[:space:]')" ]; then return 0; fi
    local dir
    dir="$(pwd)"
    while :; do
        if [ -f "$dir/.env" ] && grep -Eq '^[[:space:]]*RO_TEST_DB_URL[[:space:]]*=[[:space:]]*[^[:space:]]' "$dir/.env"; then return 0; fi
        [ "$dir" = "/" ] || [ "$dir" = "$(dirname "$dir")" ] && break
        dir="$(dirname "$dir")"
    done
    stop_ci "RO_TEST_DB_URL is not set (environment or .env). DB tests never skip (R-TEST-2): copy .env.example to .env and fill it in." 1
}

assert_legacy_root() {
    [ -d "$LEGACY_ROOT" ] || stop_ci "the full-data tests need $LEGACY_ROOT (the Node prototype); it is missing. They never skip (R-TEST-2)." 1
}

# RO_WIRE_LOG_DIR, else .superpowers/inputs/wire beside the main checkout's .git (the git common
# directory).
assert_wire_log() {
    local dir common
    if [ -n "${RO_WIRE_LOG_DIR:-}" ]; then dir="$RO_WIRE_LOG_DIR"; else
        common="$(git rev-parse --path-format=absolute --git-common-dir)" ||
            stop_ci "git rev-parse --git-common-dir failed (the default of RO_WIRE_LOG_DIR)" 1
        dir="$(dirname "$common")/.superpowers/inputs/wire"
    fi
    [ -f "$dir/$WIRE_LOG_FILE" ] || stop_ci "the full-data tests need this server's development wire log copy $dir/$WIRE_LOG_FILE (RO_WIRE_LOG_DIR, by default .superpowers/inputs/wire of the main checkout; docs/tools/ci.md); it is missing. They never skip (R-TEST-2)." 1
    export RO_WIRE_LOG_DIR="$dir"
}

# Runs one test category. Args: category allow-empty(0/1) [packages...]; no packages = workspace.
# With allow-empty a category that selects no test in the packages is reported, not failed (affected).
# The ro-uexport full tests (tools/ro-uexport/tests/RoUexport.FullTests: the committed ground heights against the
# installed client) are .NET and need the Windows client; scripts/ci.ps1 runs them in `full`, this script cannot.
note_uexport_full() {
    echo "==> ro-uexport full tests: NOT run by ci.sh (.NET, Windows client needed); scripts/ci.ps1 -Scope full runs them"
}

# Category `<name>-ignored` runs the ignored tests of profile `<name>` (`--run-ignored only`;
# build-2026-12-04 with full).
run_tests() {
    local cat="$1" allow_empty="$2" profile ignored where name start count code=0
    shift 2
    # Packages are chosen with a filterset, not `-p`: `-p` unifies features differently and rebuilds
    # crates the workspace build (category guard) already built.
    local sel=(--workspace)
    if [ $# -eq 0 ]; then where="workspace"; else
        local p expr=""
        for p in "$@"; do expr="${expr:+$expr | }package(=$p)"; done
        sel+=(-E "$expr")
        where="$*"
    fi
    case "$cat" in
        all) profile=default; ignored=default ;;
        full) profile=default; ignored=only ;;
        *-ignored) profile="${cat%-ignored}"; ignored=only ;;
        *) profile="$cat"; ignored=default ;;
    esac
    name="tests: $cat ($where)"
    echo "==> $name"
    start=$SECONDS
    count="$(test_list "$profile" "$ignored" "${sel[@]}" | wc -l | tr -d ' ')"
    if [ "$count" -eq 0 ]; then
        if [ "$allow_empty" = 1 ]; then
            add_result "$name" none $((SECONDS - start)) "no test of this category in the affected crates"
            echo "    no $cat test in the affected crates"
            return 0
        fi
        add_result "$name" FAILED $((SECONDS - start)) "selected no test"
        stop_ci "$name selected no test (vacuum guard, R-TEST-3)" 1
    fi
    case " $DB_CATEGORIES " in *" $profile "*) assert_test_db_configured ;; esac
    if [ "$ignored" = only ]; then assert_legacy_root; assert_wire_log; fi
    if { [ "$cat" = heavy ] || [ "$cat" = all ]; } && [ $# -eq 0 ]; then
        # K130: build the snapshot templates first, one test per content-consumer binary, so that no
        # test thread of the run below waits for another test's template build.
        echo "==> snapshot templates (K130)"
        cargo nextest run --profile "$profile" -E 'test(=the_snapshot_template_is_built)' --no-tests=fail "${sel[@]}" || code=$?
        if [ "$code" -ne 0 ]; then
            add_result "$name" FAILED $((SECONDS - start)) "snapshot templates: exit code $code"
            stop_ci "$name: the snapshot templates were not built (exit code $code)" "$code"
        fi
    fi
    cargo nextest run --profile "$profile" --run-ignored "$ignored" "${sel[@]}" || code=$?
    if [ "$code" -ne 0 ]; then
        add_result "$name" FAILED $((SECONDS - start)) "exit code $code"
        stop_ci "$name (exit code $code)" "$code"
    fi
    add_result "$name" ok $((SECONDS - start)) "$count tests"
    TOTAL_TESTS=$((TOTAL_TESTS + count))
    [ "$cat" = all ] || add_category "${cat%-ignored}"
}

# The binary-id alternatives of one `key = """ ... """` filterset in `section` of .config/nextest.toml
# (e.g. `[profile.db]` + default-filter, `[[profile.default.overrides]]` + filter), one per line in the
# global FILTER_ALTS (stop_ci must run in the caller's shell), sorted and unique: `E <binary id>`
# (exact) or `R <regex>` (the body of `binary_id(/^...$/)`). The section must occur exactly once. The
# value of its `test-group` key, if any, goes to FILTER_GROUP. Only this subset of the nextest filterset
# language is understood: `binary_id(<name>)` and `binary_id(/^<literal or [a-z] range characters>$/)`
# joined by `|`. Anything else is an error (stop_ci), so the category guard can never silently
# mis-classify a binary. ci.ps1 implements the same subset.
read_filter() { # section key
    local out
    out="$(awk -v target="$1" -v key="$2" '
        function fail(m) { print "ERR " m; failed = 1; exit }
        { sub(/\r$/, "") }
        !infilter && /^[ \t]*\[/ { t = $0; gsub(/[ \t]/, "", t); insec = (t == target); if (insec) nsec++; next }
        !insec { next }
        infilter {
            if ($0 ~ /^"""[ \t]*$/) { infilter = 0; got = 1; next }
            if (index($0, "\"\"\"") > 0 || index($0, "#") > 0) fail("unsupported syntax in the " key " of " target ": " $0)
            buf = buf $0 "\n"; next
        }
        $0 ~ "^[ \t]*" key "[ \t]*=" {
            if ($0 !~ "^" key "[ \t]*=[ \t]*\"\"\"[ \t]*$" || got) fail(key " of " target " must be one multi-line triple-quoted string")
            infilter = 1; next
        }
        /^test-group[ \t]*=/ { g = $0; sub(/^test-group[ \t]*=[ \t]*/, "", g); gsub(/[ \t'"'"'"]/, "", g); group = g }
        END {
            if (failed) exit 0
            if (nsec != 1) { print "ERR " target " must occur exactly once in .config/nextest.toml (found " nsec + 0 ")"; exit 0 }
            if (infilter) { print "ERR unterminated " key " of " target; exit 0 }
            if (!got) { print "ERR " target " has no " key; exit 0 }
            AL = "0123456789abcdefghijklmnopqrstuvwxyz"
            n = split(buf, parts, "|")
            for (i = 1; i <= n; i++) {
                p = parts[i]; gsub(/^[ \t\n]+|[ \t\n]+$/, "", p)
                if (p ~ /^binary_id\([A-Za-z0-9_][A-Za-z0-9_:\/.-]*\)$/) { sub(/^binary_id\(/, "", p); sub(/\)$/, "", p); print "E " p }
                else if (p ~ /^binary_id\(\/\^([A-Za-z0-9_:-]|\[[a-z0-9]-[a-z0-9]\])*\$\/\)$/) {
                    sub(/^binary_id\(\//, "", p); sub(/\/\)$/, "", p)
                    r = p
                    while (match(r, /\[[a-z0-9]-[a-z0-9]\]/)) {
                        if (index(AL, substr(r, RSTART + 1, 1)) > index(AL, substr(r, RSTART + 3, 1))) { print "ERR reversed character range in " p; exit 0 }
                        r = substr(r, RSTART + RLENGTH)
                    }
                    print "R " p
                }
                else { print "ERR unsupported filterset in " target " (only binary_id(<name>) and binary_id(/^..$/) joined by |): " p; exit 0 }
            }
            print "G " group
        }' .config/nextest.toml)" || stop_ci "reading .config/nextest.toml failed" 1
    local err
    err="$(printf '%s\n' "$out" | grep -m1 '^ERR ' || true)"
    [ -z "$err" ] || stop_ci "category guard: ${err#ERR }" 1
    FILTER_GROUP="$(printf '%s\n' "$out" | sed -n 's/^G //p')"
    FILTER_ALTS="$(printf '%s\n' "$out" | grep -v '^G ' | LC_ALL=C sort -u || true)"
    [ -n "$FILTER_ALTS" ] || stop_ci "category guard: the $2 of $1 is empty" 1
}

# Every non-ignored test must be in exactly one of the quick/db/heavy/golden/parity/build-2026-12-04 profiles (ignored
# tests are the `full` category). Fails on a test binary in no category or in two. Lists the workspace
# ONCE (default profile without its default-filter, which leaves out the parity category) and
# evaluates the profiles' default-filters itself: one `nextest list` per
# profile executes every test binary each time (minutes). The `db-tests` test group (connection
# budget, docs/tools/ci.md) selects the db, heavy, parity and build-2026-12-04 binaries with an override
# filter that must hold exactly the alternatives of those profiles' lists; that is checked here too.
category_guard() {
    echo "==> category guard"
    local LC_ALL=C
    local start=$SECONDS listing cat alt kind val bin line problems=0 total db_alts=""
    declare -A exact=() regexes=()
    for cat in $TEST_CATEGORIES; do
        regexes[$cat]=""
        read_filter "[profile.$cat]" default-filter
        case " $DB_CATEGORIES " in *" $cat "*) db_alts+="$FILTER_ALTS"$'\n' ;; esac
        while IFS= read -r alt; do
            kind="${alt%% *}"; val="${alt#* }"
            if [ "$kind" = E ]; then exact["$cat|$val"]=1; else regexes[$cat]+="$val"$'\n'; fi
        done <<< "$FILTER_ALTS"
    done
    db_alts="$(printf '%s' "$db_alts" | grep -v '^$' | LC_ALL=C sort -u || true)"
    read_filter "[[profile.default.overrides]]" filter
    if [ "$FILTER_GROUP" != "db-tests" ]; then
        echo "    [[profile.default.overrides]] must have test-group = 'db-tests' (found '${FILTER_GROUP:-none}')"; problems=$((problems + 1))
    fi
    if [ "$FILTER_ALTS" != "$db_alts" ]; then
        echo "    the filter of [[profile.default.overrides]] (test group db-tests) differs from the default-filters of [profile.db], [profile.heavy], [profile.parity] and [profile.$OLDER_BUILD_CATEGORY]:"
        diff <(printf '%s\n' "$db_alts") <(printf '%s\n' "$FILTER_ALTS") | sed -n "s/^</      only in profile db, heavy, parity or $OLDER_BUILD_CATEGORY: /p;s/^>/      only in the override: /p"
        problems=$((problems + 1))
    fi
    listing="$(test_list default default --ignore-default-filter --workspace)"
    total="$(printf '%s\n' "$listing" | grep -c . || true)"
    if [ "$total" -eq 0 ]; then echo "    the workspace lists no test at all"; problems=$((problems + 1)); fi
    while IFS= read -r bin; do
        [ -n "$bin" ] || continue
        local hit=()
        for cat in $TEST_CATEGORIES; do
            if [ -n "${exact["$cat|$bin"]:-}" ]; then hit+=("$cat"); continue; fi
            while IFS= read -r val; do
                [ -n "$val" ] || continue
                if [[ $bin =~ $val ]]; then hit+=("$cat"); break; fi
            done <<< "${regexes[$cat]}"
        done
        if [ ${#hit[@]} -eq 0 ]; then echo "    test binary in no category: $bin"; problems=$((problems + 1))
        elif [ ${#hit[@]} -gt 1 ]; then echo "    in two categories ($(IFS=,; echo "${hit[*]}" | sed 's/,/, /g')): $bin"; problems=$((problems + 1)); fi
    done < <(printf '%s\n' "$listing" | cut -d' ' -f1 | sort -u)
    if [ "$problems" -ne 0 ]; then
        add_result "category guard" FAILED $((SECONDS - start)) "$problems problems"
        stop_ci "category guard: classify every test binary in .config/nextest.toml and the table in docs/tools/ci.md" 1
    fi
    add_result "category guard" ok $((SECONDS - start)) "$total tests, each in one category"
}

# ---------------------------------------------------------------- affected

AFFECTED_PACKAGES=()
AFFECTED_ALL=0
AFFECTED_WIDE=" "

changed_paths() {
    local committed local_changes untracked
    committed="$(git diff --name-only "$BASE...HEAD")" || stop_ci "git diff $BASE...HEAD failed (is --base a valid ref?)" 1
    local_changes="$(git diff --name-only HEAD)" || stop_ci "git diff HEAD failed" 1
    untracked="$(git ls-files --others --exclude-standard)" || stop_ci "git ls-files failed" 1
    printf '%s\n%s\n%s\n' "$committed" "$local_changes" "$untracked" | grep -v '^$' | sort -u || true
}

find_python() {
    if command -v python3 > /dev/null 2>&1 && python3 -c '' > /dev/null 2>&1; then echo python3
    elif command -v python > /dev/null 2>&1; then echo python
    else stop_ci "affected needs python3 to read cargo metadata" 1; fi
}

# Lines `<name> <repo-relative dir> <comma-separated workspace packages depending on it>
# <comma-separated dependency keys of its manifest (rename, else package name; all kinds)>`.
workspace_graph() {
    local py meta
    py="$(find_python)"
    meta="$(cargo metadata --no-deps --format-version 1)" || stop_ci "cargo metadata failed" 1
    printf '%s' "$meta" | "$py" -c '
import json, os, sys
m = json.load(sys.stdin)
root = m["workspace_root"].replace("\\", "/").rstrip("/") + "/"
names = {p["name"] for p in m["packages"]}
rdeps = {n: set() for n in names}
for p in m["packages"]:
    for d in p["dependencies"]:
        if d.get("path") and d["name"] in names:
            rdeps[d["name"]].add(p["name"])
for p in m["packages"]:
    d = os.path.dirname(p["manifest_path"]).replace("\\", "/")
    if d.lower().startswith(root.lower()):
        d = d[len(root):]
    keys = sorted({x.get("rename") or x["name"] for x in p["dependencies"]})
    print(p["name"], d, ",".join(sorted(rdeps[p["name"]])) or "-", ",".join(keys) or "-")
' || stop_ci "reading cargo metadata failed" 1
}

# Root Cargo.toml and Cargo.lock (docs/tools/ci.md "affected"); ci.ps1 implements the same rules in
# Get-CargoTomlPlan / Get-CargoLockPlan. Arguments: toml|lock, the file at the merge base (empty
# when it did not exist there), the current file; the workspace graph on stdin. Prints
# `all <detail>` or `crates <comma-separated packages or -> <detail>`.
MANIFEST_PY='
import re, sys

def split_tables(lines):
    tables = {"": []}
    name = ""
    for raw in lines:
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        m = re.match(r"^\[\[?([^\[\]]+)\]\]?\s*(#.*)?$", line)
        if m:
            name = re.sub(r"[\s\"\x27]", "", m.group(1))
            tables.setdefault(name, [])
            if line.startswith("[["):
                tables[name].append("[[]]")
            continue
        tables[name].append(line)
    return tables

def split_entries(lines):
    entries, key = {}, ""
    for line in lines:
        m = re.match(r"^[\"\x27]?([A-Za-z0-9_.-]+)[\"\x27]?\s*=", line)
        if m:
            key = m.group(1)
            entries[key] = line
            continue
        entries[key] = entries[key] + "\n" + line if key in entries else line
    return entries

def changed_entries(old, new):
    o, n = split_entries(old), split_entries(new)
    return [k for k in sorted(set(o) | set(n)) if o.get(k) != n.get(k) or (k in o) != (k in n)]

def toml_plan(old, new, graph):
    ot, nt = split_tables(old), split_tables(new)
    dep_keys, members, other = set(), [], []
    for t in sorted(set(ot) | set(nt)):
        if ot.get(t) == nt.get(t) and (t in ot) == (t in nt):
            continue
        o, n = ot.get(t, []), nt.get(t, [])
        if t == "workspace.dependencies":
            dep_keys.update(k.split(".", 1)[0] for k in changed_entries(o, n))
        elif t.startswith("workspace.dependencies."):
            dep_keys.add(t[len("workspace.dependencies."):].split(".", 1)[0])
        elif t == "workspace":
            for k in changed_entries(o, n):
                (members if k in ("members", "exclude") else other).append(k if k in ("members", "exclude") else "workspace." + k)
        else:
            other.append("[%s]" % t if t else "top-level keys")
    if other:
        return "all", [], "changed: " + ", ".join(other)
    dep_keys.discard("")
    add = sorted(p for p, keys in graph.items() if dep_keys & set(keys))
    detail = []
    if dep_keys:
        detail.append("workspace dependencies changed: " + " ".join(sorted(dep_keys)))
    if members:
        detail.append("workspace %s changed" % "/".join(members))
    return "crates", add, "; ".join(detail) or "comments or formatting only"

def read_lock(lines):
    pkgs, head, cur, in_deps = {}, [], None, False
    def finish():
        if cur is not None:
            pkgs["%s %s" % (cur["name"], cur["version"])] = cur
    for raw in lines:
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line == "[[package]]":
            finish()
            cur = {"name": "", "version": "", "source": "", "text": "", "deps": []}
            in_deps = False
            continue
        if line.startswith("["):
            finish()
            cur = None
            head.append(line)
            continue
        if cur is None:
            head.append(line)
            continue
        cur["text"] += line + "\n"
        if in_deps:
            if line == "]":
                in_deps = False
            else:
                m = re.match(r"^\"([^\"]+)\",?$", line)
                if m:
                    cur["deps"].append(m.group(1))
            continue
        m = re.match(r"^(name|version|source) = \"(.*)\"$", line)
        if m:
            cur[m.group(1)] = m.group(2)
            continue
        m = re.match(r"^dependencies = \[(.*)$", line)
        if m:
            cur["deps"].extend(re.findall(r"\"([^\"]+)\"", m.group(1)))
            in_deps = "]" not in m.group(1)
    finish()
    return pkgs, "\n".join(head)

def lock_plan(old, new, graph):
    o, ohead = read_lock(old)
    n, nhead = read_lock(new)
    if ohead != nhead:
        return "all", [], "lock file header changed"
    changed = {k for k in n if k not in o or o[k]["text"] != n[k]["text"]}
    by_name = {}
    for k in sorted(n):
        by_name.setdefault(n[k]["name"], k)
    add = []
    for k in sorted(n):
        if n[k]["source"] or n[k]["name"] not in graph:
            continue
        seen, queue = {k}, [k]
        while queue:
            c = queue.pop(0)
            if c in changed:
                add.append(n[k]["name"])
                break
            for d in n[c]["deps"]:
                parts = d.split(" ")
                dk = "%s %s" % (parts[0], parts[1]) if len(parts) >= 2 else by_name.get(parts[0])
                if dk and dk in n and dk not in seen:
                    seen.add(dk)
                    queue.append(dk)
    names = sorted(changed)
    shown = ", ".join(names[:6]) + (", ... (%d in all)" % len(names) if len(names) > 6 else "")
    return "crates", sorted(add), ("lock entries new or changed: " + shown) if names else "no lock entry new or changed"

mode, old_path, new_path = sys.argv[1], sys.argv[2], sys.argv[3]
graph = {}
for line in sys.stdin:
    f = line.split()
    if len(f) >= 4:
        graph[f[0]] = [] if f[3] == "-" else f[3].split(",")
if not old_path:
    print("all - Cargo.%s added or removed" % mode)
    sys.exit(0)
try:
    old = open(old_path, encoding="utf-8-sig").read().splitlines()
    new = open(new_path, encoding="utf-8-sig").read().splitlines()
except OSError:
    print("all - Cargo.%s added or removed" % mode)
    sys.exit(0)
kind, add, detail = (toml_plan if mode == "toml" else lock_plan)(old, new, graph)
print(kind, ",".join(add) or "-", detail)
'

# `manifest_plan <toml|lock> <graph>`: runs MANIFEST_PY on Cargo.<mode> versus the merge base.
manifest_plan() {
    local mode="$1" graph="$2" file mb old="" py out
    file="Cargo.$mode"
    py="$(find_python)"
    mb="$(git merge-base "$BASE" HEAD)" || stop_ci "git merge-base $BASE HEAD failed" 1
    if git cat-file -e "$mb:$file" 2> /dev/null; then
        old="$(mktemp)"
        git show "$mb:$file" > "$old" || stop_ci "git show $mb:$file failed" 1
    fi
    out="$(printf '%s\n' "$graph" | "$py" -c "$MANIFEST_PY" "$mode" "$old" "$file")" || out="all - reading $file failed"
    [ -n "$old" ] && rm -f "$old"
    printf '%s\n' "$out"
}

# The mapping table is documented in docs/tools/ci.md ("affected"); ci.ps1 has the same rules.
# Whether a line `// covers: <record id>` was added or removed in a source file (G-K36-12): the
# implementation matrix is built from these markers, and its test lives in ro-codegen.
covers_changed() { # path merge-base
    { git diff --no-color -U0 "$2" -- "$1"; git ls-files --others --exclude-standard -- "$1" | while IFS= read -r f; do sed 's/^/+/' "$f"; done; } \
        | grep -E '^[+-][[:space:]]*//[[:space:]]*covers:' > /dev/null # not -q: it would end the pipe early (pipefail)
}

plan_affected() {
    local graph changed path add wide all what dir name note m kind base_commit
    base_commit="$(git merge-base "$BASE" HEAD)" || stop_ci "git merge-base $BASE HEAD failed" 1
    graph="$(workspace_graph)"
    changed="$(changed_paths)"
    declare -A pkgs=()
    local any=0
    while IFS= read -r path; do
        [ -n "$path" ] || continue
        any=1; add=""; wide=""; all=0; note=""
        case "$path" in
            tools/gathering-stats/* | tools/capture-content/* | tools/monster-calibration/*) wide="codegen" ;; # Python generators (audit C-4, K400)
            crates/*/* | tools/*/*)
                dir="$(printf '%s' "$path" | cut -d/ -f1-2)"
                name="$(printf '%s\n' "$graph" | awk -v d="$dir" '$2 == d { print $1 }')"
                if [ -z "$name" ]; then all=1; else
                    add="$name"
                    case "$dir" in crates/ro-protocol | crates/ro-db | tools/ro-codegen | tools/ro-import) wide="codegen" ;; esac
                fi
                case "$path" in
                    *.rs) if covers_changed "$path" "$base_commit"; then add="$add ro-codegen"; note="covers marker"; fi ;;
                esac ;;
            catalog/*) wide="codegen golden"; add="ro-codegen ro-net-ue" ;;
            migrations/content/9[0-9][0-9][0-9]_*) wide="db codegen"; add="ro-db" ;; # the generators' block
            migrations/*) wide="db"; add="ro-db" ;;
            .sqlx/*) wide="codegen"; add="ro-db ro-import ro-content" ;;
            docs/data/mapping/*) wide="codegen"; add="ro-import ro-server" ;; # ro-server/build.rs stamps them
            scripts/db/*) add="ro-db ro-server" ;; # grants.sql is built into ro-db
            scripts/deploy.sh | scripts/ops/* | ops/* | docs/tools/monitoring.md) add="ro-server" ;; # compared with the code by its tests
            docs/protocol/*) wide="codegen" ;;
            tests/golden/*) wide="golden" ;;
            config/*) add="ro-server" ;;
            data/builds/*) wide="codegen"; add="ro-import ro-server" ;;
            data/official-values/*) wide="codegen" ;; # the generators' tracked values
            deny.toml) wide="deny" ;;
            .config/nextest.toml) ;; # a new test binary: its crate is affected and the category guard runs
            scripts/ci.ps1 | scripts/ci.sh | scripts/tests/test_ci_affected.py)
                # K315: with --no-dependents the CI scripts' own tests, else `all` (the tests are an unknown path then).
                if [ "$NO_DEPENDENTS" = 1 ]; then wide="ciscripts"; else all=1; fi ;;
            Cargo.toml | Cargo.lock)
                m="$(manifest_plan "${path#Cargo.}" "$graph")"
                kind="${m%% *}"; m="${m#* }"
                if [ "$kind" = all ]; then all=1; else [ "${m%% *}" = "-" ] || add="${m%% *}"; add="${add//,/ }"; fi
                note="${m#* }" ;;
            rust-toolchain.toml | clippy.toml | .config/* | .cargo/*) all=1 ;;
            docs/* | graphify-out/* | .claude/* | release/* | scripts/lua/* | scripts/build.bat | scripts/build.sh \
                | scripts/start.bat | scripts/start.sh | scripts/release.sh | .gitignore | .gitattributes | .env.example) ;;
            */*) all=1 ;; # unknown paths fail safe
            *.md) ;;
            *) all=1 ;;
        esac
        what=""
        [ "$all" = 1 ] && what="all"
        [ -n "$add" ] && what="${what:+$what; }crates: $add"
        [ -n "$wide" ] && what="${what:+$what; }categories: $wide"
        [ -n "$what" ] || what="fmt/clippy only"
        [ -n "$note" ] && what="$what ($note)"
        echo "    $path -> $what"
        [ "$all" = 1 ] && AFFECTED_ALL=1
        local w a
        for w in $wide; do case "$AFFECTED_WIDE" in *" $w "*) ;; *) AFFECTED_WIDE="$AFFECTED_WIDE$w " ;; esac; done
        for a in $add; do pkgs[$a]=1; done
    done <<< "$changed"
    [ "$any" = 1 ] || echo "    no changed file"
    # Reverse dependencies, transitively (all dependency kinds); none with --no-dependents (K315: the
    # rounds test only the changed crates, clippy still compiles the dependents, the phase close tests them).
    local queue=("${!pkgs[@]}") p r rlist
    [ "$NO_DEPENDENTS" = 1 ] && queue=()
    while [ ${#queue[@]} -gt 0 ]; do
        p="${queue[0]}"; queue=("${queue[@]:1}")
        rlist="$(printf '%s\n' "$graph" | awk -v n="$p" '$1 == n { print $3 }')"
        [ "$rlist" = "-" ] && continue
        for r in ${rlist//,/ }; do
            if [ -z "${pkgs[$r]:-}" ]; then pkgs[$r]=1; queue+=("$r"); fi
        done
    done
    if [ ${#pkgs[@]} -gt 0 ]; then
        mapfile -t AFFECTED_PACKAGES < <(printf '%s\n' "${!pkgs[@]}" | sort)
    fi
}

# ---------------------------------------------------------------- steps

fmt_step() { run_step "cargo fmt" cargo fmt --all --check; }
clippy_step() { run_step "cargo clippy" cargo clippy --workspace --all-targets -- -D warnings; }
deny_step() { run_step "cargo deny" cargo deny check; add_category deny; }
sqlx_step() {
    # Proc macros are not re-run when an env var changes, so force the crates with `query!` macros to expand them offline (G-P8-05).
    # In a build directory of its own, as in ci.ps1: a clean in the main one made every later step rebuild
    # ro-db and all crates that depend on it. There the crates with `query!` macros are cleaned only when
    # the offline data differs from the data of the last run, because cargo does not track `.sqlx/`.
    run_step "sqlx offline data usable" sh -c '
        set -e
        target="${CARGO_TARGET_DIR:-target}"
        stamp=$(cat .sqlx/*.json | sha256sum)
        if [ "$stamp" != "$(cat "$target/sqlx-data.stamp" 2>/dev/null)" ]; then
            cargo clean -p ro-db -p ro-content -p ro-import
            mkdir -p "$target"
            printf "%s\n" "$stamp" > "$target/sqlx-data.stamp"
        fi
        cargo clean -p ro-db -p ro-content -p ro-import --target-dir "$target/sqlx-check"
        cargo check -p ro-db -p ro-content -p ro-import --all-targets --target-dir "$target/sqlx-check"'
}
# The tests of the `affected` mapping (K315), the ci.sh half: ci.ps1 runs both halves (it needs Windows
# PowerShell). Nothing is built: a fake `cargo` answers `cargo metadata`.
ci_script_tests() {
    local py
    py="$(find_python)"
    run_step "ci script tests" "$py" scripts/tests/test_ci_affected.py ShAffected
    add_category ciscripts
}
# The client build we serve: the one setting is client_build in config/*.toml.
served_build() { sed -n 's/^client_build = "\(.*\)".*/\1/p' config/production.toml; }
codegen_checks() {
    local build
    build="$(served_build)"
    run_step "ro-codegen validate" cargo run -p ro-codegen -- validate --catalog catalog --build "$build"
    # Generated code and documents must match the catalog (R-PROTO-4).
    run_step "ro-codegen check" cargo run -p ro-codegen -- check --catalog catalog --build "$build"
    # Every mapping file obeys docs/data/mapping/_format.md, and every source file it names is in the
    # committed manifest of the snapshot (files of the asset exporter, Task 14E, are listed as pending).
    run_step "ro-import check-mappings" cargo run -p ro-import -- check-mappings --build "$build"
    # The generators of the official values (K288, audit C-4): their tests, and `--check` that the tracked
    # files and migrations are what a run would write (gathering-stats reads the build snapshot).
    local py
    py="$(find_python)"
    run_step "gathering-stats tests" "$py" -m unittest discover -s tools/gathering-stats
    run_step "gathering-stats check" "$py" tools/gathering-stats/generate.py --check
    run_step "capture-content tests" "$py" -m unittest discover -s tools/capture-content
    run_step "capture-content check" "$py" tools/capture-content/generate.py --check
    # K400: the monster calibration's tests, and that its tracked outputs are what a run would write.
    run_step "monster-calibration tests" "$py" -m unittest discover -s tools/monster-calibration
    run_step "monster-calibration check" "$py" tools/monster-calibration/calibrate.py --check
}

# The goldens of the recordings of client build 2026-12-04 (K272 (2), docs/tools/switch-build.md section 5): the
# protocol code is generated for 2026-12-04, the category runs (with `full` also its ignored tests), and the
# served build's code is generated again, so the tree is left as committed (also when a step fails: the EXIT
# trap). Refused while the generated folders hold changes, which the generation would overwrite.
RESTORE_BUILD=""
restore_generated() {
    [ -n "$RESTORE_BUILD" ] || return 0
    local back="$RESTORE_BUILD"
    RESTORE_BUILD=""
    echo "==> ro-codegen generate (back to $back)"
    cargo run -q -p ro-codegen -- generate --catalog catalog --build "$back" ||
        echo "    the code of $back was NOT generated again: run ro-codegen generate --catalog catalog --build $back"
}
older_build_goldens() {
    local served dirty left
    served="$(served_build)"
    [ "$served" != "$OLDER_BUILD" ] || stop_ci "--scope $OLDER_BUILD_CATEGORY: config/production.toml serves $OLDER_BUILD already; run --scope golden" 2
    dirty="$(git status --porcelain -- crates/ro-protocol/src/generated docs/protocol)" || stop_ci "git status failed" 1
    [ -z "$dirty" ] || stop_ci "--scope $OLDER_BUILD_CATEGORY: crates/ro-protocol/src/generated or docs/protocol has changes the generation would overwrite: $dirty" 1
    RESTORE_BUILD="$served"
    trap restore_generated EXIT
    run_step "ro-codegen generate ($OLDER_BUILD)" cargo run -q -p ro-codegen -- generate --catalog catalog --build "$OLDER_BUILD"
    run_tests "$OLDER_BUILD_CATEGORY" 0
    if want full; then run_tests "$OLDER_BUILD_CATEGORY-ignored" 0; fi
    RESTORE_BUILD=""
    trap - EXIT
    run_step "ro-codegen generate ($served)" cargo run -q -p ro-codegen -- generate --catalog catalog --build "$served"
    left="$(git status --porcelain -- crates/ro-protocol/src/generated docs/protocol)" || stop_ci "git status failed" 1
    [ -z "$left" ] || stop_ci "the generated folders differ from the commit after the generation of $served: $left" 1
}

# ---------------------------------------------------------------- main

if want affected; then
    echo "==> affected (base $BASE)"
    plan_affected
    [ "$AFFECTED_ALL" = 1 ] && WANT[all]=1
    for w in $AFFECTED_WIDE; do WANT[$w]=1; done
    if [ "$NO_DEPENDENTS" = 1 ]; then crates_mode="changed only, no reverse dependencies"; else crates_mode="with reverse dependencies"; fi
    echo "    affected crates ($crates_mode): ${AFFECTED_PACKAGES[*]:-none}"
fi
if [ "$DRY_RUN" = 1 ]; then
    want affected || { echo "dry run: --dry-run only prints the affected mapping; add --scope affected"; exit 2; }
    wide_list="$(for k in "${!WANT[@]}"; do case "$k" in affected | all) ;; *) echo "$k" ;; esac; done | sort | paste -sd, -)"
    workspace=no; want all && workspace=all
    crates_list="$(printf '%s\n' "${AFFECTED_PACKAGES[@]+"${AFFECTED_PACKAGES[@]}"}" | { grep -v '^$' || true; } | paste -sd, -)"
    echo "dry run: workspace=$workspace wide categories=${wide_list:-none} crates=${crates_list:-none}"
    exit 0
fi

# `all` is exactly the pre-K72 gate (plus the category guard); it already covers quick/db/heavy/golden/codegen/deny.
if want all; then
    for c in quick db heavy golden codegen deny; do add_category "$c"; done
    fmt_step
    sqlx_step
    clippy_step
    category_guard
    assert_test_db_configured
    run_tests all 0
    deny_step
    codegen_checks
    ci_script_tests
    if want full; then run_tests full 0; note_uexport_full; fi
    # `all` leaves out the parity category (the default profile's filter); a requested `parity`
    # still runs, after `full`: never dropped silently (R-TEST-2; acceptance: --scope all,full,parity).
    want parity && run_tests parity 0
    # Likewise the goldens of 2026-12-04 (the default profile leaves them out too).
    if want "$OLDER_BUILD_CATEGORY"; then older_build_goldens; fi
    write_summary OK
    exit 0
fi

if want quick || want affected; then fmt_step; fi
if want codegen; then sqlx_step; fi
if want quick || want affected; then clippy_step; fi
runs_tests=0
if want quick || want db || want heavy || want golden || [ ${#AFFECTED_PACKAGES[@]} -gt 0 ]; then runs_tests=1; fi
if want quick || { want affected && [ "$runs_tests" = 1 ]; }; then category_guard; fi
for cat in $TEST_CATEGORIES; do
    [ "$cat" != "$OLDER_BUILD_CATEGORY" ] || continue # its own step below, around a generation
    if want "$cat"; then run_tests "$cat" 0
    elif [ ${#AFFECTED_PACKAGES[@]} -gt 0 ]; then
        case " $NOT_AFFECTED_CATEGORIES " in
            *" $cat "*) ;;
            *) run_tests "$cat" 1 "${AFFECTED_PACKAGES[@]}" ;;
        esac
    fi
done
if want full; then run_tests full 0; note_uexport_full; fi
if want "$OLDER_BUILD_CATEGORY"; then older_build_goldens; fi
if want deny; then deny_step; fi
if want codegen; then codegen_checks; add_category codegen; fi
if want ciscripts; then ci_script_tests; fi
if { want quick || want affected; } && [ -z "$(printf '%s\n' "${CATEGORIES_RUN[@]+"${CATEGORIES_RUN[@]}"}" | grep -x quick)" ]; then
    CATEGORIES_RUN=("fmt+clippy" "${CATEGORIES_RUN[@]+"${CATEGORIES_RUN[@]}"}")
fi
write_summary OK
exit 0
