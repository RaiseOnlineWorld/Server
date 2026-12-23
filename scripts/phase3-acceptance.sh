#!/usr/bin/env bash
# Phase 3 acceptance (plan Phase 3 Task 42, spec section 17 "Phase 3", decisions K112, K117, K134,
# K141, K171, K174): the Linux (and Git Bash) equivalent of scripts/phase3-acceptance.ps1, step for
# step, with the same report format.
#   1  scripts/ci.sh --scope all, then the `full` tests (RO_LEGACY_ROOT, default C:/riseonlinepoc)
#   2  ro-codegen check; the K112 implementation matrix: phase 3 closed, "phase 3: 0 open"
#   3  golden tests: Phase 3 records with captures (NPC wire and BP_NPC_Base_C opens, death,
#      equipment, loot, progression, buffs, regeneration, Phase 3 TCP and UDP records); an area
#      without a golden test fails
#   4  parity (Task 34): ro-game::parity and ro-game::parity_acceptance, against docs/phase-3/parity.md
#   5  anti-dupe suite (Task 33): ro-game::anti_dupe green
#   6  replay guard green (ro-server::replay_guard)
#   7  ro-server development boot against a scratch database with the imported content, on free
#      loopback ports: /health, the spawn tables scheduled (boot log "npc spawns scheduled" with
#      points > 0; the admin /cmd/spawn needs an online character), admin `shutdown`, persistence
#      drained
#   8  guessed-value register (every row printed for approval): the counts computable from the
#      catalog and the docs; the DB-backed counts named for a query
#   9  links: e2e-a.md, e2e-b.md, e2e-c.md, observation-protocol.md, official-session-a.md,
#      official-session-b.md, drop-sample.md, parity.md, the approvals of Tasks 9, 35, 36, 37a, 37 and
#      the gap-list approval; a missing file fails the step
# Differences to the PowerShell script: `ci.sh` has no .NET `uexport` steps; step 1 says so in its result
# ("uexport (.NET): Windows only, not run by ci.sh (not passed)"); the TLS check uses curl with the development CA.
#
# Usage: ./scripts/phase3-acceptance.sh [--steps 1,2,...] [--build <build>] [--report <path>] [--self-test]
# It BUILDS and TESTS: on the development machine it runs only through the test queue (ruling P72).
# --self-test checks the script's parsers on fixed text (no build, no database) and exits.
# Secrets: see scripts/lib/acceptance-common.sh. Exit code 0 when every step passed (or the self-test
# passed), 1 otherwise, 2 on wrong arguments.set -uo pipefail

ACC_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ACC_ROOT" || exit 2
ACC_OUT_DIR="$ACC_ROOT/tmp/acceptance"
# Distinct from the PowerShell runs (their names carry Windows process ids, these a shell's).
ACC_SCRATCH_PREFIX="rizeonline_acceptance_sh_p3_"
# Step 5: the Phase 3 channels, one zone endpoint each (K113 Q6: Dorion with two channels, Lunaskar,
# Protean, Death Valley); the development seats of Dorion's channels 1 and 2 stay in the configuration.
ACC_ZONE_CHANNELS="7000:1 7000:2 2000:1 1000:1 6000:1"
ACC_KEEP_CHANNEL_CAPACITY=1
mkdir -p "$ACC_OUT_DIR"
# shellcheck source=lib/acceptance-common.sh
. "$ACC_ROOT/scripts/lib/acceptance-common.sh"

STEPS="1,2,3,4,5,6,7,8,9"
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
for n in $SELECTED; do [[ $n =~ ^[1-9]$ ]] || { echo "steps are 1-9, got $n" >&2; exit 2; }; done
COMPLETE=0; [ "$(wc -w <<<"$SELECTED")" -eq 9 ] && COMPLETE=1
if [ -z "$REPORT" ]; then
    if [ "$COMPLETE" = 1 ]; then REPORT="$ACC_ROOT/docs/phase-3/acceptance-report.md"; else REPORT="$ACC_OUT_DIR/phase3-acceptance-report.sh.partial.md"; fi
fi

