# Phase-11 capture → content inventory (RiseOnline pcaps)

Built 2026-12-30 by sweeping `C:\riseonlinepoc\captures\*.pcapng` (26 pcapng).
Method per capture: `tshark -q -z conv,tcp` / `conv,udp` for endpoints, then
`node scripts/decode-official-session.js <pcap> <ip:port ...>` to decrypt the
custom zone-TCP (XOR mixer, per-session nonce auto-pulled from each stream's
`0x78` LOGIN_SUB_TUNNEL). `session-keys-*` files were never opened.

Histograms below = **full-stream top s2c opcodes** (the decoder prints top-20 of
the whole stream, more useful than first-200). All IP addresses are redacted to
host tokens (official server = `<off>` net, LAN client = `<lan>` net, loopback =
`<lo>`); opcodes/ports/zone-names are fine to show.

## Host-token legend (IPs redacted)

| token | role | ports | zone / notes |
|---|---|---|---|
| `H_LOGIN` | native MMO socket + web (`<off>` hosts) | TCP 2096/2097 (AES native socket), 8443/8444 (HTTPS web/gamepanel) | login / account / char-select / social bootstrap. **Not zone-decodable** (native AES + TLS). |
| `Z1` | official zone host | TCP 27000 (ch1) / 27003 (ch4), UDP 7000 | **Dorion** (`0x35`="Dorion 12" / "Dorion 42") |
| `Z2` | official zone host | TCP 21000 / 21002 / 22000, UDP 1002 | 21000=**Protean Kingdom ch1**, 21002=**Protean Kingdom ch3**, 22000=**Lunaskar Kingdom** |
| `Z3` | official zone host | TCP 23000 | **Haddar Highlands** ("Haddar Lighlands 1") — big grind zone |
| `Z4` | official zone host | TCP 26000 | **Death Valley** ("Death Valley 12") |
| `Z5` | official zone host | TCP 35000 | **LandOfDespair** ("LandOfDespair-15000") |
| `Z6` | official zone host | TCP 38501 | **SnowWar** event instance ("SnowWar-18501") |
| `Zp` | official zone host (older sessions) | TCP 27000/27001 (Dorion ch1/ch2), 22000 (Lunaskar) | phase3 / session1-3 captures |
| `<lo>` | loopback (LAN proxy) | 2096/8443 proxied login, 5432 postgres (server DB), 22000 = local-emu zone ("RISEEMU1") | proxy/full-proxy only |
| `3P` | 3rd-party (voice/AC), NOT the game | UDP ~21116, high-port TCP | ignore (non-game traffic) |

Zone-TCP opcode cheat (memory + these decodes): `0x02`=actor/pos delta (move,
zone-walk), `0x19`/`0x18`=skill cast/result (combat), `0x14`=target HP/death
delta, `0x15`/`0x34`=state/aggro, `0x21`=drop/exp-on-kill, `0x26`=combat aux,
`0x27`=chat, `0x12`=inventory/equipment init blocks, `0x04`/`0x08`/`0x09`=actor
spawn/appearance, `0x23`=stat/buff updates, `0x35`=ZoneInfo (zone name),
`0x78`=sub-tunnel handshake, `0x80`/`0x82`=ack/notify. **No `0x6x` pazar opcodes
appear in any current capture's zone-TCP** (see market note below).

## Inventory

