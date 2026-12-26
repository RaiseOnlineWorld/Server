#!/usr/bin/env bash
# The firewall of the server machine, written from the game-server rows (docs/tools/deployment.md).
#
#   firewall.sh show      prints the rules the rows ask for
#   firewall.sh check     compares them with the installed file and with what the kernel holds; exit code 1
#                         when they differ. deploy.sh does this before every deployment
#   firewall.sh apply     installs and loads them, FOR TWO MINUTES: then the rules before come back by
#                         themselves, so nobody locks themselves out
#   firewall.sh confirm   keeps them; run it from a NEW SSH connection, which proves that one still gets in
#   --release <folder>    asks the binary of this release (default: the running one)
#   --dry-run             apply: shows the difference and what would run
set -Eeuo pipefail
. "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib.sh"

usage() { sed -n '2,13p' "${BASH_SOURCE[0]}"; exit 2; }

RULES=/etc/nftables.d/rizeonline.nft
BEFORE=/etc/nftables.d/rizeonline.nft.before
REVERT_UNIT=rizeonline-firewall-revert
release="$ROOT/current"
command=""
while [ $# -gt 0 ]; do
    case "$1" in
        --release) release="${2:?}"; shift 2 ;;
        --dry-run) DRY_RUN=1; shift ;;
        show | check | apply | confirm) [ -z "$command" ] || usage; command="$1"; shift ;;
        *) usage ;;
    esac
done
[ -n "$command" ] || usage
need_root
load_conf
need_tools nft systemd-run
wanted="$(mktemp)"
trap 'rm -f "$wanted"' EXIT

generate() {
    local args=(--ssh-port "$SSH_PORT") net
    for net in $SSH_FROM; do args+=(--ssh-from "$net"); done
    (cd "$release" && as_owner "$release/bin/ro-server" --config "$SERVER_CONFIG" firewall "${args[@]}") > "$wanted" \
        || fail "the rules could not be written from the rows"
    # The same text, read by nftables itself.
    nft -c -f "$wanted" || fail "nftables refuses the rules"
}

loaded() { nft list table inet rizeonline > /dev/null 2>&1; }

case "$command" in
    show) generate; cat "$wanted" ;;
    check)
        generate
        [ -f "$RULES" ] || fail "no rules are installed: firewall.sh apply"
        if ! diff "$RULES" "$wanted"; then
            fail "the installed firewall does not fit the game-server rows (< installed, > wanted): firewall.sh apply"
        fi
        loaded || fail "the rules are installed but not loaded: systemctl status nftables"
        ! systemctl is-active --quiet "$REVERT_UNIT.timer" || fail "new rules wait for their confirmation: firewall.sh confirm"
        grep -E '^[[:space:]]*include[[:space:]]+"/etc/nftables\.d/' /etc/nftables.conf > /dev/null \
            || fail "/etc/nftables.conf does not include /etc/nftables.d/*.nft: after a restart of the machine it would be open"
        say "the firewall opens exactly the sockets of the rows" ;;
    apply)
        generate
        if [ -f "$RULES" ] && diff "$RULES" "$wanted" && loaded; then say "nothing to change"; exit 0; fi
        if [ -f "$RULES" ]; then run cp -p "$RULES" "$BEFORE"
        elif dry; then say "would remember that there were no rules of ours before"
        else printf 'table inet rizeonline\ndelete table inet rizeonline\n' > "$BEFORE"; fi
        run systemctl stop "$REVERT_UNIT.timer" 2> /dev/null || true
        # First the way back, then the change.
        run systemd-run --unit "$REVERT_UNIT" --on-active=120 --timer-property=AccuracySec=1s \
            /bin/sh -c "nft -f $BEFORE && cp -p $BEFORE $RULES"
        run install -D -m 0644 "$wanted" "$RULES"
        run nft -f "$RULES"
        dry && exit 0
        say "loaded for two minutes. Open a NEW SSH connection now and run: firewall.sh confirm"
        say "without it the rules before come back at $(date -d '+120 seconds' '+%H:%M:%S')" ;;
    confirm)
        systemctl is-active --quiet "$REVERT_UNIT.timer" || fail "no new rules wait for a confirmation (the two minutes may be over: apply again)"
        run systemctl stop "$REVERT_UNIT.timer"
        dry || loaded || fail "the rules are not loaded"
        say "the firewall stays as it is now" ;;
esac
