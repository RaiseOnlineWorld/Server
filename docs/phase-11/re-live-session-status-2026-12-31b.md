# RE-LIVE session status (2026-12-31, afternoon) — what's settled, what each open item needs

## Settled this session (committed, phase-4/re)
- Nation Crystal live body: BP_NPC_Base_C, HP 186,783, nation NONE, killable/drops box (ae938a021).
- DV portal family + wire-level: 65014 Acid→BP_PortalGate_Toxic, 65015 Lava→Lava01, 65016 Void→Void; all
  extend BP_PortalGate_C (Super boss_NPC_Base_Child_C), server-spawned+replicated, 1 own RepNotify
  (MeteorLocation); invisible because our server spawned bare BP_NPC_Base_C not the gate variant
  (ff07232cf, e29279901, 4e1741f58).
- DV guard towers: MMO_Native_Player NPCs flagged by native isGuardTower() ⟺ m_tNpcType (0xF14/3860) == 62
  or 63; destructible (HP), nation m_bNation; attack/ids in server NpcTable (4f415f05c, 4e9aa6f18).
- 0x37 event_notify: OnClientEventNotify(EventId,FinisMinutes=SECONDS,EventName)→CreateEventWidget→EventJoin_C
  on HUD root; -1 closes; open window ignores later notices (1132e6362, 1d3b262ee).
- CDW tax history: type/value/created_at all GetStringField (text; created_at shown verbatim, not a DateTime);
  client doesn't label 1/2 — withdrawal/collection is server-defined (8d7a520c7).

## P11-027 (gathering tool bonus %) — table-level finding
Both tables exist offline and both carry `SpeedBonus` + `XPBonus`:
- `GATHERING_TOOLS` (full tool def: ItemKind/Quality/Grade/Level, level ranges, CraftingType) — has the real
  SpeedBonus/XPBonus per tool.
- `GATHERING_TOOLBONUS` (keyed by Id/ItemKind/ItemQuality/ItemGrade) — SpeedBonus/XPBonus **are 0 for the
  low grades** in the shipped data.
If the tooltip binds to `GATHERING_TOOLBONUS` (0 for low grade) while the server applies from
`GATHERING_TOOLS` (real bonus), that reproduces the "window shows 0% but server applies it" bug. Confirming
the exact tooltip→table binding needs the gathering/item-tooltip widget dump or a live read of the gathering
window (the player gathering window widget isn't separately named in the filelist; only the GM table viewer
WBP_GatheringBonusDataSub is).

## Open items grouped by what they need
### Needs a teleport (not spawned/loaded where the character is)
- **Dragon's Lair** gate + elevator (L_ClanDungeon): confirmed NOT in the offline persistent level (no
  GateActor/Asansor placement; Asansor placed in NO map) → sublevel/runtime → needs a clan_dungeon entry
  teleport for the live NetGUID/path/positions/up-down stops.
- **Sevenfold monument get_info**: BP_SevenfoldMonument_C is placed in Death Valley but NOT currently
  spawned/streamed (0 live instances) → needs to be near it / it spawned, to read position + the get_info
  window reply.
- **Thalgor 94011**: placed-boss via a runtime slot DB (like the portals' LoadSlotDb); the offline umap
  doesn't carry the SSid→point binding. Needs a live read in its zone (Lunaskar Kingdom area) or the server
  boss-spawn DB. (Thalgor = Balrog mesh, cap 350.)

### Needs the user
- **Showroom** price_type + ShopCatOf tab→category_id: open the in-client web shop and each tab.
- **B2**: a second character (different STR/level) for the weight reading.

### Needs a peer deploy
- **DV portal live replicated layout** (handles + MeteorLocation): after the BP_PortalGate_* fix deploys and
  a BP_PortalGate_Void is spawned.

### Live-gated / event
- **Inferno** (P1): cancelled (needs both-nation registrants or GM force-open) — skipped.
- **P11-022** (K278 GM 9-call trial): needs the GM test command run in-game.

### Offline-tractable next (BP/native, no client needed)
- **P11-024**: GM param meanings (isSummon/ShowTopNotice/ForceKill/AllSsid) + what /ch, /Teleport,
  ClientCheatFly/Ghost/Walk do — decompile the GM command handlers.
- **P11-026**: s2c 0x03/0x05 inner_sub tail (post_state_value u32 + post_state_byte u8) — the client
  full-character reader's target field + actor state (netcache/reader decompile).
- parts of **P11-025** (InitNpcClinet.BoxDropType enum, cape bonus reader, the two shop bytes).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
