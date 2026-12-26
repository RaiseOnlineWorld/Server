#!/usr/bin/env bash
# Backups of the whole PostgreSQL cluster with PostgreSQL's own tools (docs/tools/database-operations.md,
# K237): a full copy every night, and every hour an incremental one, which holds only what changed since
# that full copy.
#
#   backup.sh full      a full copy, and the files a new machine needs; rizeonline-backup-full.timer
#   backup.sh hourly    an incremental copy; rizeonline-backup-hourly.timer. Without a usable full copy to
#                       build on it makes a full one instead
#   backup.sh hourly --equal-to <figures>   for a stopped game (deploy.sh): what the backup gives back must
#                       be exactly these figures
#   backup.sh prune     deletes what is older than KEEP_FULL_DAYS and KEEP_HOURLY_DAYS
#   backup.sh status    how old the newest ones are; exit code 1 when that is too old
#   --dry-run           shows what would happen
#
# EVERY backup is proven before it counts: scripts/db/restore.sh builds a database from it, compares every
# file with its checksum, starts it and reads what the players own. Only then it gets the file COMPLETE.
# What fails the proof is kept aside as <time>.failed and never used.
#
#   full/<time>/    data/  figures  files.tar.zst  COMPLETE
#   hourly/<time>/  data/  figures  FULL (the name of its full copy)  COMPLETE
#
# The backups lie on the same machine as the database for now (K237 (3)): they help against a damaged
# database and against mistakes, NOT against a lost disk or machine. See second_target below.
set -Eeuo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$HERE/../ops/lib.sh"

usage() { sed -n '2,24p' "${BASH_SOURCE[0]}"; exit 2; }

METRICS=/var/lib/rizeonline/metrics/backup.prom
# An hourly copy that comes later than this is a fault.
HOURLY_MAX_AGE_S=5400

# THE ONE PLACE FOR A SECOND TARGET (S3 later, K237 (3)). Called with each proven backup: its folder and
# its kind (full | hourly). Whoever fills it in: a full copy holds /etc/rizeonline with every secret and the
# data of every player, so it is encrypted BEFORE it leaves the machine, for a key this machine does not
# have; and a target that was not reached must fail here, so that the timer and `status` show it.
second_target() { # folder, kind
    :
}

age_of() { echo $(($(date +%s) - $(stat -c '%Y' "$1"))); }