# Documented criteria and inputs (as in phase3-acceptance.ps1).
LEGACY_ROOT="${RO_LEGACY_ROOT:-C:/riseonlinepoc}"
BOOT_TIMEOUT=180
STOP_TIMEOUT=60
LOGIN_HOST="login.riseonlineworld.com"
COVERAGE="docs/protocol/coverage.md"
MATRIX_DOC="docs/protocol/implementation-matrix.md"
REGISTER="docs/phase-3/guessed-values.md"
# The gap list: the Phase 3 list (Task 41).
GAP_LIST="docs/phase-3/gap-list.md"
# Step 8: the register is presented for approval (Task 42 Step 4); no decision is named here.
# An area without a binary ("area|") fails step 3: no golden test covers it yet.
GOLDEN_AREAS=(
    "NPC wire, monster entries and BP_NPC_Base_C opens|ro-game::npc_wire_golden"
    "Death and respawn records|ro-game::death_golden"
    "Equipment and damage|ro-game::equipment_golden"
    "Loot answers|ro-game::loot_golden"
    "Progression records|ro-game::progression_golden"
    "Buffs|ro-game::buffs_golden"
    "Regeneration|ro-game::regen_golden"
    "Phase 3 TCP records|ro-protocol::tcp_phase3_golden"
    "Phase 3 UDP records and loot boxes|ro-protocol::udp_phase3_golden"
)
# Step 9: "record|file|decisions|short name|approval". An entry with an approval (an extended regular
# expression, the same as in phase3-acceptance.ps1) is a user approval: its file must hold a line
# matching it, as recorded with that decision. A linked file that does not exist yet fails the step.
LINKS=(
    'E2E-A: shop, inventory and equipment (Task 38)|docs/phase-3/e2e-a.md|K120 K134||'
    'E2E-B: monsters, combat, skills, death, experience, regeneration (Task 39)|docs/phase-3/e2e-b.md|K120 K131 K141||'
    'E2E-C: drop, loot, gold, two clients, thirty minutes (Task 40)|docs/phase-3/e2e-c.md|K120 K134||'
    'Observation protocol (Task 34)|docs/phase-3/observation-protocol.md|K134||'
    'Official session A (Task 12a)|docs/phase-3/official-session-a.md|K134||'
    'Official session B (Task 12b)|docs/phase-3/official-session-b.md|K134||'
    'Drop sample (Task 12a/12b)|docs/phase-3/drop-sample.md|K134 K167||'
    'Parity results against the pre-registration (Task 34)|docs/phase-3/parity.md|K134 K141 K167||'
    'Task 9 Phase 3 tables approved (K133)|docs/data/tables/_approvals.md|K133|Task 9 tables (K133)|^## Phase 3 \(Task 9\)'
    'Task 35 npc_stat rows approved (K161)|docs/data/tables/_approvals.md|K161|Task 35 npc_stat (K161)|^## Phase 3 \(Task 35, K161\)'
    'Task 36 drop chances approved|docs/data/tables/_approvals.md|K167 K169|Task 36 drop chances|Task 36'
    'Task 37a mechanic key seeds approved (K146)|docs/data/tables/_approvals.md|K146|Task 37a keys (K146)|Task 37a'
    'Task 37 mechanic key final values approved|docs/data/tables/_approvals.md|K146 K151|Task 37 values|^## Phase 3 \(Task 37 \('
    'Gap list with its Phase 3 approval (Task 41)|docs/phase-3/gap-list.md|K134 K171|gap list Phase 3|^Approved by the user on [0-9]{4}-[0-9]{2}-[0-9]{2} \(decision K'
    'Guessed-value register presented for approval (R-PROTO-10; step 8)|docs/phase-3/guessed-values.md|K134||'
    'Implementation matrix: every record tracked to full implementation, Phase 3 closed|docs/protocol/implementation-matrix.md|K112||'
)
STEP_NAMES=(
    ""
    'CI gate `scripts/ci.sh --scope all` (the .NET `uexport` steps are Windows only) and the `full` tests'
    '`ro-codegen check`; K112 implementation matrix: phase 3 closed, 0 open'
    'Golden: Phase 3 records with captures (NPC wire and BP_NPC_Base_C opens, death, equipment, loot, progression, buffs, regeneration, Phase 3 TCP and UDP records)'
    'Parity (Task 34): pre-registered tests and thresholds against `docs/phase-3/parity.md`'
    'Anti-dupe suite (Task 33) green'
    'Replay guard green'
    'Boot with spawned monsters and admin `/health`; shutdown drains persistence including pending item jobs'
    'Guessed-value register (R-PROTO-10) printed for approval; counts against the register'
    'Links: E2E-A/B/C, observation protocol, official sessions, drop sample, parity, Task 9/35/36/37a/37 approvals and the gap-list approval'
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
    acc_run p3-sh-step1-ci.log bash "$ACC_ROOT/scripts/ci.sh" --scope all
    local code=$? summary ci_text full_text="not run"
    summary=$(grep -a -E '^CI (OK|FAILED):' "$ACC_OUT_DIR/p3-sh-step1-ci.log" | tail -n 1)
    [ "$code" = 0 ] && [[ $summary == "CI OK:"* ]] || problem "ci all failed (exit code $code)"
    ci_text="${summary#CI OK: }"; ci_text="${ci_text#CI FAILED: }"; [ -n "$summary" ] || ci_text="no CI summary line, exit code $code"
    {
        echo 'Steps of `scripts/ci.sh --scope all`:'; echo; echo '```text'
        grep -a -E '^    [^ ].*[[:space:]](ok|FAILED|none)[[:space:]]+[0-9.,]+s' "$ACC_OUT_DIR/p3-sh-step1-ci.log" | sed 's/^[[:space:]]*//'
        echo '```'; echo; echo 'The `#[ignore]` (full) tests:'; echo
    } > "$DETAILS"
    if [ ! -d "$LEGACY_ROOT" ]; then
        problem "$LEGACY_ROOT (RO_LEGACY_ROOT, the Node prototype) is missing; the full tests never skip (R-TEST-2)"
    else
        export RO_LEGACY_ROOT="$LEGACY_ROOT"
        acc_run p3-sh-step1-full-list.log cargo nextest list --workspace --run-ignored only -T oneline || problem "cargo nextest list failed"
        grep -a -E '^[a-z0-9_-]+(::[A-Za-z0-9_/.-]+)? [A-Za-z0-9_:]+$' "$ACC_OUT_DIR/p3-sh-step1-full-list.log" > "$ACC_OUT_DIR/p3-sh-ignored.txt"
        acc_run p3-sh-step1-full.log cargo nextest run --workspace --run-ignored only --no-fail-fast || problem "full: nextest failed"
        acc_nextest_summary "$ACC_OUT_DIR/p3-sh-step1-full.log"
        acc_passed_tests "$ACC_OUT_DIR/p3-sh-step1-full.log" > "$ACC_OUT_DIR/p3-sh-passed.txt"
        local ignored missing=0 t
        ignored=$(wc -l < "$ACC_OUT_DIR/p3-sh-ignored.txt")
        while IFS= read -r t; do
            if grep -F -x -q -- "$t" "$ACC_OUT_DIR/p3-sh-passed.txt"; then echo "- \`$t\`: PASS" >> "$DETAILS"; else echo "- \`$t\`: NOT PASSED" >> "$DETAILS"; missing=$((missing + 1)); fi
        done < "$ACC_OUT_DIR/p3-sh-ignored.txt"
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
    acc_run p3-sh-step2-codegen-check.log cargo run -q -p ro-codegen -- check --catalog catalog --build "$BUILD"
    local code=$? line closed all records row closed_flag rows none stub impl tested both open=""
    line=$(grep -a -E '^generated files are (current|not current)' "$ACC_OUT_DIR/p3-sh-step2-codegen-check.log" | tail -n 1)
    [ "$code" = 0 ] && [[ $line == "generated files are current"* ]] || problem "ro-codegen check: ${line:-no result line}, exit code $code"
    closed=$(grep -E '^Closed phases: ' "$MATRIX_DOC" | head -n 1)
    all=$(grep -E '^\| all \|' "$MATRIX_DOC" | head -n 1)
    records=$(sed -n -E 's/^\| all \| ([0-9]+) \|.*/\1/p' <<<"$all")
    row=$(phase_row "$MATRIX_DOC" 3)
    if [ -n "$row" ]; then
        read -r closed_flag rows none stub impl tested both <<<"$row"
        open=$((rows - both))
        [ "$rows" -gt 0 ] || problem "matrix: phase 3 owns no row (vacuum guard)"
        [ "$closed_flag" = 1 ] || problem "matrix: phase 3 is not closed in the phase table (plan Task 34 Step 2)"
        [ "$none" = 0 ] && [ "$stub" = 0 ] && [ "$open" = 0 ] || problem "matrix: phase 3 rows $rows, implemented and tested $both, $open open"
    else
        problem "no phase 3 row in $MATRIX_DOC"
    fi
    local closed_n="${closed#Closed phases: }"; closed_n="${closed_n%.}"
    [ "$(closed_phase "$closed")" -ge 3 ] || problem "matrix: $closed (phase 3 not among the closed phases)"
    acc_run p3-sh-step2-gate-tests.log cargo nextest run -p ro-codegen --test implementation_matrix --no-fail-fast || problem "gate tests failed"
    acc_passed_tests "$ACC_OUT_DIR/p3-sh-step2-gate-tests.log" > "$ACC_OUT_DIR/p3-sh-gate-passed.txt"
    local t ok=0 count=0
    { echo 'Gate tests (`cargo nextest run -p ro-codegen --test implementation_matrix`):'; echo; } > "$DETAILS"
    for t in "ro-codegen::implementation_matrix every_record_has_a_phase" \
        "ro-codegen::implementation_matrix closed_phase_records_are_implemented_and_tested"; do
        count=$((count + 1))
        if grep -F -x -q -- "$t" "$ACC_OUT_DIR/p3-sh-gate-passed.txt"; then ok=$((ok + 1)); echo "- \`$t\`: PASS" >> "$DETAILS"; else problem "not passed: $t"; echo "- \`$t\`: NOT PASSED" >> "$DETAILS"; fi
    done
    { echo; echo "Matrix phase 3 row: \`$(grep -E '^\| 2( \(closed\))? \|' "$MATRIX_DOC" | head -n 1)\`"; } >> "$DETAILS"
    local open_list
    open_list=$(open_rows "$MATRIX_DOC" 3)
    if [ -n "$open_list" ]; then
        { echo; echo "Phase 3 rows not implemented and tested ($(wc -l <<<"$open_list"); a fix round or a user decision, never a reassignment without one):"; echo
          sed 's/^/- `/; s/$/`/' <<<"$open_list"; } >> "$DETAILS"
    fi
    NUMBERS="\`$line\`; K112 matrix: $records records, closed phases ${closed_n:-?}, phase 3 rows ${rows:-?}, implemented ${impl:-?}, tested ${tested:-?}, implemented and tested ${both:-?}, **phase 3: ${open:-?} open**; gate tests $ok/$count passed"
    finish_step
}

