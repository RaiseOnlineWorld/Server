#!/usr/bin/env bash
# Phase 1 acceptance (plan Task 40, spec section 17 "Phase 1", decisions K112-K115): the Linux (and Git
# Bash) equivalent of scripts/phase1-acceptance.ps1, step for step, with the same report format.
#   1  scripts/ci.sh --scope all, then the `full` tests (RO_LEGACY_ROOT, default C:/riseonlinepoc)
#   2  ro-codegen check; the coverage "Phase 1 gate" (0 open) and the K112 implementation matrix gate
#   3  golden tests: compared sample counts per area
#   4  replay guard and the provenance of every catalog constant
#   5  ro-server development boot against a scratch database with the imported content, on free
#      loopback ports: GET /check over TLS, admin GET /health, admin `shutdown`, persistence drained
#   6  guessed-value register against the coverage gate (every row printed for approval)
#   7  links: end-to-end records, gap list approval (K114), Task 22 tables (K106)
# Differences to the PowerShell script: `ci.sh` has no .NET `uexport` steps; step 1 says so in its result
# ("uexport (.NET): Windows only, not run by ci.sh (not passed)"); the TLS check uses curl with the development CA.
#
# Usage: ./scripts/phase1-acceptance.sh [--steps 1,2,...] [--build <build>] [--report <path>]
# It BUILDS and TESTS: on the development machine it runs only through the test queue (ruling P72).
# Secrets: see scripts/lib/acceptance-common.sh. Exit code 0 when every step passed, 1 otherwise,
# 2 on wrong arguments.
set -uo pipefail

ACC_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ACC_ROOT" || exit 2
ACC_OUT_DIR="$ACC_ROOT/tmp/acceptance"
# Distinct from the PowerShell runs (their names carry Windows process ids, these a shell's).
ACC_SCRATCH_PREFIX="rizeonline_acceptance_sh_p1_"
mkdir -p "$ACC_OUT_DIR"
# shellcheck source=lib/acceptance-common.sh
. "$ACC_ROOT/scripts/lib/acceptance-common.sh"

STEPS="1,2,3,4,5,6,7"
BUILD="2026-12-04"
REPORT=""
while [ $# -gt 0 ]; do
    case "$1" in
        --steps) STEPS="${2:?--steps needs a value}"; shift 2 ;;
        --build) BUILD="${2:?--build needs a value}"; shift 2 ;;
        --report) REPORT="${2:?--report needs a value}"; shift 2 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
SELECTED=$(tr ',' '\n' <<<"$STEPS" | sort -n -u | tr '\n' ' ')
for n in $SELECTED; do [[ $n =~ ^[1-7]$ ]] || { echo "steps are 1-7, got $n" >&2; exit 2; }; done
COMPLETE=0; [ "$(wc -w <<<"$SELECTED")" -eq 7 ] && COMPLETE=1
if [ -z "$REPORT" ]; then
    if [ "$COMPLETE" = 1 ]; then REPORT="$ACC_ROOT/docs/phase-1/acceptance-report.md"; else REPORT="$ACC_OUT_DIR/phase1-acceptance-report.sh.partial.md"; fi
fi

# Documented criteria and inputs (as in phase1-acceptance.ps1).
LEGACY_ROOT="${RO_LEGACY_ROOT:-C:/riseonlinepoc}"
BOOT_TIMEOUT=180
STOP_TIMEOUT=60
LOGIN_HOST="login.riseonlineworld.com"
COVERAGE="docs/protocol/coverage.md"
MATRIX_DOC="docs/protocol/implementation-matrix.md"
REGISTER="docs/phase-1/guessed-values.md"
GAP_LIST="docs/phase-1/gap-list.md"
GOLDEN_AREAS=(
    "login burst|ro-game::login_burst_golden"
    "NMT handshake|ro-net-ue::nmt_golden"
    "packet headers|ro-net-ue::packet_golden ro-net-ue::bunch_golden"
    "pawn and Dorion level-actor opens|ro-game::udp_join_golden ro-game::level_actors_golden ro-net-ue::replication_golden ro-game::actor_list_golden"
    "cipher|ro-net-tcp::cipher_vectors"
    "HTTP bodies|ro-protocol::http_golden"
)
LINKS=(
    "End-to-end entry 1 (Task 37): new user, auto-register, create, select, spawn in Dorion, logout save|docs/phase-1/e2e-1.md|"
    "End-to-end checks 2 (Task 38, retest after Tasks 38a/38b on 2026-12-09): ten minutes in game, persistence over logout and restart, speed check, side services|docs/phase-1/e2e-2.md|K110 K111"
    "Gap list approved (Task 39)|docs/phase-1/gap-list.md|K114"
    "Task 22 Dorion seed tables approved|docs/brainstorm/2026-12-06-decision-log.md|K106"
    "Implementation matrix: every record tracked to full implementation, Phase 1 closed|docs/protocol/implementation-matrix.md|K112 K115"
    "Phase 2 planning answers (the evidence rules the gap list follows)|docs/superpowers/plans|K113"
)
STEP_NAMES=(
    ""
    'CI gate `scripts/ci.sh --scope all` (the .NET `uexport` steps are Windows only) and the `full` tests'
    '`ro-codegen check`; coverage Phase 1 gate; K112 implementation matrix gate'
    'Golden: login burst, NMT handshake, packet headers, pawn and Dorion level-actor opens, cipher, HTTP bodies'
    'Replay guard; provenance of every catalog constant'
    'Boot, `/check` over TLS, admin `/health`, shutdown drains persistence'
    'Guessed-value register (R-PROTO-10) against the coverage gate'
    'Links: end-to-end records, gap list and table approvals'
)

