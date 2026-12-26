# Official 17.0.1 session decode — all timeline items (2026-12-25)

Two raw dumpcap captures of official 17.0.1 play (real EOS, no proxy), decoded with the p5-1701
`ro-pcap` (XOR-table zone cipher; UDP UE net stream) + a scratch `ro_pcap`-internal raw-param dumper.
Socket.IO/HTTP paths are TLS and stay opaque. **No IPs, player/character ids or names, GUIDs or keys are
recorded here** (ro-pcap redacts player names to char-counts; the raw walk output is kept local only).
Detailed sub-docs: zone/teleport/inventory `1cb8fcac1`, the fish FText `f5df6da3c`.

Legend: **DONE** decoded with values · **DATA** resolved from 17.0.1 game data · **PENDING** rides the
zone stream, field values need another dumper run (tq6 was busy) · **TLS** socket.io, not decodable here.

## Decode milestone
The official zone cipher is the XOR key-table of `ro-net-tcp` (NOT ChaCha20 — my first tool was wrong).
Zone TCP :26000 (STX 74 19 framing), zone UDP :6000 (UE net). walk-zone field-decodes the gameplay set;
"parameters not decoded" = 0 with the p5-1701 (2026-12-17) catalog.

## Items
- **Daily sign-in** (×2): RPCs `Server_GetDailySignInRewardItem` (c2s) → `Client_GetDailySignInRewardItemResult` (s2c) on SocialSystemComponent_C. On the zone stream, not socket.io. **PENDING** reward fields.
- **Fishing refusal + catch** (P9-172 msg / FText): **DONE** `f5df6da3c`. `Client_PossesFishMessage` FText = **Base(0) localized** (ns `MMOFishingArea`; key `PossesPlayer_Log09`→"Equipment Error", `_Log12`→"Bait not found.", `_Log13`→"Start Fishing Mode"). Refutes the server's guessed None(-1)/FromString.
- **Death Valley walk**: **DONE** `SetZoneName` ZoneNumber **6000** ("Death Valley 1"), isEventZone false. Dorion 1 = **7000**.
- **Town return** (P9-150, K342/K343): **DONE** `TeleportUserSucces` ZoneID 7000 ZoneKanalID 1 **TeleportError "" (ACCEPTED, no refusal)** ZoneNamePacket "L_Dorion". No hit had landed → supports the in-combat return window keying off **damage taken**, not own attack. (Cap rule: client data = 25; the recordings' 25/48 camp returns remain the noted contradiction — the PlayerLevelCap native reader stays a Ghidra row.)
- **Crafting** (Small HP Recovery Potion, CraftingExchangeInfo): `Server_CraftingStart` (c2s, many) + `Client_CraftingProcessStatusChange` / `Client_CraftSytemXp` / `Client_CraftExchangeResult` / `Client_ExchangeItemRunResult`. On the zone stream. **PENDING** field values (recipe asset / run / result).
- **Boxes / Gold Chest** (P9-164, K294 one-reward-per-chest): **DONE** `DropBox_C` opens on its own channel and closes ~30 s later (reason Destroyed); c2s `TryToLootBox{TargetBox}` → s2c `OpenLootContainer{Name=<not sent>, ItemsArray=<not sent>, Location, IsSpecial=false}`; the reward arrives as **one** `ClientReceiveLoot{NewItem: InventorySlotInfo}`. So the chest reward is a single ClientReceiveLoot item, not an items-array in OpenLootContainer — consistent with K294.
- **Drops (loot)**: **DONE** shape. `ClientReceiveLoot.NewItem` = full `InventorySlotInfo {item_num, amount, slot_number, duration, remaining_rental_time, expiration_time, ruin: 4×RuinSlotDetails, serial_num, b_flag}`, `Picket` bool. (Drop-rate tally needs a longer farm sample; the capture was cut short by a memory reap + the user's stop.)
- **Market / auction buy** (18:22 at NPC, 18:39 remote): request is **TLS** (socket.io pazar/auction). The **arrival rides the zone**: `ClinetPazarSatinAlNativeSuccesItem` / `...Failed` (s2c) + the gold change + inventory writeback. So the bought item appears on the zone stream even though the request is TLS.
- **PvP death feed** (P9-136/193 context): **DONE** `ClinetNativeDeatNotice {NoticeType=<not sent>, DeatPlayerName (FString), KillerActor (FString), Location, DeatNation (Karus/Elmorad), KillerNation}` — the global "X killed by Y" feed (names redacted to char counts). Plus `BP_NPC_Base_C.DeathNotify` for mob deaths.
- **Lucky draw** (P9-131): `GetLuckyDrawDetails` on the zone stream (not socket.io). **PENDING** the per-draw refusal codes.
- **Bingo** (P9-128): `Client_GetBingoTicketData` on the zone stream. **PENDING** the status + join refusal.
- **Snowball event** (P9-129/120/130, K316): zone numbers decodable; loadout **DATA**: Candy Cane = ITEMBASE `810470000` + `810480000` (Kind 11, the 2 in hand); Snow Ball = MAGIC `30075619` (no ITEMBASE item → the 9999 stack is event ammo), Snowball Explosion magic `29951060`. **PENDING** (dumper): the inventory-swap record (full replace vs temp bag), the 9999 stack item id + slots, the event costume slots/ids, the skill-whitelist (every skill refused, only Snow Ball works), the score/result, and the restore after the event. The event registration/countdown parts may be socket.io (**TLS**).
- **Sleep potion** (P9-172, "Lullaby Potion"): **DATA** item `650012550`, magic `30029283` (area sleep, radius 1200, **60 s**, 100% hit, "doesn't work on bosses"; the Priest skill version is magic `30155864` / skill 1117, 20 s). **PENDING** the live cast/abnormal records (buff ids, the 60 s lower-bound wait, wake-on-hit).
- **Ayaz Ata NPC + New Year quests** (K342, quests 161-170; G-P5-23/C-5 data layer): **PENDING** the NPC position/replication, the data-layer (AWorldDataLayers / RepEffectiveActiveDataLayerNames) and the quest-list exchange.
- **Chat whisper + item link** (P9-141/189): the text is **TLS** (socket.io chat). Any item-link lookup / whisper notice on the zone stream: **PENDING** (none obvious in the inventory).
- **Upgrade announcements** (K310 +9 / K328 Epic·Unique +7 / P9-177 rare result): ride TCP s2c `0x27` write_log (seen ×77 in walk-tcp). **PENDING** field decode (walk-tcp field mode / a dumper).
- **Row 8 mount hit → dismount** (P9-180, R11) and **row 9 die-with-buffs** (P9-136/193): in OLDER official pcaps; **PENDING** (decode with the phase-4-item ro-pcap).

## Net
Cipher + catalog work; the drops/box/loot/death/gold/exp/teleport/zone items + the fish FText (Base 0,
refuting the guess) are decoded. The SocialSystemComponent field values (craft/daily/lucky/bingo), the
snowball swap/costume/skill-whitelist, the upgrade announces, and rows 8/9 are dumpable but were gated on
tq6 (b1701) for the dumper rebuild; the captures are kept so they decode later. TLS-only: clan, chat,
market/auction request, item-recovery request, party-seek.
