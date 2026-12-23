#!/usr/bin/env bash
# Phase 0 acceptance (plan Task 22, spec section 17 "Phase 0", decisions K84-K87): the Linux (and Git
# Bash) equivalent of scripts/phase0-acceptance.ps1, step for step (promised by the Phase 0 plan, Task 22
# step 1; written in Phase 1 Task 40).
#   1  scripts/ci.sh --scope all. ci.sh has no .NET `uexport` steps: they are reported as "Windows only"
#      (scripts/ci.ps1), never as passed.
#   2  cargo nextest run --workspace --run-ignored all (the `full` tests read RO_LEGACY_ROOT, default
#      C:/riseonlinepoc)
#   3  ro-import import + report --build <build> into a scratch database (diff 0 per table, schema-only
#      tables listed apart), then the seed tools level-spawner (K78) and copy-drops (K61, K79)
#   4  ro-codegen check
#   5  coverage report: records "required for Phase 1" that are not verified (spec section 17 wants 0;
#      accepted by K86 at the Phase 0 acceptance)
#   6  ro-zlib oracle vectors (at least 432, all byte-exact)
#   7  NMT and TCP golden round trips (compared sample counts against fixtures.toml min_samples)
#   8  ro-server development boot against the scratch database, GET /health on loopback, stop. The
#      server is stopped by the admin `shutdown` command (K94 P8: the same path as Ctrl+C; Ctrl+C cannot
#      be sent portably from Git Bash to a native Windows process), and since Phase 1 added listeners the
#      boot uses free loopback ports for all of them (never the defaults of a running server).
#
# Usage: ./scripts/phase0-acceptance.sh [--steps 1,2,...] [--build <build>] [--report <path>]
# The default report is tmp/acceptance/phase0-acceptance-report.sh.md: the committed
# docs/phase-0/acceptance-report.md records the accepted Windows run (K92) and is not overwritten.
# It BUILDS and TESTS: on the development machine it runs only through the test queue (ruling P72).
# Secrets: see scripts/lib/acceptance-common.sh. Exit code 0 when every step passed or is accepted by a
# recorded user decision, 1 otherwise, 2 on wrong arguments.
set -uo pipefail

ACC_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ACC_ROOT" || exit 2
ACC_OUT_DIR="$ACC_ROOT/tmp/acceptance"
ACC_SCRATCH_PREFIX="rizeonline_acceptance_sh_p0_"
mkdir -p "$ACC_OUT_DIR"
# shellcheck source=lib/acceptance-common.sh
. "$ACC_ROOT/scripts/lib/acceptance-common.sh"

STEPS="1,2,3,4,5,6,7,8"
BUILD="2026-12-04"
REPORT=""
COVERAGE_ACCEPTED_BY="K86"
while [ $# -gt 0 ]; do
    case "$1" in
        --steps) STEPS="${2:?--steps needs a value}"; shift 2 ;;
        --build) BUILD="${2:?--build needs a value}"; shift 2 ;;
        --report) REPORT="${2:?--report needs a value}"; shift 2 ;;
        --coverage-accepted-by) COVERAGE_ACCEPTED_BY="${2-}"; shift 2 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
SELECTED=$(tr ',' '\n' <<<"$STEPS" | sort -n -u | tr '\n' ' ')
for n in $SELECTED; do [[ $n =~ ^[1-8]$ ]] || { echo "steps are 1-8, got $n" >&2; exit 2; }; done
COMPLETE=0; [ "$(wc -w <<<"$SELECTED")" -eq 8 ] && COMPLETE=1
[ -n "$REPORT" ] || REPORT="$ACC_OUT_DIR/phase0-acceptance-report.sh.md"

