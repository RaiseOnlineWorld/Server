#!/usr/bin/env bash
# Phase 2 acceptance (plan Phase 2 Task 34, spec section 17 "Phase 2", decisions K112, K113, K116): the
# Linux (and Git Bash) equivalent of scripts/phase2-acceptance.ps1, step for step, with the same report
# format.
#   1  scripts/ci.sh --scope all, then the `full` tests (RO_LEGACY_ROOT, default C:/riseonlinepoc)
#   2  ro-codegen check; the K112 implementation matrix: phase 2 closed, "phase 2: 0 open"
#   3  golden tests: compared sample counts per area (remote pawn and PlayerState opens, 0x03/0x06,
#      the 0x02/0x02 broadcast, TeleportUserSucces, chat shapes, the s2c 0x27/0x15 gate level text, the
#      Phase 2 TCP and UDP records); an area without a golden test fails
#   4  replay guard (its crates/*/src walk covers crates/ro-social/src) and the provenance of every
#      catalog constant
#   5  ro-server development boot against a scratch database with the imported content, every Phase 2
#      endpoint from the game-server rows (K116) on free loopback ports: every instance running and its
#      zone TCP port accepting, GET /check over TLS, admin GET /health, admin `shutdown`, persistence
#      drained
#   6  guessed-value register (every row printed for approval): the row count its approval decision
#      (K135) names; every guessed Phase 2 record that Phase 2 code uses (impl implemented or stub) on a
#      register row
#   7  links: e2e-a.md, e2e-b.md, e2e-c.md, official-session.md; the gap list's and the register's
#      Phase 2 approval (K135), the E2E-B and E2E-C acceptance (K135), the Task 9 tables (K122), each
#      approval line checked in its file
# Differences to the PowerShell script: `ci.sh` has no .NET `uexport` steps; step 1 says so in its result
# ("uexport (.NET): Windows only, not run by ci.sh (not passed)"); the TLS check uses curl with the development CA.
#
# Usage: ./scripts/phase2-acceptance.sh [--steps 1,2,...] [--build <build>] [--report <path>] [--self-test]
# It BUILDS and TESTS: on the development machine it runs only through the test queue (ruling P72).
# --self-test checks the script's parsers on fixed text (no build, no database) and exits.
# Secrets: see scripts/lib/acceptance-common.sh. Exit code 0 when every step passed (or the self-test
# passed), 1 otherwise, 2 on wrong arguments.
set -uo pipefail

ACC_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ACC_ROOT" || exit 2
ACC_OUT_DIR="$ACC_ROOT/tmp/acceptance"
# Distinct from the PowerShell runs (their names carry Windows process ids, these a shell's).
ACC_SCRATCH_PREFIX="rizeonline_acceptance_sh_p2_"
# Step 5: the Phase 2 channels, one zone endpoint each (K113 Q6: Dorion with two channels, Lunaskar,
# Protean, Death Valley); the development seats of Dorion's channels 1 and 2 stay in the configuration.
ACC_ZONE_CHANNELS="7000:1 7000:2 2000:1 1000:1 6000:1"
ACC_KEEP_CHANNEL_CAPACITY=1
mkdir -p "$ACC_OUT_DIR"
# shellcheck source=lib/acceptance-common.sh
. "$ACC_ROOT/scripts/lib/acceptance-common.sh"

STEPS="1,2,3,4,5,6,7"
BUILD="2026-12-04"
REPORT=""
SELF_TEST=0
while [ $# -gt 0 ]; do
    case "$1" in
        --steps) STEPS="${2:?--steps needs a value}"; shift 2 ;;
        --build) BUILD="${2:?--build needs a value}"; shift 2 ;;
        --report) REPORT="${2:?--report needs a value}"; shift 2 ;;
        --self-test) SELF_TEST=1; shift ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
SELECTED=$(tr ',' '\n' <<<"$STEPS" | sort -n -u | tr '\n' ' ')
for n in $SELECTED; do [[ $n =~ ^[1-7]$ ]] || { echo "steps are 1-7, got $n" >&2; exit 2; }; done
COMPLETE=0; [ "$(wc -w <<<"$SELECTED")" -eq 7 ] && COMPLETE=1
if [ -z "$REPORT" ]; then
    if [ "$COMPLETE" = 1 ]; then REPORT="$ACC_ROOT/docs/phase-2/acceptance-report.md"; else REPORT="$ACC_OUT_DIR/phase2-acceptance-report.sh.partial.md"; fi
fi

