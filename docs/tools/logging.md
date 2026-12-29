# Reading the server logs

The logging standard is K95; the binding rules are R-LOG-1..9 in
`docs/rules/code-and-architecture-rules.md` (section 8). This page is the operator view.

## Where the lines go

| Output | Format | Configured by |
|---|---|---|
| Console (stdout) | human pattern, level coloured on a terminal | `log.console` (default `true`) |
| File `log.dir/ro-server.log.<YYYY-MM-DD>` | JSON lines (`json`, required in production) or the human pattern (`human`, development only) | `log.file_format` (default `json`), `log.max_files` (default 7 daily files; 0 keeps all), `log.max_mib_per_day` (default 1024) |
| In-memory ring | human pattern without colour | `log.ring_lines` (default 1000, 0 = off, max 100 000) |

**The day's limit (Phase 8 Task 4).** Once the lines of a day have reached `log.max_mib_per_day`, only
`error` lines are written to the file, and one line says so; at twice the limit nothing more is written
until the next day. The console, the ring and the metrics go on; `ro_log_lines_dropped_total` counts what
is left out. The count starts anew when the server restarts.

**Violations of a connection** (zone endpoints) are all counted, but each kind writes at most one line in
60 seconds per connection, with the number of `repeats` since; connections that have not logged in share
one such log per endpoint.

**Violations of a player** (the instance, and the flood check of a zone UDP link; G-P8-34) are all counted
and all go to the rules, but each player and kind writes at most one `violation` (or `move refused`) line
in 60 seconds. The rest of that minute becomes one `violations repeated` line when the minute is over,
with their `count`, the highest `severity` and the `last` detail. A flood of one player and kind thus
writes two lines a minute; `ro_violations_total{kind}` shows how many there were.

All three use the minimum level `log.level` (`trace`, `debug`, `info`, `warn`, `error`).

A fourth output, the development wire log, is separate from these three: its own file, no level,
never the console or the ring (section "The wire log" below).

## The human pattern

```text
[2026-12-08 10:11:12.345] [info] [main] boot: ro-server running (mode=development, config=config/development.toml). Ctrl+C to stop.
[2026-12-08 10:11:12.346] [warn] [ro-admin] admin: admin request refused (logged at powers of two) peer=203.0.113.9 reason="forbidden"
[2026-12-08 10:15:40.002] [info] [main] shutdown: closing the database pool
```

`[local time] [level] [thread] subsystem: message key=value … [span{fields} > …]`. The subsystem
prefixes (`boot`, `shutdown`, `admin`, `db`, `content`, `login`, `zone`, `tcp`, `udp`, `proto`,
`script`, `social`, `zlib`, `util`) are listed in R-LOG-3; a line from a library outside the
workspace shows that crate's name (`sqlx:`).

## The JSON file

One object per line:

```json
{"ts":"2026-12-08T10:11:12.346+03:00","level":"warn","thread":"ro-admin","subsystem":"admin","msg":"admin request refused (logged at powers of two)","fields":{"peer":"203.0.113.9","reason":"forbidden"}}
```

A `spans` array is added when the event happened inside spans. Useful filters (with `jq`, or
`ConvertFrom-Json` in PowerShell):

```text
jq -c 'select(.level == "error" or .level == "warn")' logs/ro-server.log.2026-12-08
jq -c 'select(.subsystem == "zone" and .fields.instance_id == 3)' logs/ro-server.log.2026-12-08
Get-Content logs\ro-server.log.2026-12-08 | ConvertFrom-Json | Where-Object subsystem -eq 'db'
```

## `GET /logs/tail` (admin API)

The last lines of the ring, newest last. Loopback only: any other peer gets 403, even with the
admin token.

```text
curl "http://127.0.0.1:9130/logs/tail?n=50"
Invoke-RestMethod "http://127.0.0.1:9130/logs/tail?n=50" | Select-Object -ExpandProperty lines
```

Answer: `{"enabled":true,"count":<k>,"lines":["…", …]}`. `n` defaults to 200 and is capped at
5000; a non-numeric `n` is 400. With `log.ring_lines = 0` the answer is
`{"enabled":false,"count":0,"lines":[]}`.