unset DATABASE_URL
export SQLX_OFFLINE=true
acc_init_secrets
# An aborted run stops its server and drops its scratch database (INT and TERM exit through EXIT).
trap acc_cleanup EXIT
trap "exit 130" INT TERM

# Each step sets STATUS (pass|fail) and NUMBERS and writes its details to $DETAILS.
PROBLEMS=()
problem() { PROBLEMS+=("$1"); }
finish_step() {
    if [ "${#PROBLEMS[@]}" -eq 0 ]; then STATUS=pass; else STATUS=fail; local IFS=';'; NUMBERS="$NUMBERS; ${PROBLEMS[*]}"; fi
}

step1() {
    acc_run p1-sh-step1-ci.log bash "$ACC_ROOT/scripts/ci.sh" --scope all
    local code=$? summary ci_text full_text="not run"
    summary=$(grep -a -E '^CI (OK|FAILED):' "$ACC_OUT_DIR/p1-sh-step1-ci.log" | tail -n 1)
    [ "$code" = 0 ] && [[ $summary == "CI OK:"* ]] || problem "ci all failed (exit code $code)"
    ci_text="${summary#CI OK: }"; ci_text="${ci_text#CI FAILED: }"; [ -n "$summary" ] || ci_text="no CI summary line, exit code $code"
    {
        echo 'Steps of `scripts/ci.sh --scope all`:'; echo; echo '```text'
        grep -a -E '^    [^ ].*[[:space:]](ok|FAILED|none)[[:space:]]+[0-9.,]+s' "$ACC_OUT_DIR/p1-sh-step1-ci.log" | sed 's/^[[:space:]]*//'
        echo '```'; echo; echo 'The `#[ignore]` (full) tests:'; echo
    } > "$DETAILS"
    if [ ! -d "$LEGACY_ROOT" ]; then
        problem "$LEGACY_ROOT (RO_LEGACY_ROOT, the Node prototype) is missing; the full tests never skip (R-TEST-2)"
    else
        export RO_LEGACY_ROOT="$LEGACY_ROOT"
        acc_run p1-sh-step1-full-list.log cargo nextest list --workspace --run-ignored only -T oneline || problem "cargo nextest list failed"
        grep -a -E '^[a-z0-9_-]+(::[A-Za-z0-9_/.-]+)? [A-Za-z0-9_:]+$' "$ACC_OUT_DIR/p1-sh-step1-full-list.log" > "$ACC_OUT_DIR/p1-sh-ignored.txt"
        acc_run p1-sh-step1-full.log cargo nextest run --workspace --run-ignored only --no-fail-fast || problem "full: nextest failed"
        acc_nextest_summary "$ACC_OUT_DIR/p1-sh-step1-full.log"
        acc_passed_tests "$ACC_OUT_DIR/p1-sh-step1-full.log" > "$ACC_OUT_DIR/p1-sh-passed.txt"
        local ignored missing=0 t
        ignored=$(wc -l < "$ACC_OUT_DIR/p1-sh-ignored.txt")
        while IFS= read -r t; do
            if grep -F -x -q -- "$t" "$ACC_OUT_DIR/p1-sh-passed.txt"; then echo "- \`$t\`: PASS" >> "$DETAILS"; else echo "- \`$t\`: NOT PASSED" >> "$DETAILS"; missing=$((missing + 1)); fi
        done < "$ACC_OUT_DIR/p1-sh-ignored.txt"
        [ "$ignored" -gt 0 ] && [ "$NX_RUN" -gt 0 ] || problem "full: no ignored test listed or run (vacuum guard, R-TEST-3)"
        # `--run-ignored only` counts the non-ignored tests (they ran in ci all) as skipped; every
        # ignored test must run and pass (R-TEST-2).
        [ "$NX_FAILED" = 0 ] && [ "$NX_PASSED" = "$NX_RUN" ] && [ "$NX_RUN" = "$ignored" ] || problem "full: $NX_RUN of $ignored ignored tests run, $NX_FAILED failed"
        [ "$missing" = 0 ] || problem "full: $missing ignored test(s) without a PASS line"
        full_text="$NX_PASSED of $ignored \`#[ignore]\` (full) tests passed, $NX_FAILED failed (RO_LEGACY_ROOT \`$LEGACY_ROOT\`; the $NX_SKIPPED other tests ran in ci all)"
        { echo; echo "nextest: \`$NX_LINE\`"; } >> "$DETAILS"
    fi
    NUMBERS="ci all: $ci_text; uexport (.NET): Windows only, not run by ci.sh (not passed); full: $full_text"
    finish_step
}