step3() {
    local log="$ACC_OUT_DIR/p3-sh-step3-golden.log"
    acc_run p3-sh-step3-golden.log cargo nextest run --workspace --profile golden --success-output immediate --test-threads 1 --no-fail-fast || problem "golden tests failed"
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
    ' "$log" > "$ACC_OUT_DIR/p3-sh-golden.tsv"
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
            rec=$(awk -F'\t' -v b="$bin" '$1 == b' "$ACC_OUT_DIR/p3-sh-golden.tsv")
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
    done < <(sort "$ACC_OUT_DIR/p3-sh-golden.tsv") >> "$DETAILS"
    NUMBERS="samples compared per area, summed over its comparisons (a fixture compared by several tests counts once per test; per-test counts and lower bounds in the details): $area_text; golden profile $NX_PASSED/$NX_RUN tests passed"
    finish_step
}

step4() {
    local ok=1 texts=""
    acc_run p3-sh-step4-parity.log cargo nextest run -p ro-game --test parity --no-fail-fast || ok=0
    acc_nextest_summary "$ACC_OUT_DIR/p3-sh-step4-parity.log"
    { echo 'Parity results: `docs/phase-3/parity.md`; pre-registration: `docs/phase-3/observation-protocol.md` section 8.'; echo; echo '### ro-game::parity'; echo; echo '```text'; } > "$DETAILS"
    grep -a -E '^[[:space:]]*(PASS|FAIL|SIGSEGV|SIGABRT|TIMEOUT|LEAK)[[:space:]]+\[|^[[:space:]]*Summary \[' "$ACC_OUT_DIR/p3-sh-step4-parity.log" | head -n 80 >> "$DETAILS"
    echo '```' >> "$DETAILS"
    [ "$ok" = 1 ] && [ "$NX_RUN" -gt 0 ] && [ "$NX_FAILED" = 0 ] && [ "$NX_PASSED" = "$NX_RUN" ] || problem "ro-game::parity: $NX_FAILED of $NX_RUN failed"
    texts="ro-game::parity $NX_PASSED/$NX_RUN passed, $NX_FAILED failed"
    if [ -f crates/ro-game/tests/parity_acceptance.rs ]; then
        acc_run p3-sh-step4-parity-acceptance.log cargo nextest run --profile parity -p ro-game --test parity_acceptance --no-fail-fast || ok=0
        acc_nextest_summary "$ACC_OUT_DIR/p3-sh-step4-parity-acceptance.log"
        { echo; echo '### ro-game::parity_acceptance'; echo; echo '```text'; } >> "$DETAILS"
        grep -a -E '^[[:space:]]*(PASS|FAIL|SIGSEGV|SIGABRT|TIMEOUT|LEAK)[[:space:]]+\[|^[[:space:]]*Summary \[' "$ACC_OUT_DIR/p3-sh-step4-parity-acceptance.log" | head -n 80 >> "$DETAILS"
        echo '```' >> "$DETAILS"
        [ "$ok" = 1 ] && [ "$NX_RUN" -gt 0 ] && [ "$NX_FAILED" = 0 ] && [ "$NX_PASSED" = "$NX_RUN" ] || problem "ro-game::parity_acceptance: $NX_FAILED of $NX_RUN failed"
        texts="$texts; ro-game::parity_acceptance $NX_PASSED/$NX_RUN passed, $NX_FAILED failed"
    else
        problem "crates/ro-game/tests/parity_acceptance.rs is missing"
    fi
    if [ -f docs/phase-3/parity.md ]; then
        { echo; echo 'Parity results document (`docs/phase-3/parity.md`) rows:'; echo; grep -E '^\| P-' docs/phase-3/parity.md | head -n 20; } >> "$DETAILS"
    else problem 'docs/phase-3/parity.md is missing'; fi
    NUMBERS="parity (pre-registered tests; results \`docs/phase-3/parity.md\`): $texts"
    finish_step
}