# Documented criteria (as in phase0-acceptance.ps1):
# spec section 17 Phase 0 "Golden": ro-zlib is byte-exact on 432/432 samples.
ZLIB_MIN_CASES=432
# spec section 17 Phase 0 "Catalog": every record required for Phase 1 is verified, i.e. 0 not verified.
COVERAGE_REQUIRED_MAX=0
LEGACY_ROOT="${RO_LEGACY_ROOT:-C:/riseonlinepoc}"
BOOT_TIMEOUT=180
STOP_TIMEOUT=60
COVERAGE="docs/protocol/coverage.md"
GAP_LIST="docs/phase-0/gap-list.md"
FIXTURES="tests/golden/$BUILD/fixtures.toml"
ZLIB_VECTORS="tests/golden/$BUILD/vectors/zlib.json"
STEP_NAMES=(
    ""
    'CI gate: `scripts/ci.sh` (scope `all`; the .NET `uexport` steps are Windows only)'
    'All tests including `#[ignore]` (full): `cargo nextest run --workspace --run-ignored all`'
    "Import parity: \`ro-import import\` + \`report --build $BUILD\` (scratch DB), seeds \`level-spawner\`, \`copy-drops\`"
    '`ro-codegen check`'
    'Coverage: records required for Phase 1 not verified (spec: 0)'
    'zlib oracle vectors (spec: >= 432, all byte-exact)'
    'NMT and TCP golden round trips'
    '`ro-server` development boot + admin `/health`, admin `shutdown` stop'
)

unset DATABASE_URL
export SQLX_OFFLINE=true
acc_init_secrets
# An aborted run stops its server and drops its scratch database (INT and TERM exit through EXIT).
trap acc_cleanup EXIT
trap "exit 130" INT TERM

PROBLEMS=()
problem() { PROBLEMS+=("$1"); }
finish_step() {
    if [ "${#PROBLEMS[@]}" -eq 0 ]; then STATUS=pass; else STATUS=fail; local IFS=';'; NUMBERS="$NUMBERS; ${PROBLEMS[*]}"; fi
}

# `key = <integer>` of `[section]` of fixtures.toml.
toml_int() {
    awk -v sec="$2" -v key="$3" '
        /^[[:space:]]*\[[^]]+\][[:space:]]*$/ { s = $0; gsub(/[][[:space:]]/, "", s); insec = (s == sec); next }
        insec && $0 ~ "^[[:space:]]*" key "[[:space:]]*=[[:space:]]*[0-9]+[[:space:]]*$" { sub(/.*=[[:space:]]*/, ""); print; exit }' "$1"
}

step1() {
    acc_run p0-sh-step1-ci.log bash "$ACC_ROOT/scripts/ci.sh" --scope all
    local code=$? summary
    summary=$(grep -a -E '^CI (OK|FAILED):' "$ACC_OUT_DIR/p0-sh-step1-ci.log" | tail -n 1)
    [ "$code" = 0 ] && [[ $summary == "CI OK:"* ]] || problem "exit code $code"
    NUMBERS="${summary#CI OK: }"; NUMBERS="${NUMBERS#CI FAILED: }"; [ -n "$summary" ] || NUMBERS="no CI summary line, exit code $code"
    NUMBERS="$NUMBERS; uexport (.NET): Windows only, not run by ci.sh (not passed)"
    {
        echo 'Steps of `scripts/ci.sh --scope all`:'; echo; echo '```text'
        grep -a -E '^    [^ ].*[[:space:]](ok|FAILED|none)[[:space:]]+[0-9.,]+s' "$ACC_OUT_DIR/p0-sh-step1-ci.log" | sed 's/^[[:space:]]*//'
        echo '```'
    } > "$DETAILS"
    finish_step
}

