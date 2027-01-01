# Deployment on Linux

How the server comes onto a rented Linux machine (K29, K30, K228 (6)) and how a new release replaces the old
one without losing what players did. **No machine is rented yet: everything here is written and checked by
reading, nothing has run on a machine.** The first run belongs on a virtual machine at home.

If something is broken right now: [runbooks.md](runbooks.md).

## The machine to rent

| Need | Why |
|---|---|
| Flood protection that covers **UDP** and **passes the player's own address on** | the game is UDP. A protection that shows us only its own address turns every limit per address against all players at once |
| Protection always on, or switched on by itself within seconds, for any port | the game uses many ports, among them 443, 1000, 2000 and 7000 |
| Real hardware or cores of our own, not shared ones | the game computes 30 times a second |
| Cores, memory, line | from the load measurement (Phase 8 Tasks 8 and 31); not known yet |
| Two disks mirrored, SSD | the database |
| A console over the web and a rescue system | the way in when SSH is locked |
| Debian 13 or Ubuntu 24.04 (or newer), PostgreSQL 19 from the PostgreSQL project's own package source | the scripts are written for their paths |
| Room on the disk for about 25 times the database | 16 for the backups, the rest for copies during a deployment |

Later, before many players depend on it: a second target for the backups away from this machine (S3, K237). **Until
then a lost disk or machine loses the backups too.**

## Secrets

Names only. No value ever stands in the repository, a log, a chat or on a command line.

