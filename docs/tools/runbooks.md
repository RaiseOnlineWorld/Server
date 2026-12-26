# Runbooks: what to do when something breaks

For the person who is woken at night. Read the box, then the one page you need.

> 1. **Breathe. A server that is down loses nothing.** Players lose something only when somebody puts an old
>    database back, deletes something, or lets them play on a broken state.
> 2. **Never** put a backup back over the running database. **Never** delete or rename a database, a WAL file or a
>    folder under `/var/lib/postgresql` "to make room". **Never** stop PostgreSQL with `kill -9`.
> 3. Not sure? Close the server (`systemctl stop ro-server`) and wait for daylight.
> 4. Write down what you do and when.

Everything runs as root (`sudo -i`). `D=/opt/rizeonline/current/scripts`.

**First look, always:**

```bash
$D/deploy.sh status                                    # what runs, is a deployment unfinished
systemctl status ro-server postgresql@19-main nftables
journalctl -u ro-server -n 80 -o cat                   # the last lines of the server
df -h / /var/lib/postgresql /var/backups; free -h
$D/db/backup.sh status
```

## The server does not start

The last lines of the journal name the reason; the server says it in words.

| It says | Do |
|---|---|
| `Start request repeated too quickly` | it ended five times in ten minutes. Find the reason above that line first, then `systemctl reset-failed ro-server; systemctl start ro-server` |
| `closed for maintenance` | it runs, closed. An unfinished deployment: `$D/deploy.sh status`, then `$D/deploy.sh back` |
| `database schema is not up to date` … `Behind` | a release was started by hand without its migration. Deploy it with `deploy.sh` |
| … `Ahead` | an old release on a newer database. Start the release that belongs to it (`status` lists the last steps); never change the database to fit |
| `hold no import of build` | the import of this release did not run. Deploy it with `deploy.sh` |
| `database connection failed` | PostgreSQL is down: next page |
| `production needs … from the environment` | `/etc/rizeonline/server.env` is missing something |
| `is already in use` | another process holds the port: `ss -tulpn \| grep <port>`. Two servers? Stop the one that is not the service |
| `Permission denied` on a port below 1024 | the installed service file lacks the capability: compare it with the release's |
| certificate or key `unreadable` | `ls -l /etc/rizeonline/certs`; the key belongs to root:rizeonline_server, 0640 |
| `panicked` | a fault in the program. If it comes back at once after each start, keep it down and call whoever writes the program, with the journal |

## PostgreSQL is down

`journalctl -u postgresql@19-main -n 80`, `/var/log/postgresql/`.

- **Disk full:** next page. **Out of memory:** `journalctl -k | grep -i oom`, then start it again.
- After a crash it repairs itself on the start; that can take minutes. Let it.
- `could not read block`, `invalid page`, `checksum`: the disk is damaged. **Stop everything, change nothing.** Copy
  `/var/lib/postgresql` **and `/var/backups/rizeonline`** to another machine at once if they can still be read: the
  backups lie on the same disk. Then "The database is damaged".
- Meanwhile the game server keeps what was played in memory and saves when the database is back. After one minute
  nobody can log in, after five all players are moved out with a notice (K234 (3)); both end by themselves. Do not restart the
  game server while PostgreSQL is down: that memory would be gone.

## The database's disk is full

PostgreSQL stops itself before it writes anything wrong. Nothing is damaged.

1. What fills it? `du -xh --max-depth=2 /var/lib/postgresql /var/backups/rizeonline | sort -h | tail`
2. `pg_wal` is large: a backup is running or hangs (`systemctl status rizeonline-backup-full rizeonline-backup-hourly`;
   stopping that service is safe). **Never delete anything in `pg_wal`.**
3. Room that may be made, in this order: old releases and archives in `/opt/rizeonline/releases` (not `current`, not
   the one before); databases `rizeonline_failed_…` and `rizeonline_before_…` of deployments long finished
   (`sudo -u postgres dropdb <name>`; read the name twice); `journalctl --vacuum-size=500M`; backups
   named `*.failed`, `backup.sh prune`, then a smaller `KEEP_FULL_DAYS` in `deploy.conf` and `prune` again. Never the
   newest full copy and what is built on it.