| capture | ~size | decodes on | zone / proto | top s2c opcodes | gameplay guess |
|---|---|---|---|---|---|
| `official-drop-20261222_…183814` | 14 MB | `Z1`:27000 (stream 89) | Dorion | 0x02:66k 0x19:1315 0x18:908 0x21:559 0x15:541 0x34:238 0x26:178 0x27:68 | **combat + loot/drops** (long Dorion grind). UDP here is only 3P. |
| `official-drop-udp-20261222_…195430` | 0.9 MB | — (UDP only) | `Z1`:7000 UDP, 4519 pkts | n/a (UDP RPCs) | **UDP zone RPC loot/pet/exp** (Dorion). Use `pcap-rpc-tally.js`; no TCP. |
| `official-drop-udpmine-20261222_…200154` | 42 KB | — | LAN multicast (HASP :1947) only | — | **empty of game data** |
| `official-drop-all-20261222_…200912` | 30 MB | `Z1`:27000 (99k fr), `Z2`:21000, `Z2`:21002 | Dorion + Protean ch1 + Protean ch3 | Dorion 0x02:85k 0x19:2386 0x18:1252 0x21:987 0x26:543; Protean 0x19/0x14/0x23 | **richest combat/loot, multi-zone** (Dorion + Protean Kingdom) |
| `official-drop-all-20261222_…211230` | 31 MB | TCP `Z2`:21002 **undecryptable** (mid-session, no 0x78) | + UDP `Z2`:1002, 89k pkts | — | **UDP zone gameplay** (Protean ch3); TCP can't be keyed |
| `official-drop-all-MERGED` | 60 MB | = 200912 + 211230 merged | Dorion+Protean | (same streams) | **merge/duplicate** — use 200912 for TCP |
| `official-drop-backup-20261222_…211439` | 13 MB | TCP `Z2`:21002 **undecryptable** | Protean ch3 (+UDP) | — | **backup of 211230** (no 0x78) |
| `official-drops-20261225_…185119` | 115 MB | `Z2`:21002, **`Z6`:38501 (110k fr!)** | Protean ch3 + **SnowWar event** | SnowWar 0x02:78k 0x19:9983 0x18:8507+4927 0x14×many 0x15:423 | **massive event/PvP combat (SnowWar)** + Protean grind. Heavy TLS CDN too. |
| `official-drops-20261225_…192028` | 7.5 KB | — | multicast only | — | **empty** |
| `official-20261225_…180854` | 72 MB | `Z1`:27000 (20k+9k fr), `Z2`:22000, `Z4`:26000 + `H_LOGIN` | Dorion + Lunaskar + Death Valley | Dorion 0x02:17k 0x18:391 0x19:161 0x27:61; +0x78/0x86,0x87 subs | **full session: login + multi-zone combat/exp** |
| `official-backup-20261226_…021055` | 24 MB | same endpoints as `…021003` (larger sibling) | Dorion/Lunaskar/Haddar/LandOfDespair | (≈ 021003) | **full session (longer sibling of 021003)** |
| `official-session-20261226_…021003` | 18 MB | `Z1`:27000/27003, `Z2`:22000, `Z3`:23000, `Z5`:35000 + `H_LOGIN` | Dorion ch1/ch4 + Lunaskar + Haddar + LandOfDespair | LandOfDespair 0x02:4249 0x34:916 0x19:374 0x15:433; Haddar 0x14/0x19/0x21 | **broadest full session: login→char→multi-zone combat/exp/chat** |
| `official-session-cont-20261226_…024001` | 6 MB | TCP `Z3`:23000 **undecryptable** (no 0x78); mostly LAN/router | Haddar continuation | — | **negligible zone content** (continuation) |
| `phase3-anvil-20261212_…203244` | 26 MB | `Zp`:22000 (Lunaskar, stream 3 37k fr), `Zp`:27000 (Dorion) | Lunaskar + Dorion | 0x02:36k 0x19:155 0x18:149 0x21:75 0x14×many 0x12/0xcd init | **ANVIL/upgrade UI session + combat** (Lunaskar). Drop-icon clicks are client-side → no s2c drop packet; upgrade likely UDP RPC. |
| `phase3-anvil-20261212_…200754` | 640 B | — | — | — | **empty / broken dump** (disposable) |
| `phase3-official-20261212_…173003` | 24 MB | `Z1`:27000, **`Z3`:23000 (stream 12, 41k fr bulk)**, `Z2`:22000 | Dorion + Haddar + Lunaskar | Haddar 0x02:34k 0x34:1144 0x15:1048 0x19:374 0x26:259 0x27:141; c2s 0x22 subs | **combat + exp + death-penalty + loot-box observation**. Social plaintext sidecars exist (see note). |
| `phase3-official-20261212_…191847` | 5.6 MB | — (only TLS; no zone 0x78) | TLS/login | — | **login/TLS only**, drop-info UI trigger attempt (no zone decode) |
| `proxy-20261206_…195717` | 44 MB | `Zp`:27000 (Dorion, brief) via proxy; `H_LOGIN`+`<lo>` loopback | Dorion entry + login | 0x02:441 0x37:14 0x12/0xa9 init (short) | **LAN-proxy: login + brief Dorion zone entry** |
| `proxy-20261210_…214036` | 169 MB | — (no zone TCP); heavy TLS + `<lo>`:5432 postgres | login/account/web + server DB | — | **LAN-proxy: login / account / web + DB; no zone gameplay** |
| `proxy-20261210_…220526` | 115 MB | `Zp`:22000 (Lunaskar combat) + `H_LOGIN`+`<lo>`:5432 | Lunaskar + login | 0x02:4021 0x18:30 0x19:8 0x34/0x15/0x21 0x78/0xbd c2s | **LAN-proxy: login + Lunaskar zone combat** |
| `full-proxy-20261206_…185626` | 392 B | — | — | — | **empty** |
| `full-proxy-20261206_…190608` | 29 MB | `Z2`:22000 (Lunaskar), **`<lo>`:22000 (local-emu Dorion "RISEEMU1")**, `Z4`:26000 (Death Valley) + `H_LOGIN` | real zones + local emu zone | Lunaskar 0x02:2363 0x12/0xf9 init; emu-Dorion 0x02:95 0x12/0xcd | **full-proxy: login + zone (real Lunaskar/Death Valley + local-emu Dorion)** |
| `session1-game` | 1 MB | `Zp`:27000 (Dorion s0), `Zp`:27001 (Dorion ch2 handshake only) + `H_LOGIN` | Dorion | 0x02:879 0x18:37 0x19:14 0x27:14 0x23 subs | **short session: login + Dorion combat** |
| `session2-game` | 5 MB | `Zp`:27000 (Dorion), `Zp`:27001 (Dorion ch2 "Dorion 22"), `Zp`:22000 (Lunaskar 5.7k fr) + `H_LOGIN` | Dorion ch1/ch2 + Lunaskar | Lunaskar 0x02:5400 0x18:18 0x19:6 0x23/0xe7 buffs | **session: login + Dorion + Lunaskar combat** |
| `session3-game` | 2.9 KB | — | — | — | **empty** |
| `_udp_probe` | 732 B | — | — | — | **empty probe** |

