#!/usr/bin/env bash
# Puts a new release on the server machine without losing what players did (docs/tools/deployment.md).
#
#   deploy.sh run <release id> [--dry-run] [--yes] [--now] [--expected-change <name>]
#   deploy.sh back      goes back after a deployment that was cut off (power, a lost machine)
#   deploy.sh status    what runs, whether a deployment is unfinished, what is left over from old ones
#
#   --dry-run  makes every check that only reads, then shows the steps; changes nothing
#   --yes      asks no questions (the checks stay)
#   --now      no warning time for the players
#   --expected-change <name>   the release changes what players own, as ops/expected-changes/<name>.sql of
#              the release says and the user approved; exactly that and nothing else is accepted
#
# The steps. Each proves its result before the next begins:
#
#   0 checks         nothing is changed. Most deployments that fail should fail here
#   1 warning        the players are told
#   2 stop           the old server stops and has saved everybody
#   3 backup         a copy of the database, equal in every figure, and a proven incremental backup
#   4 change         migrations, rights, import; gold, Cash and items are the same as before, or exactly as approved
#   5 start closed   the new server runs, nobody can come in
#   6 health         it loads and saves a character, its ports are free, the firewall fits
#   7 open           THE POINT OF NO RETURN: from here on players play on the new state
#
# If anything fails before step 7, the script goes back by itself: the copy of step 3 becomes the database
# again and the old release starts. Nobody was let in, so nothing is lost. Once a player could log in there
# is no way back, only forward with a new release: going back would throw away what was played since.
#
# Run it inside tmux or screen: a broken SSH connection counts as an interruption and makes it go back.
set -Eeuo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$HERE/ops/lib.sh"

usage() { sed -n '2,15p' "${BASH_SOURCE[0]}"; exit 2; }

STATE="$STATE_DIR/state"
HISTORY="$STATE_DIR/history.log"
OPEN_WAIT_S=300
YES=0
NOW=0
EXPECTED=""

# The state of the running deployment, written to the disk before each phase begins.
PHASE="" NEW="" OLD="" COPY="" FAILED_DB="" DEPLOY_ID="" INVOCATION="" WAS_RUNNING=0

save_state() {
    dry && return 0
    printf 'PHASE=%s\nDEPLOY_ID=%s\nNEW=%s\nOLD=%s\nCOPY=%s\nFAILED_DB=%s\nINVOCATION=%s\nWAS_RUNNING=%s\n' \
        "$PHASE" "$DEPLOY_ID" "$NEW" "$OLD" "$COPY" "$FAILED_DB" "$INVOCATION" "$WAS_RUNNING" > "$STATE.part"
    sync "$STATE.part"
    mv "$STATE.part" "$STATE"
    sync "$STATE_DIR"
    printf '%s %s %s -> %s: %s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ')" "$DEPLOY_ID" "${OLD:-none}" "$NEW" "$PHASE" >> "$HISTORY"
}

phase() { PHASE="$1"; save_state; }

load_state() {
    check_root_file "$STATE"
    # shellcheck disable=SC1090
    . "$STATE"
}

end_state() { # word for the history
    PHASE="$1"; save_state
    rm -f "$STATE"
    sync "$STATE_DIR"
}

release_dir() { printf '%s/releases/%s' "$ROOT" "$1"; }
release_value() { sed -n "s/^$2=//p" "$(release_dir "$1")/RELEASE"; }
new_tool() { local dir; dir="$(release_dir "$NEW")"; (cd "$dir" && as_owner "$dir/bin/$1" "${@:2}"); }
expected_file() { printf '%s/ops/expected-changes/%s.sql' "$(release_dir "$NEW")" "$EXPECTED"; }
expected_db() { printf '%s_expected_%s' "$DB_NAME" "$DEPLOY_ID"; }
# One header line of the approved change. Args: approved | in words
expected_line() { sed -n "s/^-- $1: //p" "$(expected_file)" | head -1; }
database_exists() { [ "$(admin_sql postgres "SELECT count(*) FROM pg_database WHERE datname = '$1'")" = 1 ]; }