# Documented criteria and inputs (as in phase2-acceptance.ps1).
LEGACY_ROOT="${RO_LEGACY_ROOT:-C:/riseonlinepoc}"
BOOT_TIMEOUT=180
STOP_TIMEOUT=60
LOGIN_HOST="login.riseonlineworld.com"
COVERAGE="docs/protocol/coverage.md"
MATRIX_DOC="docs/protocol/implementation-matrix.md"
REGISTER="docs/phase-2/guessed-values.md"
# The gap list: Phase 1's list carries the Phase 2 update (section 11, Task 33).
GAP_LIST="docs/phase-1/gap-list.md"
# Step 6: the decision that approved the register; its text names the approved row count
# ("<n> guessed rows"), which the register must still hold (a row added later needs a new approval).
REGISTER_DECISION="K135"
# An area without a binary ("area|") fails step 3: no golden test covers it yet.
GOLDEN_AREAS=(
    "remote pawn and PlayerState opens|ro-game::remote_actors_golden"
    "0x03/0x06 remote list|ro-game::remote_tcp_golden"
    "0x02/0x02 broadcast|ro-game::broadcast_golden"
    "TeleportUserSucces|ro-net-ue::teleport_golden"
    "chat shapes|ro-protocol::phase2_chat_golden"
    "0x27/0x15 gate level text|ro-game::gate_text_golden"
    "Phase 2 TCP and UDP records|ro-protocol::phase2_tcp_golden ro-protocol::phase2_udp_golden"
)
# Step 7: "record|file|decisions|short name|approval". An entry with an approval (an extended regular
# expression, the same as in phase2-acceptance.ps1) is a user approval: its file must hold a line
# matching it, as recorded with that decision.
LINKS=(
    'E2E-A: two clients on two PCs in Dorion (Task 26)|docs/phase-2/e2e-a.md|K113 K135||'
    'E2E-B: zones, gates, town return, channels, GM, persistence (Task 31), accepted|docs/phase-2/e2e-b.md|K135|E2E-B accepted (K135)|^> \*\*Accepted by the user on [0-9]{4}-[0-9]{2}-[0-9]{2} \(K135\)'
    'E2E-C: thirty minutes, live correction, social reconnect, skill bar (Task 32), accepted|docs/phase-2/e2e-c.md|K135|E2E-C accepted (K135)|^> \*\*Accepted by the user on [0-9]{4}-[0-9]{2}-[0-9]{2} \(K135\)'
    'The proxied official sessions (Task 13; K121 U-5)|docs/phase-2/official-session.md|K121||'
    'Gap list with its Phase 2 approval (Task 33)|docs/phase-1/gap-list.md|K135|gap list Phase 2 (K135)|^Approved by the user on [0-9]{4}-[0-9]{2}-[0-9]{2} \(decision K135\)'
    'Guessed-value register approved (R-PROTO-10; step 6)|docs/phase-2/guessed-values.md|K135|register (K135)|^> \*\*Approved by the user on [0-9]{4}-[0-9]{2}-[0-9]{2} \(K135\)'
    'Task 9 zone content tables approved|docs/data/tables/_approvals.md|K122|Task 9 tables (K122)|^## Phase 2 zones \(Phase 2 Task 9\) \([0-9]{4}-[0-9]{2}-[0-9]{2}, K122\)'
    'Implementation matrix: every record tracked to full implementation, Phase 2 closed|docs/protocol/implementation-matrix.md|K112||'
    'Game-server rows: every listener and zone endpoint from the database|docs/tools/game-servers.md|K116||'
)
STEP_NAMES=(
    ""
    'CI gate `scripts/ci.sh --scope all` (the .NET `uexport` steps are Windows only) and the `full` tests'
    '`ro-codegen check`; K112 implementation matrix: phase 2 closed, 0 open'
    'Golden: remote pawn and PlayerState opens, 0x03/0x06, 0x02/0x02 broadcast, TeleportUserSucces, chat shapes, 0x27/0x15 gate level text, Phase 2 TCP and UDP records'
    'Replay guard (with `crates/ro-social/src`); provenance of every catalog constant'
    'Boot of every Phase 2 endpoint from the game-server rows, `/check` over TLS, admin `/health`, shutdown drains persistence'
    'Guessed-value register (R-PROTO-10) against the guessed Phase 2 records'
    'Links: end-to-end records, official session, gap list and table approvals'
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
    acc_run p2-sh-step1-ci.log bash "$ACC_ROOT/scripts/ci.sh" --scope all
    local code=$? summary ci_text full_text="not run"
    summary=$(grep -a -E '^CI (OK|FAILED):' "$ACC_OUT_DIR/p2-sh-step1-ci.log" | tail -n 1)
    [ "$code" = 0 ] && [[ $summary == "CI OK:"* ]] || problem "ci all failed (exit code $code)"
    ci_text="${summary#CI OK: }"; ci_text="${ci_text#CI FAILED: }"; [ -n "$summary" ] || ci_text="no CI summary line, exit code $code"
    {
        echo 'Steps of `scripts/ci.sh --scope all`:'; echo; echo '```text'
        grep -a -E '^    [^ ].*[[:space:]](ok|FAILED|none)[[:space:]]+[0-9.,]+s' "$ACC_OUT_DIR/p2-sh-step1-ci.log" | sed 's/^[[:space:]]*//'
        echo '```'; echo; echo 'The `#[ignore]` (full) tests:'; echo
    } > "$DETAILS"
    if [ ! -d "$LEGACY_ROOT" ]; then
        problem "$LEGACY_ROOT (RO_LEGACY_ROOT, the Node prototype) is missing; the full tests never skip (R-TEST-2)"
    else
        export RO_LEGACY_ROOT="$LEGACY_ROOT"
        acc_run p2-sh-step1-full-list.log cargo nextest list --workspace --run-ignored only -T oneline || problem "cargo nextest list failed"
        grep -a -E '^[a-z0-9_-]+(::[A-Za-z0-9_/.-]+)? [A-Za-z0-9_:]+$' "$ACC_OUT_DIR/p2-sh-step1-full-list.log" > "$ACC_OUT_DIR/p2-sh-ignored.txt"
        acc_run p2-sh-step1-full.log cargo nextest run --workspace --run-ignored only --no-fail-fast || problem "full: nextest failed"
        acc_nextest_summary "$ACC_OUT_DIR/p2-sh-step1-full.log"
        acc_passed_tests "$ACC_OUT_DIR/p2-sh-step1-full.log" > "$ACC_OUT_DIR/p2-sh-passed.txt"
        local ignored missing=0 t
        ignored=$(wc -l < "$ACC_OUT_DIR/p2-sh-ignored.txt")
        while IFS= read -r t; do
            if grep -F -x -q -- "$t" "$ACC_OUT_DIR/p2-sh-passed.txt"; then echo "- \`$t\`: PASS" >> "$DETAILS"; else echo "- \`$t\`: NOT PASSED" >> "$DETAILS"; missing=$((missing + 1)); fi
        done < "$ACC_OUT_DIR/p2-sh-ignored.txt"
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

# The totals row of phase $2 in the matrix document $1 ("| 2 (closed) | rows | none | stub |
# implemented | tested | implemented and tested |") as "closed rows none stub impl tested both"
# (closed 1 or 0); nothing when there is none.
phase_row() {
    sed -n -E "s/^\| $2( \(closed\))? \| ([0-9]+) \| ([0-9]+) \| ([0-9]+) \| ([0-9]+) \| ([0-9]+) \| ([0-9]+) \|.*/\1 \2 \3 \4 \5 \6 \7/p" "$1" |
        head -n 1 | sed -E 's/^ \(closed\) /1 /; s/^ /0 /'
}

# The highest closed phase named by the matrix document's "Closed phases:" line $1, which ro-codegen
# writes as "none.", "1." or "1 to <n>." (closed_text in tools/ro-codegen/src/matrix.rs); -1 when the
# line is missing or of another form.
closed_phase() {
    case "$1" in
        "Closed phases: none.") echo 0 ;;
        "Closed phases: 1.") echo 1 ;;
        *) sed -n -E 's/^Closed phases: 1 to ([0-9]+)\.$/\1/p' <<<"$1" | grep . || echo -1 ;;
    esac
}

