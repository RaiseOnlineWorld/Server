#!/usr/bin/env bash
# Shows and compares what players own in two databases or files (docs/tools/database-operations.md).
#
#   verify-backup.sh figures <database> [file]     write the figures of a database (default: to the screen)
#   verify-backup.sh compare <file A> <file B>     every figure must be equal
#   verify-backup.sh compare --new-tables <A> <B>  B may have tables A does not have (after a migration)
#
# Exit code 0: equal; 1: different, or the figures could not be read. Changes nothing.
set -Eeuo pipefail
. "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/../ops/lib.sh"

usage() { sed -n '2,9p' "${BASH_SOURCE[0]}"; exit 2; }

compare() {
    local new_tables=0 a b
    if [ "${1:-}" = --new-tables ]; then new_tables=1; shift; fi
    [ $# -eq 2 ] || usage
    for a in "$1" "$2"; do
        [ -s "$a" ] || fail "$a is missing or empty"
        grep -q '^end=complete$' "$a" || fail "$a is not complete"
    done
    a="$1"; b="$2"
    if [ "$new_tables" = 1 ]; then
        # Every line of A must stand in B unchanged.
        local lost
        lost="$(LC_ALL=C comm -23 <(LC_ALL=C sort "$a") <(LC_ALL=C sort "$b"))"
        if [ -n "$lost" ]; then
            printf 'before:\n%s\nafter:\n' "$lost"
            while IFS= read -r line; do grep -F "${line%%=*}=" "$b" || echo "${line%%=*}: gone"; done <<< "$lost"
            fail "what players own changed ($a, $b)"
        fi
    elif ! diff "$a" "$b"; then
        fail "the figures differ ($a, $b)"
    fi
    say "equal: $(grep -c . "$a") figures ($(grep '^item serials=' "$a"), $(grep '^accounts=' "$a"))"
}

case "${1:-}" in
    figures)
        need_root
        [ $# -ge 2 ] || usage
        out="$(mktemp)"; trap 'rm -f "$out"' EXIT
        figures "$2" "$out"
        if [ -n "${3:-}" ]; then install -m 0600 "$out" "$3"; else cat "$out"; fi ;;
    compare) shift; compare "$@" ;;
    *) usage ;;
esac