confirm() { # question, word to type
    [ "$YES" = 1 ] && return 0
    local answer
    printf '\n%s\nType %s to go on: ' "$1" "$2"
    read -r answer < /dev/tty || fail "no answer (use --yes where nobody can answer)"
    [ "$answer" = "$2" ] || fail "not confirmed"
}

# Every file of a release is the one that was built.
check_release() {
    local dir; dir="$(release_dir "$1")"
    [ -d "$dir" ] || fail "there is no release $1 in $ROOT/releases"
    [ -z "$(find "$dir" \( ! -user root -o -perm /022 \) -print -quit)" ] || fail "release $1: files that others than root can change"
    (cd "$dir" && sha256sum --quiet -c SHA256SUMS) || fail "release $1 is damaged"
    [ "$(cd "$dir" && find . -type f ! -name SHA256SUMS | wc -l)" = "$(wc -l < "$dir/SHA256SUMS")" ] || fail "release $1 holds files its list does not name"
}

# ---------------------------------------------------------------- the server

# The running server's answer to `server_state`, as one word; empty when nothing answers.
server_state() { admin_api server_state 2> /dev/null | jq -r '.state // empty' 2> /dev/null || true; }

# Whether that run of the server ever let a player in: the login API is the last thing it starts.
# yes | no | unknown (the log cannot be read, so the worst has to be assumed). Args: invocation id
let_players_in() {
    local log; log="$(mktemp)"
    if [ -z "$1" ] || ! journal_of "$1" "$log" || ! grep -F 'closed for maintenance' "$log" > /dev/null; then echo unknown
    elif grep -F 'login API serving' "$log" > /dev/null; then echo yes
    else echo no; fi
    rm -f "$log"
}

last_lines() { journalctl -u "$SERVICE" -n 25 -o cat --no-pager >&2 || true; }

# Waits until the server is in a state; the process must be the service's, from the wanted release.
wait_for() { # state, release, seconds
    local waited=0 pid body dir
    dir="$(release_dir "$2")"
    while :; do
        case "$(unit_value ActiveState)" in
            failed | inactive) last_lines; fail "the server ended (its last lines stand above)" ;;
        esac
        # A new run means the one before ended; it starts closed again, and waiting would not open it.
        [ "$(unit_value InvocationID)" = "$INVOCATION" ] || { last_lines; fail "the server ended and was started again (its last lines stand above)"; }
        body="$(admin_api server_state 2> /dev/null || true)"
        if [ "$(jq -r '.state // empty' <<< "$body" 2> /dev/null || true)" = "$1" ]; then
            pid="$(unit_value MainPID)"
            [ "$(jq -r .pid <<< "$body")" = "$pid" ] || fail "another process than the service answers on $ADMIN"
            [ "$(readlink -f "/proc/$pid/exe")" = "$(readlink -f "$dir/bin/ro-server")" ] || fail "the running server is not from release $2"
            return 0
        fi
        [ "$waited" -lt "$3" ] || { last_lines; fail "the server is not '$1' after $3 s"; }
        sleep 1; waited=$((waited + 1))
    done
}

# Starts a release open for players and proves that the login serves. A release from before the
# `server_state` command is recognised by its log.
start_open() { # release
    local waited=0 inv log
    rm -f "$MAINTENANCE_FLAG"; sync "$STATE_DIR"
    systemctl reset-failed "$SERVICE" 2> /dev/null || true
    run systemctl start "$SERVICE"
    log="$(mktemp)"
    while :; do
        inv="$(unit_value InvocationID)"
        journal_of "$inv" "$log" || true
        if grep -F 'login API serving' "$log" > /dev/null; then break; fi
        case "$(unit_value ActiveState)" in failed | inactive) last_lines; rm -f "$log"; return 1 ;; esac
        [ "$waited" -lt "$OPEN_WAIT_S" ] || { last_lines; rm -f "$log"; return 1; }
        sleep 1; waited=$((waited + 1))
    done
    rm -f "$log"
    say "release $1 is open for players"
}