step2() {
    acc_run p1-sh-step2-codegen-check.log cargo run -q -p ro-codegen -- check --catalog catalog --build "$BUILD"
    local code=$? line gate row closed all records rows none stub impl tested both
    line=$(grep -a -E '^generated files are (current|not current)' "$ACC_OUT_DIR/p1-sh-step2-codegen-check.log" | tail -n 1)
    [ "$code" = 0 ] && [[ $line == "generated files are current"* ]] || problem "ro-codegen check: ${line:-no result line}, exit code $code"
    gate=$(grep -E '^Records needed for phase 1: ' "$COVERAGE" | head -n 1)
    local re='Records needed for phase 1: ([0-9]+)\. Complete: ([0-9]+)\. Lifted by a user decision: ([0-9]+)\. With guessed values .*: ([0-9]+)\. Observed only: ([0-9]+)\. Open: ([0-9]+)\.'
    local g_total="" g_complete="" g_lifted="" g_guessed="" g_observed="" g_open=""
    if [[ $gate =~ $re ]]; then
        g_total=${BASH_REMATCH[1]}; g_complete=${BASH_REMATCH[2]}; g_lifted=${BASH_REMATCH[3]}
        g_guessed=${BASH_REMATCH[4]}; g_observed=${BASH_REMATCH[5]}; g_open=${BASH_REMATCH[6]}
        [ "$g_total" -gt 0 ] || problem "coverage gate: 0 records (vacuum guard)"
        [ "$g_open" = 0 ] || problem "coverage gate: $g_open open"
        [ "$g_observed" = 0 ] || problem "coverage gate: $g_observed observed only"
    else
        problem "no Phase 1 gate line in $COVERAGE"
    fi
    closed=$(grep -E '^Closed phases: ' "$MATRIX_DOC" | head -n 1)
    row=$(grep -E '^\| 1 \(closed\) \|' "$MATRIX_DOC" | head -n 1)
    all=$(grep -E '^\| all \|' "$MATRIX_DOC" | head -n 1)
    records=$(sed -n -E 's/^\| all \| ([0-9]+) \|.*/\1/p' <<<"$all")
    re='^\| 1 \(closed\) \| ([0-9]+) \| ([0-9]+) \| ([0-9]+) \| ([0-9]+) \| ([0-9]+) \| ([0-9]+) \|'
    if [[ $row =~ $re ]]; then
        rows=${BASH_REMATCH[1]}; none=${BASH_REMATCH[2]}; stub=${BASH_REMATCH[3]}; impl=${BASH_REMATCH[4]}; tested=${BASH_REMATCH[5]}; both=${BASH_REMATCH[6]}
        [ "$rows" -gt 0 ] || problem "matrix: phase 1 owns no row (vacuum guard)"
        [ "$none" = 0 ] && [ "$stub" = 0 ] && [ "$both" = "$rows" ] || problem "matrix: phase 1 rows $rows, implemented and tested $both"
    else
        problem "no closed phase 1 row in $MATRIX_DOC"
    fi
    [[ $closed == "Closed phases: 1."* ]] || problem "matrix: $closed"
    local closed_n="${closed#Closed phases: }"; closed_n="${closed_n%.}"
    acc_run p1-sh-step2-gate-tests.log cargo nextest run -p ro-codegen --test implementation_matrix --test phase --no-fail-fast || problem "gate tests failed"
    acc_passed_tests "$ACC_OUT_DIR/p1-sh-step2-gate-tests.log" > "$ACC_OUT_DIR/p1-sh-gate-passed.txt"
    local t ok=0 count=0
    { echo 'Gate tests (`cargo nextest run -p ro-codegen --test implementation_matrix --test phase`):'; echo; } > "$DETAILS"
    for t in "ro-codegen::implementation_matrix every_record_has_a_phase" \
        "ro-codegen::implementation_matrix closed_phase_records_are_implemented_and_tested" \
        "ro-codegen::phase phase1_gate_has_no_open_item"; do
        count=$((count + 1))
        if grep -F -x -q -- "$t" "$ACC_OUT_DIR/p1-sh-gate-passed.txt"; then ok=$((ok + 1)); echo "- \`$t\`: PASS" >> "$DETAILS"; else problem "not passed: $t"; echo "- \`$t\`: NOT PASSED" >> "$DETAILS"; fi
    done
    { echo; echo "Coverage: \`$gate\`"; echo; echo "Matrix totals: \`$row\`"; } >> "$DETAILS"
    NUMBERS="\`$line\`; coverage Phase 1 gate: $g_total records, $g_complete complete, $g_lifted lifted by a decision, $g_guessed with guessed values, $g_observed observed only, **$g_open open**; K112 matrix: $records records, closed phases ${closed_n:-?}, phase 1 rows ${rows:-?}, implemented ${impl:-?}, tested ${tested:-?}, implemented and tested **${both:-?}**; gate tests $ok/$count passed (every record has a phase; 0 unknown, misplaced or duplicate markers)"
    finish_step
}