| Secret | Lies in | Rights | Kept also by | Changed how | A change breaks |
|---|---|---|---|---|---|
| `RO_DB_URL` of the server | `/etc/rizeonline/server.env` | root, 0600 | nobody; it holds no password | edit, restart | – |
| `RO_DB_URL` of the owner | `/etc/rizeonline/owner.env` | root:rizeonline_owner, 0640 | nobody; no password | edit | – |
| `RO_ADMIN_TOKEN` | `server.env` | root, 0600 | the operator | `openssl rand -hex 32`, restart | tools that use the old one |
| `RO_METRICS_TOKEN` (read-only, for the monitoring) | `server.env`, **and** alone in `/etc/alloy/metrics-token` | root, 0600; alloy, 0400 | the operator | as above, in both places | the graphs until both are the same |
| TLS key of the account web panel (Phase 8 Task 12) | the path of `[panel.tls]`, for example `/etc/rizeonline/certs/panel-key.pem` | root:rizeonline_server, 0640 | the authority that signs it renews it | new certificate, restart | the panel only; the game goes on |
| Telegram bot token of the alarms (K275 (3)) | `/etc/alertmanager/telegram-token` | alertmanager, 0400 | the operator | a new token from the bot's settings, `systemctl reload alertmanager` | the alarms until the file holds the new one |
| `RO_HARDWARE_KEY` (Phase 8 Task 20) | `server.env` | root, 0600 | **the operator, offline** | never without need | every stored machine ban becomes worthless |
| `RO_TOTP_KEY` (K412 (2); at least 32 characters, `openssl rand -hex 32`) | `server.env` | root, 0600 | **the operator, offline** | never without need; absent: the panel offers no 2FA | every stored 2FA secret becomes unreadable: accounts with 2FA on can no longer lock or unlock items until they set it up again (which needs the old code) |
| `RO_PRELOGIN_SALT` (Phase 8 Task 20) | `server.env` | root, 0600 | the operator | with a new client build | the check of the pre-login until it fits again |
| `RO_CHAT_SALT` (K417; the client's salt of the chat and auction sockets' hashes, P9-592) | `server.env` | root, 0600 | the operator | with a new client build; absent: the hash of the auction socket's `pazarItems` is not checked, the session key alone decides (the start says so once) | the auction window of every client until it fits again (each claim is refused as `binding_mismatch`) |
| `RO_SMTP_PASSWORD`, with `RO_SMTP_HOST`, `RO_SMTP_USER` and `RO_MAIL_FROM` (K308 (7), K309 (3): the panel's reset and confirmation mails; read when `[panel] mail` is `"smtp"` (TLS, port 465) or `"smtp-starttls"` (port 587); `RO_SMTP_HOST` may name another port as `host:port`; `RO_MAIL_FROM` is a plain address without a name) | `server.env` | root, 0600 | the operator and the mail provider | at the provider, then edit, restart | the panel's mails until both are the same |
| TLS key of the game | `/etc/rizeonline/certs/server-key.pem` | root:rizeonline_server, 0640 | the operator | new certificate, restart | players whose client does not trust the new certificate |
| SSH keys of people | on their own computers | – | each person | remove the line in `authorized_keys` | – |

**Before the first start: from where the GMs log in** (K234 (4)). `RO_GM_NETWORKS=203.0.113.0/28, 198.51.100.7` in
`server.env` names the networks, for the game and the account web panel; a change needs a restart. It is no secret,
but it names addresses of people, so it stays out of the repository. Without it the list is not enforced: a GM logs
in from everywhere (K305 (1), the user's choice for now). A GM elsewhere gets the answer of a wrong password; `GmLoginRefused` reports it. For a home line whose address
changes, name the provider's network, or let the GMs come in over a VPN or a machine with a fixed address.
Whatever the list says, the session of a GM is bound to the address its login came from (P9-288, K309 (6)): a
stolen session key is refused elsewhere (zone TCP and UDP login, login API, web shop, clan socket), the refusal
ends the GM's session and raises `GmSessionElsewhere`. A GM whose address changes logs in again. A GM behind a
carrier-grade NAT that does not keep one public address per machine, or whose login and game take different
address families (IPv6 to the login, IPv4 to the zone), is refused in the game: let that GM come in over a VPN or a
machine with a fixed address.

Lost or seen by a stranger: change it the same day; [runbooks.md](runbooks.md), "A secret got out".

## A new machine, step by step

As root (`sudo -i`), about two hours. Each step says how to see that it worked.

1. **Access.** Put your SSH key on the machine, log in with it from a second window, only then forbid
   passwords: in `/etc/ssh/sshd_config.d/10-keys.conf` the lines `PasswordAuthentication no`,
   `KbdInteractiveAuthentication no`, `PermitRootLogin prohibit-password`; `systemctl reload ssh`.
   *See:* a login without a key is refused; `sshd -T | grep passwordauth` says `no`.
2. **System.** `apt update && apt full-upgrade`, `unattended-upgrades` for security updates **without
   automatic restarts**, time over NTP. *See:* `timedatectl` says `synchronized: yes`.
3. **Programs.** PostgreSQL 19 as <https://www.postgresql.org/download/> describes, then
   `apt install nftables zstd jq curl tmux`. *See:* `psql --version` says 19.
4. **System users**, without a login shell:
   ```bash
   for u in rizeonline_server rizeonline_owner rizeonline_backup; do
     useradd --system --home-dir /nonexistent --shell /usr/sbin/nologin "$u"; done
   ```
5. **Folders.**
   ```bash
   install -d -m 0755 /opt/rizeonline/releases /etc/rizeonline
   install -d -m 0755 /etc/nftables.d /etc/postgresql/19/main/conf.d
   install -d -m 0750 -g rizeonline_server /etc/rizeonline/certs
   install -d -m 0700 /var/lib/rizeonline/deploy
   install -d -m 0711 /var/backups/rizeonline
   cd /var/backups/rizeonline && install -d -m 0711 work full hourly
   ```
6. **The first release** (made with `scripts/release.sh`, see below). Copy the archive over, then:
   ```bash
   cd /opt/rizeonline/releases && sha256sum -c <id>.tar.zst.sha256
   tar --zstd -xf <id>.tar.zst --no-same-owner && R=/opt/rizeonline/releases/<id>
   ```
   *See:* `cd $R && sha256sum --quiet -c SHA256SUMS` says nothing.
7. **PostgreSQL.**
   ```bash
   install -m 0644 $R/ops/postgresql/rizeonline.conf /etc/postgresql/19/main/conf.d/
   systemctl restart postgresql@19-main
   sudo -u postgres createdb --template=template0 --encoding=UTF8 --locale=C rizeonline
   sudo -u postgres psql -X -d rizeonline -f $R/scripts/db/roles.sql
   ```
   *See:* `sudo -u postgres psql -c 'SHOW data_checksums'` and `… 'SHOW summarize_wal'` both say `on`.
8. **Settings and secrets.** Copy the examples of `$R/ops/etc/` to `/etc/rizeonline/deploy.conf` (0644),
   `server.env` (0600) and `owner.env` (0640, group `rizeonline_owner`) and fill them in. Copy
   `$R/config/production.toml` to `/etc/rizeonline/production.toml` (0644) and change there: the certificate
   paths to `/etc/rizeonline/certs/…` (they stand twice, `[login]` and `[social_tls]`), and `web_shop_dir`
   if the shop is to be open. Put the certificate files there, the key as root:rizeonline_server 0640.
9. **Database content.**
    ```bash
    as_owner() { runuser -u rizeonline_owner -- bash -c 'set -a; . /etc/rizeonline/owner.env; set +a; exec "$@"' _ "$@"; }
    cd $R
    as_owner bin/ro-server --config /etc/rizeonline/production.toml migrate
    as_owner bin/ro-import import --build <client build> --skip-game-server-seed
    as_owner bin/ro-import level-spawner --build <client build>
    as_owner bin/ro-import copy-drops
    ```
    *See:* `schema: behind -> up-to-date`, `rights: given`, `… tables imported`.
10. **Addresses and ports** ([game-servers.md](game-servers.md)): write a rows file with the machine's public
    address and `as_owner bin/ro-import game-server-rows --file rows.toml`. No UDP port from 30000 on.
11. **Kernel and firewall.**
    ```bash
    echo nf_conntrack > /etc/modules-load.d/rizeonline.conf && modprobe nf_conntrack
    install -m 0644 $R/ops/sysctl/90-rizeonline.conf /etc/sysctl.d/ && sysctl --system
    install -D -m 0644 $R/ops/journald/rizeonline.conf /etc/systemd/journald.conf.d/rizeonline.conf
    systemctl restart systemd-journald
    printf '#!/usr/sbin/nft -f\nflush ruleset\ninclude "/etc/nftables.d/*.nft"\n' > /etc/nftables.conf
    systemctl enable --now nftables
    $R/scripts/ops/firewall.sh apply --release $R --dry-run
    $R/scripts/ops/firewall.sh apply --release $R
    ```
    Within two minutes open a **new** SSH connection and run `$R/scripts/ops/firewall.sh confirm`; without it
    the machine opens again by itself. *See:* from outside, `nc -zv <address> 5432` and `9130` do not connect.
12. **Services.**
    ```bash
    cp $R/ops/systemd/* /etc/systemd/system/ && systemctl daemon-reload && systemctl enable ro-server
    ln -s $R /opt/rizeonline/current        # only this once; later deploy.sh does it
    ```
13. **First backup.** `$R/scripts/db/backup.sh full`, then `$R/scripts/db/backup.sh hourly`, then
    `systemctl enable --now rizeonline-backup-full.timer rizeonline-backup-hourly.timer`.
    *See:* both end with `proven:`, and `$R/scripts/db/backup.sh status` has no warning.
    Then the hourly look for gold and items from nowhere, useful also without the monitoring:
    `$R/scripts/db/economy-check.sh check && systemctl enable --now rizeonline-economy-check.timer`.
14. **Restore it once** on another machine ([database-operations.md](database-operations.md), "Drills").
    Without this step the machine is not ready.
15. **Start.** `systemctl start ro-server`, `journalctl -u ro-server -f`. *See:* `login API serving`, then
    log in with the client. `systemd-analyze security ro-server`: write the number down here.
16. **Pull the plug once** while nobody plays (restart the machine from the provider's page): the server must
    come back by itself.

The names of the game's hosts must point at the machine for the players' clients; that is not part of this page
([game-servers.md](game-servers.md)).

## Building a release

On a Linux machine with the same distribution, never on the server: `scripts/release.sh`. It refuses changes
that are in no commit, builds, and writes `release/<id>.tar.zst` with a checksum of every file. Only a commit
whose full CI run was green is deployed. **A release holds the client's data and is published nowhere.**

**Navigation meshes (P9-287).** The release carries `data/navmesh/<build>/` (the `.ronm` files of
`ro-uexport navmesh` and their `manifest.json`, [ro-uexport.md](ro-uexport.md) section 11) beside the ground
heights. Before it builds, `tools/release-navmesh/check.py` checks the folder: the manifest is `ronm` version 1
of the release's build, every file it names lies inside the folder with the size and SHA-256 it names, its
levels are exactly the levels the ground heights' manifest (`data/zones/<build>/manifest.json`) gives
`navmeshTiles` above 0, and no other file is there. When such levels exist and the folder is missing, the
release **fails**; `scripts/release.sh --without-navmesh` builds it without meshes and says so. `RELEASE` records
the outcome in `NAVMESH=`: `<levels> levels, <bytes> bytes`, `none` (no level of the build has a navmesh) or
`missing` (left out by `--without-navmesh`). The client build 2026-12-04 has 33 levels with a navmesh and no
export (its paks are gone, `docs/tools/level-data-17.0.0.md`), so its releases need `--without-navmesh`; the
server reads no navmesh yet (Phase 8 Task 18), so nothing is lost. The checker's tests:
`python3 tools/release-navmesh/test_check.py` (no CI scope runs them; one of them checks the committed export of
2026-12-17).

## A deployment

```bash
tmux                                                        # a broken connection must not cut it off
cd /opt/rizeonline/releases
sha256sum -c <id>.tar.zst.sha256 && tar --zstd -xf <id>.tar.zst --no-same-owner
sudo <id>/scripts/deploy.sh run <id> --dry-run              # every check, no change
sudo <id>/scripts/deploy.sh run <id>
```

It always takes the script of the **new** release. Every line says what it does, and `proven:` what it proved.

| Step | Goes on only if | If it fails |
|---|---|---|
| 0 checks | files, rights, checksums, room on the disk, a proven backup of the last 90 minutes, firewall equal to the rows | nothing happened |
| 1 warning | – | nothing happened |
| 2 stop | the process ended cleanly **and** its log says `persistence drained unsaved=0` | the old server starts again |
| 3 backup | the copy of the database has the same figures as the database; an incremental backup was made, and what it gives back has them too | the old server starts again |
| 4 change | schema up to date, import equal to its source, nobody's gold, Cash or items changed, or exactly as approved | back |
| 5 start closed | the new process says `closed`: only the admin API listens | back |
| 6 health | a character loaded and saved (and taken back), its points saved as differences and read back ([crash-safety.md](../phase-8/crash-safety.md) section 6), ports free, certificates readable, firewall equal | back |
| **7 open** | you type `open` | **no way back, only forward** |

**What "back" is.** The copy of step 3 becomes the database again (two names change places), its figures are
compared, the old release starts. The state that failed stays as `rizeonline_failed_<time>` to look into. The
script does it by itself, also after Ctrl+C or a broken connection. After a power cut: `deploy.sh status`, then
`deploy.sh back`. Until then every start of the server comes up closed. Going back restores the copy even when
the release carried no migration: the import changed tables too.

**Why there is none after step 7.** Players have played on the new state. The copy does not know that; putting
it back would take it from them. A fault is then repaired with a new release.

The copy costs the size of the database on the disk. Delete it when the release has proven itself
(`deploy.sh status` lists them).

### A release that changes what players own

Only when the expected difference was written down and approved by the user beforehand (K237 (4)):
`ops/expected-changes/README.md` says how. Then `deploy.sh run <id> --expected-change <name>`. The script works out
from the approved file what every account, character and item must be afterwards, shows it in figures, and accepts
exactly that. More, less, or nothing at all: it goes back. Without the option any difference goes back.

### When a release changes the service

`deploy.sh` warns when `ops/systemd/ro-server.service` differs from the installed file. Before the deployment:
`cp <release>/ops/systemd/ro-server.service /etc/systemd/system/ && systemctl daemon-reload`. It counts from the
next start. The same by hand for `ops/sysctl`, `ops/postgresql`, `ops/journald` and `ops/monitoring`; read what changed.

## The admin API from outside

It listens on the machine itself only; production refuses anything else (G-P8-02). Through SSH:
`ssh -L 9130:127.0.0.1:9130 <machine>`, then `http://127.0.0.1:9130/health` on your own computer.
Every call bears the token, from the machine itself too (K397 (4)): `Authorization: Bearer $RO_ADMIN_TOKEN`.
The server does not start without `RO_ADMIN_TOKEN`; the tokenless local use of a development server is the
setting `admin.loopback_without_token`, which production refuses.

| Command (`POST /cmd/<name>`) | Answer |
|---|---|
| `server_state` | `closed`, `opening` or `open`, and the process id |
| `self_check` | only while closed: loads and saves a character (its points too, as differences) in a transaction that is taken back, tries ports and certificates |
| `open_listeners` | opens a closed server |

While the server runs, `reload_content` reads the content again from the database: changed values count from the
next tick, for everybody. It refuses, and changes nothing, when items, skills or NPCs are gone, when the shop's
products differ or when the content is of another client build: that takes a deployment.

`setting <key> <true|false>` changes one row of `game.server_settings` that the running server follows:
`auto_register` (with the next login) and `test_shop_open` (in every instance at once; it cannot be opened where the
configuration closes it, as in production). Every other key needs a restart.

`captcha <character> <kind>` makes a player solve a captcha within two minutes (kind 1 to 5; 3 also stops upgrades
meanwhile). Unsolved, the player is disconnected in the ordinary way. **A solved one proves little:** the client checks
its own answer. Both are written to the history of the account.

The content editor (`[editor]`, [content-editor.md](../phase-8/content-editor.md)) changes single values from a browser,
through `ssh -L 9132:127.0.0.1:9132 <machine>`.

Every load, at the start and with this command, lays the values GMs edited (`content.imported_value_override`) over
the imported ones. An edit that no longer fits or that breaks a rule is set aside: the imported value applies, an
error line names the edit and the rule, and the answer of the command lists it under `set_aside`. It never keeps
the server from starting. A fault of the imported tables still does.

`RO_MAINTENANCE=true` starts a server closed; `deploy.sh` writes it into
`/var/lib/rizeonline/deploy/maintenance.env` and takes it away after the opening.

## The firewall

`scripts/ops/firewall.sh` writes the rules from the enabled rows of `game.game_server_listener` and
`game.game_server_zone_endpoint`; there is no list to keep by hand. Everything else is closed. After changing
rows: `firewall.sh apply`, then `confirm` from a new connection, then restart the server. The limits per address
follow from the server's own settings (`players_per_address` in `[limits]` and the datagrams of one player in
`[zone_endpoint_limits]`), so they are never below them: with 100 players behind one address 1,000 new connections at
once and 50 a second after that, 24,000 datagrams a second. After changing one of the two: `firewall.sh apply`.