switch_to() { # release
    rm -f "$ROOT/current.new"
    ln -s "$(release_dir "$1")" "$ROOT/current.new"
    mv -T "$ROOT/current.new" "$ROOT/current"
    sync "$ROOT"
    [ "$(readlink -f "$ROOT/current")" = "$(readlink -f "$(release_dir "$1")")" ] || fail "$ROOT/current does not show release $1"
}

# ---------------------------------------------------------------- the economy check

# No check runs from the stop until the end: its session would block the copies of the database, and it
# would compare figures of a half-changed one. The lock is the check's own; it waits ten minutes for it and
# then tries again an hour later.
hold_economy_check() {
    install -d -m 0700 "$ECONOMY_DIR"
    exec 8> "$ECONOMY_DIR/lock"
    flock -w 600 8 || fail "the hourly economy check has run for 10 minutes: journalctl -u rizeonline-economy-check"
}

# The database is another one than at the last check, or it was changed without rows in the economy log.
begin_economy_check_anew() {
    exec 8>&-
    "$HERE/db/economy-check.sh" forget || warn "run it by hand, else the next check raises a false alarm: economy-check.sh forget"
}

# ---------------------------------------------------------------- 0 checks

checks() {
    step "0 checks (nothing is changed)"
    [ "$(findmnt -no FSTYPE -T "$STATE_DIR")" != tmpfs ] || fail "$STATE_DIR does not survive a restart of the machine"
    check_secret_file "$ETC/server.env"
    check_secret_file "$ETC/owner.env" rizeonline_owner
    grep -E '^RO_DB_URL=.' "$ETC/server.env" > /dev/null && grep -E '^RO_ADMIN_TOKEN=.' "$ETC/server.env" > /dev/null \
        || fail "$ETC/server.env lacks RO_DB_URL or RO_ADMIN_TOKEN"
    ! grep -E '^RO_MAINTENANCE' "$ETC/server.env" > /dev/null || fail "$ETC/server.env sets RO_MAINTENANCE: a server restarted at night would stay closed"
    check_root_file "$SERVER_CONFIG"
    # Step 2 reads in the log that everybody was saved.
    ! grep -E '^(console = false|level = "(warn|error)")' "$SERVER_CONFIG" > /dev/null \
        || fail "$SERVER_CONFIG keeps the log lines away that prove the final saves: console = true, level = \"info\""
    say "the secret files are readable by their owners only"

    check_release "$NEW"
    if [ -n "$OLD" ]; then
        [ "$OLD" != "$NEW" ] || fail "release $NEW is running already"
        check_release "$OLD"
    fi
    say "release $NEW is as it was built (commit $(release_value "$NEW" COMMIT), client build $(release_value "$NEW" CLIENT_BUILD))"
    if ! cmp -s "$(release_dir "$NEW")/ops/systemd/ro-server.service" /etc/systemd/system/ro-server.service; then
        warn "the installed ro-server.service differs from the release's (docs/tools/deployment.md, \"When a release changes the service\")"
    fi
    # Reads the machine's configuration with the new binary: a key it lacks shows here.
    SCHEMA="$(new_tool ro-server --config "$SERVER_CONFIG" schema-status)" || fail "the new binary cannot read the configuration or the database"
    case "$SCHEMA" in
        up-to-date) say "the release carries no migration" ;;
        behind) say "the release carries a migration" ;;
        *) fail "the database is '$SCHEMA' for this release: it is older than the database, or an applied migration was edited" ;;
    esac

    if [ -n "$EXPECTED" ]; then
        [ -f "$(expected_file)" ] || fail "the release holds no ops/expected-changes/$EXPECTED.sql"
        [[ "$(expected_line approved)" =~ ^K[0-9]+ ]] || fail "$EXPECTED.sql names no decision (-- approved: K...)"
        [ -n "$(expected_line 'in words')" ] || fail "$EXPECTED.sql does not say in words what changes (-- in words: ...)"
        warn "this release CHANGES WHAT PLAYERS OWN: $(expected_line 'in words') (approved: $(expected_line approved))"
    fi

    local size free
    size="$(admin_sql postgres "SELECT pg_database_size('$DB_NAME')")"
    free="$(df --output=avail -B1 "$(admin_sql postgres 'SHOW data_directory')" | tail -1)"
    [ "$free" -gt $((size * 4)) ] || fail "the disk of the database has $((free >> 20)) MiB free; the copies and the changes need up to $((size * 4 >> 20))"
    say "room for the copy: database $((size >> 20)) MiB, free $((free >> 20)) MiB"
    [ -z "$(admin_sql postgres "SELECT 1 FROM pg_prepared_xacts WHERE database = '$DB_NAME'")" ] || fail "the database holds a prepared transaction"

    "$HERE/db/backup.sh" --dry-run status || fail "the backups are not in order (above). First repair them: docs/tools/runbooks.md"
    "$HERE/ops/firewall.sh" --release "$(release_dir "$NEW")" check
    if [ "$WAS_RUNNING" = 1 ]; then
        curl -fsS --noproxy '*' --max-time 10 "http://$ADMIN/health" > /dev/null || fail "the running server does not answer on $ADMIN"
        say "the old server ($OLD) runs and answers"
    else
        warn "the server does not run, or it is closed. What it saved is in the database; if it broke down, read the runbook first"
    fi
}