step3() {
    local log="$ACC_OUT_DIR/p1-sh-step3-golden.log"
    acc_run p1-sh-step3-golden.log cargo nextest run --workspace --profile golden --success-output immediate --test-threads 1 --no-fail-fast || problem "golden tests failed"
    acc_nextest_summary "$log"
    [ "$NX_RUN" -gt 0 ] && [ "$NX_FAILED" = 0 ] && [ "$NX_PASSED" = "$NX_RUN" ] || problem "$NX_FAILED of $NX_RUN tests failed"
    # binary<TAB>pass<TAB>fail<TAB>"n (>= m), ..."<TAB>sum, per binary (compared lines follow their status line).
    awk '
        match($0, /^[[:space:]]*(PASS|FAIL|SIGSEGV|SIGABRT|TIMEOUT|LEAK)[[:space:]]+\[[^]]*\][[:space:]]+(\([[:space:]]*[0-9]+\/[0-9]+\)[[:space:]]+)?/) {
            rest = substr($0, RSTART + RLENGTH); split(rest, f, /[[:space:]]+/); cur = f[1]
            st = $0; sub(/^[[:space:]]*/, "", st); split(st, s, /[[:space:]]+/)
            if (!(cur in seen)) { seen[cur] = 1; order[++n] = cur }
            if (s[1] == "PASS") pass[cur]++; else fail[cur]++
            next
        }
        cur != "" && match($0, /golden compared: [0-9]+ samples, lower bound [0-9]+/) {
            split(substr($0, RSTART, RLENGTH), w, /[[:space:]]+/)
            c = w[3]; b = w[7]
            txt[cur] = (txt[cur] == "" ? "" : txt[cur] ", ") c " (>= " b ")"
            sum[cur] += c
            if (c + 0 < b + 0) low[cur] = 1
        }
        END { for (i = 1; i <= n; i++) { k = order[i]; printf "%s\t%d\t%d\t%s\t%d\t%d\n", k, pass[k], fail[k], (txt[k] == "" ? "none" : txt[k]), sum[k], low[k] } }
    ' "$log" > "$ACC_OUT_DIR/p1-sh-golden.tsv"
    { echo '| Area | Test binary | Tests passed | Compared samples (lower bound) |'; echo '|---|---|---:|---|'; } > "$DETAILS"
    local entry area bins bin rec pass fail txt sum low area_text="" area_sum area_checks known=" "
    for entry in "${GOLDEN_AREAS[@]}"; do
        area="${entry%%|*}"; bins="${entry#*|}"; area_sum=0; area_checks=0
        for bin in $bins; do
            known="$known$bin "
            rec=$(awk -F'\t' -v b="$bin" '$1 == b' "$ACC_OUT_DIR/p1-sh-golden.tsv")
            IFS=$'\t' read -r _ pass fail txt sum low <<<"${rec:-$bin	0	0	none	0	0}"
            [ "$pass" -gt 0 ] && [ "$fail" = 0 ] || problem "$area: $bin has no passing test"
            [ "$txt" != none ] || problem "$area: $bin printed no compared count"
            [ "$low" = 0 ] || problem "$bin compared below its lower bound"
            area_sum=$((area_sum + sum))
            area_checks=$((area_checks + $(grep -o ">=" <<<"$txt" | wc -l)))
            echo "| $area | \`$bin\` | $pass | $txt |" >> "$DETAILS"
        done
        area_text="$area_text${area_text:+; }$area $area_sum in $area_checks comparison(s)"
    done
    while IFS=$'\t' read -r bin pass fail txt sum low; do
        [[ $known == *" $bin "* ]] && continue
        [ "$txt" = none ] && txt="no fixture count"
        echo "| other golden | \`$bin\` | $pass | $txt |"
    done < <(sort "$ACC_OUT_DIR/p1-sh-golden.tsv") >> "$DETAILS"
    NUMBERS="samples compared per area, summed over its comparisons (a fixture compared by several tests counts once per test; per-test counts and lower bounds in the details): $area_text; golden profile $NX_PASSED/$NX_RUN tests passed"
    finish_step
}

