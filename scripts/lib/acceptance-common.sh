# shellcheck shell=bash
# Helpers shared by scripts/phase0-acceptance.sh and scripts/phase1-acceptance.sh (Linux, and Git Bash on
# Windows). Sourced, never run. The PowerShell scripts implement the same steps on their own.
#
# Secrets (R-SEC-1): RO_TEST_DB_URL is read from the environment, this checkout's .env or the main
# checkout's .env; only its database name is replaced by the scratch database of the run. The URLs and
# the password (as `:<password>@`) are masked in every captured line (`acc_mask`); they reach the tools
# only as RO_DB_URL / DATABASE_URL of this shell and are never printed. `acc_check_leaks` checks every
# stored file at the end.
#
# Callers set before sourcing: ACC_ROOT (the checkout), ACC_OUT_DIR (logs), ACC_SCRATCH_PREFIX.

ACC_MASK_ENV=("ACC_SECRET_COUNT=0")
ACC_SECRET_COUNT=0
ACC_DB_URL=""
ACC_DB_NAME=""
ACC_DB_CREATED=0
ACC_DB_PROBLEM="RO_TEST_DB_URL is not set (environment, this checkout's .env or the main checkout's .env); the scratch database needs it (R-TEST-2: no skip)"
ACC_EXE_SUFFIX=""
ACC_IMPORT_EXE=""
ACC_SERVER_EXE=""

acc_add_secret() {
    [ -n "$1" ] || return 0
    ACC_SECRET_COUNT=$((ACC_SECRET_COUNT + 1))
    ACC_MASK_ENV[0]="ACC_SECRET_COUNT=$ACC_SECRET_COUNT"
    ACC_MASK_ENV+=("ACC_SECRET_$ACC_SECRET_COUNT=$1")
}

# Replaces every secret with *** (literal match; the secrets reach awk only through its environment).
acc_mask() {
    env "${ACC_MASK_ENV[@]}" awk '
        BEGIN { n = ENVIRON["ACC_SECRET_COUNT"] + 0 }
        {
            line = $0
            for (i = 1; i <= n; i++) {
                s = ENVIRON["ACC_SECRET_" i]
                if (s == "") continue
                out = ""
                while ((p = index(line, s)) > 0) { out = out substr(line, 1, p - 1) "***"; line = substr(line, p + length(s)) }
                line = out line
            }
            print line
        }'
}

# Runs a command, shows and keeps its output (stdout and stderr, masked) in $ACC_OUT_DIR/<log>.
# Returns the command's exit code.
acc_run() {
    local log="$ACC_OUT_DIR/$1"
    shift
    printf '==> %s\n' "$*" | acc_mask
    "$@" 2>&1 | acc_mask | tee "$log"
    return "${PIPESTATUS[0]}"
}

# The main checkout (worktrees share its git directory): .env and certs/ live there.
acc_main_checkout() {
    local common
    if common=$(git -C "$ACC_ROOT" rev-parse --path-format=absolute --git-common-dir 2>/dev/null) && [ -n "$common" ]; then
        dirname "$common"
    else
        printf '%s\n' "$ACC_ROOT"
    fi
}

# A path as the native tools of this machine read it inside a file (C:/... on Windows).
acc_native_path() {
    if command -v cygpath >/dev/null 2>&1; then cygpath -m "$1"; else printf '%s\n' "$1"; fi
}

acc_test_db_url() {
    if [ -n "${RO_TEST_DB_URL:-}" ]; then printf '%s\n' "$RO_TEST_DB_URL"; return; fi
    local file="$ACC_ROOT/.env"
    [ -f "$file" ] || file="$(acc_main_checkout)/.env"
    [ -f "$file" ] || return 0
    sed -n 's/^[[:space:]]*RO_TEST_DB_URL[[:space:]]*=[[:space:]]*//p' "$file" | tail -n 1 | sed "s/[[:space:]]*\$//; s/^[\"']//; s/[\"']\$//"
}