# ---------------------------------------------------------------- 1 warning

warn_players() {
    step "1 warning to the players"
    if [ "$WAS_RUNNING" = 0 ] || [ "$NOW" = 1 ]; then say "none"; return 0; fi
    local minutes text left i
    # shellcheck disable=SC2206
    local plan=($WARN_MINUTES)
    for i in "${!plan[@]}"; do
        minutes="${plan[$i]}"; left="${plan[$((i + 1))]:-0}"
        # shellcheck disable=SC2059
        # K300 (1): Turkish and English in one banner (the game does not tell the player's language); one
        # %s per language.
        text="$(printf "$NOTICE_TEXT" "$minutes" "$minutes")"
        if dry; then say "would tell the players: $text"; continue; fi
        admin_api notice "$(jq -cn --arg text "$text" '[$text]')" > /dev/null || warn "the notice did not go out"
        say "told the players: $minutes minute(s)"
        sleep $(((minutes - left) * 60))
    done
}

# ---------------------------------------------------------------- 2 stop

stop_old() {
    step "2 stop, and everybody saved"
    if dry; then
        say "would set the closed start (a restart of the machine must not open a half-changed server),"
        say "stop $SERVICE, and go on only if it ended cleanly and its log says 'persistence drained unsaved=0'"
        return 0
    fi
    INVOCATION="$(unit_value InvocationID)"
    hold_economy_check
    phase stopping
    printf 'RO_MAINTENANCE=true\n' > "$MAINTENANCE_FLAG"
    sync "$MAINTENANCE_FLAG" "$STATE_DIR"
    if [ "$WAS_RUNNING" = 1 ]; then
        run systemctl stop "$SERVICE"
        prove_saved "$INVOCATION"
    else
        run systemctl stop "$SERVICE"
        say "the server was not open for players, so there was nobody to save"
    fi
    case "$(unit_value ActiveState)" in inactive | failed) ;; *) fail "the server is still '$(unit_value ActiveState)'" ;; esac
    no_sessions
    phase stopped
}