# The record rows of phase $2 in the matrix document $1 that are not implemented and tested (what the
# gate test closed_phase_records_are_implemented_and_tested lists once the phase is closed), one
# "<id> (impl <impl>, tested <tested>)" per line.
open_rows() {
    sed -n -E "s/^\| \`([^\`]+)\` \| [^|]+ \| $2 \| ([^|]*[^| ]) \| [^|]+ \| ([^|]*[^| ]) \|[[:space:]]*$/\1\t\2\t\3/p" "$1" |
        awk -F'\t' '$2 != "implemented" || $3 == "no" { print $1 " (impl " $2 ", tested " $3 ")" }'
}

# id<TAB>name<TAB>impl of every record of phase $2 whose status is `guessed` in the matrix document $1;
# the name (the id's last segment) is what a register row names it by.
guessed_records() {
    sed -n -E "s/^\| \`([^\`]+)\` \| [^|]+ \| $2 \| ([^|]*[^| ]) \| guessed \|.*/\1\t\2/p" "$1" |
        awk -F'\t' '{ n = split($1, p, /[:.]/); print $1 "\t" p[n] "\t" $2 }'
}

# The row count a decision log row (stdin) names as approved ("<n> guessed rows"), or nothing.
approved_row_count() {
    sed -n -E 's/.*[^0-9]([0-9]+) guessed rows.*/\1/p' | head -n 1
}

