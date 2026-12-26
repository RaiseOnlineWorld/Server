# shellcheck shell=bash
# Shared by the scripts that run on the server machine (deploy.sh, ops/firewall.sh, db/*.sh). Sourced,
# never run.
#
# Rules these scripts keep:
# - a step proves its result before the next one begins; a proof that cannot be read counts as failed;
# - no secret on a command line, in the output or in a file they write. Secrets stay in the files under
#   /etc/rizeonline, whose owner and rights are checked before use;
# - with DRY_RUN=1 nothing is changed: `run` prints the command instead of running it.

ETC=/etc/rizeonline
CONF="$ETC/deploy.conf"
STATE_DIR=/var/lib/rizeonline/deploy
MAINTENANCE_FLAG="$STATE_DIR/maintenance.env"
ROOT=/opt/rizeonline
# What scripts/db/economy-check.sh remembers, and the lock that keeps two checks apart.
ECONOMY_DIR=/var/lib/rizeonline/economy
DRY_RUN="${DRY_RUN:-0}"

say() { printf '%s  %s\n' "$(date '+%H:%M:%S')" "$*"; }
step() { printf '\n%s  == %s\n' "$(date '+%H:%M:%S')" "$*"; }
warn() { printf '%s  WARNING: %s\n' "$(date '+%H:%M:%S')" "$*" >&2; }
fail() { printf '%s  FAILED: %s\n' "$(date '+%H:%M:%S')" "$*" >&2; exit 1; }
dry() { [ "$DRY_RUN" = 1 ]; }

# Runs a command that changes something; shows it first. In a dry run it only shows it.
run() {
    if dry; then printf '          would run: %s\n' "$*"; return 0; fi
    printf '          run: %s\n' "$*"
    "$@"
}

need_root() { [ "$(id -u)" = 0 ] || fail "run this as root (sudo)"; }

need_tools() {
    local tool missing=""
    for tool in "$@"; do command -v "$tool" > /dev/null 2>&1 || missing="$missing $tool"; done
    [ -z "$missing" ] || fail "these programs are missing:$missing (docs/tools/deployment.md, \"A new machine\")"
}

# A file nobody but root can change. Args: path
check_root_file() {
    local owner mode
    [ -f "$1" ] || fail "$1 does not exist"
    owner="$(stat -L -c '%U' "$1")"; mode="$(stat -L -c '%a' "$1")"
    [ "$owner" = root ] || fail "$1 belongs to $owner, not to root"
    [ $((8#$mode & 8#022)) -eq 0 ] || fail "$1 can be changed by others than root (mode $mode)"
}

# A file with a secret: root's, and readable by root alone or by one named group. Args: path [group]
check_secret_file() {
    local mode group
    check_root_file "$1"
    mode="$(stat -L -c '%a' "$1")"; group="$(stat -L -c '%G' "$1")"
    [ $((8#$mode & 8#007)) -eq 0 ] || fail "$1 holds a secret and everybody can read it (mode $mode)"
    if [ $((8#$mode & 8#040)) -ne 0 ] && [ "$group" != root ] && [ "$group" != "${2:-root}" ]; then
        fail "$1 holds a secret and the group $group can read it"
    fi
}

# The settings of this machine; ops/etc/deploy.conf.example explains each one.
load_conf() {
    check_root_file "$CONF"
    DB_NAME=rizeonline
    SERVICE=ro-server.service
    ADMIN=127.0.0.1:9130
    SERVER_CONFIG="$ETC/production.toml"
    SSH_PORT=22
    SSH_FROM=""
    WARN_MINUTES="10 5 1"
    NOTICE_TEXT="Sunucu %s dakika sonra bakım için kapanıyor. Lütfen güvenli bir yerde oyundan çıkın. / The server goes down for maintenance in %s minute(s). Please log out in a safe place."
    BACKUP_DIR=/var/backups/rizeonline
    FULL_MAX_AGE_HOURS=26
    # K276: full copies 7 days, hourly ones 1 day.
    KEEP_FULL_DAYS=7
    KEEP_HOURLY_DAYS=1
    SHOP_DIR=""
    PG_BIN=/usr/lib/postgresql/19/bin
    # shellcheck disable=SC1090
    . "$CONF"
    [[ "$DB_NAME" =~ ^[a-z_][a-z0-9_]*$ ]] || fail "DB_NAME in $CONF is no plain database name"
    # pg_verifybackup and pg_ctl have no wrapper in /usr/bin on Debian and Ubuntu.
    PATH="$PATH:$PG_BIN"
}

# SQL as the administrator of the cluster (peer login of the system user postgres). Args: database, sql
admin_sql() {
    runuser -u postgres -- psql -XqAt -v ON_ERROR_STOP=1 -d "$1" -c "$2"
}

# A command as the owner role: its database URL comes from a file, never from the command line, which
# every user of the machine can read. Args: command...
as_owner() {
    # shellcheck disable=SC2016
    runuser -u rizeonline_owner -- bash -c 'set -a; . "$1"; set +a; shift; exec "$@"' _ "$ETC/owner.env" "$@"
}

# Calls an admin command. Prints the body; the HTTP status decides the exit code. Args: name [json-args]
admin_api() {
    local body status
    body="$(curl -sS --noproxy '*' --max-time 40 -H 'Content-Type: application/json' \
        -d "{\"args\":${2:-[]}}" -w '\n%{http_code}' "http://$ADMIN/cmd/$1" 2> /dev/null)" || return 7
    status="${body##*$'\n'}"
    printf '%s\n' "${body%$'\n'*}"
    [ "$status" = 200 ]
}

unit_value() { systemctl show -p "$1" --value "$SERVICE"; }

# Everything one run of the server wrote, into a file (never a pipe into `grep -q`: with pipefail an
# early end of grep would look like a failure). Args: invocation id, file
journal_of() {
    journalctl --sync 2> /dev/null || true
    journalctl "_SYSTEMD_INVOCATION_ID=$1" -o cat --no-pager > "$2"
}

# The figures of what players own in a database: scripts/db/figures.sql. Args: database, file
figures() {
    runuser -u postgres -- psql -Xq -v ON_ERROR_STOP=1 -d "$1" < "$LIB_ROOT/scripts/db/figures.sql" > "$2" \
        || fail "the figures of database $1 could not be read"
    grep -q '^accounts=' "$2" && grep -q '^rows game\.account=' "$2" && grep -q '^end=' "$2" \
        || fail "the figures of database $1 are not complete ($2)"
}
LIB_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