step2() {
    if [ ! -d "$LEGACY_ROOT" ]; then
        problem "$LEGACY_ROOT (RO_LEGACY_ROOT, the Node prototype) is missing; the full tests never skip (R-TEST-2)"
        NUMBERS="not run"; finish_step; return
    fi
    export RO_LEGACY_ROOT="$LEGACY_ROOT"
    acc_run p0-sh-step2-ignored-list.log cargo nextest list --workspace --run-ignored only -T oneline || { problem "cargo nextest list failed"; NUMBERS="not run"; finish_step; return; }
    grep -a -E '^[a-z0-9_-]+(::[A-Za-z0-9_/.-]+)? [A-Za-z0-9_:]+$' "$ACC_OUT_DIR/p0-sh-step2-ignored-list.log" > "$ACC_OUT_DIR/p0-sh-ignored.txt"
    acc_run p0-sh-step2-nextest-all.log cargo nextest run --workspace --run-ignored all
    local code=$? ignored missing=0 full_counts t
    acc_nextest_summary "$ACC_OUT_DIR/p0-sh-step2-nextest-all.log"
    acc_passed_tests "$ACC_OUT_DIR/p0-sh-step2-nextest-all.log" > "$ACC_OUT_DIR/p0-sh-passed.txt"
    ignored=$(wc -l < "$ACC_OUT_DIR/p0-sh-ignored.txt")
    full_counts=$(grep -c -E ' (\S+::)?full_counts$' "$ACC_OUT_DIR/p0-sh-ignored.txt" || true)
    { echo 'The `#[ignore]` (full) tests of the run:'; echo; } > "$DETAILS"
    while IFS= read -r t; do
        if grep -F -x -q -- "$t" "$ACC_OUT_DIR/p0-sh-passed.txt"; then echo "- \`$t\`: PASS" >> "$DETAILS"; else echo "- \`$t\`: NOT PASSED" >> "$DETAILS"; missing=$((missing + 1)); fi
    done < "$ACC_OUT_DIR/p0-sh-ignored.txt"
    [ "$code" = 0 ] || problem "exit code $code"
    [ "$NX_RUN" -gt 0 ] || problem "no test ran (vacuum guard, R-TEST-3)"
    [ "$NX_FAILED" = 0 ] && [ "$NX_PASSED" = "$NX_RUN" ] || problem "$NX_FAILED failed"
    [ "$ignored" -gt 0 ] || problem "no ignored (full) test listed"
    [ "$full_counts" -gt 0 ] || problem "no full_counts test listed"
    [ "$missing" = 0 ] || problem "$missing ignored test(s) without a PASS line"
    NUMBERS="$NX_RUN tests run, $NX_PASSED passed, $NX_FAILED failed, $NX_SKIPPED skipped; of them $ignored \`#[ignore]\` (full) tests, $((ignored - missing)) passed, $full_counts \`full_counts\`"
    [ -z "$NX_LINE" ] || { echo; echo "nextest: \`$NX_LINE\`"; } >> "$DETAILS"
    finish_step
}