# Percent-decoding of a URL part.
acc_urldecode() { printf '%b' "${1//%/\\x}"; }

# Parses RO_TEST_DB_URL once, before any step runs, so every output is masked.
ACC_URL_SCHEME=""; ACC_URL_USER=""; ACC_URL_PASSWORD=""; ACC_URL_HOST=""; ACC_URL_PORT=""; ACC_URL_QUERY=""; ACC_URL_AUTHORITY=""
acc_init_secrets() {
    local base
    base=$(acc_test_db_url)
    [ -n "$base" ] || return 0
    acc_add_secret "$base"
    local re='^([A-Za-z][A-Za-z0-9+.-]*://)(([^:@/]*)(:([^@/]*))?@)?([^:/?#]+)(:([0-9]+))?(/[^?#]*)?(\?[^#]*)?$'
    if [[ ! $base =~ $re ]]; then
        ACC_DB_PROBLEM="RO_TEST_DB_URL is not a postgres URL of the form scheme://user@host/database"
        return 0
    fi
    ACC_URL_SCHEME="${BASH_REMATCH[1]}"; ACC_URL_USER="${BASH_REMATCH[3]}"; ACC_URL_PASSWORD="${BASH_REMATCH[5]}"
    ACC_URL_HOST="${BASH_REMATCH[6]}"; ACC_URL_PORT="${BASH_REMATCH[8]}"; ACC_URL_QUERY="${BASH_REMATCH[10]}"
    local rest="${base#"$ACC_URL_SCHEME"}"
    ACC_URL_AUTHORITY="${rest%%[/?#]*}"
    ACC_DB_NAME="${ACC_SCRATCH_PREFIX}$$"
    ACC_DB_URL="${ACC_URL_SCHEME}${ACC_URL_AUTHORITY}/${ACC_DB_NAME}${ACC_URL_QUERY}"
    acc_add_secret "$ACC_DB_URL"
    [ -z "$ACC_URL_PASSWORD" ] || acc_add_secret ":${ACC_URL_PASSWORD}@"
}

acc_db_url_of() { printf '%s\n' "${ACC_URL_SCHEME}${ACC_URL_AUTHORITY}/$1${ACC_URL_QUERY}"; }

# Scratch databases of runs of this script whose process is gone (psql through PG* variables only).
acc_sweep_stale() {
    command -v psql >/dev/null 2>&1 || { echo "WARNING: psql not found, stale scratch databases are not swept"; return 0; }
    local names n pid like
    like="${ACC_SCRATCH_PREFIX//_/\\_}%"
    names=$(PGHOST="$ACC_URL_HOST" PGPORT="${ACC_URL_PORT:-5432}" PGUSER="$(acc_urldecode "$ACC_URL_USER")" \
        PGPASSWORD="$(acc_urldecode "$ACC_URL_PASSWORD")" PGDATABASE=postgres \
        psql -X -A -t -c "SELECT datname FROM pg_database WHERE datname LIKE '$like'" 2>/dev/null) ||
        { echo "WARNING: listing scratch databases failed, not swept"; return 0; }
    for n in $names; do
        [[ $n =~ ^${ACC_SCRATCH_PREFIX}([0-9]+)$ ]] || continue
        pid="${BASH_REMATCH[1]}"
        kill -0 "$pid" 2>/dev/null && continue
        DATABASE_URL="$(acc_db_url_of "$n")" acc_run scratch-db-drop-stale.log cargo sqlx database drop -y --force --no-dotenv ||
            echo "WARNING: could not drop the stale scratch database $n"
    done
}