## Where the social / economy flows actually live (market, clan bank, auction, trade)

**None of the 26 pcaps carry market / auction / clan / party-trade as decodable
zone-TCP.** No `0x6x` pazar opcodes appear in any decoded zone stream. Those
flows are **socket.io over WSS (TLS)** (chat / clan / auction-pazar) and the
**native AES socket** (2096/2097) — neither is recoverable from the pcap bytes.

The proxy-record sessions wrote them out as **plaintext JSONL sidecars** instead
(the proxy decrypted WSS before forwarding). Point economy/social agents here,
NOT at the pcaps:

- **Auction / player-market (pazar):** `C:\riseonlinepoc\logs\pcap\auction-*.jsonl`
  (largest ~229 KB and ~223 KB from the Dec-10 proxy sessions; ~9.9 KB Dec-06) and
  `C:\riseonlinepoc\captures\social-records-20261206\auction-1796576528619.jsonl`.
- **Clan (members / bank / roster):** `C:\riseonlinepoc\captures\social-records-20261206\clan-1796576528624.jsonl`
  (~253 KB) plus `logs\pcap\clan-*.jsonl`.
- **Chat:** `social-records-20261206\chat-1796576528618.jsonl` (~118 KB) and zone-TCP
  `0x27` in any combat capture.

Historical note: earlier `logs\decoded\proxy-zone-*.jsonl` (another agent's run,
**not from the current capture set**) do show pazar `0x62/0x64/0x65/0x66` (s2c) and
`0x6e/0x6f/0x72/0x74/0x75/0x76` (c2s) on a :22000 stream — evidence the zone-TCP
pazar path exists, but no capture presently on disk records it.

## Quick picks for the other mining agents

- **Combat (skills, HP, death, exp):** `official-drop-all-…200912` (richest, multi-zone),
  `official-20261225-180854`, `official-session-021003`, `phase3-official-173003`
  (also death-penalty + loot-box obs), `official-drop-…183814`.
- **Loot / item drops:** TCP side → `official-drop-…183814`, `official-drop-all-…200912`
  (`0x21` on-kill); UDP RPC side → `official-drop-udp-…195430` (`Z1`:7000) and
  `official-drop-all-…211230` (`Z2`:1002, 89k pkts) via `pcap-rpc-tally.js`.
- **Event / PvP (SnowWar):** `official-drops-20261225-185119` (`Z6`:38501, 110k frames).
- **Anvil / item upgrade:** `phase3-anvil-20261212-203244` (the designated anvil
  session; note upgrade UI is largely client-side / UDP RPC, not a distinct s2c opcode).
- **Login / char-select / account / web:** `proxy-20261210-214036` (login+DB, no zone),
  any `official-*`/`session*` opening frames on `H_LOGIN` (2097/8444) — but these are
  native-AES/TLS, not plaintext.
- **Market / auction / clan bank / chat:** **not in pcap** → use the JSONL sidecars
  listed above (`logs\pcap\auction-*.jsonl`, `social-records-20261206\clan-*.jsonl`).
- **Zone-walk / navigation (pos deltas):** any capture — `0x02` dominates every stream.

Doc: `C:\rizeonline\.superpowers\wt\p4-re\docs\phase-11\sweep-captures-inventory.md`