step3() {
    acc_init_scratch_db || { problem "$ACC_DB_PROBLEM"; NUMBERS="scratch database not created"; finish_step; return; }
    acc_build_exes || { problem "build failed"; NUMBERS="not run"; finish_step; return; }
    local start import_seconds imp_code rep_code seed_code drops_code imported parity
    start=$(date +%s)
    acc_run p0-sh-step3-import.log "$ACC_IMPORT_EXE" import --build "$BUILD"; imp_code=$?
    import_seconds=$(($(date +%s) - start))
    imported=$(grep -a -E '^[0-9]+ tables imported$' "$ACC_OUT_DIR/p0-sh-step3-import.log" | tail -n 1)
    [ "$imp_code" = 0 ] || problem "import exit code $imp_code"
    acc_run p0-sh-step3-report.log "$ACC_IMPORT_EXE" report --build "$BUILD"; rep_code=$?
    [ "$rep_code" = 0 ] || problem "report exit code $rep_code"
    # table source collapsed db diff missing extra changed build [DIFFERENT], and the schema-only list.
    awk -v build="$BUILD" -v out="$ACC_OUT_DIR/p0-sh-tables.tsv" -v so="$ACC_OUT_DIR/p0-sh-schema-only.txt" '
        BEGIN { printf "" > out; printf "" > so }
        /^[^[:space:]]+[[:space:]]+-?[0-9]+[[:space:]]+-?[0-9]+[[:space:]]+-?[0-9]+[[:space:]]+-?[0-9]+[[:space:]]+-?[0-9]+[[:space:]]+-?[0-9]+[[:space:]]+-?[0-9]+[[:space:]]+[^[:space:]]+([[:space:]]+DIFFERENT)?[[:space:]]*$/ {
            diff = ($5 != 0 || $6 != 0 || $7 != 0 || $8 != 0 || $10 == "DIFFERENT" || $9 != build)
            print $1 "\t" $2 "\t" $3 "\t" $4 "\t" $5 "\t" $6 "\t" $7 "\t" $8 "\t" $9 "\t" diff >> out
            next
        }
        /^[^[:space:]].*:$/ { section = substr($0, 1, length($0) - 1); next }
        section == "schema only, no rows expected" && /^  [^[:space:]]+[[:space:]]*$/ { t = $1; print t >> so }
    ' "$ACC_OUT_DIR/p0-sh-step3-report.log"
    parity=$(grep -a -E '^(parity with|DIFFERENT from) build' "$ACC_OUT_DIR/p0-sh-step3-report.log" | tail -n 1)
    local tables nonzero schema_only source_rows db_rows
    tables=$(wc -l < "$ACC_OUT_DIR/p0-sh-tables.tsv")
    nonzero=$(awk -F'\t' '$10 == 1' "$ACC_OUT_DIR/p0-sh-tables.tsv" | wc -l)
    schema_only=$(wc -l < "$ACC_OUT_DIR/p0-sh-schema-only.txt")
    source_rows=$(awk -F'\t' '{ s += $2 } END { print s + 0 }' "$ACC_OUT_DIR/p0-sh-tables.tsv")
    db_rows=$(awk -F'\t' '{ s += $4 } END { print s + 0 }' "$ACC_OUT_DIR/p0-sh-tables.tsv")
    [ "$tables" -gt 0 ] || problem "the report lists no table (vacuum guard, R-TEST-3)"
    [ "$nonzero" = 0 ] || problem "$nonzero table(s) differ"
    [[ $parity == "parity with build"* ]] || problem "no parity line"
    acc_run p0-sh-step3-level-spawner.log "$ACC_IMPORT_EXE" level-spawner --build "$BUILD"; seed_code=$?
    [ "$seed_code" = 0 ] || problem "level-spawner exit code $seed_code"
    acc_run p0-sh-step3-copy-drops.log "$ACC_IMPORT_EXE" copy-drops; drops_code=$?
    [ "$drops_code" = 0 ] || problem "copy-drops exit code $drops_code"
    NUMBERS="$tables imported tables, diff 0 in $((tables - nonzero)) of them ($source_rows source rows, $db_rows db rows); $schema_only schema-only tables; import $import_seconds s; level-spawner exit $seed_code, copy-drops exit $drops_code"
    {
        echo "\`ro-import import --build $BUILD\` (exit $imp_code): ${imported:-no summary line}. \`ro-import report --build $BUILD\` (exit $rep_code): ${parity:-no parity line}."
        echo
        echo '| Table | Source rows | Collapsed | DB rows | Diff | Missing | Extra | Changed | Imported build |'
        echo '|---|---:|---:|---:|---:|---:|---:|---:|---|'
        awk -F'\t' '{ printf "| `%s` | %s | %s | %s | %s | %s | %s | %s | %s%s |\n", $1, $2, $3, $4, $5, $6, $7, $8, $9, ($10 == 1 ? " **DIFFERENT**" : "") }' "$ACC_OUT_DIR/p0-sh-tables.tsv"
        echo
        echo "Schema-only tables (K27, no rows expected, excluded from parity): $schema_only"
        echo
        sed 's/.*/- `&`/' "$ACC_OUT_DIR/p0-sh-schema-only.txt"
        echo
        echo "\`ro-import level-spawner --build $BUILD\` (K78, exit $seed_code):"
        echo; echo '```text'
        grep -a -E '^[^ ]+: [0-9]+ seed row\(s\)|^(dropped|excluded|blocked|removed): |^the tables hold|^rows differ' "$ACC_OUT_DIR/p0-sh-step3-level-spawner.log"
        echo '```'; echo
        echo "\`ro-import copy-drops\` (K61, K79, exit $drops_code):"
        echo; echo '```text'
        grep -a -E '^[^ ]+: [0-9]+ row\(s\) from the client lists|^the operator tables|^rows differ|^blocked rows' "$ACC_OUT_DIR/p0-sh-step3-copy-drops.log"
        echo '```'
    } > "$DETAILS"
    finish_step
}