prove_saved() { # invocation id
    local log; log="$(mktemp)"
    [ "$(unit_value Result)" = success ] && [ "$(unit_value ExecMainStatus)" = 0 ] \
        || { last_lines; rm -f "$log"; fail "the old server did not end cleanly ($(unit_value Result), exit code $(unit_value ExecMainStatus)): somebody may not be saved"; }
    journal_of "$1" "$log"
    if ! grep -E 'persistence drained unsaved=0$' "$log" > /dev/null || ! grep -E 'shutdown complete$' "$log" > /dev/null; then
        grep -F 'not saved' "$log" >&2 || true
        rm -f "$log"
        fail "the log of the old server does not say that everybody is saved"
    fi
    rm -f "$log"
    say "proven: the server ended cleanly, no character is unsaved"
}

no_sessions() {
    local others
    others="$(admin_sql postgres "SELECT string_agg(usename || ' (' || coalesce(nullif(application_name, ''), 'no name') || ')', ', ') FROM pg_stat_activity WHERE datname = '$DB_NAME'")"
    [ -z "$others" ] || fail "somebody still works in the database: $others"
}

# ---------------------------------------------------------------- 3 backup

backup() {
    step "3 backup"
    if dry; then
        say "would copy database $DB_NAME to $COPY, compare what players own in both, and lock the copy"
        "$HERE/db/backup.sh" --dry-run hourly
        return 0
    fi
    figures "$DB_NAME" "$STATE_DIR/$DEPLOY_ID.before"
    # A copy inside the cluster: going back is then a change of two names, exact and done in a second.
    # The backup after it is for a damaged cluster.
    run admin_sql postgres "CREATE DATABASE \"$COPY\" TEMPLATE \"$DB_NAME\" STRATEGY file_copy"
    figures "$COPY" "$STATE_DIR/$DEPLOY_ID.copy"
    "$HERE/db/verify-backup.sh" compare "$STATE_DIR/$DEPLOY_ID.before" "$STATE_DIR/$DEPLOY_ID.copy"
    run admin_sql postgres "ALTER DATABASE \"$COPY\" WITH ALLOW_CONNECTIONS false"
    phase copied
    say "proven: $COPY holds what $DB_NAME holds"
    "$HERE/db/backup.sh" hourly --equal-to "$STATE_DIR/$DEPLOY_ID.before" || fail "the backup failed or gives back something else"
}

# ---------------------------------------------------------------- 4 change

change() {
    step "4 migrations, rights, import"
    local build dir; build="$(release_value "$NEW" CLIENT_BUILD)"; dir="$(release_dir "$NEW")"
    if dry; then
        say "would run as rizeonline_owner: ro-server migrate; ro-import import --build $build; ro-import report --build $build"
        say "would go on only if the schema is up to date, the import equals its source and"
        say "gold, Cash and items are $([ -n "$EXPECTED" ] && echo "exactly as approved in $EXPECTED.sql" || echo 'the same as before')"
        return 0
    fi
    phase changing
    local expected="$STATE_DIR/$DEPLOY_ID.before"
    if [ -n "$EXPECTED" ]; then expected="$STATE_DIR/$DEPLOY_ID.expected"; work_out_expected "$expected"; fi
    new_tool ro-server --config "$SERVER_CONFIG" migrate || fail "the migration failed"
    [ "$(new_tool ro-server --config "$SERVER_CONFIG" schema-status)" = up-to-date ] || fail "the schema is not up to date after the migration"
    new_tool ro-import import --build "$build" --repository-root "$dir" --skip-game-server-seed > "$STATE_DIR/$DEPLOY_ID.import" 2>&1 \
        || { tail -20 "$STATE_DIR/$DEPLOY_ID.import" >&2; fail "the import failed"; }
    new_tool ro-import report --build "$build" --repository-root "$dir" > "$STATE_DIR/$DEPLOY_ID.report" 2>&1 \
        || { tail -20 "$STATE_DIR/$DEPLOY_ID.report" >&2; fail "the imported tables differ from their source"; }
    figures "$DB_NAME" "$STATE_DIR/$DEPLOY_ID.after"
    "$HERE/db/verify-backup.sh" compare --new-tables "$expected" "$STATE_DIR/$DEPLOY_ID.after"
    phase changed
    if [ -n "$EXPECTED" ]; then say "proven: the schema is new, the import complete, and exactly the approved change was made"
    else say "proven: the schema is new, the import complete, and nobody's gold, Cash or items changed"; fi
}