step4() {
    acc_run p1-sh-step4-replay-guard.log cargo nextest run -p ro-server --test replay_guard --no-fail-fast || problem "replay guard failed"
    acc_nextest_summary "$ACC_OUT_DIR/p1-sh-step4-replay-guard.log"
    acc_passed_tests "$ACC_OUT_DIR/p1-sh-step4-replay-guard.log" | grep -F -x -q "ro-server::replay_guard production_code_holds_no_capture_copy" ||
        problem "production_code_holds_no_capture_copy did not pass"
    # file<TAB>name<TAB>source of every [[constant]] record of catalog/.
    find catalog -name '*.toml' -type f | sort | while IFS= read -r f; do
        awk -v file="$f" '
            /^[[:space:]]*\[\[/ { if (inc) print file "\t" name "\t" src; inc = ($0 ~ /^[[:space:]]*\[\[constant\]\][[:space:]]*$/); name = ""; src = ""; next }
            inc && /^name[[:space:]]*=/ { name = $0; sub(/^name[[:space:]]*=[[:space:]]*"/, "", name); sub(/".*/, "", name) }
            inc && /^source[[:space:]]*=/ { src = $0; sub(/^source[[:space:]]*=[[:space:]]*"/, "", src); sub(/"[[:space:]]*$/, "", src) }
            END { if (inc) print file "\t" name "\t" src }' "$f"
    done > "$ACC_OUT_DIR/p1-sh-constants.tsv"
    local total in_constants no_source per_file
    total=$(wc -l < "$ACC_OUT_DIR/p1-sh-constants.tsv")
    in_constants=$(awk -F'\t' '$1 == "catalog/udp/constants.toml"' "$ACC_OUT_DIR/p1-sh-constants.tsv" | wc -l)
    no_source=$(awk -F'\t' '$3 ~ /^[[:space:]]*$/' "$ACC_OUT_DIR/p1-sh-constants.tsv" | wc -l)
    per_file=$(cut -f1 "$ACC_OUT_DIR/p1-sh-constants.tsv" | sort | uniq -c | awk '{printf "%s%s %s", (NR > 1 ? ", " : ""), $2, $1}')
    [ "$total" -gt 0 ] || problem "no [[constant]] record found in catalog/ (vacuum guard)"
    [ "$no_source" = 0 ] || problem "$no_source constant(s) without source"
    NUMBERS="replay guard $NX_PASSED/$NX_RUN tests passed (no literal over 16 bytes and no fixture path in \`crates/*/src\` outside the allow-list); \`catalog/udp/constants.toml\`: $in_constants records; every one of the $total \`[[constant]]\` records of \`catalog/\` has a source ($((total - no_source))/$total: $per_file)"
    echo 'The replay guard'"'"'s allow-list (`crates/ro-server/tests/replay_guard.rs` `ALLOWED`) names each accepted literal with its reason; `catalog/udp/constants.toml` holds no record because the constants importer finds no build-independent constant in `static-actor-classes.json` (build values live in the build layer, R-PROTO-11); the hand-written constants of the packet layer and the TCP frame kinds carry their provenance.' > "$DETAILS"
    finish_step
}

CHECK_STATUS=""; CHECK_TEXT="not sent"
tls_check_hook() {
    local body="$ACC_OUT_DIR/check.body" extra=()
    # Schannel (Git for Windows curl) checks revocation, which a development CA has no list for.
    curl -V | head -n 1 | grep -q Schannel && extra=(--ssl-no-revoke)
    CHECK_STATUS=$(curl -sS "${extra[@]}" --noproxy '*' -m 10 --cacert "$(acc_native_path "$ACC_CERTS/ca-cert.pem")" \
        --resolve "$LOGIN_HOST:${ACC_PORTS[1]}:127.0.0.1" -o "$body" -w '%{http_code}' "https://$LOGIN_HOST:${ACC_PORTS[1]}/check" 2>"$ACC_OUT_DIR/check.err" || true)
    if [ "$CHECK_STATUS" = 200 ]; then
        CHECK_TEXT="200 over TLS (SNI $LOGIN_HOST; certificate checked by curl against the development CA), body $(wc -c < "$body") bytes"
    else
        CHECK_TEXT="failed: status $CHECK_STATUS $(head -c 200 "$ACC_OUT_DIR/check.err" | tr '\n' ' ')"
    fi
}

step5() {
    acc_init_scratch_db || { problem "$ACC_DB_PROBLEM"; NUMBERS="scratch database not created"; finish_step; return; }
    acc_build_exes || { problem "build failed"; NUMBERS="not booted"; finish_step; return; }
    local start import_seconds imported logdir="$ACC_OUT_DIR/p1-sh-server-logs" config="$ACC_OUT_DIR/development.phase1-acceptance.sh.toml"
    start=$(date +%s)
    acc_run p1-sh-step5-import.log "$ACC_IMPORT_EXE" import --build "$BUILD" || { problem "ro-import import failed"; NUMBERS="content not imported"; finish_step; return; }
    import_seconds=$(($(date +%s) - start))
    imported=$(grep -a -E '^[0-9]+ tables imported$' "$ACC_OUT_DIR/p1-sh-step5-import.log" | tail -n 1)
    rm -rf "$logdir"
    acc_boot_config "$config" "$logdir" "$BUILD" || { problem "boot configuration failed"; NUMBERS="not booted"; finish_step; return; }
    CHECK_TEXT="not sent"
    acc_boot_and_stop "$config" "$BOOT_TIMEOUT" tls_check_hook "$STOP_TIMEOUT"
    local p
    for p in "${BOOT_PROBLEMS[@]}"; do problem "$p"; done
    acc_collect_server_log "$logdir" "$ACC_OUT_DIR/p1-sh-step5-server.log"
    local log="$ACC_OUT_DIR/p1-sh-step5-server.log" drained=False stopped=False
    grep -q '"boot complete"' "$log" || problem 'no "boot complete" log line'
    grep -q '"persistence drained"' "$log" && drained=True || problem 'no "persistence drained" log line'
    grep -q '"shutdown complete"' "$log" && stopped=True || problem 'no "shutdown complete" log line'
    grep -q 'content not imported yet' "$log" && problem 'the server found no imported content'
    if [ "$BOOT_HEALTH_STATUS" != 000 ] && { [ "$BOOT_HEALTH_STATUS" != 200 ] || ! grep -q -E '"status"[[:space:]]*:[[:space:]]*"ok"' <<<"$BOOT_HEALTH_BODY"; }; then
        problem "/health answered $BOOT_HEALTH_STATUS $BOOT_HEALTH_BODY"
    fi
    [ "$CHECK_STATUS" = 200 ] || problem "/check over TLS: $CHECK_TEXT"
    local health_text="no answer"
    [ "$BOOT_HEALTH_STATUS" != 000 ] && health_text="$BOOT_HEALTH_STATUS \`$BOOT_HEALTH_BODY\`"
    NUMBERS="import $import_seconds s ($imported); development boot to /health $BOOT_SECONDS s; GET /check over TLS: $CHECK_TEXT; admin GET /health: $health_text; admin \`shutdown\`: $BOOT_STOP_STATUS, exit code $BOOT_EXIT, \"persistence drained\": $drained, \"shutdown complete\": $stopped"
    {
        echo "Ports of this run (loopback, chosen free at run time; the default ports of a running server are never used): $(ACC_PORT_TEXT)."
        echo; echo 'Server log of the run: `tmp/acceptance/p1-sh-step5-server.log` (git-ignored). Shutdown lines:'; echo; echo '```text'
        grep -E '"(boot complete|stop requested|instances stopped|persistence drained|world stopped|shutdown complete)"' "$log" |
            sed -n -E 's/.*"msg"[[:space:]]*:[[:space:]]*"([^"]+)".*/\1/p'
        echo '```'
    } > "$DETAILS"
    finish_step
}

step6() {
    local rows resolved
    grep -E '^\|' "$REGISTER" | tail -n +3 > "$ACC_OUT_DIR/p1-sh-register-rows.txt"
    rows=$(wc -l < "$ACC_OUT_DIR/p1-sh-register-rows.txt")
    resolved=$(grep -c -E '^\|[[:space:]]*~~' "$ACC_OUT_DIR/p1-sh-register-rows.txt" || true)
    [ "$rows" -gt 0 ] || problem "the register has no row (vacuum guard)"
    # kind<TAB>key<TAB>field of every item of "### Guessed" below "## Phase 1 gate" (markdown escapes removed).
    awk '
        /^## / { sec = $0; next }
        sec != "## Phase 1 gate" { next }
        /^### / { subsec = $0; next }
        subsec == "### Guessed" && match($0, /^- [^ ]+ `[^`]+`( field [^ :]+)?: /) {
            item = substr($0, 3, RLENGTH - 4)
            kind = item; sub(/ .*/, "", kind)
            key = item; sub(/^[^`]*`/, "", key); sub(/`.*/, "", key)
            field = ""
            if (item ~ /` field /) { field = item; sub(/.*` field /, "", field) }
            gsub(/\\/, "", field)
            print kind "\t" key "\t" field
        }' "$COVERAGE" > "$ACC_OUT_DIR/p1-sh-guessed.tsv"
    local gate gate_guessed items records unregistered=0 kind key field record leaf hit label
    gate=$(grep -E '^Records needed for phase 1: ' "$COVERAGE" | head -n 1)
    gate_guessed=$(sed -n -E 's/.*With guessed values .*: ([0-9]+)\. Observed only.*/\1/p' <<<"$gate"); gate_guessed=${gate_guessed:--1}
    items=$(wc -l < "$ACC_OUT_DIR/p1-sh-guessed.tsv")
    records=$(cut -f1,2 "$ACC_OUT_DIR/p1-sh-guessed.tsv" | sort -u | wc -l)
    [ "$items" -gt 0 ] || problem "no guessed value listed in the coverage Phase 1 gate (vacuum guard)"
    [ "$records" = "$gate_guessed" ] || problem "the gate counts $gate_guessed records with guessed values, its list names $records"
    { echo 'Guessed catalog values of the coverage "Phase 1 gate" and the register row that names each (row numbers count the table rows of the register):'; echo; } > "$DETAILS"
    while IFS=$'\t' read -r kind key field; do
        case "$kind" in
            rpc) record="${key##*.}" ;;
            tcp_message) record="${key%%[/ ]*}" ;;
            *) record="$key" ;;
        esac
        leaf="${field##*.}"
        # Same lookup as tools/ro-codegen/tests/phase.rs `registered`: an open (not struck-through)
        # row names the record (an NMT message also as NMT_<name>) and the field's last segment, each
        # as a whole name; every matching row is listed.
        hit=$(awk -v r="$record" -v l="$leaf" -v k="$kind" '
            function word(c) { return c ~ /[A-Za-z0-9_]/ }
            function whole(s, n,   p, off, b, a) {
                if (n == "") return 1
                off = 0
                while ((p = index(substr(s, off + 1), n)) > 0) {
                    p += off
                    b = (p > 1) ? substr(s, p - 1, 1) : ""
                    a = substr(s, p + length(n), 1)
                    if (!(b != "" && word(b)) && !(a != "" && word(a))) return 1
                    off = p
                }
                return 0
            }
            $0 !~ /^\|[[:space:]]*~~/ && (whole($0, r) || (k == "nmt" && whole($0, "NMT_" r))) && whole($0, l) {
                hits = hits (hits == "" ? "" : ", ") NR
            }
            END { print hits }' "$ACC_OUT_DIR/p1-sh-register-rows.txt")
        label="$kind \`$key\`"; [ -n "$field" ] && label="$label field \`$field\`"
        if [ -z "$hit" ]; then
            unregistered=$((unregistered + 1)); echo "- $label: **no register row**" >> "$DETAILS"
        else
            local plural=""; [[ $hit == *,* ]] && plural="s"
            echo "- $label: register row$plural $hit" >> "$DETAILS"
        fi
    done < "$ACC_OUT_DIR/p1-sh-guessed.tsv"
    [ "$unregistered" = 0 ] || problem "$unregistered guessed value(s) without a register row"
    { echo; echo "The register \`$REGISTER\`, every row, for the user's approval (R-PROTO-10):"; echo; grep -E '^\|' "$REGISTER"; } >> "$DETAILS"
    NUMBERS="register: $rows rows ($((rows - resolved)) open guesses, $resolved resolved and kept struck through); coverage Phase 1 gate: $gate_guessed records with $items guessed values, $((items - unregistered))/$items on a register row (register rows that name no catalog record, server-design and configuration guesses, are not cross-checked by this step)"
    finish_step
}