# The table rows (1-based) of the register rows file $1 that name $2 as a whole name and are open
# (not struck through), comma-separated.
register_rows_naming() {
    awk -v r="$2" '
        function word(c) { return c ~ /[A-Za-z0-9_]/ }
        function whole(s, n,   p, off, b, a) {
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
        $0 !~ /^\|[[:space:]]*~~/ && whole($0, r) { hits = hits (hits == "" ? "" : ", ") NR }
        END { print hits }' "$1"
}

step2() {
    acc_run p2-sh-step2-codegen-check.log cargo run -q -p ro-codegen -- check --catalog catalog --build "$BUILD"
    local code=$? line closed all records row closed_flag rows none stub impl tested both open=""
    line=$(grep -a -E '^generated files are (current|not current)' "$ACC_OUT_DIR/p2-sh-step2-codegen-check.log" | tail -n 1)
    [ "$code" = 0 ] && [[ $line == "generated files are current"* ]] || problem "ro-codegen check: ${line:-no result line}, exit code $code"
    closed=$(grep -E '^Closed phases: ' "$MATRIX_DOC" | head -n 1)
    all=$(grep -E '^\| all \|' "$MATRIX_DOC" | head -n 1)
    records=$(sed -n -E 's/^\| all \| ([0-9]+) \|.*/\1/p' <<<"$all")
    row=$(phase_row "$MATRIX_DOC" 2)
    if [ -n "$row" ]; then
        read -r closed_flag rows none stub impl tested both <<<"$row"
        open=$((rows - both))
        [ "$rows" -gt 0 ] || problem "matrix: phase 2 owns no row (vacuum guard)"
        [ "$closed_flag" = 1 ] || problem "matrix: phase 2 is not closed in the phase table (plan Task 34 Step 2)"
        [ "$none" = 0 ] && [ "$stub" = 0 ] && [ "$open" = 0 ] || problem "matrix: phase 2 rows $rows, implemented and tested $both, $open open"
    else
        problem "no phase 2 row in $MATRIX_DOC"
    fi
    local closed_n="${closed#Closed phases: }"; closed_n="${closed_n%.}"
    [ "$(closed_phase "$closed")" -ge 2 ] || problem "matrix: $closed (phase 2 not among the closed phases)"
    acc_run p2-sh-step2-gate-tests.log cargo nextest run -p ro-codegen --test implementation_matrix --no-fail-fast || problem "gate tests failed"
    acc_passed_tests "$ACC_OUT_DIR/p2-sh-step2-gate-tests.log" > "$ACC_OUT_DIR/p2-sh-gate-passed.txt"
    local t ok=0 count=0
    { echo 'Gate tests (`cargo nextest run -p ro-codegen --test implementation_matrix`):'; echo; } > "$DETAILS"
    for t in "ro-codegen::implementation_matrix every_record_has_a_phase" \
        "ro-codegen::implementation_matrix closed_phase_records_are_implemented_and_tested"; do
        count=$((count + 1))
        if grep -F -x -q -- "$t" "$ACC_OUT_DIR/p2-sh-gate-passed.txt"; then ok=$((ok + 1)); echo "- \`$t\`: PASS" >> "$DETAILS"; else problem "not passed: $t"; echo "- \`$t\`: NOT PASSED" >> "$DETAILS"; fi
    done
    { echo; echo "Matrix phase 2 row: \`$(grep -E '^\| 2( \(closed\))? \|' "$MATRIX_DOC" | head -n 1)\`"; } >> "$DETAILS"
    local open_list
    open_list=$(open_rows "$MATRIX_DOC" 2)
    if [ -n "$open_list" ]; then
        { echo; echo "Phase 2 rows not implemented and tested ($(wc -l <<<"$open_list"); a fix round or a user decision, never a reassignment without one):"; echo
          sed 's/^/- `/; s/$/`/' <<<"$open_list"; } >> "$DETAILS"
    fi
    NUMBERS="\`$line\`; K112 matrix: $records records, closed phases ${closed_n:-?}, phase 2 rows ${rows:-?}, implemented ${impl:-?}, tested ${tested:-?}, implemented and tested ${both:-?}, **phase 2: ${open:-?} open**; gate tests $ok/$count passed"
    finish_step
}

step3() {
    local log="$ACC_OUT_DIR/p2-sh-step3-golden.log"
    acc_run p2-sh-step3-golden.log cargo nextest run --workspace --profile golden --success-output immediate --test-threads 1 --no-fail-fast || problem "golden tests failed"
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
    ' "$log" > "$ACC_OUT_DIR/p2-sh-golden.tsv"
    { echo '| Area | Test binary | Tests passed | Compared samples (lower bound) |'; echo '|---|---|---:|---|'; } > "$DETAILS"
    local entry area bins bin rec pass fail txt sum low area_text="" area_sum area_checks known=" "
    for entry in "${GOLDEN_AREAS[@]}"; do
        area="${entry%%|*}"; bins="${entry#*|}"; area_sum=0; area_checks=0
        if [ -z "$bins" ]; then
            problem "$area: no golden test yet"
            echo "| $area | none yet | 0 | none |" >> "$DETAILS"
        fi
        for bin in $bins; do
            known="$known$bin "
            rec=$(awk -F'\t' -v b="$bin" '$1 == b' "$ACC_OUT_DIR/p2-sh-golden.tsv")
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
    done < <(sort "$ACC_OUT_DIR/p2-sh-golden.tsv") >> "$DETAILS"
    NUMBERS="samples compared per area, summed over its comparisons (a fixture compared by several tests counts once per test; per-test counts and lower bounds in the details): $area_text; golden profile $NX_PASSED/$NX_RUN tests passed"
    finish_step
}

step4() {
    acc_run p2-sh-step4-replay-guard.log cargo nextest run -p ro-server --test replay_guard --no-fail-fast || problem "replay guard failed"
    acc_nextest_summary "$ACC_OUT_DIR/p2-sh-step4-replay-guard.log"
    acc_passed_tests "$ACC_OUT_DIR/p2-sh-step4-replay-guard.log" | grep -F -x -q "ro-server::replay_guard production_code_holds_no_capture_copy" ||
        problem "production_code_holds_no_capture_copy did not pass"
    # The guard walks every crates/*/src; the Phase 2 crate ro-social must be one of them.
    local social
    social=$(find crates/ro-social/src -name '*.rs' -type f 2>/dev/null | wc -l)
    [ "$social" -gt 0 ] || problem "crates/ro-social/src holds no Rust source for the guard to scan (vacuum guard)"
    # file<TAB>name<TAB>source of every [[constant]] record of catalog/.
    find catalog -name '*.toml' -type f | sort | while IFS= read -r f; do
        awk -v file="$f" '
            /^[[:space:]]*\[\[/ { if (inc) print file "\t" name "\t" src; inc = ($0 ~ /^[[:space:]]*\[\[constant\]\][[:space:]]*$/); name = ""; src = ""; next }
            inc && /^name[[:space:]]*=/ { name = $0; sub(/^name[[:space:]]*=[[:space:]]*"/, "", name); sub(/".*/, "", name) }
            inc && /^source[[:space:]]*=/ { src = $0; sub(/^source[[:space:]]*=[[:space:]]*"/, "", src); sub(/"[[:space:]]*$/, "", src) }
            END { if (inc) print file "\t" name "\t" src }' "$f"
    done > "$ACC_OUT_DIR/p2-sh-constants.tsv"
    local total in_constants no_source per_file
    total=$(wc -l < "$ACC_OUT_DIR/p2-sh-constants.tsv")
    in_constants=$(awk -F'\t' '$1 == "catalog/udp/constants.toml"' "$ACC_OUT_DIR/p2-sh-constants.tsv" | wc -l)
    no_source=$(awk -F'\t' '$3 ~ /^[[:space:]]*$/' "$ACC_OUT_DIR/p2-sh-constants.tsv" | wc -l)
    per_file=$(cut -f1 "$ACC_OUT_DIR/p2-sh-constants.tsv" | sort | uniq -c | awk '{printf "%s%s %s", (NR > 1 ? ", " : ""), $2, $1}')
    [ "$total" -gt 0 ] || problem "no [[constant]] record found in catalog/ (vacuum guard)"
    [ "$no_source" = 0 ] || problem "$no_source constant(s) without source"
    NUMBERS="replay guard $NX_PASSED/$NX_RUN tests passed (no literal over 16 bytes and no fixture path in \`crates/*/src\` outside the allow-list; $social files of \`crates/ro-social/src\` among them); \`catalog/udp/constants.toml\`: $in_constants records; every one of the $total \`[[constant]]\` records of \`catalog/\` has a source ($((total - no_source))/$total: $per_file)"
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

ZONES_LISTENING=0
INSTANCES_RUNNING=0
endpoints_hook() {
    tls_check_hook
    local t
    ZONES_LISTENING=0
    for t in "${ACC_ZONE_TCPS[@]}"; do acc_port_in_use "$t" && ZONES_LISTENING=$((ZONES_LISTENING + 1)); done
}

step5() {
    acc_init_scratch_db || { problem "$ACC_DB_PROBLEM"; NUMBERS="scratch database not created"; finish_step; return; }
    acc_build_exes || { problem "build failed"; NUMBERS="not booted"; finish_step; return; }
    local start import_seconds imported logdir="$ACC_OUT_DIR/p2-sh-server-logs" config="$ACC_OUT_DIR/development.phase2-acceptance.sh.toml"
    start=$(date +%s)
    acc_run p2-sh-step5-import.log "$ACC_IMPORT_EXE" import --build "$BUILD" || { problem "ro-import import failed"; NUMBERS="content not imported"; finish_step; return; }
    import_seconds=$(($(date +%s) - start))
    imported=$(grep -a -E '^[0-9]+ tables imported$' "$ACC_OUT_DIR/p2-sh-step5-import.log" | tail -n 1)
    rm -rf "$logdir"
    acc_boot_config "$config" "$logdir" "$BUILD" || { problem "boot configuration failed"; NUMBERS="not booted"; finish_step; return; }
    CHECK_TEXT="not sent"; ZONES_LISTENING=0
    acc_boot_and_stop "$config" "$BOOT_TIMEOUT" endpoints_hook "$STOP_TIMEOUT"
    local p channels
    for p in "${BOOT_PROBLEMS[@]}"; do problem "$p"; done
    acc_collect_server_log "$logdir" "$ACC_OUT_DIR/p2-sh-step5-server.log"
    local log="$ACC_OUT_DIR/p2-sh-step5-server.log" drained=False stopped=False
    channels=$(wc -w <<<"$ACC_ZONE_CHANNELS")
    INSTANCES_RUNNING=$(grep -c -E '"msg"[[:space:]]*:[[:space:]]*"instance .+ running"' "$log" || true)
    grep -q '"boot complete"' "$log" || problem 'no "boot complete" log line'
    grep -q '"persistence drained"' "$log" && drained=True || problem 'no "persistence drained" log line'
    grep -q '"shutdown complete"' "$log" && stopped=True || problem 'no "shutdown complete" log line'
    grep -q 'content not imported yet' "$log" && problem 'the server found no imported content'
    [ "$INSTANCES_RUNNING" = "$channels" ] || problem "$INSTANCES_RUNNING of $channels instances logged \"running\""
    [ "$ZONES_LISTENING" = "$channels" ] || problem "$ZONES_LISTENING of $channels zone TCP ports accepted a connection"
    if [ "$BOOT_HEALTH_STATUS" != 000 ] && { [ "$BOOT_HEALTH_STATUS" != 200 ] || ! grep -q -E '"status"[[:space:]]*:[[:space:]]*"ok"' <<<"$BOOT_HEALTH_BODY"; }; then
        problem "/health answered $BOOT_HEALTH_STATUS $BOOT_HEALTH_BODY"
    fi
    [ "$CHECK_STATUS" = 200 ] || problem "/check over TLS: $CHECK_TEXT"
    local health_text="no answer"
    [ "$BOOT_HEALTH_STATUS" != 000 ] && health_text="$BOOT_HEALTH_STATUS \`$BOOT_HEALTH_BODY\`"
    NUMBERS="import $import_seconds s ($imported); development boot to /health $BOOT_SECONDS s; Phase 2 endpoints from the game-server rows (K116): $channels channels, $INSTANCES_RUNNING instances running, $ZONES_LISTENING/$channels zone TCP ports accepting; GET /check over TLS: $CHECK_TEXT; admin GET /health: $health_text; admin \`shutdown\`: $BOOT_STOP_STATUS, exit code $BOOT_EXIT, \"persistence drained\": $drained, \"shutdown complete\": $stopped"
    {
        echo "Ports of this run (loopback, chosen free at run time; the default ports of a running server are never used): $(ACC_PORT_TEXT)."
        echo; echo 'Server log of the run: `tmp/acceptance/p2-sh-step5-server.log` (git-ignored). Instance and shutdown lines:'; echo; echo '```text'
        grep -E '"(boot complete|stop requested|instances stopped|persistence drained|world stopped|shutdown complete)"|"instance .+ running"' "$log" |
            sed -n -E 's/.*"msg"[[:space:]]*:[[:space:]]*"([^"]+)".*/\1/p'
        echo '```'
    } > "$DETAILS"
    finish_step
}

step6() {
    local rows resolved records all unused unregistered=0 id name impl hit approval_line approved approved_text
    grep -E '^\|' "$REGISTER" | tail -n +3 > "$ACC_OUT_DIR/p2-sh-register-rows.txt"
    rows=$(wc -l < "$ACC_OUT_DIR/p2-sh-register-rows.txt")
    resolved=$(grep -c -E '^\|[[:space:]]*~~' "$ACC_OUT_DIR/p2-sh-register-rows.txt" || true)
    [ "$rows" -gt 0 ] || problem "the register has no row (vacuum guard)"
    # The register is the approved one: its approval line names the decision, and it still holds the
    # row count that decision approved.
    approval_line=$(grep -E "^> \*\*Approved by the user on [0-9]{4}-[0-9]{2}-[0-9]{2} \($REGISTER_DECISION\)" "$REGISTER" | head -n 1)
    [ -n "$approval_line" ] || problem "the register has no approval line naming $REGISTER_DECISION"
    approved=$(grep -E "^\|[[:space:]]*$REGISTER_DECISION[[:space:]]*\|" "$ACC_ROOT/docs/brainstorm/2026-12-06-decision-log.md" | head -n 1 | approved_row_count)
    if [ -z "$(acc_decision_title "$REGISTER_DECISION")" ]; then problem "decision $REGISTER_DECISION is not in the decision log"
    elif [ -z "$approved" ]; then problem "decision $REGISTER_DECISION names no approved row count (\`<n> guessed rows\`)"
    elif [ "$approved" != "$rows" ]; then problem "the register holds $rows rows, $REGISTER_DECISION approved $approved"; fi
    approved_text="$REGISTER_DECISION approved ${approved:-count unknown}"
    [ -n "$approval_line" ] && approved_text="$approved_text, approval line present"
    # Every guessed Phase 2 record that Phase 2 code uses (impl implemented or stub) has an open
    # register row that names it; one with impl none is used by no code yet (step 2 lists it as open
    # while it is a Phase 2 row).
    guessed_records "$MATRIX_DOC" 2 > "$ACC_OUT_DIR/p2-sh-guessed-all.tsv"
    awk -F'\t' '$3 != "none"' "$ACC_OUT_DIR/p2-sh-guessed-all.tsv" > "$ACC_OUT_DIR/p2-sh-guessed.tsv"
    all=$(wc -l < "$ACC_OUT_DIR/p2-sh-guessed-all.tsv")
    records=$(wc -l < "$ACC_OUT_DIR/p2-sh-guessed.tsv")
    unused=$((all - records))
    [ "$records" -gt 0 ] || problem "no guessed Phase 2 record used by Phase 2 code in the matrix (vacuum guard)"
    { echo 'Phase 2 records with status `guessed` used by Phase 2 code (implementation matrix impl `implemented` or `stub`) and the register row that names each (row numbers count the table rows of the register):'; echo; } > "$DETAILS"
    while IFS=$'\t' read -r id name impl; do
        hit=$(register_rows_naming "$ACC_OUT_DIR/p2-sh-register-rows.txt" "$name")
        if [ -z "$hit" ]; then
            unregistered=$((unregistered + 1)); echo "- \`$id\`: **no register row**" >> "$DETAILS"
        else
            local plural=""; [[ $hit == *,* ]] && plural="s"
            echo "- \`$id\`: register row$plural $hit" >> "$DETAILS"
        fi
    done < "$ACC_OUT_DIR/p2-sh-guessed.tsv"
    [ "$unregistered" = 0 ] || problem "$unregistered guessed Phase 2 record(s) used by Phase 2 code without a register row"
    if [ "$unused" -gt 0 ]; then
        { echo; echo 'Phase 2 records with status `guessed` and impl `none` (used by no code; step 2 lists them as open while they are Phase 2 rows):'; echo
          awk -F'\t' '$3 == "none" { print "- `" $1 "`" }' "$ACC_OUT_DIR/p2-sh-guessed-all.tsv"; } >> "$DETAILS"
    fi
    { echo; echo "The register \`$REGISTER\`, every row, for the user's approval (R-PROTO-10):"; echo; grep -E '^\|' "$REGISTER"; } >> "$DETAILS"
    NUMBERS="register: $rows rows ($((rows - resolved)) open guesses, $resolved resolved and kept struck through; $approved_text); Phase 2 records with status \`guessed\`: $all, used by Phase 2 code (impl implemented or stub) $records, on a register row: **$((records - unregistered))/$records**; $unused with impl none (used by no code, no row needed yet) (register rows that name no catalog record, server-design and configuration guesses, are not cross-checked by this step)"
    finish_step
}

step7() {
    { echo '| Record | File | Decisions | Approval line |'; echo '|---|---|---|---|'; } > "$DETAILS"
    local entry what file decisions short approval id title ds link present=0 rel cell approvals="" recorded=0 count=0
    for entry in "${LINKS[@]}"; do
        IFS='|' read -r what file decisions short approval <<<"$entry"
        ds=""
        for id in $decisions; do
            title=$(acc_decision_title "$id")
            if [ -n "$title" ]; then ds="$ds${ds:+; }$id ($title)"; else ds="$ds${ds:+; }$id **MISSING**"; problem "decision $id not in the decision log"; fi
        done
        if [[ $file == docs/phase-2/* ]]; then rel="${file#docs/phase-2/}"; link="[$rel]($rel)"; else link="[$file](../${file#docs/})"; fi
        if [ -e "$file" ]; then present=$((present + 1)); else link="$link **MISSING**"; problem "missing $file"; fi
        # A user approval: the file records it in a line of the documented form.
        cell="-"
        if [ -n "$approval" ]; then
            count=$((count + 1))
            if [ -e "$file" ] && grep -E -q -- "$approval" "$file"; then
                recorded=$((recorded + 1)); cell="recorded"; approvals="$approvals${approvals:+, }$short recorded"
            else
                cell="**MISSING**"; approvals="$approvals${approvals:+, }$short MISSING"; problem "$file has no approval line for $short"
            fi
        fi
        echo "| $what | $link | ${ds:--} | $cell |" >> "$DETAILS"
    done
    NUMBERS="${#LINKS[@]} records linked ($present present); user approvals recorded $recorded/$count: $approvals"
    finish_step
}

# The parsers of the steps on fixed text (no build, no database). Exit code 0 when every check holds.
self_test() {
    local dir fails=() row g
    dir=$(mktemp -d)
    printf '%s\n' \
        '        PASS [   0.012s] ( 1/2) ro-game::town_return town_return_lands_within_the_random_radius' \
        '        FAIL [   0.020s] ( 2/2) ro-game::town_return refused_town_return_sends_0x38_with_the_reason' \
        '     Summary [   0.031s] 2 tests run: 1 passed, 1 failed, 3 skipped' > "$dir/nextest.log"
    acc_nextest_summary "$dir/nextest.log"
    [ "$NX_RUN" = 2 ] && [ "$NX_PASSED" = 1 ] && [ "$NX_FAILED" = 1 ] && [ "$NX_SKIPPED" = 3 ] || fails+=("acc_nextest_summary")
    [ "$(acc_passed_tests "$dir/nextest.log")" = "ro-game::town_return town_return_lands_within_the_random_radius" ] || fails+=("acc_passed_tests")
    printf '%s\n' \
        'Closed phases: 1 to 2.' \
        '| 1 (closed) | 62 | 0 | 0 | 62 | 62 | 62 |' \
        '| 2 (closed) | 36 | 1 | 0 | 35 | 35 | 35 |' \
        '| 3 | 180 | 178 | 2 | 0 | 0 | 0 |' \
        '| `tcp:0x38:town_teleport_reject` | s2c | 2 | implemented | guessed | ro-game::town_return |' \
        '| `tcp:0x27:chat_gm_message_28` | s2c | 2 | none | guessed | no |' \
        '| `rpc:ModularPlayerCharacter_C.Client_TeleportBlockStatusRep` | s2c | 3 | none | guessed | no |' \
        '| `tcp:0x05:town_return_request` | c2s | 2 | implemented | verified | ro-game::town_return |' > "$dir/matrix.md"
    [ "$(phase_row "$dir/matrix.md" 2)" = "1 36 1 0 35 35 35" ] || fails+=("phase_row (closed phase 2)")
    [ "$(phase_row "$dir/matrix.md" 3)" = "0 180 178 2 0 0 0" ] || fails+=("phase_row (open phase 3)")
    [ -z "$(phase_row "$dir/matrix.md" 9)" ] || fails+=("phase_row (no row)")
    [ "$(closed_phase 'Closed phases: 1 to 2.') $(closed_phase 'Closed phases: 1.') $(closed_phase 'Closed phases: none.') $(closed_phase 'Closed phases: 1, 2.')" = "2 1 0 -1" ] || fails+=("closed_phase")
    [ "$(open_rows "$dir/matrix.md" 2)" = "tcp:0x27:chat_gm_message_28 (impl none, tested no)" ] || fails+=("open_rows")
    [ "$(guessed_records "$dir/matrix.md" 2)" = "tcp:0x38:town_teleport_reject	town_teleport_reject	implemented
tcp:0x27:chat_gm_message_28	chat_gm_message_28	none" ] || fails+=("guessed_records")
    printf '%s\n' '| Frame kind of s2c 0x38 `town_teleport_reject`: cipher |' '| town_teleport_reject_x |' '| ~~town_teleport_reject~~ |' > "$dir/rows.txt"
    [ "$(register_rows_naming "$dir/rows.txt" town_teleport_reject)" = "1" ] || fails+=("register_rows_naming")
    [ "$(approved_row_count <<<'| K135 | t | (Task 33: 10 closed, 7 carried, 30 new, 102 guessed rows). |')" = 102 ] &&
        [ -z "$(approved_row_count <<<'| K1 | t | no count |')" ] || fails+=("approved_row_count")
    local entry gap_approval=""
    for entry in "${LINKS[@]}"; do [[ $entry == *"|$GAP_LIST|"* ]] && gap_approval="${entry##*|}"; done
    grep -E -q -- "$gap_approval" <<<'Approved by the user on 2026-12-11 (decision K135): the Phase 2 update' &&
        ! grep -E -q -- "$gap_approval" <<<'Approved by the user on 2026-12-09 (decision K114): the closure' || fails+=("link approval pattern")
    rm -rf "$dir"
    if [ "${#fails[@]}" -gt 0 ]; then echo "SELF-TEST FAILED: ${fails[*]}"; return 1; fi
    echo "SELF-TEST OK: nextest summary and PASS lines, matrix phase row, closed phases, open rows, guessed records, approved row count, whole-name lookup, approval pattern"
}

# ---------------------------------------------------------------- main

if [ "$SELF_TEST" = 1 ]; then
    trap - EXIT
    self_test; exit $?
fi

COMMIT=$(git rev-parse --short HEAD)
BRANCH=$(git rev-parse --abbrev-ref HEAD)
DIRTY=$(git status --porcelain -- . ':(exclude)docs/phase-2/acceptance-report.md' ':(exclude)graphify-out/cache' | wc -l)
STARTED=$(date '+%Y-%m-%d %H:%M')
T0=$(date +%s)
RESULT_LINES=()
FAILED=0
for n in $SELECTED; do
    echo
    echo "==> acceptance step $n: ${STEP_NAMES[$n]}"
    PROBLEMS=(); STATUS=fail; NUMBERS=""
    DETAILS="$ACC_OUT_DIR/p2-sh-step$n.details.md"; : > "$DETAILS"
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
    echo '<!-- Generated by scripts/phase2-acceptance.ps1 (or .sh); do not edit by hand except the "User acceptance" section. -->'
    echo
    echo '# Phase 2 acceptance report'
    echo
    echo "Generated $STARTED by \`scripts/phase2-acceptance.sh\` on commit \`$COMMIT\` (branch \`$BRANCH\`, $TREE), client build \`$BUILD\`, total $TOTAL s. Steps run: $(tr ' ' ',' <<<"${SELECTED% }" | sed 's/,/, /g')$PARTIAL."
    echo
    echo "**Result: $OUTCOME.** Criteria: spec section 17 Phase 2 ([spec](../superpowers/specs/2026-12-06-rust-server-design.md)), plan Phase 2 Task 34; the decisions in [the decision log](../brainstorm/2026-12-06-decision-log.md). The real-client criteria (two players in the world, channels, zone change, chat, teleports) are the end-to-end records of step 7. Logs of the run: \`tmp/acceptance/\` (git-ignored)."
    echo
    echo '| # | Step | Result | Time | Key numbers |'
    echo '|---|---|---|---:|---|'
    printf '%s\n' "${RESULT_LINES[@]}"
    echo
    echo '## Step details'
    for n in $SELECTED; do
        d="$ACC_OUT_DIR/p2-sh-step$n.details.md"
        [ -s "$d" ] || continue
        echo; echo "### Step $n"; echo; cat "$d"
    done
    echo
    echo '## User acceptance'
    echo
    echo 'Status: **pending user acceptance** (plan Phase 2 Task 34 Step 4).'
    echo
    echo '- Date: _(placeholder, filled at the acceptance)_'
    echo '- Approval note and decision: _(placeholder: the K-decision that records the acceptance)_'
    echo '- Presented for approval: this report, the guessed-value register (step 6, R-PROTO-10), the end-to-end records (step 7) and the gap list additions made at the acceptance.'
} | acc_mask > "$REPORT"

acc_check_leaks "$REPORT"
echo
echo "==> Phase 2 acceptance summary"
printf '%s\n' "${RESULT_LINES[@]}" | acc_mask
[ -z "$ACC_LEAKS" ] || echo "    SECRET LEAK in:$ACC_LEAKS (these files were redacted in place; the run fails)"
echo "report: ${REPORT#"$ACC_ROOT"/}"
if [ "$FAILED" = 0 ] && [ -z "$ACC_LEAKS" ] && [ "$DROPPED" = 1 ]; then
    echo "PHASE 2 ACCEPTANCE OK: $OUTCOME"; exit 0
fi
echo "PHASE 2 ACCEPTANCE FAILED: $OUTCOME"
exit 1