# What the approved change makes of the database of this moment: applied to a throw-away copy, then read.
work_out_expected() { # file for the figures
    local db; db="$(expected_db)"
    run admin_sql postgres "CREATE DATABASE \"$db\" TEMPLATE \"$DB_NAME\" STRATEGY file_copy"
    { echo 'SET ROLE rizeonline_owner;'; cat "$(expected_file)"; } \
        | runuser -u postgres -- psql -Xq -v ON_ERROR_STOP=1 --single-transaction -d "$db" > /dev/null || fail "$EXPECTED.sql cannot be applied"
    figures "$db" "$1"
    run admin_sql postgres "DROP DATABASE \"$db\""
    if cmp -s "$STATE_DIR/$DEPLOY_ID.before" "$1"; then fail "$EXPECTED.sql changes nothing: wrong file?"; fi
    say "the approved change, in figures (< before, > after):"
    diff "$STATE_DIR/$DEPLOY_ID.before" "$1" | grep '^[<>]' || true
}

# ---------------------------------------------------------------- 5, 6, 7

start_closed() {
    step "5 start, closed to players"
    if dry; then
        say "would point $ROOT/current to $NEW, start $SERVICE and wait until it says 'closed'"
        return 0
    fi
    switch_to "$NEW"
    systemctl reset-failed "$SERVICE" 2> /dev/null || true
    run systemctl start "$SERVICE"
    INVOCATION="$(unit_value InvocationID)"
    phase closed
    wait_for closed "$NEW" "$OPEN_WAIT_S"
    say "proven: the new server runs, only its admin API listens"
}

health() {
    step "6 health"
    local answer
    if dry; then
        say "would ask it to load and save a character (taken back), to try its ports and certificates, and compare the firewall"
        return 0
    fi
    curl -fsS --noproxy '*' --max-time 10 "http://$ADMIN/health" | jq -e '.status == "ok"' > /dev/null || fail "/health is not ok"
    answer="$(admin_api self_check)" || fail "the self check says: $(jq -r '.error // .' <<< "$answer" 2> /dev/null || echo "$answer")"
    jq -e '.ok == true' <<< "$answer" > /dev/null || fail "the self check gave no answer that can be read"
    say "self check: $(jq -c . <<< "$answer")"
    if [ "$(jq -r '.character_saved_and_taken_back' <<< "$answer")" = null ] && ! grep -E '^characters=0,' "$STATE_DIR/$DEPLOY_ID.before" > /dev/null; then
        fail "the self check found no character, but the database has some"
    fi
    "$HERE/ops/firewall.sh" --release "$(release_dir "$NEW")" check
    phase checked
}

open_server() {
    step "7 open: the point of no return"
    if dry; then
        say "would ask once more, send open_listeners and wait until the server says 'open'"
        return 0
    fi
    confirm "Everything is proven. After this, players play on the new state and there is no way back to the backup." "open"
    phase opening
    admin_api open_listeners > /dev/null || warn "no answer to open_listeners; the state decides"
    wait_for open "$NEW" "$OPEN_WAIT_S"
    finish_open
}

finish_open() {
    rm -f "$MAINTENANCE_FLAG"; sync "$STATE_DIR"
    end_state open
    say "release $NEW is open for players"
    if [ -n "$EXPECTED" ]; then begin_economy_check_anew; fi
    say "The copy $COPY stays for looking things up. NEVER put it back: it does not know what is played from now on."
    say "Delete it when the release has proven itself: sudo -u postgres dropdb $COPY"
}

# ---------------------------------------------------------------- back

