# Official session 2026-12-26 decode — K245/K354/K352/P9-150/K238 (2026-12-26)

Primary capture: the continuous backup (login→02:50, has the zone nonce), decoded with ro-pcap
`walk-tcp` + `walk-zone --npc-props --town-npcs`; socket plaintext from the Node-proxy jsonl. Names,
keys, tokens masked; no IPs. Session route: Dorion → **LandOfDespair 15000** (dungeon) → Dorion →
Lunaskar 2000 → **Haddar Highlands 3000** (the Haddar/Hagard monsters).

## (a) Haddar/Hagard measured max HP (K245)
**Settled:** monsters spawn as `NPC_C` (archetype 0xaf01fc75) with replicated `hp`/`MaxHp`. Measured
`MaxHp` in Haddar Highlands (zone 3000): **15870, 21200, 36000, 37900, 38800, 45000, 45316, 46760,
79300, 159580** (and more instances at those values). Dungeon (LandOfDespair) monsters: **7011, 8999,
9304**. Each monster's HP is fully on the wire (current + max).
**Open:** the monster **name / level / template id is NOT on the client wire** — the client resolves the
model from `SpawnSSid` against its local MonsterInfoDb; walk-zone's npc-props prints hp/MaxHp but not the
SpawnSSid value, and `InitNpcClinet` carries name+level only for **town** NPCs (merchants/Ayaz Ata, all
level 70), not combat monsters. So mapping each measured MaxHp to a named monster, and the K245 formula
comparison (which needs the level), require the user's click-order or a SpawnSSid→MonsterInfoDb resolve.
Measured values recovered; identity + formula-diff pending that mapping.

## (b) Land of Despair dungeon (P7 T10 / K354 / K352)
**Settled:** entry = s2c `TeleportUserSucces` ZoneID **15000**, ZoneKanalID **5**, ZoneNamePacket "" (zone
address not committed); then `SetZoneName "LandOfDespair-15000"` ZoneNumber 15000 isEventZone false
(~145-152 s). On entry the server sends `ClientGetDungoenRemainingEntrance` (s2c, the remaining-entries
count). Dungeon monsters spawn as NPC_C MaxHp 7011/8999/9304. Inventory deltas ride s2c
`UpdateInventoryNativeRobItemClinet { slot, Amount, IsRemove }` (field 177, 67 bits).
**Open:** the **two dungeon key item numbers** (the key consume = an item removal; the delta RPC carries
only slot+Amount, so the key item ids need the slot→item map from the inventory snapshot) — not yet
extracted. The **progress-to-100% records** + the **dragon-boss spawn trigger** (a boss NPC_C open at
100%) and the **in-dungeon death** (the 0x11 buff-end batch at death + confirmation that no exp-change RPC
was sent) — need frame-level walk-tcp/zone of the dungeon window (~frames 13196-83657); next pass.

## (c) Escape → town (P9-150)
**Settled:** the zone TCP carries s2c `0x38/0x01 town_teleport_reject` and s2c `0x05` town-return records
in the session (reject reason enum: 1 HP-low, 2/3 recently-damaged cooldown, else [Err-N] — per the
catalog). So the Escape/town path is present.
**Open:** correlating the specific ~02:40 Escape: the c2s `0x05/0x01` request ↔ its answer (0x05 success
vs 0x38 reject + reason) ↔ whether any damage (s2c 0x14/0x23) landed in the 3.0 s before — needs
frame-level decode at that timestamp; next pass.

## (d) Drops (K238/K239), date 2026-12-26
**Settled:** in the farming stretch, loot rode s2c `DropItemSucces` ×24, `ClientReceiveLoot` ×8,
`OpenLootContainer` ×31, `UpdateInventoryNativeRobItemClinet` ×74, with `ChangeExpClinet` ×25 and
`ChangeGoldClinetSend` ×24; monster kills via `BP_NPC_Base_C.DeathNotify` (×41 + ×14 across zones).
**Open:** the per-item drop tally (item ids + amounts per drop, and per-monster rates) = decode the
DropItemSucces / ClientReceiveLoot payloads; next pass.

## (e) Socket chat/clan (up to ~02:35, before the RAM reap)
**Settled:** socket plaintext captured in the Node-proxy jsonl: **chat 24 records, clan 331 records**
(auction 0 — no market activity). The socket tap died with the memory reaper at ~02:35; the upgrade
announce was NOT recorded (the user was told to hold the upgrade; RAM never cleared to restart the proxy).
**Open:** decode the chat/clan event shapes from the jsonl (sanitized, no names); the upgrade-announce
socket message is still uncaptured (needs a future socket session with RAM headroom).

## Net
Carriers, zone route, measured monster MaxHp set, dungeon entry + entrance RPC, loot RPC counts, and the
socket record counts are settled. The remaining per-value decodes (monster name/level mapping, 2 dungeon
keys, progress/dragon/death-0x11-batch, Escape 3 s correlation, per-item drop tally, chat/clan payloads)
are the next decode pass over the same primary capture + jsonl.
