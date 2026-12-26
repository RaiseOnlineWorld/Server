#!/usr/bin/env bash
# Finds gold, Cash and items that came from nowhere (docs/tools/monitoring.md, "Money or items from
# nowhere"). Every change of them is written into game.economy_log in the same transaction as the change.
# So between two checks what players own must have moved by exactly what the log says.
#
#   economy-check.sh check     compares with the last check; every hour by its timer
#   economy-check.sh show      the findings nobody has accepted yet
#   economy-check.sh accept    the findings are looked into: puts them away, the alert ends
#   economy-check.sh forget    starts anew: after a restored database or a repair by hand (deploy.sh does it
#                              itself when it goes back and after an approved change)
#
# Reads the database only (role rizeonline_backup). The findings hold numbers of characters and accounts;
# they stay in a folder of root. The monitoring gets their count, never a number of a person.
set -Eeuo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$HERE/../ops/lib.sh"

usage() { sed -n '2,13p' "${BASH_SOURCE[0]}"; exit 2; }

DIR="$ECONOMY_DIR"
METRICS=/var/lib/rizeonline/metrics/economy.prom
LAST="$DIR/last"
FINDINGS="$DIR/findings"
# More rows than are written while one transaction is open (a transaction ends within seconds).
MARGIN=100000

# The log rows above a boundary, summed the way the figures are kept. Args: word of the lines, boundary
#   bank: gold with the reason Banka (3) goes to the account's bank and comes from it;
#   item: a move between bag and bank (1002, 1003) names pieces that stay on the account.
log_sums() {
    cat <<SQL
WITH entry AS MATERIALIZED (
    SELECT l.kind, l.reason, l.character_id, c.account_id, l.item_id, l.amount, l.gold_delta, l.currency_delta
    FROM game.economy_log l JOIN game.character c USING (character_id) WHERE l.log_id > $2)
SELECT '$1', 'gold', character_id, sum(gold_delta) FROM entry WHERE kind = 2 GROUP BY character_id
UNION ALL SELECT '$1', 'bank', account_id, -sum(gold_delta) FROM entry WHERE kind = 2 AND reason = 3 GROUP BY account_id
UNION ALL SELECT '$1', 'cash', account_id, sum(currency_delta) FROM entry WHERE kind = 3 GROUP BY account_id
UNION ALL SELECT '$1', 'item', item_id, sum(amount) FROM entry WHERE kind = 1 AND reason NOT IN (1002, 1003) GROUP BY item_id;
SQL
}

# Everything in one snapshot, so a purchase is either in both the balance and the log or in neither.
# The kinds of items a new character starts with are left out: no row names those. Args: old boundary
snapshot_sql() {
    cat <<SQL
BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY;
SELECT greatest(coalesce(max(log_id), 0) - $MARGIN, 0) AS boundary FROM game.economy_log \gset
SELECT 'have', 'gold', character_id, gold FROM game.character;
SELECT 'have', 'bank', account_id, bank_money FROM game.account a
WHERE EXISTS (SELECT 1 FROM game.character c WHERE c.account_id = a.account_id);
SELECT 'have', 'cash', account_id, cash FROM game.account a
WHERE EXISTS (SELECT 1 FROM game.character c WHERE c.account_id = a.account_id);
SELECT 'have', 'item', item_id, sum(amount) FROM game.item_instance
WHERE item_id NOT IN (SELECT item_id FROM content.character_new_item) GROUP BY item_id;
$(log_sums new "$1")
$(log_sums tail ':boundary')
SELECT 'end', :boundary;
COMMIT;
SQL
}

count_of() { if [ -f "$FINDINGS" ]; then grep -c "^[^ ]* $1 " "$FINDINGS" || true; else echo 0; fi; }

held() { awk -F'|' -v kind="$1" '$1 == "have" && $2 == kind { sum += $4 } END { printf "%.0f", sum }' "$LAST"; }

write_metrics() {
    local kind
    [ -f "$LAST" ] || return 0
    install -d -m 0755 "$(dirname "$METRICS")"
    {
        # A moment, not an age: when the check stops running, the alert sees it grow old.
        echo "rizeonline_economy_check_timestamp_seconds $(stat -c '%Y' "$LAST")"
        for kind in gold bank cash item; do
            echo "rizeonline_economy_findings{kind=\"$kind\"} $(count_of "$kind")"
        done
        for kind in gold bank cash; do
            echo "rizeonline_economy_held{kind=\"$kind\"} $(held "$kind")"
        done
    } > "$METRICS.part"
    chmod 0644 "$METRICS.part"
    mv "$METRICS.part" "$METRICS"
}

check() {
    local boundary=0 now="$DIR/now" off="$DIR/off" stamp
    if [ -f "$LAST" ]; then boundary="$(sed -n 's/^end|//p' "$LAST")"; fi
    [[ "$boundary" =~ ^[0-9]+$ ]] || fail "$LAST is damaged; look at it, then: economy-check.sh forget"
    snapshot_sql "$boundary" \
        | runuser -u rizeonline_backup -- psql -XqAt -F '|' -v ON_ERROR_STOP=1 -d "$DB_NAME" > "$now"
    grep -q '^end|' "$now" || fail "the database did not answer completely"
    if [ ! -f "$LAST" ]; then
        mv "$now" "$LAST"
        say "first check: $(grep -c '^have|' "$LAST") figures written down, nothing to compare yet"
        return 0
    fi
    awk -f "$HERE/economy-compare.awk" "$LAST" "$now" > "$off" || fail "the two checks could not be compared"
    stamp="$(date -u '+%Y-%m-%dT%H:%M:%SZ')"
    if [ -s "$off" ]; then
        sed "s/^/$stamp /" "$off" >> "$FINDINGS"
        warn "$(grep -c . "$off") figures moved without a row in the economy log: economy-check.sh show"
    else
        say "every change of gold, Cash and items has its row"
    fi
    rm -f "$off"
    # Last: a check that broke off before is made again from the same figures.
    mv "$now" "$LAST"
}

show() {
    [ -s "$FINDINGS" ] || { say "no findings"; return 0; }
    echo "time                 what number difference   (gold: character, bank and cash: account, item: item id)"
    cat "$FINDINGS"
}

accept() {
    [ -s "$FINDINGS" ] || { say "no findings"; return 0; }
    cat "$FINDINGS" >> "$DIR/accepted"
    rm -f "$FINDINGS"
    say "put away into $DIR/accepted"
}

forget() { rm -f "$LAST" "$DIR/now" "$DIR/off"; say "the next check begins anew; findings stay"; }

[ $# -eq 1 ] || usage
case "$1" in check | show | accept | forget) command="$1" ;; *) usage ;; esac
need_root
load_conf
need_tools psql awk flock
umask 077
install -d -m 0700 "$DIR"
exec 9> "$DIR/lock"
flock -w 600 9 || fail "another check has run for 10 minutes"
"$command"
case "$command" in check | accept) write_metrics ;; esac