step4() {
    acc_run p0-sh-step4-codegen-check.log cargo run -q -p ro-codegen -- check --catalog catalog --build "$BUILD"
    local code=$? line
    line=$(grep -a -E '^generated files are (current|not current)' "$ACC_OUT_DIR/p0-sh-step4-codegen-check.log" | tail -n 1)
    [ "$code" = 0 ] && [[ $line == "generated files are current"* ]] || problem "exit code $code"
    NUMBERS="${line:+\`$line\`}"; [ -n "$line" ] || NUMBERS="no result line, exit code $code"
    finish_step
}

step5() {
    # kind<TAB>name<TAB>complete(0|1)<TAB>open points of "## Required for phase 1".
    awk '
        /^## / { inreq = ($0 ~ /^## Required for phase 1[[:space:]]*$/); next }
        !inreq { next }
        match($0, /^- [^ ]+ `[^`]+`:[[:space:]]*(complete)?[[:space:]]*$/) {
            if (cur != "") print cur "\t" pts
            kind = $2; name = $0; sub(/^[^`]*`/, "", name); sub(/`.*/, "", name)
            cur = kind "\t" name "\t" ($0 ~ /complete[[:space:]]*$/ ? 1 : 0); pts = 0; next
        }
        /^[[:space:]]+- / && cur != "" { pts++ }
        END { if (cur != "") print cur "\t" pts }' "$COVERAGE" > "$ACC_OUT_DIR/p0-sh-required.tsv"
    local items open by_kind blockers lifted remaining k85
    items=$(wc -l < "$ACC_OUT_DIR/p0-sh-required.tsv")
    open=$(awk -F'\t' '$3 == 0' "$ACC_OUT_DIR/p0-sh-required.tsv" | wc -l)
    by_kind=$(awk -F'\t' '$3 == 0 { c[$1]++ } END { for (k in c) print c[k] " " k }' "$ACC_OUT_DIR/p0-sh-required.tsv" | sort -k2 | paste -sd',' - | sed 's/,/, /g')
    blockers=$(grep -o -E '^\|[[:space:]]*G-P1-[0-9]+[[:space:]]*\|.*\|[[:space:]]*1[[:space:]]*\|[[:space:]]*B[[:space:]]*\|' "$GAP_LIST" | sed -E 's/^\|[[:space:]]*(G-P1-[0-9]+).*/\1/' | paste -sd' ' -)
    if [ -z "$blockers" ]; then
        problem "no Phase 1 blocker (P1 = B) parsed from $GAP_LIST section 4: its table layout changed (vacuum guard)"
        NUMBERS="gap list not parsed"; finish_step; return
    fi
    if [ "$items" = 0 ]; then problem "the coverage report lists no record required for Phase 1 (vacuum guard)"; NUMBERS="no record"; finish_step; return; fi
    k85=$(grep -E '^\|[[:space:]]*K85[[:space:]]*\|' docs/brainstorm/2026-12-06-decision-log.md | head -n 1)
    lifted=$(grep -o -E 'G-P1-[0-9]+' <<<"$k85" | sort -u | paste -sd' ' -)
    remaining=""
    for b in $blockers; do [[ " $lifted " == *" $b "* ]] || remaining="$remaining${remaining:+, }$b"; done
    NUMBERS="$open of $items records required for Phase 1 not verified ($by_kind; criterion $COVERAGE_REQUIRED_MAX, spec section 17); gap list Phase 1 blockers: $(wc -w <<<"$blockers"), lifted by K85: ${lifted// /, }, open: $remaining"
    STATUS=fail
    if [ "$open" -le "$COVERAGE_REQUIRED_MAX" ]; then STATUS=pass
    elif [ -n "$COVERAGE_ACCEPTED_BY" ]; then
        local title
        title=$(acc_decision_title "$COVERAGE_ACCEPTED_BY")
        if [ -n "$title" ]; then STATUS=accepted; NUMBERS="$NUMBERS; accepted by $COVERAGE_ACCEPTED_BY ($title)"
        else NUMBERS="$NUMBERS; decision $COVERAGE_ACCEPTED_BY not found in the decision log"; fi
    fi
    {
        echo "Records of \`$COVERAGE\` section \"Required for phase 1\" that are not verified (open points per record):"; echo
        awk -F'\t' '$3 == 0 { printf "- %s `%s`: %s open point(s)\n", $1, $2, $4 }' "$ACC_OUT_DIR/p0-sh-required.tsv"
        echo
        echo "Phase 1 blockers of the gap list (P1 = B): ${blockers// /, }."
        echo "Lifted by decision K85: ${lifted// /, }. Still open: $remaining."
    } > "$DETAILS"
}