# The newest proven backup of a kind, or nothing. Args: full | hourly
newest() {
    local dir found=""
    for dir in "$BACKUP_DIR/$1"/*/; do if [ -f "${dir}COMPLETE" ]; then found="${dir%/}"; fi; done
    printf '%s' "$found"
}

room_for() { # bytes needed
    local free; free="$(df --output=avail -B1 "$BACKUP_DIR" | tail -1)"
    [ "$free" -gt "$1" ] || fail "$BACKUP_DIR has $((free >> 20)) MiB free, the backup and its proof need up to $(($1 >> 20)): docs/tools/runbooks.md, \"The database's disk is full\""
}

cluster_size() { admin_sql postgres 'SELECT sum(pg_database_size(oid))::bigint FROM pg_database'; }

# pg_basebackup as the backup role, into work/new. Args: further options
copy_cluster() {
    rm -rf "$BACKUP_DIR/work/new"
    install -d -m 0700 -o rizeonline_backup -g rizeonline_backup "$BACKUP_DIR/work/new"
    # -X stream: the changes made during the copy are in it, so it needs no archive to be complete.
    run runuser -u rizeonline_backup -- "$PG_BIN/pg_basebackup" -D "$BACKUP_DIR/work/new/data" -F plain -X stream \
        --manifest-checksums=SHA256 --no-password -l "rizeonline $STAMP" "$@"
}

# Gives the copy its place, proves it and marks it complete. Args: kind, figures to be equal to ("" = none)
take_in() {
    local target="$BACKUP_DIR/$1/$STAMP" equal=()
    # From here on it belongs to postgres, who has to start it for the proof.
    chown -R postgres:postgres "$BACKUP_DIR/work/new/data"
    mv "$BACKUP_DIR/work/new/data" "$target/data"
    sync -f "$target"
    [ -z "$2" ] || equal=(--equal-to "$2")
    # A full copy is read to its last row; hourly the checksums of all files and the game's tables are read.
    [ "$1" = full ] || equal+=(--quick)
    rm -rf "$BACKUP_DIR/work/proof"
    if ! "$HERE/restore.sh" --backup "$target" --into "$BACKUP_DIR/work/proof" --figures-to "$target/figures" "${equal[@]}"; then
        rm -rf "$BACKUP_DIR/work/proof"
        mv "$target" "$target.failed"
        fail "the backup $1/$STAMP did not pass its proof; it is kept as $STAMP.failed and never used"
    fi
    rm -rf "$BACKUP_DIR/work/proof" "$BACKUP_DIR/work/new"
    touch "$target/COMPLETE"; sync -f "$target"
    say "proven: $1/$STAMP gives the database back ($(du -sh "$target" | cut -f1))"
    second_target "$target" "$1"
}

full() {
    local target="$BACKUP_DIR/full/$STAMP" list
    step "full copy $STAMP"
    # The copy, and the database built from it for the proof.
    room_for $(($(cluster_size) * 5 / 2))
    if dry; then say "would copy the cluster to $target and prove it"; return 0; fi
    install -d -m 0700 -o postgres -g postgres "$target"
    copy_cluster -c fast
    # What a new machine needs besides the database; with every secret, so for root alone.
    list=("${ETC#/}")
    [ -z "$SHOP_DIR" ] || list+=("${SHOP_DIR#/}")
    (umask 077; tar -C / -cf - "${list[@]}" | zstd -T0 -q > "$target/files.tar.zst")
    zstd -dqc "$target/files.tar.zst" | tar -tf - > /dev/null
    take_in full "$EQUAL_TO"
}

hourly() {
    local base target
    base="$(newest full)"
    if [ -z "$base" ] || [ "$(age_of "$base/COMPLETE")" -gt $((FULL_MAX_AGE_HOURS * 3600)) ]; then
        warn "no full copy younger than $FULL_MAX_AGE_HOURS h to build on: making one now"
        full; return
    fi
    target="$BACKUP_DIR/hourly/$STAMP"
    step "hourly copy $STAMP, on top of full/$(basename "$base")"
    room_for $(($(cluster_size) * 3 / 2))
    if dry; then say "would copy what changed since then to $target and prove both together"; return 0; fi
    # The backup role may not look into the folder of the full copy; it needs only its list of files.
    install -m 0400 -o rizeonline_backup "$base/data/backup_manifest" "$BACKUP_DIR/work/manifest"
    if ! copy_cluster -c fast --incremental="$BACKUP_DIR/work/manifest"; then
        # For example the record of changed blocks (summarize_wal) does not reach back that far.
        warn "PostgreSQL could not make an incremental copy (above): making a full one"
        full; return
    fi
    install -d -m 0700 -o postgres -g postgres "$target"
    basename "$base" > "$target/FULL"
    take_in hourly "$EQUAL_TO"
}

prune() {
    local dir name count=0 used=""
    step "old backups"
    for dir in "$BACKUP_DIR"/hourly/*/; do
        dir="${dir%/}"; [ -d "$dir" ] || continue
        if [ "$(age_of "$dir")" -gt $((KEEP_HOURLY_DAYS * 86400)) ] && [ "$dir" != "$(newest hourly)" ]; then run rm -rf -- "$dir"
        elif [ -f "$dir/FULL" ]; then used="$used $(cat "$dir/FULL")"; fi
    done
    # Newest first: the two newest proven full copies stay whatever their age, and so does every one that
    # an hourly copy still needs.
    while IFS= read -r dir; do
        name="$(basename "$dir")"
        if [ -f "$dir/COMPLETE" ]; then
            count=$((count + 1))
            [ "$count" -gt 2 ] || continue
        fi
        case " $used " in *" $name "*) continue ;; esac
        [ "$(age_of "$dir")" -le $((KEEP_FULL_DAYS * 86400)) ] || run rm -rf -- "$dir"
    done < <(find "$BACKUP_DIR/full" -mindepth 1 -maxdepth 1 -type d | LC_ALL=C sort -r)
    say "kept: $(find "$BACKUP_DIR/full" -name COMPLETE | wc -l) full, $(find "$BACKUP_DIR/hourly" -name COMPLETE | wc -l) hourly"
}