acc_init_scratch_db() {
    [ "$ACC_DB_CREATED" = 1 ] && return 0
    [ -n "$ACC_DB_URL" ] || { echo "$ACC_DB_PROBLEM" >&2; return 1; }
    acc_sweep_stale
    if ! DATABASE_URL="$ACC_DB_URL" acc_run scratch-db-create.log cargo sqlx database create --no-dotenv; then
        echo "creating the scratch database $ACC_DB_NAME failed; needs sqlx-cli 0.9.1" >&2
        return 1
    fi
    ACC_DB_CREATED=1
    export RO_DB_URL="$ACC_DB_URL"
}

acc_drop_scratch_db() {
    [ "$ACC_DB_CREATED" = 1 ] || return 0
    if DATABASE_URL="$ACC_DB_URL" acc_run scratch-db-drop.log cargo sqlx database drop -y --force --no-dotenv; then
        ACC_DB_CREATED=0
        return 0
    fi
    return 1
}

# The target directory cargo builds into.
acc_target_dir() {
    if [ -n "${CARGO_TARGET_DIR:-}" ]; then printf '%s\n' "$CARGO_TARGET_DIR"; return; fi
    cargo metadata --no-deps --format-version 1 | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p' | sed 's/\\\\/\//g'
}

# Builds ro-import and ro-server (debug) once; sets ACC_IMPORT_EXE / ACC_SERVER_EXE.
acc_build_exes() {
    [ -n "$ACC_SERVER_EXE" ] && return 0
    acc_run build-tools.log cargo build -p ro-import -p ro-server || { echo "cargo build -p ro-import -p ro-server failed" >&2; return 1; }
    local target
    target=$(acc_target_dir)
    [ -f "$target/debug/ro-server.exe" ] && ACC_EXE_SUFFIX=".exe"
    ACC_IMPORT_EXE="$target/debug/ro-import$ACC_EXE_SUFFIX"
    ACC_SERVER_EXE="$target/debug/ro-server$ACC_EXE_SUFFIX"
    [ -f "$ACC_IMPORT_EXE" ] && [ -f "$ACC_SERVER_EXE" ] || { echo "missing $ACC_SERVER_EXE or $ACC_IMPORT_EXE after the build" >&2; return 1; }
}

# nextest's summary of a log: sets NX_RUN NX_PASSED NX_FAILED NX_SKIPPED NX_LINE.
acc_nextest_summary() {
    NX_LINE=$(grep -a -E '^[[:space:]]*Summary \[' "$1" | tail -n 1 | sed 's/^[[:space:]]*//')
    NX_RUN=$(sed -n 's/.* \([0-9][0-9]*\) tests\{0,1\} run: .*/\1/p' <<<"$NX_LINE"); NX_RUN=${NX_RUN:-0}
    NX_PASSED=$(sed -n 's/.* run: \([0-9][0-9]*\) passed.*/\1/p' <<<"$NX_LINE"); NX_PASSED=${NX_PASSED:-0}
    NX_FAILED=$(sed -n 's/.* \([0-9][0-9]*\) failed.*/\1/p' <<<"$NX_LINE"); NX_FAILED=${NX_FAILED:-0}
    NX_SKIPPED=$(sed -n 's/.* \([0-9][0-9]*\) skipped.*/\1/p' <<<"$NX_LINE"); NX_SKIPPED=${NX_SKIPPED:-0}
}

# `<binary-id> <test name>` of every PASS line of a nextest log, one per line.
acc_passed_tests() {
    sed -n -E 's/^[[:space:]]*PASS \[[^]]*\][[:space:]]+(\([[:space:]]*[0-9]+\/[0-9]+\)[[:space:]]+)?([^[:space:]]+)[[:space:]]+(.*[^[:space:]])[[:space:]]*$/\2 \3/p' "$1"
}

# The title of a decision of the decision log, empty if it is missing.
acc_decision_title() {
    sed -n -E "s/^\|[[:space:]]*$1[[:space:]]*\|[[:space:]]*([^|]*[^|[:space:]])[[:space:]]*\|.*/\1/p" "$ACC_ROOT/docs/brainstorm/2026-12-06-decision-log.md" | head -n 1
}