step6() {
    local cases
    cases=$(grep -o '"input_hex"[[:space:]]*:' "$ZLIB_VECTORS" | wc -l)
    acc_run p0-sh-step6-zlib.log cargo nextest run --workspace -E 'binary_id(ro-zlib::vectors)'
    local code=$?
    acc_nextest_summary "$ACC_OUT_DIR/p0-sh-step6-zlib.log"
    [ "$code" = 0 ] || problem "exit code $code"
    [ "$cases" -ge "$ZLIB_MIN_CASES" ] || problem "only $cases cases, need $ZLIB_MIN_CASES (spec section 17)"
    [ "$NX_RUN" -gt 0 ] && [ "$NX_FAILED" = 0 ] && [ "$NX_PASSED" = "$NX_RUN" ] || problem "$NX_FAILED of $NX_RUN tests failed"
    NUMBERS="$cases vectors (at least $ZLIB_MIN_CASES), byte-exact compress and inflate of all of them: \`ro-zlib::vectors\` $NX_PASSED/$NX_RUN tests passed"
    finish_step
}

step7() {
    local nmt_min tcp_min log="$ACC_OUT_DIR/p0-sh-step7-golden.log"
    nmt_min=$(toml_int "$FIXTURES" nmt min_samples)
    tcp_min=$(toml_int "$FIXTURES" tcp-frames min_samples)
    acc_run p0-sh-step7-golden.log cargo nextest run --workspace --success-output final -E 'binary_id(ro-net-ue::nmt_golden) | binary_id(ro-protocol::tcp_roundtrip)'
    local code=$?
    acc_nextest_summary "$log"
    local nmt_ok nmt_all cuts tcp_ok tcp_all no_layout
    nmt_ok=$(sed -n -E 's/.*nmt round trip: ([0-9]+) bit-exact of ([0-9]+) records.*/\1/p' "$log" | tail -n 1); nmt_ok=${nmt_ok:--1}
    nmt_all=$(sed -n -E 's/.*nmt round trip: ([0-9]+) bit-exact of ([0-9]+) records.*/\2/p' "$log" | tail -n 1); nmt_all=${nmt_all:--1}
    cuts=$(sed -n -E 's/.*nmt truncation: ([0-9]+) cuts rejected.*/\1/p' "$log" | tail -n 1); cuts=${cuts:--1}
    tcp_ok=$(sed -n -E 's/.*tcp round trip: ([0-9]+) byte-exact of ([0-9]+) records, ([0-9]+) failures, ([0-9]+) without layout.*/\1/p' "$log" | tail -n 1); tcp_ok=${tcp_ok:--1}
    tcp_all=$(sed -n -E 's/.*tcp round trip: ([0-9]+) byte-exact of ([0-9]+) records.*/\2/p' "$log" | tail -n 1); tcp_all=${tcp_all:--1}
    no_layout=$(sed -n -E 's/.*tcp round trip: .*, ([0-9]+) without layout.*/\1/p' "$log" | tail -n 1); no_layout=${no_layout:--1}
    [ "$code" = 0 ] || problem "exit code $code"
    [ "$NX_RUN" -gt 0 ] && [ "$NX_FAILED" = 0 ] && [ "$NX_PASSED" = "$NX_RUN" ] || problem "$NX_FAILED of $NX_RUN tests failed"
    [ "$nmt_ok" -ge "$nmt_min" ] || problem "NMT compared $nmt_ok, lower bound $nmt_min"
    [ "$tcp_ok" -ge "$tcp_min" ] || problem "TCP compared $tcp_ok, lower bound $tcp_min"
    NUMBERS="NMT $nmt_ok of $nmt_all records bit-exact (lower bound $nmt_min), $cuts truncations rejected; TCP $tcp_ok of $tcp_all payloads byte-exact (lower bound $tcp_min), $no_layout without layout; $NX_PASSED/$NX_RUN tests passed"
    finish_step
}

