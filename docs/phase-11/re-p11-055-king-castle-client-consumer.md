# P11-055 — King & castle: treasury, tax, notices, bonus events, clan-boss entry price (client consumer)

**Row (was P9-059):** King and castle (16.4): the king's treasury, tax, notices and bonus
events; the price of a clan boss entry — settle the CLIENT consumer (WBP + socket/RPC
shapes). Mark official prices/rates "needs recording".

**Build:** 2026-12-23/17.0.1. **Method:** static — `KingWD` kismet decompile (cue4parse),
SDK header structs, the phase-9 socket/RPC catalog, prior RE (`re-p11-a9-king-tax-warehouse.md`,
`re-c6-p9-132-king-title-bonuses.md`, `re-g5-castlewar-king-zone-rpcs.md`,
`re-p11-116-cdw-tax-history.md`). No debugger, no live. Game/UI data only.

## Client consumer — the King panel `KingWD`

The king UI is `/Game/MMO/Blueprints/UserInterface/King/KingWD`. It talks to the **social
server over the `kingdom` / `kingdom-system` Socket.IO channel**, not a zone-TCP opcode. The
replies it reads are `is_king`, `king_current`, `king_list`; the c2s request is `kingdom`
with an `action` field ∈ {current, next, applicant, kingdoms, titles, logs, buffs,
**options**, join, vote, **manage**}. Treasury / tax / send-gold / notice / bonus-event
operations all ride the `options` (read the bounds) + `manage(do=…)` (perform the act)
payloads — there is no dedicated per-op RPC.

### Treasury + tax (settled client-side; values server-delivered)
`KingWD` bakes the enforced keys:
- **`min_tax`, `max_tax`** — the allowed tax-rate range the client enforces on the king's tax
  (panel text: "You can set a tax in this range of values. Min: …").
- **`send_gold_limit`** — the cap on the king's send-gold act (panel text: "Limit you can
  send total … Gold: {n}").
- **`notice_limit`, `notice_time`, `notice_message`** — the king-notice constraints.
- **`min_value`, `max_value`** — generic bound pair echoed with any option.
- Display tokens: `"Lunaskar King: <Gold_1>{1}</>"`, `"Protean King: <Gold_1>{1}</>"`,
  `is_king`, `UI.Data.King.ClanKingList`, `UI.Data.King.IsKing`; panel sections "Kingdom
  Logs", "Kingdom Overview", "Past Kings".

Per-kind tax split (SDK): **`KingSystemTaxInfo = { TotalTaxPrice, RepairTaxPrice,
GateTaxPrice, NpcBuyTaxPrice }`** (int64 each) — the king's income broken out by NPC repair,
gate use, and NPC purchases (the NPC-key-sale tax of PN 11.0.0 rides `NpcBuyTaxPrice`). The
current rate is **`KingSystemInfo = { Lunaskar: KingDetails, Protean: KingDetails }`**,
`KingDetails = { CharacterId, TaxValue(int) }` per nation.

### Notices
The notice is delivered/validated through `kingdom(action=options)` carrying
`notice_limit`/`notice_time`/`notice_message`; the client enforces the length/time limit and
submits via `manage`. The kingdom log ("every act") is the `logs` action reply.

### Bonus events
The king's start-a-bonus-event powers (XP / gold / BP / gathering / crafting — PN 8.0.0) are
driven from the same `options`/`manage(do=…)` payload set; the client holds the key names and
enforces the bounds, but **the per-kind price, min/max rate and duration are server config**
(delivered in the `options` reply at runtime, not baked into the client). Court-title bonuses
are pure data: `KingSystemTitleBonusKeyValueInfoDB.TitleBonuses` of `ExtraBonusInfo{Tag,
Value, IsPercent}` keyed by `EExternalTitleTag` (16 titles: King, Queen, Prince, General,
Warlord, Archmage, Healer, Guard_Captain, Bounty_Hunter, Gatherer, Crafter, Gambler, Trader,
Greedy, Scholar, Foolish-penalty) — rendered as numeric stat lines via the shared stat labels,
no bespoke bonus prose in `KingWD` (`re-c6-p9-132`).

## Clan-boss entry price — client consumer

The clan boss is dungeon **port 8000 (`L_ClanBoss`, Clan category, 50 players)** in
`DT_DungeonInfoDB`. Entry is driven by the dungeon window, not the king panel:
- c2s **`ServerGetDungoenRemainingEntrance(DungeonPort:int)`** (on selecting the dungeon),
  reply s2c **`ClientGetDungoenRemainingEntrance(CanOpen?:bool, Remaining:int)`**.
- c2s **`Server_RegisterIntoDungeonMap(DungeonPort:int, DungeonDifficulty:EDungeonDifficulty,
  DungeonType:EDungeonType, PlayersCounter:int)`** — the leader's "enter" (clan group assembly
  ready-check via `ClanDungeon_C`, opened by `Client_AtanPlayerNotify`, `re-c7`).

**There is no client-side "clan-boss entry price" constant.** `DT_DungeonInfoDB` carries the
title/level-range/bonus-line/drop-grade fields but **no entry-cost / AP-cost column**; the
client does not hold a gold or Action-Point price for clan-boss entry. The web research
records AP gating (level-5 room needs 10,000 clan AP, PN 11.0.3/14.0.0) and a contradicted
"3 paid entries a day" line — all **server/official config**, not in the client.

## Verdict

**partly.** The **client consumer is settled**: `KingWD` over the `kingdom`/`kingdom-system`
socket (`options`/`manage(do=…)` payloads), holding+enforcing `min_tax`/`max_tax`/
`send_gold_limit`/`notice_limit`/`notice_time`/`notice_message`/`min_value`/`max_value`, with
the per-kind tax buckets `KingSystemTaxInfo{Total,Repair,Gate,NpcBuy}` and rate
`KingSystemInfo.KingDetails.TaxValue`; clan-boss entry rides the dungeon-window RPCs
(`ServerGetDungoenRemainingEntrance` / `Server_RegisterIntoDungeonMap`) with **no client price
field**. **needs recording:** the official numeric values delivered in the `options` reply —
the actual min/max tax, `send_gold_limit`, treasury start/weekly top-up, bonus-event per-kind
price/rate/duration, and the clan-boss entry price / AP cost. Those are the server's own
choice and never baked into the client.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