step5() {
    acc_run p3-sh-step5-anti-dupe.log cargo nextest run -p ro-game --test anti_dupe --no-fail-fast || problem "anti-dupe suite failed"
    acc_nextest_summary "$ACC_OUT_DIR/p3-sh-step5-anti-dupe.log"
    [ "$NX_RUN" -gt 0 ] && [ "$NX_FAILED" = 0 ] && [ "$NX_PASSED" = "$NX_RUN" ] || problem "anti_dupe: $NX_FAILED of $NX_RUN failed (vacuum guard)"
    { echo 'Anti-dupe suite (`crates/ro-game/tests/anti_dupe.rs`, Task 33):'; echo; echo '```text'; grep -a -E '^[[:space:]]*(PASS|FAIL)[[:space:]]+\[|^[[:space:]]*Summary \[' "$ACC_OUT_DIR/p3-sh-step5-anti-dupe.log" >> "$DETAILS"; echo '```'; } >> "$DETAILS"
    NUMBERS="anti-dupe suite $NX_PASSED/$NX_RUN tests passed, $NX_FAILED failed (Task 33; \`ro-game::anti_dupe\`)"
    finish_step
}
step6() {
    acc_run p3-sh-step6-replay-guard.log cargo nextest run -p ro-server --test replay_guard --no-fail-fast || problem "replay guard failed"
    acc_nextest_summary "$ACC_OUT_DIR/p3-sh-step6-replay-guard.log"
    acc_passed_tests "$ACC_OUT_DIR/p3-sh-step6-replay-guard.log" | grep -F -x -q "ro-server::replay_guard production_code_holds_no_capture_copy" ||
        problem "production_code_holds_no_capture_copy did not pass"
    # The guard walks every crates/*/src; the Phase 3 crate ro-social must be one of them.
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
    done > "$ACC_OUT_DIR/p3-sh-constants.tsv"
    local total in_constants no_source per_file
    total=$(wc -l < "$ACC_OUT_DIR/p3-sh-constants.tsv")
    in_constants=$(awk -F'\t' '$1 == "catalog/udp/constants.toml"' "$ACC_OUT_DIR/p3-sh-constants.tsv" | wc -l)
    no_source=$(awk -F'\t' '$3 ~ /^[[:space:]]*$/' "$ACC_OUT_DIR/p3-sh-constants.tsv" | wc -l)
    per_file=$(cut -f1 "$ACC_OUT_DIR/p3-sh-constants.tsv" | sort | uniq -c | awk '{printf "%s%s %s", (NR > 1 ? ", " : ""), $2, $1}')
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

step7() {
    acc_init_scratch_db || { problem "$ACC_DB_PROBLEM"; NUMBERS="scratch database not created"; finish_step; return; }
    acc_build_exes || { problem "build failed"; NUMBERS="not booted"; finish_step; return; }
    local start import_seconds imported logdir="$ACC_OUT_DIR/p3-sh-server-logs" config="$ACC_OUT_DIR/development.phase3-acceptance.sh.toml"
    start=$(date +%s)
    acc_run p3-sh-step7-import.log "$ACC_IMPORT_EXE" import --build "$BUILD" || { problem "ro-import import failed"; NUMBERS="content not imported"; finish_step; return; }
    import_seconds=$(($(date +%s) - start))
    imported=$(grep -a -E '^[0-9]+ tables imported$' "$ACC_OUT_DIR/p3-sh-step7-import.log" | tail -n 1)
    # The spawn points of the levels come from the seed command, as on the dev DB (K78).
    acc_run p3-sh-step7-level-spawner.log "$ACC_IMPORT_EXE" level-spawner --build "$BUILD" || problem "ro-import level-spawner failed"
    rm -rf "$logdir"
    acc_boot_config "$config" "$logdir" "$BUILD" || { problem "boot configuration failed"; NUMBERS="not booted"; finish_step; return; }
    CHECK_TEXT="not sent"; ZONES_LISTENING=0
    acc_boot_and_stop "$config" "$BOOT_TIMEOUT" endpoints_hook "$STOP_TIMEOUT"
    local p channels
    for p in "${BOOT_PROBLEMS[@]}"; do problem "$p"; done
    acc_collect_server_log "$logdir" "$ACC_OUT_DIR/p3-sh-step7-server.log"
    local log="$ACC_OUT_DIR/p3-sh-step7-server.log" drained=False stopped=False
    channels=$(wc -w <<<"$ACC_ZONE_CHANNELS")
    INSTANCES_RUNNING=$(grep -c -E '"msg"[[:space:]]*:[[:space:]]*"instance .+ running"' "$log" || true)
    # Phase 3: spawn tables loaded. The admin /cmd/spawn command needs an online character; with no
    # client online this run checks the boot log line "npc spawns scheduled" with points > 0 instead.
    local spawn_points
    spawn_points=$(grep -a '"npc spawns scheduled"' "$log" | grep -o -E '"points"[[:space:]]*:[[:space:]]*[0-9]+' | grep -o -E '[0-9]+$' | awk '{s+=$1} END {print s+0}')
    [ "$spawn_points" -gt 0 ] || problem 'no "npc spawns scheduled" log line with points > 0 (spawn tables not loaded, or no spawn points)'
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
    NUMBERS="import $import_seconds s ($imported); development boot to /health $BOOT_SECONDS s; Phase 3 endpoints from the game-server rows (K116): $channels channels, $INSTANCES_RUNNING instances running, $ZONES_LISTENING/$channels zone TCP ports accepting; GET /check over TLS: $CHECK_TEXT; admin GET /health: $health_text; admin \`shutdown\`: $BOOT_STOP_STATUS, exit code $BOOT_EXIT, \"persistence drained\": $drained, \"shutdown complete\": $stopped, spawn points scheduled: $spawn_points"
    {
        echo "Ports of this run (loopback, chosen free at run time; the default ports of a running server are never used): $(ACC_PORT_TEXT)."
        echo; echo 'Server log of the run: `tmp/acceptance/p3-sh-step7-server.log` (git-ignored). Instance and shutdown lines:'; echo; echo '```text'
        grep -E '"(boot complete|stop requested|instances stopped|persistence drained|world stopped|shutdown complete)"|"instance .+ running"|"npc spawns scheduled"' "$log" |
            sed -n -E 's/.*"msg"[[:space:]]*:[[:space:]]*"([^"]+)".*/\1/p'
        echo '```'
        echo 'Admin `/cmd/spawn` was not called: it needs an online character and no client is online in this run; the spawn tables are verified from the boot log (`npc spawns scheduled` with `points > 0`), and `/health` answers.'
    } > "$DETAILS"
    finish_step
}

step8() {
    local rows resolved approval_line="" approval_text catalog_records=0 catalog_guessed=0 mech_rows=0 mech_guessed=0 k161 k172
    grep -E '^\|' "$REGISTER" | tail -n +3 > "$ACC_OUT_DIR/p3-sh-register-rows.txt"
    rows=$(wc -l < "$ACC_OUT_DIR/p3-sh-register-rows.txt")
    resolved=$(grep -c -E '^\|[[:space:]]*~~' "$ACC_OUT_DIR/p3-sh-register-rows.txt" || true)
    [ "$rows" -gt 0 ] || problem "the register has no row (vacuum guard)"
    # The Phase 3 register is presented for approval at this step (Task 42): no approval line required
    # yet; one present is reported.
    if grep -q -E '^> \*\*Approved by the user on [0-9]{4}-[0-9]{2}-[0-9]{2}' "$REGISTER"; then approval_text="approval line present"; else approval_text="not yet approved (presented for approval)"; fi
    # Counts computable from the repository (no database): Phase 3 catalog records with status guessed
    # (catalog/*.toml records with "phase = 3" and "status = \"guessed\"").
    while IFS= read -r f; do
        awk '
            /^[[:space:]]*\[\[/ { if (phase == 3) { rec++; if (st == "guessed") g++ } phase = ""; st = ""; next }
            /^phase[[:space:]]*=/ { v = $0; sub(/^phase[[:space:]]*=[[:space:]]*/, "", v); phase = v + 0 }
            /^status[[:space:]]*=/ { v = $0; sub(/^status[[:space:]]*=[[:space:]]*"/, "", v); sub(/".*/, "", v); st = v }
            END { if (phase == 3) { rec++; if (st == "guessed") g++ }; printf "%d %d\n", rec, g }
        ' "$f"
    done < <(find catalog -name '*.toml' -type f) | awk '{r+=$1; g+=$2} END {printf "%d %d\n", r, g}' > "$ACC_OUT_DIR/p3-sh-catalog-counts.txt"
    read -r catalog_records catalog_guessed < "$ACC_OUT_DIR/p3-sh-catalog-counts.txt"
    [ "$catalog_records" -gt 0 ] || problem "no Phase 3 catalog record found (vacuum guard)"
    if [ -f docs/data/tables/mechanic_setting.md ]; then
        mech_rows=$(grep -c -E '^\| `[^`]+` \|' docs/data/tables/mechanic_setting.md || true)
        mech_guessed=$(grep -E '^\| `[^`]+` \|' docs/data/tables/mechanic_setting.md | grep -c -E '\|[[:space:]]*guessed[[:space:]]*\|' || true)
    else problem "docs/data/tables/mechanic_setting.md is missing"; fi
    k161=$(grep -E '^\|[[:space:]]*K161[[:space:]]*\|' docs/brainstorm/2026-12-06-decision-log.md | head -n 1)
    if [ -n "$k161" ] && grep -q -E '[0-9]+ monster types, [0-9]+ values: [0-9]+ observed' <<<"$k161"; then
        npc_text=$(grep -o -E '[0-9]+ monster types, [0-9]+ values: [0-9]+ observed' <<<"$k161" | head -n 1)
    else problem "decision K161 is not in the decision log or names no count"; npc_text="K161 count not parsed"; fi
    k172=$(grep -E '^\|[[:space:]]*K172[[:space:]]*\|' docs/brainstorm/2026-12-06-decision-log.md | head -n 1)
    if [ -n "$k172" ]; then drop_text="placeholder 50 % per K172 (monster_drop_slot.drop_rate 5000/10000, chest chance 5000 bp); the stored count of drop chance rows needs the DB query"; else problem "decision K172 is not in the decision log"; drop_text="K172 missing"; fi
    {
        echo 'Counts computable from the repository and the approvals (no database):'; echo
        echo "- Phase 3 catalog records: $catalog_records; status \`guessed\`: $catalog_guessed (catalog/*.toml records with \`phase = 3\`)"
        echo "- \`content.mechanic_setting\` rows documented for Phase 3: $mech_rows; guessed: $mech_guessed (\`docs/data/tables/mechanic_setting.md\` table rows)"
        echo "- \`content.npc_stat\` values: $npc_text"
        echo "- Drop chances: $drop_text"
        echo; echo 'Counts that need the database (the scratch DB of step 7, when run):'
        echo "- \`SELECT count(*) FROM content.npc_stat_value_status WHERE value_status = 'guessed'\`"
        echo '- `SELECT count(*) FROM content.monster_drop_slot WHERE drop_rate <> 10000` and the group/chest tables; the placeholder chances are approved in K172'
        echo "- \`SELECT count(*) FROM content.mechanic_setting WHERE status = 'guessed'\`"
        echo; echo "The register \`$REGISTER\`, every row, for the user's approval (R-PROTO-10):"; echo; grep -E '^\|' "$REGISTER"
    } > "$DETAILS"
    NUMBERS="register: $rows rows ($((rows - resolved)) open guesses, $resolved resolved and kept struck through; $approval_text); Phase 3 catalog records: $catalog_records, of them status \`guessed\`: $catalog_guessed; \`mechanic_setting\` rows documented for Phase 3: $mech_rows, guessed: $mech_guessed; \`npc_stat\` values: $npc_text; drop chances: $drop_text (register rows that name no catalog record, server-design and configuration guesses, are not cross-checked)"
    finish_step
}
step9() {
    { echo '| Record | File | Decisions | Approval line |'; echo '|---|---|---|---|'; } > "$DETAILS"
    local entry what file decisions short approval id title ds link present=0 rel cell approvals="" recorded=0 count=0
    for entry in "${LINKS[@]}"; do
        IFS='|' read -r what file decisions short approval <<<"$entry"
        ds=""
        for id in $decisions; do
            title=$(acc_decision_title "$id")
            if [ -n "$title" ]; then ds="$ds${ds:+; }$id ($title)"; else ds="$ds${ds:+; }$id **MISSING**"; problem "decision $id not in the decision log"; fi
        done
        if [[ $file == docs/phase-3/* ]]; then rel="${file#docs/phase-3/}"; link="[$rel]($rel)"; else link="[$file](../${file#docs/})"; fi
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
        'Closed phases: 1 to 3.' \
        '| 1 (closed) | 62 | 0 | 0 | 62 | 62 | 62 |' \
        '| 2 (closed) | 36 | 1 | 0 | 35 | 35 | 35 |' \
        '| 3 (closed) | 111 | 0 | 0 | 111 | 111 | 111 |' \
        '| 4 | 2 | 0 | 0 | 0 | 0 | 0 |' \
        '| `tcp:0x38:town_teleport_reject` | s2c | 2 | implemented | guessed | ro-game::town_return |' \
        '| `tcp:0x27:chat_gm_message_28` | s2c | 2 | none | guessed | no |' \
        '| `rpc:ModularPlayerCharacter_C.Client_TeleportBlockStatusRep` | s2c | 3 | none | guessed | no |' \
        '| `tcp:0x05:town_return_request` | c2s | 2 | implemented | verified | ro-game::town_return |' > "$dir/matrix.md"
    [ "$(phase_row "$dir/matrix.md" 3)" = "1 111 0 0 111 111 111" ] || fails+=("phase_row (closed phase 3)")
    [ "$(phase_row "$dir/matrix.md" 4)" = "0 2 0 0 0 0 0" ] || fails+=("phase_row (open phase 4)")
    [ -z "$(phase_row "$dir/matrix.md" 9)" ] || fails+=("phase_row (no row)")
    [ "$(closed_phase 'Closed phases: 1 to 3.') $(closed_phase 'Closed phases: 1.') $(closed_phase 'Closed phases: none.') $(closed_phase 'Closed phases: 1, 2.')" = "3 1 0 -1" ] || fails+=("closed_phase")
    [ "$(open_rows "$dir/matrix.md" 3)" = "rpc:ModularPlayerCharacter_C.Client_TeleportBlockStatusRep (impl none, tested no)" ] || fails+=("open_rows")
    [ "$(guessed_records "$dir/matrix.md" 3)" = "rpc:ModularPlayerCharacter_C.Client_TeleportBlockStatusRep	Client_TeleportBlockStatusRep	none" ] || fails+=("guessed_records")
    printf '%s\n' '| Frame kind of s2c 0x38 `town_teleport_reject`: cipher |' '| town_teleport_reject_x |' '| ~~town_teleport_reject~~ |' > "$dir/rows.txt"
    [ "$(register_rows_naming "$dir/rows.txt" town_teleport_reject)" = "1" ] || fails+=("register_rows_naming")
    [ "$(approved_row_count <<<'| K135 | t | (Task 33: 10 closed, 7 carried, 30 new, 102 guessed rows). |')" = 102 ] &&
        [ -z "$(approved_row_count <<<'| K1 | t | no count |')" ] || fails+=("approved_row_count")
    local entry gap_approval=""
    for entry in "${LINKS[@]}"; do [[ $entry == *"|$GAP_LIST|"* ]] && gap_approval="${entry##*|}"; done
    grep -E -q -- "$gap_approval" <<<'Approved by the user on 2026-12-16 (decision K180): the Phase 3 gap list' &&
        ! grep -E -q -- "$gap_approval" <<<'Status: approved by the user 2026-12-09, K114' || fails+=("link approval pattern")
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
DIRTY=$(git status --porcelain -- . ':(exclude)docs/phase-3/acceptance-report.md' ':(exclude)graphify-out/cache' | wc -l)
STARTED=$(date '+%Y-%m-%d %H:%M')
T0=$(date +%s)
RESULT_LINES=()
FAILED=0
for n in $SELECTED; do
    echo
    echo "==> acceptance step $n: ${STEP_NAMES[$n]}"
    PROBLEMS=(); STATUS=fail; NUMBERS=""
    DETAILS="$ACC_OUT_DIR/p3-sh-step$n.details.md"; : > "$DETAILS"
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
    echo '<!-- Generated by scripts/phase3-acceptance.ps1 (or .sh); do not edit by hand except the "User acceptance" section. -->'
    echo
    echo '# Phase 3 acceptance report'
    echo
    echo "Generated $STARTED by \`scripts/phase3-acceptance.sh\` on commit \`$COMMIT\` (branch \`$BRANCH\`, $TREE), client build \`$BUILD\`, total $TOTAL s. Steps run: $(tr ' ' ',' <<<"${SELECTED% }" | sed 's/,/, /g')$PARTIAL."
    echo
    echo "**Result: $OUTCOME.** Criteria: spec section 17 Phase 3 ([spec](../superpowers/specs/2026-12-06-rust-server-design.md)), plan Phase 3 Task 42; the decisions in [the decision log](../brainstorm/2026-12-06-decision-log.md). The real-client criteria (two players in the world, channels, zone change, chat, teleports) are the end-to-end records of step 9. Logs of the run: \`tmp/acceptance/\` (git-ignored)."
    echo
    echo '| # | Step | Result | Time | Key numbers |'
    echo '|---|---|---|---:|---|'
    printf '%s\n' "${RESULT_LINES[@]}"
    echo
    echo '## Step details'
    for n in $SELECTED; do
        d="$ACC_OUT_DIR/p3-sh-step$n.details.md"
        [ -s "$d" ] || continue
        echo; echo "### Step $n"; echo; cat "$d"
    done
    echo
    echo '## User acceptance'
    echo
    echo 'Status: **pending user acceptance** (plan Phase 3 Task 42 Step 4).'
    echo
    echo '- Date: _(placeholder, filled at the acceptance)_'
    echo '- Approval note and decision: _(placeholder: the K-decision that records the acceptance)_'
    echo '- Presented for approval: this report, the guessed-value register (step 8, R-PROTO-10), the end-to-end records (step 9) and the gap list additions made at the acceptance.'
} | acc_mask > "$REPORT"

acc_check_leaks "$REPORT"
echo
echo "==> Phase 3 acceptance summary"
printf '%s\n' "${RESULT_LINES[@]}" | acc_mask
[ -z "$ACC_LEAKS" ] || echo "    SECRET LEAK in:$ACC_LEAKS (these files were redacted in place; the run fails)"
echo "report: ${REPORT#"$ACC_ROOT"/}"
if [ "$FAILED" = 0 ] && [ -z "$ACC_LEAKS" ] && [ "$DROPPED" = 1 ]; then
    echo "PHASE 3 ACCEPTANCE OK: $OUTCOME"; exit 0
fi
echo "PHASE 3 ACCEPTANCE FAILED: $OUTCOME"
exit 1