step7() {
    { echo '| Record | File | Decisions |'; echo '|---|---|---|'; } > "$DETAILS"
    local entry what file decisions id title ds link present=0 rel
    for entry in "${LINKS[@]}"; do
        IFS='|' read -r what file decisions <<<"$entry"
        ds=""
        for id in $decisions; do
            title=$(acc_decision_title "$id")
            if [ -n "$title" ]; then ds="$ds${ds:+; }$id ($title)"; else ds="$ds${ds:+; }$id **MISSING**"; problem "decision $id not in the decision log"; fi
        done
        if [[ $file == docs/phase-1/* ]]; then rel="${file#docs/phase-1/}"; link="[$rel]($rel)"; else link="[$file](../${file#docs/})"; fi
        if [ -e "$file" ]; then present=$((present + 1)); else link="$link **MISSING**"; problem "missing $file"; fi
        echo "| $what | $link | ${ds:--} |" >> "$DETAILS"
    done
    local approval k106
    approval=$(grep -E '^Approved by the user on .*K114' "$GAP_LIST" | head -n 1)
    [ -n "$approval" ] || problem "the gap list has no approval line naming K114"
    k106=$(acc_decision_title K106)
    NUMBERS="${#LINKS[@]} records linked ($present present); gap list approval K114: $([ -n "$approval" ] && echo recorded || echo MISSING); Task 22 tables K106: $([ -n "$k106" ] && echo recorded || echo MISSING)"
    finish_step
}

# ---------------------------------------------------------------- main

COMMIT=$(git rev-parse --short HEAD)
BRANCH=$(git rev-parse --abbrev-ref HEAD)
DIRTY=$(git status --porcelain -- . ':(exclude)docs/phase-1/acceptance-report.md' ':(exclude)graphify-out/cache' | wc -l)
STARTED=$(date '+%Y-%m-%d %H:%M')
T0=$(date +%s)
RESULT_LINES=()
FAILED=0
for n in $SELECTED; do
    echo
    echo "==> acceptance step $n: ${STEP_NAMES[$n]}"
    PROBLEMS=(); STATUS=fail; NUMBERS=""
    DETAILS="$ACC_OUT_DIR/p1-sh-step$n.details.md"; : > "$DETAILS"
    s0=$(date +%s)
    "step$n"
    secs=$(($(date +%s) - s0))
    [ "$STATUS" = pass ] || FAILED=$((FAILED + 1))
    mark="❌"; [ "$STATUS" = pass ] && mark="✅"
    RESULT_LINES+=("| $n | ${STEP_NAMES[$n]} | $mark | $secs s | ${NUMBERS//|/\\|} |")
    echo "==> acceptance step $n: $STATUS ($secs s): $NUMBERS" | acc_mask
done
DROPPED=1
acc_drop_scratch_db || { DROPPED=0; echo "WARNING: the scratch database $ACC_DB_NAME could not be dropped"; }
TOTAL=$(($(date +%s) - T0))

OUTCOME="all steps passed"; [ "$FAILED" -gt 0 ] && OUTCOME="$FAILED step(s) failed"
PARTIAL=""; [ "$COMPLETE" = 1 ] || PARTIAL=" (partial run)"
TREE="clean working tree"; [ "$DIRTY" -gt 0 ] && TREE="$DIRTY uncommitted change(s)"
mkdir -p "$(dirname "$REPORT")"
{
    echo '<!-- Generated by scripts/phase1-acceptance.ps1 (or .sh); do not edit by hand except the "User acceptance" section. -->'
    echo
    echo '# Phase 1 acceptance report'
    echo
    echo "Generated $STARTED by \`scripts/phase1-acceptance.sh\` on commit \`$COMMIT\` (branch \`$BRANCH\`, $TREE), client build \`$BUILD\`, total $TOTAL s. Steps run: $(tr ' ' ',' <<<"${SELECTED% }" | sed 's/,/, /g')$PARTIAL."
    echo
    echo "**Result: $OUTCOME.** Criteria: spec section 17 Phase 1 ([spec](../superpowers/specs/2026-12-06-rust-server-design.md)), plan Task 40; the decisions in [the decision log](../brainstorm/2026-12-06-decision-log.md). The real-client criteria (new user to Dorion, ten minutes in game, side services, persistence over logout and restart) are the end-to-end records of step 7. Logs of the run: \`tmp/acceptance/\` (git-ignored)."
    echo
    echo '| # | Step | Result | Time | Key numbers |'
    echo '|---|---|---|---:|---|'
    printf '%s\n' "${RESULT_LINES[@]}"
    echo
    echo '## Step details'
    for n in $SELECTED; do
        d="$ACC_OUT_DIR/p1-sh-step$n.details.md"
        [ -s "$d" ] || continue
        echo; echo "### Step $n"; echo; cat "$d"
    done
    echo
    echo '## User acceptance'
    echo
    echo 'Status: **pending user acceptance** (plan Task 40 Step 4).'
    echo
    echo '- Date: _(placeholder, filled at the acceptance)_'
    echo '- Approval note and decision: _(placeholder: the K-decision that records the acceptance)_'
    echo '- Presented for approval: this report, the guessed-value register (step 6, R-PROTO-10), the end-to-end records (step 7) and the gap list additions made at the acceptance.'
} | acc_mask > "$REPORT"

acc_check_leaks "$REPORT"
echo
echo "==> Phase 1 acceptance summary"
printf '%s\n' "${RESULT_LINES[@]}" | acc_mask
[ -z "$ACC_LEAKS" ] || echo "    SECRET LEAK in:$ACC_LEAKS (these files were redacted in place; the run fails)"
echo "report: ${REPORT#"$ACC_ROOT"/}"
if [ "$FAILED" = 0 ] && [ -z "$ACC_LEAKS" ] && [ "$DROPPED" = 1 ]; then
    echo "PHASE 1 ACCEPTANCE OK: $OUTCOME"; exit 0
fi
echo "PHASE 1 ACCEPTANCE FAILED: $OUTCOME"
exit 1