## The wire log (development only)

`log.wire_dump = true` (default `false`) writes one line for every message the server receives or
sends whose implementation matrix record (K112, `docs/protocol/implementation-matrix.md`) is not
`implemented`, and for every c2s zone TCP frame the server refuses because it does not decode, to
reverse engineer unknown payloads from live traffic (plan Task 41, G-Q-63). The server
refuses the key in production at boot. How to run an experiment: [wire-dump.md](wire-dump.md).

| Key | Default | Meaning |
|---|---|---|
| `log.wire_dump` | `false` | the switch; development only |
| `log.wire_dump_lines_per_minute` | `60` | the most lines per connection and record in one minute (at least 1) |

- **File:** `log.dir/wire.log.<YYYY-MM-DD>` of the local day (a new file from the first line after local
  midnight on; the main file changes at midnight UTC), `log.max_files` kept. A thread of its own (`ro-wire-dump`) writes it; the sessions hand it the raw bytes through
  a bounded channel (4096 events) and never wait: a full channel drops the event and counts it.
- **What:** zone TCP messages (c2s from the logged-in connection, s2c from the instance), UDP RPCs on
  the actor and on sub-objects (both directions, with the outcome `handled`, `not_served` or
  `refused`), NMT control messages, Socket.IO events (c2s, rejected payloads, s2c replies).
- **Refused zone TCP frames (G-Q-63):** a c2s frame of the logged-in connection that does not decode
  (an opcode or sub-opcode the catalog has no layout for, a known message without a codec, or a
  known message whose bytes are malformed) is written as `outcome=refused` with its plaintext
  payload (decrypted, or inflated from the compression envelope), whatever its record's state: the
  server could not serve these bytes. The line carries `opcode`, `sub` (the byte after the opcode),
  `len`, `decode_error` and `hex`. Nothing is decoded to find the record: it is named when exactly
  one catalog layout has the payload's opcode, direction and sub-opcode, and is `rec=?` when none
  or several (`when` layouts) do. The violation and the drop or close stay as without the log.
  Example (asserted by `ro-protocol::wire_dump
  a_refused_frame_of_an_unknown_sub_opcode_is_written_with_its_bytes`):
  `[TCP-IN rec=? impl=unknown phase=? peer=char:42 outcome=refused opcode=0x05 sub=0x03 len=4 decode_error=no layout for opcode 0x05, sub-opcode Some(3), c2s hex=0503aabb]`.
- **Refused UDP control messages (G-Q-64):** a received NMT message that does not decode (an
  index outside the catalog, a message without a codec, truncated or malformed parameters) is
  written as `NMT-IN outcome=refused` with the control bunch's bits from its index byte on
  (`index`, `name`, `bits`, `len`, `decode_error`, `hex`), on an attached link and on a link still
  in its NMT login (`peer=link:<link id>`, the endpoint's link id; the handshake's own messages are
  implemented records and are not written). A record with a `secret` field (NMT_Login) gets no
  `hex`. The link closes as without the log. Asserted by `ro-protocol::wire_dump
  a_control_message_that_did_not_decode_is_written_refused_with_its_bytes`.
- **Throttle:** a connection and record write at most `log.wire_dump_lines_per_minute` lines in a
  one-minute window; the rest of the window is reported in one line
  `[WIRE-SUPPRESSED rec=<id> peer=<peer> count=<k>]` when it ends (the writer checks ended windows,
  reports dropped events and flushes once per second). A message without a known record counts by
  what is known of it (`?:sub:<object name>:<checksum>`, `?:sio:<service>.<event>`,
  `?:tcp:<opcode>`, or `?:tcp:<opcode>:<sub-opcode>` for an opcode with sub-opcodes in that
  direction). Dropped events are reported as `[WIRE-DROPPED count=<k>]`.
- **Caps (K123):** at most 64 KiB of one message (and of one `u8` array parameter) is written as hex,
  and at most 64 KiB of one Socket.IO JSON text; a longer one ends with `hex_cut=true` /
  `json_cut=true`, and `len` is always the full length. Together with the throttle these are the
  only volume controls; they do not depend on what the content is.