# Loopback HTTP without proxy: prints the status code (000 when nothing answers); the body goes to $3.
acc_http() {
    local method="$1" url="$2" body_file="$3" data="${4:-}"
    if [ -n "$data" ]; then
        curl -s --noproxy '*' -m 5 -X "$method" -H 'Content-Type: application/json' -d "$data" -o "$body_file" -w '%{http_code}' "$url" || true
    else
        curl -s --noproxy '*' -m 5 -X "$method" -o "$body_file" -w '%{http_code}' "$url" || true
    fi
}

# True when something on this machine uses the port (TCP or UDP).
acc_port_in_use() {
    local p="$1"
    if command -v ss >/dev/null 2>&1; then
        ss -H -ltun 2>/dev/null | awk '{print $5}' | grep -E "[:.]$p\$" -q
    elif command -v netstat >/dev/null 2>&1; then
        netstat -an 2>/dev/null | grep -E "[:.]$p[[:space:]]" -q
    else
        (exec 3<>"/dev/tcp/127.0.0.1/$p") 2>/dev/null
    fi
}

# The value of a `[[fact]]` of a catalog file (integer facts).
acc_fact_value() {
    awk -v key="$2" '
        /^\[\[/ { infact = 0 }
        $0 ~ "^key[[:space:]]*=[[:space:]]*\"" key "\"" { infact = 1; next }
        infact && /^value[[:space:]]*=/ { sub(/^value[[:space:]]*=[[:space:]]*/, ""); print; exit }' "$1"
}

# The channels a boot serves, one zone endpoint each, as `zone:channel` words (a phase script sets
# it before acc_boot_config; Phase 1 serves Dorion channel 1 only).
ACC_ZONE_CHANNELS="${ACC_ZONE_CHANNELS:-7000:1}"
# 1 keeps the configuration's [[channel_capacity]] tables (they must name served channels only).
ACC_KEEP_CHANNEL_CAPACITY="${ACC_KEEP_CHANNEL_CAPACITY:-0}"

# Free loopback ports for the admin API and the game-server rows of a boot: sets ACC_PORTS (10 TCP
# ports: admin, login TLS, login plain, chat/auction x2, clan x2 and clan HTTP, subevent, game events) and one zone pair
# per channel of ACC_ZONE_CHANNELS in ACC_ZONE_UDPS / ACC_ZONE_TCPS (TCP = UDP + the catalog fact
# tcp.port_offset), the first also as ACC_ZONE_UDP / ACC_ZONE_TCP. Registered-port range below the
# ephemeral range, never the defaults of a running server (they are in use).
acc_pick_ports() {
    local offset upper p t taken=" " tries zc
    offset=$(acc_fact_value "$ACC_ROOT/catalog/tcp/facts.toml" tcp.port_offset)
    [ -n "$offset" ] || { echo "no tcp.port_offset fact" >&2; return 1; }
    upper=$((65535 - offset)); [ "$upper" -gt 49151 ] && upper=49151
    ACC_ZONE_UDPS=(); ACC_ZONE_TCPS=()
    for zc in $ACC_ZONE_CHANNELS; do
        p=""
        for ((tries = 0; tries < 400; tries++)); do
            p=$((20000 + (RANDOM * 32768 + RANDOM) % (upper - 20000)))
            t=$((p + offset))
            [[ $taken == *" $p "* || $taken == *" $t "* ]] && { p=""; continue; }
            acc_port_in_use "$p" || acc_port_in_use "$t" || break
            p=""
        done
        [ -n "$p" ] || { echo "no free zone port pair for $zc" >&2; return 1; }
        ACC_ZONE_UDPS+=("$p"); ACC_ZONE_TCPS+=("$t"); taken="$taken$p $t "
    done
    ACC_ZONE_UDP=${ACC_ZONE_UDPS[0]}; ACC_ZONE_TCP=${ACC_ZONE_TCPS[0]}
    ACC_PORTS=()
    for ((tries = 0; tries < 4000 && ${#ACC_PORTS[@]} < 10; tries++)); do
        p=$((20000 + (RANDOM * 32768 + RANDOM) % (49151 - 20000)))
        [[ $taken == *" $p "* ]] && continue
        acc_port_in_use "$p" && continue
        ACC_PORTS+=("$p"); taken="$taken$p "
    done
    [ "${#ACC_PORTS[@]}" -eq 10 ] || { echo "not enough free ports" >&2; return 1; }
}

# Replaces exactly one line matching the extended regex $2 in file $1 by $3 (fails otherwise).
acc_set_line() {
    local count
    count=$(grep -c -E "$2" "$1" || true)
    [ "$count" = 1 ] || { echo "config: expected one line matching $2, found $count" >&2; return 1; }
    awk -v re="$2" -v rep="$3" '$0 ~ re { print rep; next } { print }' "$1" > "$1.tmp" && mv "$1.tmp" "$1"
}

# Writes the development configuration of a boot to $1: the admin port (acc_pick_ports), the log
# directory $2, the certificate paths of this checkout or the main checkout; and the game-server rows
# of the boot (K116: free loopback ports for every listener) into the scratch database through
# `ro-import game-server-rows --replace` (needs RO_DB_URL and ACC_IMPORT_EXE). Sets ACC_CERTS.
acc_boot_config() {
    local config="$1" logdir="$2" build="$3" certs
    certs="$ACC_ROOT/certs"
    [ -f "$certs/server-cert.pem" ] || certs="$(acc_main_checkout)/certs"
    for f in server-cert.pem server-key.pem ca-cert.pem; do
        [ -f "$certs/$f" ] || { echo "the development certificates are missing ($certs/$f, K91 item 11)" >&2; return 1; }
    done
    ACC_CERTS="$certs"
    grep -q -E '^mode[[:space:]]*=[[:space:]]*"development"' "$ACC_ROOT/config/development.toml" || { echo 'config/development.toml is not in mode "development"' >&2; return 1; }
    grep -q -E "^client_build[[:space:]]*=[[:space:]]*\"$build\"" "$ACC_ROOT/config/development.toml" || { echo "config/development.toml is not of build $build" >&2; return 1; }
    acc_pick_ports || return 1
    cp "$ACC_ROOT/config/development.toml" "$config"
    acc_set_line "$config" '^bind[[:space:]]*=[[:space:]]*"[^"]*:9130"' "bind = \"127.0.0.1:${ACC_PORTS[0]}\"" &&
    acc_set_line "$config" '^dir[[:space:]]*=' "dir = '$(acc_native_path "$logdir")'" || return 1
    # A boot of Dorion channel 1 only drops the development seats of Dorion's channels
    # ([[channel_capacity]] tables, Task 24): they would name a channel row the boot does not have.
    if [ "$ACC_KEEP_CHANNEL_CAPACITY" != 1 ]; then
        awk '/^\[\[channel_capacity\]\]/ { skip = 1; next } /^\[/ { skip = 0 } !skip' "$config" > "$config.tmp" &&
            mv "$config.tmp" "$config" || return 1
    fi
    # K116: every listener is a game-server row. The scratch database gets the rows of this boot
    # (every listener and the zone endpoint on loopback, free ports; the plain-HTTP listener
    # enabled), replacing what is there (the development seed of `ro-import import`).
    local rows="${config%.toml}.game-server-rows.toml" l
    {
        printf '[server]\nid = 1\nname = "Rizeonline"\nshard_name = "Rizeonline"\n'
        for l in "login_tls ${ACC_PORTS[1]} 0" "login_dev ${ACC_PORTS[2]} 0" \
            "chat_auction ${ACC_PORTS[3]} 0" "chat_auction ${ACC_PORTS[4]} 1" \
            "clan ${ACC_PORTS[5]} 0" "clan ${ACC_PORTS[6]} 1" "clan_http ${ACC_PORTS[7]} 0" \
            "subevent ${ACC_PORTS[8]} 0" "game_events ${ACC_PORTS[9]} 0"; do
            # shellcheck disable=SC2086 # three words: service, port, sort order
            set -- $l
            printf '\n[[listener]]\nservice = "%s"\nlisten_ip = "127.0.0.1"\nport = %s\nsort_order = %s\n' "$1" "$2" "$3"
        done
        local i=0 zc
        for zc in $ACC_ZONE_CHANNELS; do
            printf '\n[[zone_endpoint]]\nendpoint_id = %s\nlisten_ip = "127.0.0.1"\nadvertised_ip = "127.0.0.1"\nudp_port = %s\n' "$((i + 1))" "${ACC_ZONE_UDPS[$i]}"
            printf 'channels = [{ zone_id = %s, channel = %s }]\n' "${zc%%:*}" "${zc#*:}"
            i=$((i + 1))
        done
    } > "$rows"
    acc_run game-server-rows.log "$ACC_IMPORT_EXE" game-server-rows --replace --file "$(acc_native_path "$rows")" || {
        echo "ro-import game-server-rows failed" >&2
        return 1
    }
    local native
    native=$(acc_native_path "$certs")
    sed -i "s#\"certs/#\"$native/#g" "$config"
}

ACC_PORT_TEXT() {
    printf 'admin %s, login TLS %s, login plain %s, chat/auction %s/%s, clan %s/%s/%s, subevent %s, game events %s' \
        "${ACC_PORTS[0]}" "${ACC_PORTS[1]}" "${ACC_PORTS[2]}" "${ACC_PORTS[3]}" "${ACC_PORTS[4]}" "${ACC_PORTS[5]}" "${ACC_PORTS[6]}" \
        "${ACC_PORTS[7]}" "${ACC_PORTS[8]}" "${ACC_PORTS[9]}"
    local i=0 zc
    for zc in $ACC_ZONE_CHANNELS; do
        printf ', zone %s channel %s UDP %s / TCP %s' "${zc%%:*}" "${zc#*:}" "${ACC_ZONE_UDPS[$i]}" "${ACC_ZONE_TCPS[$i]}"
        i=$((i + 1))
    done
}

# Boots the server with $1 (config), waits for /health, optionally runs $3 (a function taking the
# admin port), sends the admin `shutdown` command (K94 P8: the same path as Ctrl+C; Ctrl+C cannot be
# sent portably from Git Bash to a native Windows process) and waits for the exit. Sets BOOT_SECONDS,
# BOOT_HEALTH_STATUS, BOOT_HEALTH_BODY, BOOT_STOP_STATUS, BOOT_EXIT, BOOT_PROBLEMS (array).
acc_boot_and_stop() {
    local config="$1" timeout_boot="$2" hook="${3:-}" timeout_stop="$4" admin="${ACC_PORTS[0]}" pid start now
    BOOT_PROBLEMS=(); BOOT_HEALTH_STATUS="000"; BOOT_HEALTH_BODY=""; BOOT_STOP_STATUS="000"; BOOT_EXIT=""
    "$ACC_SERVER_EXE" --config "$(acc_native_path "$config")" >"$ACC_OUT_DIR/server.stdout.log" 2>"$ACC_OUT_DIR/server.stderr.log" &
    pid=$!
    ACC_SERVER_PID=$pid
    start=$(date +%s)
    while :; do
        if ! kill -0 "$pid" 2>/dev/null; then break; fi
        BOOT_HEALTH_STATUS=$(acc_http GET "http://127.0.0.1:$admin/health" "$ACC_OUT_DIR/health.body")
        [ "$BOOT_HEALTH_STATUS" != "000" ] && break
        now=$(date +%s)
        [ $((now - start)) -ge "$timeout_boot" ] && break
        sleep 0.5
    done
    BOOT_SECONDS=$(($(date +%s) - start))
    BOOT_HEALTH_BODY=$(cat "$ACC_OUT_DIR/health.body" 2>/dev/null || true)
    if ! kill -0 "$pid" 2>/dev/null; then
        wait "$pid"; BOOT_EXIT=$?; ACC_SERVER_PID=""
        BOOT_PROBLEMS+=("the server exited during boot (exit code $BOOT_EXIT)")
        return 0
    fi
    [ "$BOOT_HEALTH_STATUS" != "000" ] || BOOT_PROBLEMS+=("/health did not answer within $timeout_boot s")
    [ -z "$hook" ] || "$hook"
    BOOT_STOP_STATUS=$(acc_http POST "http://127.0.0.1:$admin/cmd/shutdown" "$ACC_OUT_DIR/shutdown.body" '{}')
    [ "$BOOT_STOP_STATUS" = 200 ] || BOOT_PROBLEMS+=("admin shutdown command answered $BOOT_STOP_STATUS")
    start=$(date +%s)
    while kill -0 "$pid" 2>/dev/null; do
        now=$(date +%s)
        if [ $((now - start)) -ge "$timeout_stop" ]; then
            BOOT_PROBLEMS+=("no clean stop within $timeout_stop s after the shutdown command (killed)")
            kill -9 "$pid" 2>/dev/null || true
            break
        fi
        sleep 0.5
    done
    wait "$pid"; BOOT_EXIT=$?; ACC_SERVER_PID=""
    [ "$BOOT_EXIT" = 0 ] || BOOT_PROBLEMS+=("exit code $BOOT_EXIT after the shutdown command")
}

# The server's JSON log lines of a log directory, masked, into $2.
acc_collect_server_log() {
    : > "$2"
    local f
    for f in "$1"/*; do [ -f "$f" ] && acc_mask < "$f" >> "$2"; done
    local s
    for s in server.stdout.log server.stderr.log; do
        [ -f "$ACC_OUT_DIR/$s" ] && { acc_mask < "$ACC_OUT_DIR/$s" > "$ACC_OUT_DIR/$s.masked"; mv "$ACC_OUT_DIR/$s.masked" "$ACC_OUT_DIR/$s"; }
    done
}

# R-SEC-1: masks and lists every stored file that holds a secret. Sets ACC_LEAKS.
acc_check_leaks() {
    ACC_LEAKS=""
    local f i secret hit
    while IFS= read -r -d '' f; do
        hit=0
        for ((i = 1; i < ${#ACC_MASK_ENV[@]}; i++)); do
            secret="${ACC_MASK_ENV[i]#*=}"
            [ -n "$secret" ] && grep -F -q -- "$secret" "$f" && hit=1
        done
        if [ "$hit" = 1 ]; then
            ACC_LEAKS="$ACC_LEAKS ${f#"$ACC_ROOT"/}"
            acc_mask < "$f" > "$f.tmp" && mv "$f.tmp" "$f"
        fi
    done < <(find "$ACC_OUT_DIR" "$@" -type f -print0)
}

# Aborted runs (review M-4): stops a server this script booted and drops the scratch database. The
# scripts call it from `trap ... EXIT` (also after INT/TERM, which exit through it).
ACC_SERVER_PID=""
acc_cleanup() {
    if [ -n "$ACC_SERVER_PID" ] && kill -0 "$ACC_SERVER_PID" 2>/dev/null; then
        echo "cleanup: stopping the server this run booted (pid $ACC_SERVER_PID)"
        kill "$ACC_SERVER_PID" 2>/dev/null || true
        sleep 2
        kill -9 "$ACC_SERVER_PID" 2>/dev/null || true
    fi
    ACC_SERVER_PID=""
    acc_drop_scratch_db || echo "WARNING: the scratch database $ACC_DB_NAME could not be dropped"
}
