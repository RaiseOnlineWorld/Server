# Phase 3 — official observation session (facts)

Session: 2026-12-12, ~17:30–18:10 local (~40 min), the observation Priest (class 112 `Paladin`, level 82), official server, Dorion start. Full-proxy method of Phase 2 official sessions 1–3 (`official-session.md`): original EOS/EAC active, HTTP via local proxy (hosts→127.0.0.1), **zone passthrough to the real zone servers**; raw pcap filtered to the official subnet only.

**R-SEC (K125 / R-SEC-1):** no key material (token/token2/token3/sessionkey/ticket/JWT, per-session cipher nonces), no account identity (name/id/userid/email/HWID), no personal/public IPs, no server IPs, no other players — all withheld. Session keys stay in the local capture folder, never copied. The character is "the observation Priest".

## Capture artefacts (local, POC repo — not copied here)
- **pcap:** `captures/phase3-official-20261212-173003_00001_20261212173003.pcapng` (POC repo), 23.9 MB, **217 k packets**, capture filter = the official subnet only (nothing else on the machine), on both active Wi-Fi NICs. Earliest packet 17:30:04, latest 18:09:57.
- **Marker log (per-step timestamps):** `captures/phase3-markers-20261212-173003.md` (POC repo).
- **Social plaintext (Socket.IO record mode):** `logs/pcap/{chat,clan}-17970859*.jsonl` (POC repo) — chat ~11 KB, clan ~145 KB; auction/luckydraw empty (not exercised before the proxy stopped, below).
- Zone TCP is encrypted but offline-decryptable (fixed md5 key + per-stream 0x78 nonce from the pcap) → peer `ro-pcap` tools (`walk-tcp`, `walk-zone`, `convert-combat`).

## Zone-TCP streams (the character changed zones twice; all in the one pcap)
Capture-relative times (capture start = 0 s ≈ 17:30:04):
| stream | role | zone-TCP frames | first → last (s) |
|---|---|---|---|
| Zone 1 = **Dorion 1** (zone 7000) | login + first burst | 1 406 | 338 → 409 |
| Zone 2 (bulk gameplay) | most combat/casts | 37 355 | 643 → 2240 |
| Zone 3 | further gameplay | 12 558 | 413 → 2299 |
(Zone 2/3 names/numbers resolve from each stream's s2c 0x35 on decode. The **login burst (s2c 0x03/0x01 self record + s2c 0x13/0x02 stats)** that every formula check needs is in Zone 1, ~338–409 s. UDP netconn (movement/gameplay) is captured alongside.)

## What the user did (protocol sessions A/B — "most done")
Session A (combat): 8 Beasts R-only (per-swing 0x06 check), ~70 Beast→player hits (monster damage + swing interval), Holy Shock II ×10 / III ×5 on surviving targets, heals + heal-over-time ×3 below full HP, every Priest buff ×1, sitting regen (90 s), town-return refusals, in-combat channel change, and the death step. Session B (economy): shop buy/sell, equip/unequip with character-window reads, durability + repair, consumables, inventory ops, shop distance, loot pickup.

## Key user-reported facts (game data; no PII)
- **Death XP loss: 221,315,968 xp** lost on death (level-82 observation Priest). **This is a PERCENTAGE of the level's exp band, verified exact: 221,315,968 = 4.00 % of level-82 `MaxExp` 5,532,899,200** (`LEVEL_UP` table, `data/builds/2026-12-04/live_ram_LEVEL_UP.jsonl`; `5,532,899,200 × 0.04 = 221,315,968` to the unit). The user notes the rate is **premium-tiered** (~3 % with premium, ~5 % without, from memory); this sample measured **exactly 4.0 %**, so the death penalty = `rate% × MaxExp[level]` with a per-account-tier rate (4 % here). [death-penalty datum — the client has no death-penalty body, this is the only source.]
- **Loot boxes + looting ARE captured** — the user killed 10–20 box-dropping creatures (low-level Beasts give no box, so the user used box-dropping monsters). So box open / item pickup / gold / the untouched-box lifetime are in the pcap. (Also: **`BoxLife` is a client field in `MonsterInfoDb`** — the box lifetime is a per-monster client value, not observation-only.)
- The user reports "most of the rest" of the A/B steps completed.

### Drop table — where it lives (answers "is the per-monster drop list in the client?")
The per-monster "obtainable items" list the client shows when you target a monster is **fetched from the server at runtime**, NOT read from a client DataTable: the UI `WBP_RAP_MonsterDrop` calls **`GetItemDropInfoOnServer` / `SetItemDropInfoOnServer`** (matches R3-04 `Server_GetItemDropInfoOnServer`, server-only). So:
- The client PAK has: the **box lifetime** (`MonsterInfoDb.BoxLife`), the **drop/gold roll LOGIC** (in the exe — 12 slots 1..10000, weighted group lottery, gold = money×70–100 %+1–9, none if looter >30 lvl above), and the display UI — but **NOT the drop-item DATA** (which items / weights per monster). `loot_tables.csv` + `loot_entries.csv` in the POC repo are empty schema stubs.
- **The drop DATA is server-side → but it is recoverable from THIS pcap:** every monster the user targeted/killed triggered a `GetItemDropInfoOnServer` round-trip, so the server's per-monster drop lists are in the zone-TCP capture. Mining those s2c responses (ro-pcap) reconstructs a per-monster drop table for the monsters seen this session. (A full table needs either the server DB or targeting every monster.)

### Rich formula-isolation scenarios captured (user-reported, high value)
- **Other players' skill casts, including archers** — s2c skill frames from other actors (archer projectile skills etc.).
- **Buffs** cast.
- **Attack WITH the attack-buff vs WITHOUT** — isolates the attack-buff multiplier term in the attack formula.
- **Attack while BREAKING the target's defence vs NOT** (defence-break skill on/off) — isolates the armour-reduction/defence-break effect.
These directly feed the attack/defence + skill-damage specs (the buff and defence-break terms can be solved by the on/off difference).

## Capture note — proxy stopped mid-session (zone capture unaffected)
~38 min in, the local HTTP/Socket.IO proxy process was auto-stopped by the harness under system memory pressure (not a crash, not a protocol event). Because the zone is **passthrough** (client connects directly to the real zone servers), the zone TCP/UDP capture was **unaffected** and continued to the end. Only the in-game social sockets (chat/clan/auction, which route through the proxy) would have errored after that point; the social plaintext records therefore cover the earlier part of the session only. The zone combat/economy data — the purpose of this capture — is complete.

## Hand-off
Capture paths above are ready for `ro-pcap` mining (branch `phase-3/task-15a`). The formula port-specs this feeds: `formulas-attack-defence.md` (anchors), `formulas-skill-damage.md` (spell/heal/HoT/status — client stubs, observation-only), `formulas-progression-loot.md` (exp-per-kill, death penalty 221,315,968, regen interval, loot-box life — observation-only).