- **Full payload (K120):** the log exists to see unknown packets, so it writes the full payload of
  every message it records, IN and OUT, whether its record is known or not: `hex=` for TCP, RPC and
  NMT, `json=` for Socket.IO (an RPC index, TCP opcode or Socket.IO event outside the catalog
  included; `sensitive` data such as hardware ids, IP or wallet too). Nothing is held back for other
  players. It stays development-only (refused in production, never on the console).
- **Secrets (R-SEC-1):** the only redaction: a record with a field marked `secret` (catalog, Task
  39c: passwords, session keys, tokens, tickets) never gets `hex=`; its line says `redacted=true`
  and carries `len` and the decoded parameters with every marked member as `<redacted>`. A refused
  TCP frame gets no `hex=` when any layout of its opcode, direction and sub-opcode has such a field
  (a malformed c2s 0x01 login holds the session key; fail closed). The JSON
  of a Socket.IO event keeps all keys, but the value of a key that is a secret mark (`password`,
  `token`, `sessionKey`/`session_key`, `ticket`, `TKN`, `GUID`, `hash`; case-insensitive), at any
  depth and everything below it, becomes `"<redacted:len>"` (the key match is by part of the name, so
  an unmarked key such as `ticketCount` is scrubbed too; a test keeps the list covering every
  Socket.IO `secret` mark of the catalog). A Socket.IO line whose JSON was scrubbed ends with
  `redacted=true` after the JSON, like the byte carriers. The scrubbed JSON is parsed and written
  again, so it is not the original text: keys come out sorted and numbers normalized (`len` is the
  original size). The normal logs keep their redaction.