step8() {
    acc_init_scratch_db || { problem "$ACC_DB_PROBLEM"; NUMBERS="scratch database not created"; finish_step; return; }
    acc_build_exes || { problem "build failed"; NUMBERS="not booted"; finish_step; return; }
    local logdir="$ACC_OUT_DIR/p0-sh-server-logs" config="$ACC_OUT_DIR/development.phase0-acceptance.sh.toml"
    rm -rf "$logdir"
    acc_boot_config "$config" "$logdir" "$BUILD" || { problem "boot configuration failed"; NUMBERS="not booted"; finish_step; return; }
    acc_boot_and_stop "$config" "$BOOT_TIMEOUT" "" "$STOP_TIMEOUT"
    local p
    for p in "${BOOT_PROBLEMS[@]}"; do problem "$p"; done
    acc_collect_server_log "$logdir" "$ACC_OUT_DIR/p0-sh-step8-server.log"
    local log="$ACC_OUT_DIR/p0-sh-step8-server.log" stopped=False not_imported=0 content
    grep -q '"boot complete"' "$log" || problem 'no "boot complete" log line'
    grep -q '"shutdown complete"' "$log" && stopped=True || problem 'no "shutdown complete" log line'
    grep -q 'content not imported yet' "$log" && not_imported=1
    # After step 3 the scratch database holds the imported content: the build check must have compared it.
    [ "$not_imported" = 1 ] && [[ " $SELECTED " == *" 3 "* ]] && problem "the server found no imported content after step 3"
    if [ "$BOOT_HEALTH_STATUS" != 000 ] && { [ "$BOOT_HEALTH_STATUS" != 200 ] || ! grep -q -E '"status"[[:space:]]*:[[:space:]]*"ok"' <<<"$BOOT_HEALTH_BODY"; }; then
        problem "/health answered $BOOT_HEALTH_STATUS $BOOT_HEALTH_BODY"
    fi
    content="content build check passed (config, catalog and database $BUILD)"
    [ "$not_imported" = 1 ] && content="content not imported (warning)"
    local body_text="no answer"
    [ "$BOOT_HEALTH_STATUS" != 000 ] && body_text="$BOOT_HEALTH_STATUS \`$BOOT_HEALTH_BODY\`"
    NUMBERS="development boot to /health $BOOT_SECONDS s; GET /health on 127.0.0.1: $body_text; $content; admin shutdown $BOOT_STOP_STATUS, exit code $BOOT_EXIT, \"shutdown complete\" logged: $stopped"
    echo "Ports of this run (loopback, chosen free at run time): $(ACC_PORT_TEXT)." > "$DETAILS"
    finish_step
}

# ---------------------------------------------------------------- main