4. `systemctl start postgresql@19-main`, wait for `ready to accept connections`, then `systemctl restart ro-server`
   if it ended.

## A flood (attack)

Signs: many players thrown out at once, the ping of all rises, `nft list table inet rizeonline | grep counter` grows
by the second.

1. Is it the line or the machine? `ip -s link` twice, ten seconds apart. More than the line carries: only the
   provider can help. Open a ticket / switch their protection on, name **UDP**, the address and the ports.
2. Players still come in: leave everything as it is.
3. One or few sources (`nft list set inet rizeonline udp_rate4` and `tcp_new4` show who sends):
   `nft insert rule inet rizeonline input ip saddr <address> drop` (`insert` puts it before the others). It is gone
   after the next `firewall.sh apply`. Do not block whole countries or a provider: thousands of players share addresses.
4. Do not lower the limits in a hurry: they then hit players behind one shared address.
5. The server itself ends under it (`panicked`): that is a fault, not only a flood. Save the journal; call whoever
   writes the program.

## A deployment failed and did not come back

`deploy.sh` said `GOING BACK FAILED`, or the machine went off in the middle. The server is closed or down, nobody was
let in, both states exist.

1. `$D/deploy.sh status`: the phase and the names of the databases.
2. Remove the reason (disk, PostgreSQL), then `$D/deploy.sh back`. It can be run again as often as needed.
   If `current` points at a broken release, use the script of the new release:
   `/opt/rizeonline/releases/<id>/scripts/deploy.sh back`.
3. By hand only when the script cannot, and only this: the database to play on must be the one named
   `rizeonline_before_<time>`. It must end up being called `rizeonline`; whatever has that name now is first renamed to
   `rizeonline_failed_<time>`. Nothing is deleted. Then `roles.sql`, `verify-backup.sh figures` and `compare` with
   `/var/lib/rizeonline/deploy/<time>.before`, the link `current` to the old release, remove
   `maintenance.env` and `state` in `/var/lib/rizeonline/deploy`, start.

## A wrong migration

- **Before the opening** (step 7): `deploy.sh` goes back by itself. Repair the migration as a **new file**; the
  failed one never counted, so there it may still be edited.
- **After the opening:** next page. An applied migration file is never edited: write another one that puts it right.

## The new release is open and broken

Players have played on it. **The copy `rizeonline_before_…` is not a way back any more.**

1. Bad enough to close? Items or gold multiply, characters disappear: **yes, at once** (`systemctl stop ro-server`;
   everybody is saved). A wrong text, a broken quest: no.
2. Make a full copy before any repair: `$D/db/backup.sh full`.
3. `deploy.sh` said this itself (exit code 3)? The next start then comes up closed. If the server is good after all:
   start it, `self_check`, `open_listeners`, then remove `/var/lib/rizeonline/deploy/maintenance.env`.
4. The repair is a new release through `deploy.sh`. An old binary on the new database refuses to start, and that is
   right.
5. The data itself is damaged (a migration or a fault wrote nonsense): stop, keep it closed, and wake whoever decides.
   The choices are to repair the rows, with the economy log and the copy as a reference, or to go back to an hourly
   backup ("The database is damaged") and lose what was played after it. Only the owner of the game decides that, with
   the hours and the players named beforehand.

## The database is damaged

It does not start, or its content is nonsense, and the machine and the backups are there. **Up to about one hour of play
is lost**: everything since the last hourly backup.

1. `systemctl stop ro-server rizeonline-backup-full.timer rizeonline-backup-hourly.timer`.
2. `ls -d /var/backups/rizeonline/*/*/COMPLETE`: the newest one from **before** the damage. Say aloud how old it is.
3. `$D/db/restore.sh --backup /var/backups/rizeonline/hourly/<time> --into /var/lib/postgresql/19/restored`, first with
   `--dry-run`. It proves the result and shows what players own in it.
4. `systemctl stop postgresql@19-main`. Two names change places, **nothing is deleted**:
   `cd /var/lib/postgresql/19 && mv main main.damaged && mv restored main`.
5. `systemctl start postgresql@19-main`, then `sudo -u postgres psql -X -d rizeonline -f $D/db/roles.sql`.
6. `$D/db/economy-check.sh forget`: the last check knew the newer state and would raise a false alarm.
   Start the release that ran at the time of the backup; `ro-server` refuses a database that does not fit it.
