#!/usr/bin/env bash
# Builds a database from a backup, in an EMPTY folder, and proves it (docs/tools/database-operations.md,
# docs/tools/runbooks.md). It never touches the running database: it starts a second one beside it, on a
# socket of its own, closed to everybody else, reads it and stops it again. A person decides what happens
# with the result. backup.sh proves every backup with this same script.
#
#   restore.sh --backup <folder>       a folder full/<time> or hourly/<time>; for an hourly one its full copy
#                                      must lie beside it, in ../full/
#              --into <empty folder>
#              [--equal-to <figures>]  what players own must be exactly this
#              [--figures-to <file>]   writes what players own
#              [--quick]               leaves out reading every row of every table
#              [--keep-running]        leaves it running, to look into it
#              [--dry-run]
#
# The machine needs the same major version of PostgreSQL. A backup gives back the moment it was made; there
# is no moment in between.
set -Eeuo pipefail
. "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/../ops/lib.sh"

usage() { sed -n '2,18p' "${BASH_SOURCE[0]}"; exit 2; }

backup="" into="" equal_to="" figures_to="" quick=0 keep_running=0
DB_NAME="${DB_NAME:-rizeonline}"
PG_BIN="${PG_BIN:-/usr/lib/postgresql/19/bin}"
START_WAIT_S=3600
while [ $# -gt 0 ]; do
    case "$1" in
        --backup) backup="${2:?}"; shift 2 ;;
        --into) into="${2:?}"; shift 2 ;;
        --equal-to) equal_to="${2:?}"; shift 2 ;;
        --figures-to) figures_to="${2:?}"; shift 2 ;;
        --quick) quick=1; shift ;;
        --keep-running) keep_running=1; shift ;;
        --dry-run) DRY_RUN=1; shift ;;
        *) usage ;;
    esac
done
[ -n "$backup" ] && [ -n "$into" ] || usage

need_root
PATH="$PATH:$PG_BIN"
need_tools pg_ctl pg_combinebackup pg_verifybackup pg_dump psql runuser
backup="$(realpath "$backup")"; into="$(realpath -m "$into")"
started=$SECONDS

# ---------------------------------------------------------------- checks, nothing is changed

[ -f "$backup/data/backup_manifest" ] || fail "$backup is no backup of backup.sh"
if [ -e "$into" ] && [ -n "$(ls -A "$into")" ]; then
    fail "$into is not empty: this script never writes over a database. Name an empty folder"
fi
parts=("$backup/data")
if [ -f "$backup/FULL" ]; then
    base="$(dirname "$(dirname "$backup")")/full/$(cat "$backup/FULL")"
    [ -f "$base/COMPLETE" ] || fail "the full copy $base, which this backup builds on, is missing or was never proven"
    parts=("$base/data" "$backup/data")
fi
if dry; then
    say "would build a database in $into from: ${parts[*]}"
    say "would compare every file with its checksum, start it closed, read what players own, and stop it"
    exit 0
fi

# ---------------------------------------------------------------- build

install -d -m 0700 -o postgres -g postgres "$into"
run_dir="$(mktemp -d /run/rizeonline-restore.XXXXXX)"
chown postgres:postgres "$run_dir"; chmod 0700 "$run_dir"
stop_it() { if [ -f "$into/postmaster.pid" ]; then as_postgres pg_ctl -D "$into" -m fast -w -t 600 stop > /dev/null; fi; }
cleanup() {
    local code=$?
    trap - EXIT
    if [ "$code" -ne 0 ]; then
        stop_it || true
        rm -rf "$run_dir"
        echo "The restore did not succeed; $into is not usable." >&2
    fi
    exit "$code"
}
trap cleanup EXIT
trap 'exit 130' INT TERM HUP
as_postgres() { (cd / && runuser -u postgres -- "$@"); }

# With one part it copies, with two it puts the changed blocks into the full copy. Never --link: starting the
# result would then write into the backup itself.
as_postgres pg_combinebackup --copy --manifest-checksums=SHA256 -o "$into" "${parts[@]}" || fail "the parts do not make a database"
# Reads every file again and compares it with the checksums PostgreSQL made when it copied, and the WAL too.
as_postgres pg_verifybackup --quiet "$into" || fail "files differ from what PostgreSQL copied"

# ---------------------------------------------------------------- start, closed to everybody

# The settings stand in a folder of their own, so nothing of this start stays in the data folder.
{
    echo "data_directory = '$into'"
    echo "hba_file = '$run_dir/pg_hba.conf'"
    echo "ident_file = '$run_dir/pg_ident.conf'"
    echo "unix_socket_directories = '$run_dir'"
    echo "logging_collector = off"
} > "$run_dir/postgresql.conf"
echo "local all postgres peer" > "$run_dir/pg_hba.conf"
: > "$run_dir/pg_ident.conf"
chown postgres:postgres "$run_dir"/*
# On the command line, because there they win over postgresql.auto.conf, which came with the backup.
as_postgres pg_ctl -D "$into" -l "$run_dir/log" -w -t "$START_WAIT_S" \
    -o "-c config_file=$run_dir/postgresql.conf -c listen_addresses= -c archive_mode=off" start > /dev/null \
    || { tail -20 "$run_dir/log" >&2 || true; fail "the database built from the backup does not start (its last lines stand above)"; }

# ---------------------------------------------------------------- proof

now="$run_dir/figures"
as_postgres psql -Xq -v ON_ERROR_STOP=1 -h "$run_dir" -d "$DB_NAME" < "$LIB_ROOT/scripts/db/figures.sql" > "$now" \
    || fail "the restored database cannot be read"
grep '^end=complete$' "$now" > /dev/null || fail "the figures are not complete"
if [ -n "$equal_to" ]; then "$LIB_ROOT/scripts/db/verify-backup.sh" compare "$equal_to" "$now"
else grep -E '^(accounts|characters|gold of characters|cash|item serials|economy log)=' "$now"; fi
[ -z "$figures_to" ] || install -m 0600 "$now" "$figures_to"
if [ "$quick" = 0 ]; then
    # Reads every row once: a damaged page shows here and not weeks later.
    as_postgres pg_dump -h "$run_dir" -d "$DB_NAME" -f /dev/null || fail "the restored database cannot be read to its end"
fi
say "restored and read in $(((SECONDS - started + 59) / 60)) minute(s)"
if [ "$keep_running" = 1 ]; then
    say "it runs, closed to everybody else: sudo -u postgres psql -h $run_dir -d $DB_NAME"
    say "to stop it: sudo -u postgres $PG_BIN/pg_ctl -D $into -m fast stop"
else
    stop_it || fail "the restored database does not stop"
    rm -rf "$run_dir"
fi