go_back() {
    step "going back to ${OLD:-the state before} (from: $PHASE)"
    case "$PHASE" in
        stopping | stopped)
            # The database is untouched. A copy that was never proven is worth nothing.
            systemctl stop "$SERVICE" 2> /dev/null || true
            if [ -n "$COPY" ] && database_exists "$COPY"; then run admin_sql postgres "DROP DATABASE \"$COPY\""; fi ;;
        copied) say "the database was not changed; the copy $COPY can be deleted later" ;;
        changing | changed | closed | checked | opening | returning)
            if [ "$PHASE" = opening ]; then
                if [ "$(server_state)" = open ]; then say "the server is open after all"; finish_open; return 0; fi
                case "$(let_players_in "$INVOCATION")" in no) ;; *) forward_only ;; esac
            fi
            run systemctl stop "$SERVICE" || true
            [ "$(unit_value ActiveState)" != active ] || fail "the new server does not stop"
            # It may have opened between the question and the stop.
            if [ "$PHASE" = opening ] && [ "$(let_players_in "$INVOCATION")" != no ]; then forward_only; fi
            run admin_sql postgres "DROP DATABASE IF EXISTS \"$(expected_db)\""
            put_copy_back
            phase returned ;;
        returned) say "the database is the one of before already" ;;
        *) fail "the state file says '$PHASE', which this script does not know" ;;
    esac
    if [ -z "$OLD" ]; then
        end_state back
        warn "there was no release before this one: the server stays down"
        return 0
    fi
    switch_to "$OLD"
    if [ "$WAS_RUNNING" = 0 ]; then
        rm -f "$MAINTENANCE_FLAG"; sync "$STATE_DIR"
        end_state back
        warn "the server did not run before the deployment, so it stays down: systemctl start $SERVICE"
        return 0
    fi
    start_open "$OLD" || fail "the OLD release does not start either: docs/tools/runbooks.md, \"The server does not start\""
    end_state back
    say "the old release $OLD runs on the state of before. Nobody was let in meanwhile, so nothing is lost"
}

# Two names change places. Every line can be cut off and run again.
put_copy_back() {
    phase returning
    if database_exists "$COPY"; then
        if database_exists "$DB_NAME"; then
            admin_sql postgres "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = '$DB_NAME'" > /dev/null
            run admin_sql postgres "ALTER DATABASE \"$DB_NAME\" RENAME TO \"$FAILED_DB\""
        fi
        run admin_sql postgres "ALTER DATABASE \"$COPY\" WITH ALLOW_CONNECTIONS true"
        run admin_sql postgres "ALTER DATABASE \"$COPY\" RENAME TO \"$DB_NAME\""
    fi
    database_exists "$DB_NAME" && database_exists "$FAILED_DB" || fail "the databases $DB_NAME and $FAILED_DB are not both there: do nothing by hand before reading docs/tools/runbooks.md, \"A deployment failed and did not come back\""
    # The rights on the database itself do not travel with a copy.
    runuser -u postgres -- psql -Xq -d "$DB_NAME" < "$HERE/db/roles.sql" > /dev/null || fail "the rights on the database could not be given"
    figures "$DB_NAME" "$STATE_DIR/$DEPLOY_ID.back"
    "$HERE/db/verify-backup.sh" compare "$STATE_DIR/$DEPLOY_ID.before" "$STATE_DIR/$DEPLOY_ID.back"
    say "proven: the database is the one of before the deployment; the failed one is $FAILED_DB"
    begin_economy_check_anew
}

forward_only() {
    warn "players may have been let in: this script does not go back."
    warn "The server is '$(unit_value ActiveState)'. Read docs/tools/runbooks.md, \"The new release is open and broken\"."
    # This deployment is over, so the next one, with the repair, can begin. The closed start stays set.
    end_state opened-and-broken
    warn "The next start comes up closed; the admin command open_listeners opens it."
    trap - EXIT
    exit 3
}