7. Log in with the client, look at a character. `$D/db/backup.sh full`, then start the two timers again.
8. Tell the players which minutes are gone. Keep `main.damaged` until everybody is sure.

## The machine is lost

**As long as the backups lie only on the machine itself, a lost disk or machine loses them too.** A second target (S3)
is planned (K237). Until then this page depends on getting the old disk back.

1. The provider's console and rescue system first. In the rescue system the disk can often still be read: copy
   `/var/backups/rizeonline`, `/etc/rizeonline` and `/var/lib/postgresql` to another machine **before** anything else.
   Ask the provider not to wipe or replace the disks.
2. Broken into? Do not bring it back; page "A secret got out" as well.
3. A new machine: steps 1 to 7 of [deployment.md](deployment.md).
4. Files and secrets from the newest full copy: `zstd -dc full/<time>/files.tar.zst | tar -C / -xf -`.
5. The database as in "The database is damaged", from step 3; the saved `full/` and `hourly/` lie side by side.
6. The release that ran before (its archive lies where it was built), then steps 10 to 16. The rows still hold the old
   public address: change `advertised_ip`, and point the names at the new machine.
7. Before opening: `RO_MAINTENANCE=true` in `/var/lib/rizeonline/deploy/maintenance.env`, start, `self_check`, then
   `open_listeners` and remove the file.

Nothing readable anywhere: what players did is gone. The game can start again only empty. That is what a second target
is for.

## One character breaks its channel

A channel ended by a fault twice within half an hour while it worked for the same character. That character cannot
enter any more; everybody else can.

1. `POST /cmd/held_characters` lists them. Save the log lines before each `instance panicked`: they say what the
   character did.
2. The channel itself stays closed until the server is restarted (`ChannelCrashed`). Announce it and restart at a quiet
   time. **A restart also lets the character in again**, so the fault should be known by then.
3. The fault is repaired, or it was something else: `POST /cmd/release_character` with the character's number.

## A character or item is wrong, or somebody has too much

1. Do not close the server for one player.
2. Look first: `game.economy_log` holds every exchange with gold, items and Cash (reason, amount, serial number,
   counterpart). A serial number that exists twice is impossible in the tables; equal items with different numbers show
   how they were made.
3. **The same trick used by several players** (a dupe): stop the server, save the journal and `backup.sh full`, find the
   time of the first case in the log. Taking things away again is decided by the owner of the game, from a list of names,
   serial numbers and amounts, and is itself done through commands that write into the log, never by editing rows
   in the running game.

## A GM account was taken over

1. `POST /cmd/authority` with the login name and `1` (an ordinary player), then `POST /cmd/kick` with the character.
   The new value counts from the next login, so the kick is part of it.
2. What did it do? `journalctl -u ro-server | grep -E 'GM (command|panel)'` with the character's id; items and gold in
   the economy log.
3. A new password for the account, then the authority back. Did the password come from this machine? Then the next page.

## A secret got out, or a stranger was on the machine

- **A secret was seen:** change it by the table in [deployment.md](deployment.md), the same day. The admin token alone
  opens nothing from outside; a stranger with the TLS key can pose as our server.
- **A stranger was on it:** `systemctl stop ro-server`; take the network away from the provider's page; do **not**
  repair it. New machine as under "The machine is lost", from a backup **before** the break-in, **every** secret new,
  every person's SSH key checked. Player passwords are stored as Argon2id hashes; tell the players all the same.
- Somebody could read `/var/backups/rizeonline`: that holds every secret and the whole database. Treat it as if they had
  been on the machine.

## The backups are not in order

| `backup.sh status` says | Do |
|---|---|
| no proven backup in the last 90 minutes | `journalctl -u rizeonline-backup-hourly -n 50`; usually room on the disk. Then `backup.sh hourly` by hand |
| the full copy is too old | `journalctl -u rizeonline-backup-full -n 50`, then `backup.sh full` |
| backups failed their proof (`*.failed`) | **take it seriously:** the disk or the memory may be going. `journalctl -k \| grep -iE 'error\|ata\|nvme'`, `smartctl -a`. Make a full copy at once and carry it to another machine by hand |

No deployment while this is open; `deploy.sh` refuses it anyway.