- **Socket.IO opening requests:** every Socket.IO socket (chat, auction, clan, subevent, game
  events) gets one `SIO-UPGRADE` line when it connects: the request method, the request target
  (path and query, as received) and every request header, names and values, in order. Only the
  values of the handshake query keys the catalog marks `secret` for the service (`GUID` and `TKN` of
  chat+auction, `session_key` of clan, …; every value for a service the catalog does not name)
  become `<redacted:len>`, and the line then says `redacted=true` before the target; headers are
  written in full (the client's identity token is looked for there, Phase 2 Task 18). The whole
  line is at most 64 KiB (K123): a longer one is cut and ends with `line_cut=true`.
- **Outcomes:** a TCP IN line says `received`: the reader handed the message to the instance, which
  serves it or drops it as not served (the line does not know which); or `refused`: the frame did
  not decode (above). A TCP OUT line is written
  after the queue took the message (`sent`) or did not / the message has no frame kind (`dropped`).
  A Socket.IO payload that is not valid JSON never reaches a handler (the Socket.IO parser refuses
  the packet), so there is no raw text to write.
- **Not written:** the NMT handshake before the UDP session (`udp_login`, gap list G-Q-64); the zone
  TCP login and the frames before it; a c2s TCP frame refused before the decoder (a plain frame other
  than the compression envelope, an envelope inside a cipher frame, an envelope that does not
  inflate, a frame over the rate limit or over `max_payload_len`).

Line format: the local time, then `[<CARRIER>-<IN|OUT> rec=<record id> impl=<none|stub> phase=<n>
peer=<char:<id>|sid:<socket id>|link:<udp link id>> outcome=<…> …]`. Carriers: `TCP` (`opcode`, `sub`, `len`,
`params`, `hex` of the plaintext payload), `RPC` (`class`, `object=actor|sub_object|
unresolved_sub_object`, `idx` (field index), `name`, `bits`, `len`, `params`, `hex` of the
parameter bits, LSB first), `NMT` (`index`, `name`, `bits`, `len`, `params`, `hex`), `SIO`
(`service`, `event`, `len`, `json` or `params`). The opening request of a Socket.IO socket has its
own form: `[SIO-UPGRADE peer=sid:<socket id> service=<service> method=<method> [redacted=true]
target=<path?query> headers=[["<name>","<value>"],…]]`. RPC parameters: a `u8` array as
`ByteProperty[<count>]:<hex>`, another array as `<element property>[<count>]` (`StructProperty`,
`StrProperty`, …, from the catalog type), an array that was not sent as `absent`, any other value
as its `Debug` text (`Some(…)`, or `None` when it was not sent).

```text
2026-12-10 14:02:11.481 [RPC-IN rec=rpc:MMOPlayerController_C.AntiCheatMessageToClient impl=none phase=11 peer=char:42 outcome=not_served class=MMOPlayerController_C object=actor idx=95 name=AntiCheatMessageToClient bits=49 len=7 params={Message=ByteProperty[4]:deadbeef} hex=0900bc5b7ddf01]:deadbeef} hex=0900bc5b7ddf01]
2026-12-10 14:02:11.513 [RPC-OUT rec=rpc:ModularPlayerCharacter_C.ChatWhoResponse impl=none phase=11 peer=char:42 outcome=sent class=ModularPlayerCharacter_C object=actor idx=129 name=ChatWhoResponse bits=1 len=1 params={NumberOfPlayers=None} hex=00]
```

Grep one RPC or one record:

```text
grep "name=AntiCheatMessageToServer" logs/wire.log.2026-12-10
Select-String -Path logs\wire.log.* -Pattern "rec=rpc:MMOPlayerController_C.AntiCheatMessageToServer"
Select-String -Path logs\wire.log.* -Pattern "\[SIO-IN .* outcome=refused"
Select-String -Path logs\wire.log.* -Pattern "\[SIO-UPGRADE .* service=chat_auction"
```

## Boot and shutdown

A successful boot ends with the banner `boot: ro-server running (mode=…, config=…). Ctrl+C to stop.`
A failed boot logs `boot: boot failed error=…` (when logging was already up) and the process also
prints the error to stderr. Ctrl+C, Ctrl+Break, closing the console window, a system shutdown (Windows),
SIGTERM (Linux) and the admin command `POST /cmd/shutdown` all take the one shutdown path (K94 P8); a
second request is logged and changes nothing. A task the server cannot run without (World, the
persistence writer, the login API, the side services, a zone endpoint) that ends by itself takes the
same path: `shutdown: a task the server cannot run without ended by itself` at `error`, one line for
each such task that has ended, with how it ended and the text of a panic (an instance that panics is closed by World and the server runs on,
K41). It logs its steps under `shutdown:`: ending the events that end with the server → stop accepting
(login, zone endpoints, side services) → finishing the running changes of clans, market and friend
lists → stopping the instances (their players' final saves) →
draining the persistence queue → `persistence drained` → `world stopped` → stopping the admin API →
closing the database pools → `shutdown complete`. Every character whose save was not committed is
named at `error`, once: a player of an instance that did not stop in time is named after the drain,
unless the writer reports its final save committed during the drain (the instance stopped late,
G-P8-28) or named it itself.

Every step is bounded: the whole shutdown takes at most `persistence.drain_deadline_s` + 50 s (80 s
with the committed configuration; `ro_server::shutdown::WORST_CASE_FIXED`, 5 s of it for the events
that end with the server (Phase 7 Task 5), 5 s for World to name the open rooms (Phase 7 Task 4a), 5 s for the owners of clans, market and friends to finish and
5 s for World to name the players of an instance that did not stop). Set a service manager's
stop timeout above it (systemd's default `TimeoutStopSec` is 90 s). On Windows a console close or a
system shutdown leaves the process only a few seconds; a longer drain is cut by the system. The
process exits with an error when a save was lost (`unsaved` > 0 or the writer was gone) or when a task
ended by itself, so a service manager set to restart on failure starts it again.

With `RO_MAINTENANCE=true` the boot stops before any public listener with `boot: closed for maintenance …`
(`warn`) and goes on at the admin command `open_listeners` ([deployment.md](deployment.md)). The deployment
reads three lines of this log as proof: `persistence drained unsaved=0`, `shutdown complete` and `login API
serving`. Whoever changes one of them changes `scripts/deploy.sh` too.

## Non-ASCII text on Windows

The console shows UTF-8 text (Turkish characters, player names) correctly without `chcp 65001`:
Rust writes to the console in UTF-16. Redirected output and the files are UTF-8.