COMMIT=$(git rev-parse --short HEAD)
BRANCH=$(git rev-parse --abbrev-ref HEAD)
DIRTY=$(git status --porcelain -- . ':(exclude)graphify-out/cache' | wc -l)
STARTED=$(date '+%Y-%m-%d %H:%M')
T0=$(date +%s)
RESULT_LINES=()
FAILED=0
ACCEPTED=0
for n in $SELECTED; do
    echo
    echo "==> acceptance step $n: ${STEP_NAMES[$n]}"
    PROBLEMS=(); STATUS=fail; NUMBERS=""
    DETAILS="$ACC_OUT_DIR/p0-sh-step$n.details.md"; : > "$DETAILS"
    s0=$(date +%s)
    "step$n"
    secs=$(($(date +%s) - s0))
    case "$STATUS" in
        pass) mark="✅" ;;
        accepted) mark="accepted ($COVERAGE_ACCEPTED_BY)"; ACCEPTED=$((ACCEPTED + 1)) ;;
        *) mark="❌"; FAILED=$((FAILED + 1)) ;;
    esac
    RESULT_LINES+=("| $n | ${STEP_NAMES[$n]} | $mark | $secs s | ${NUMBERS//|/\\|} |")
    echo "==> acceptance step $n: $STATUS ($secs s): $NUMBERS" | acc_mask
done
DROPPED=1
acc_drop_scratch_db || { DROPPED=0; echo "WARNING: the scratch database $ACC_DB_NAME could not be dropped"; }
TOTAL=$(($(date +%s) - T0))

OUTCOME="all steps passed"
if [ "$FAILED" -gt 0 ]; then OUTCOME="$FAILED step(s) failed"
elif [ "$ACCEPTED" -gt 0 ]; then OUTCOME="all steps passed; $ACCEPTED accepted by a recorded user decision"; fi
PARTIAL=""; [ "$COMPLETE" = 1 ] || PARTIAL=" (partial run)"
TREE="clean working tree"; [ "$DIRTY" -gt 0 ] && TREE="$DIRTY uncommitted change(s)"
mkdir -p "$(dirname "$REPORT")"
{
    echo '<!-- Generated by scripts/phase0-acceptance.sh (the Linux equivalent of phase0-acceptance.ps1). -->'
    echo
    echo '# Phase 0 acceptance report (Linux script)'
    echo
    echo "Generated $STARTED on commit \`$COMMIT\` (branch \`$BRANCH\`, $TREE), client build \`$BUILD\`, total $TOTAL s, $(uname -s). Steps run: $(tr ' ' ',' <<<"${SELECTED% }" | sed 's/,/, /g')$PARTIAL."
    echo
    echo "**Result: $OUTCOME.** Criteria: spec section 17 Phase 0. The accepted Windows run is \`docs/phase-0/acceptance-report.md\` (K92)."
    echo
    echo '| # | Step | Result | Time | Key numbers |'
    echo '|---|---|---|---:|---|'
    printf '%s\n' "${RESULT_LINES[@]}"
    echo
    echo '## Step details'
    for n in $SELECTED; do
        d="$ACC_OUT_DIR/p0-sh-step$n.details.md"
        [ -s "$d" ] || continue
        echo; echo "### Step $n"; echo; cat "$d"
    done
} | acc_mask > "$REPORT"

acc_check_leaks "$REPORT"
echo
echo "==> Phase 0 acceptance summary"
printf '%s\n' "${RESULT_LINES[@]}" | acc_mask
[ -z "$ACC_LEAKS" ] || echo "    SECRET LEAK in:$ACC_LEAKS (these files were redacted in place; the run fails)"
echo "report: ${REPORT#"$ACC_ROOT"/}"
if [ "$FAILED" = 0 ] && [ -z "$ACC_LEAKS" ] && [ "$DROPPED" = 1 ]; then
    echo "PHASE 0 ACCEPTANCE OK: $OUTCOME"; exit 0
fi
echo "PHASE 0 ACCEPTANCE FAILED: $OUTCOME"
exit 1