status() {
    local bad=0 dir kind full_at=0 any_at=0 at drill_at=0 now failed
    now="$(date +%s)"
    for kind in full hourly; do
        dir="$(newest "$kind")"
        [ -n "$dir" ] || continue
        at="$(stat -c '%Y' "$dir/COMPLETE")"
        [ "$kind" != full ] || full_at="$at"
        [ "$at" -le "$any_at" ] || any_at="$at"
    done
    [ ! -f "$BACKUP_DIR/DRILL" ] || drill_at="$(stat -c '%Y' "$BACKUP_DIR/DRILL")"
    failed="$(find "$BACKUP_DIR/full" "$BACKUP_DIR/hourly" -maxdepth 1 -name '*.failed' -mtime -2 | wc -l)"
    say "newest proven backup: $([ "$any_at" -gt 0 ] && echo "$(((now - any_at) / 60)) minutes ago" || echo none)"
    say "newest full copy: $([ "$full_at" -gt 0 ] && echo "$(((now - full_at) / 3600)) hours ago" || echo none)"
    say "last restore on another machine: $([ "$drill_at" -gt 0 ] && echo "$(((now - drill_at) / 86400)) days ago" || echo never)"
    say "they lie on this machine only: a lost disk or machine takes them along"
    if [ $((now - any_at)) -gt "$HOURLY_MAX_AGE_S" ]; then warn "no proven backup in the last $((HOURLY_MAX_AGE_S / 60)) minutes"; bad=1; fi
    if [ $((now - full_at)) -gt $((FULL_MAX_AGE_HOURS * 3600)) ]; then warn "the full copy is older than $FULL_MAX_AGE_HOURS h"; bad=1; fi
    [ "$failed" = 0 ] || warn "$failed backup(s) of the last two days failed their proof (*.failed)"
    if ! dry; then
        # Moments, not ages: when this script stops running, the alert still sees them grow old. 0: never.
        install -d -m 0755 "$(dirname "$METRICS")"
        {
            echo "rizeonline_backup_proven_timestamp_seconds $any_at"
            echo "rizeonline_backup_full_timestamp_seconds $full_at"
            echo "rizeonline_backup_drill_timestamp_seconds $drill_at"
            echo "rizeonline_backup_failed_recently $failed"
        } > "$METRICS.part"
        chmod 0644 "$METRICS.part"
        mv "$METRICS.part" "$METRICS"
    fi
    return "$bad"
}

command="" EQUAL_TO=""
while [ $# -gt 0 ]; do
    case "$1" in
        --dry-run) DRY_RUN=1 ;;
        --equal-to) EQUAL_TO="$(realpath "${2:?}")"; shift ;;
        full | hourly | prune | status) [ -z "$command" ] || usage; command="$1" ;;
        *) usage ;;
    esac
    shift
done
[ -n "$command" ] || usage
need_root
load_conf
need_tools psql pg_basebackup pg_combinebackup pg_verifybackup zstd tar flock
[ -d "$BACKUP_DIR/full" ] && [ -d "$BACKUP_DIR/hourly" ] && [ -d "$BACKUP_DIR/work" ] || fail "$BACKUP_DIR is not set up (docs/tools/deployment.md, \"A new machine\")"
[ "$KEEP_HOURLY_DAYS" -le "$KEEP_FULL_DAYS" ] || fail "KEEP_HOURLY_DAYS is more than KEEP_FULL_DAYS: an hourly copy is worth nothing without its full one"
STAMP="$(date -u '+%Y%m%dT%H%M%SZ')"
if [ "$command" != status ]; then
    exec 8> /run/lock/rizeonline-backup
    flock -w 3600 8 || fail "another backup has run for an hour"
fi
"$command"