on_exit() {
    local code=$?
    trap - EXIT
    if [ "$code" -eq 0 ] || [ -z "$PHASE" ] || dry; then exit "$code"; fi
    # From here on an interruption must not cut the way back.
    trap '' INT TERM HUP
    warn "the deployment stopped in the phase '$PHASE' (exit code $code)"
    trap 'warn "GOING BACK FAILED. The server stays closed. docs/tools/runbooks.md, \"A deployment failed and did not come back\""; exit 4' EXIT
    set -e
    go_back
    trap - EXIT
    exit 1
}

# ---------------------------------------------------------------- main

command="${1:-}"; [ $# -gt 0 ] && shift
target=""
while [ $# -gt 0 ]; do
    case "$1" in
        --dry-run) DRY_RUN=1 ;;
        --yes) YES=1 ;;
        --now) NOW=1 ;;
        --expected-change)
            EXPECTED="${2:-}"; [[ "$EXPECTED" =~ ^[A-Za-z0-9_-]+$ ]] || usage
            shift ;;
        -*) usage ;;
        *) [ -z "$target" ] || usage; target="$1" ;;
    esac
    shift
done
case "$command" in run) [[ "$target" =~ ^[A-Za-z0-9._-]+$ ]] || usage ;; back | status) [ -z "$target" ] || usage ;; *) usage ;; esac

need_root
load_conf
need_tools psql jq curl flock sha256sum systemctl journalctl runuser findmnt nft
[ -d "$STATE_DIR" ] || fail "$STATE_DIR does not exist (docs/tools/deployment.md, \"A new machine\")"
exec 9> /run/lock/rizeonline-deploy
flock -n 9 || fail "another deployment is running"

case "$command" in
    status)
        say "running release: $(readlink "$ROOT/current" 2> /dev/null || echo none); service: $(unit_value ActiveState); state: $(server_state)"
        [ ! -f "$MAINTENANCE_FLAG" ] || say "the next start is CLOSED ($MAINTENANCE_FLAG)"
        if [ -f "$STATE" ]; then say "UNFINISHED deployment:"; cat "$STATE"; else say "no unfinished deployment"; fi
        say "databases:"; admin_sql postgres "SELECT '  ' || datname || '  ' || pg_size_pretty(pg_database_size(datname)) FROM pg_database WHERE NOT datistemplate ORDER BY 1"
        [ ! -f "$HISTORY" ] || { say "the last steps:"; tail -12 "$HISTORY"; } ;;
    back)
        [ -f "$STATE" ] || fail "there is no unfinished deployment: a finished one has no way back (docs/tools/runbooks.md)"
        load_state
        if dry; then say "would go back from the phase '$PHASE' to ${OLD:-no release}"; exit 0; fi
        confirm "The deployment $DEPLOY_ID stopped in the phase '$PHASE'. The server goes back to ${OLD:-no release}." "back"
        trap '' INT TERM HUP
        go_back ;;
    run)
        [ ! -f "$STATE" ] || fail "a deployment is unfinished: deploy.sh status, then deploy.sh back"
        NEW="$target"
        OLD=""
        [ ! -L "$ROOT/current" ] || OLD="$(basename "$(readlink -f "$ROOT/current")")"
        DEPLOY_ID="$(date -u '+%Y%m%d_%H%M%S')"
        COPY="${DB_NAME}_before_$DEPLOY_ID"
        FAILED_DB="${DB_NAME}_failed_$DEPLOY_ID"
        # A server that runs but is closed holds no player: there is nothing to save and nothing to open again.
        if [ "$(unit_value ActiveState)" = active ] && [ "$(server_state)" != closed ]; then WAS_RUNNING=1; fi
        dry && say "DRY RUN: nothing is changed"
        checks
        dry || confirm "Deploy $NEW over ${OLD:-nothing}?${EXPECTED:+ It changes what players own: $(expected_line 'in words')}" "deploy"
        trap on_exit EXIT
        trap 'exit 130' INT TERM HUP
        warn_players
        stop_old
        backup
        change
        start_closed
        health
        open_server
        if dry; then step "dry run finished: every check passed, nothing was changed"; else step "done"; fi ;;
esac
