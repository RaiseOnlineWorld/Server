# K385 — capture inventory vs catalog, sections A–E (2026-12-27)

`capture_tally` + `compare_catalog` (p9-main tooling; capture_tally run from a scratchpad copy patched for the
`need(a.recording)` list bug). **Scope so far: the 12-22 official session** (`official-drop-all-MERGED`,
build-layer 2026-12-17). The 12-25/26 session tallies are **RAM-blocked** — `capture_tally` OOMs while the
peer's build queue runs (the harness killed the batch for low memory); they'll be added when RAM frees. The
**G13 never_sent/refused** section needs phase-9-ahead's catalog additions (not merged) — pending.

## A. Not in the catalog — 0
The 12-22 wire is **catalog-complete**: no unknown opcodes, sub-opcodes, NMT ids, unnamed call indexes, or
out-of-enum values. Everything observed maps to a catalog record.

## B. In the catalog, not implemented (impl none/stub), now seen — 4
- `MMOPlayerController_C.ClientReceiveLocalizedMessage` (phase 9, **none**): 746×, 69–77 B — the stock
  EngineMessage path ([[re-r-proto-1-clientreceivelocalizedmessage]]).
- `MMOPlayerController_C.AntiCheatMessageToClient` (phase 9, **none**): 611×, 209–4113 B — the s2c anti-cheat
  channel; unimplemented and heavily used.
- `MMOPlayerController_C.autoParty` (phase 9, **stub**): 3×, 0 B — the G8 `autoParty` row; a 0-byte (flag) call.
- `ModularPlayerCharacter_C.ClientExternalBonusInfo` (phase 9, **stub**): 1×, 3450 B — external title/premium
  bonus-info push.

## C. Called but never captured, now seen — 1
- `tcp:0x37:event_score_update` (phase 7, implemented): 215× — catalog said never captured; now seen (add
  "recorded on 2026-12-22").

## D. Known, but the layout does not read every message — 5 (all "type not resolved")
`ClinetLoginPlayerController` (3×, 246 B), `ClientSetRotation` (3×), `ClientAckUpdateLevelVisibility` (248×,
597–805 B), `ServerUpdateLevelVisibility` (904×, 600–1409 B), `ModularPlayerCharacter_C.AddInfoLogWindow`
(4×, 986 B). Their param layouts need modelling in the catalog.

## E. Not compared — no catalog record of that kind — 60
- **Gathering-node actor classes** (no catalog class + "no handle table"): mining (`CopperMine1_C`,
  `Excavation_Site_C`/`2_C`, `SandStone1_C`/`2_C`), herbalism (`Herbalism_Lv1/2_*`), skinning (`Skin_Geyik_C`,
  `Skin_Zebra_C`), farming (`Toplama_*` crops), trees (`Lv_1/2_Agac_1_C`, `Lv_1_XmasTree_C`). World gather
  actors that open/replicate without a modelled handle table.
- **Replicated arrays not read:** `MerchantProxyLite_C.PazarPreviewItem` (459×, up to 13.7 KB — the player
  market preview list), `SocialGameState_C.GameAHTax` (8×).
- **NPC_C property streams:** `ftext_source`, `soft_object_path` (24× each). **`Pet_C`:** no handle table (330×).
- Engine world actors `WorldDataLayers`, `WorldSettings_1`.
- **Other (non-zone) TCP connections** (ports only, no addresses): 2097 (TLS, 4.18 MB s→c — a data/zone
  channel), 8444 (TLS — HTTPS API), 8009 (no data), 21116, 38983 (2.76 MB c→s — a large client upload).

## 12-25 / 12-26 sessions (build 2026-12-23) — added 2026-12-27
Tallied 5 more official sessions: `official-20261225-180854`, `official-drops-20261225-185119`,
`official-drops-20261225-192028` (no zone session), `official-session-20261226-021003`,
`official-session-cont-20261226-024001` (tiny). New vs the 12-22 session:

- **A (not in catalog) — 2 NEW records**, both in `official-20261225-180854`:
  - **`tcp:0x8f/0xd0:s2c`** — 1×, 128 B (18:33:53).
  - **`tcp:0x3f/0x46:s2c`** — 1×, 128 B (18:45:22).
  No catalog record for these opcode/sub pairs → Phase 9 must add them (both 128 B s2c; capture again to
  decode fields). These are the only truly uncatalogued records across ALL official sessions.
- **B (in catalog, unimplemented, now seen) — new beyond the 12-22 set:**
  - **`MMOPlayerState_C.GiftWidget`** (phase 9, none): 1×, 775 B — the **G4 GiftWidget** record, now live on
    the wire (its array/RoomType fields decode from this capture or live reflection).
  - **`MMOPlayerState_C.Update_DM_LeaderBoard`** (phase 9, none): 471×, 512–6463 B — DeathMatch leaderboard
    update, heavy during the DM event (19:05–19:19).
  - **`MMOPlayerController_C.ClinetOpenServerState`** (phase 9, none): 1×, 211 B.
  - **`SocialSystemComponent_C.Client_ObjectEventLogMessage`** (phase 9, stub): 8×, 1–6 B.
- **C (called, now captured):** **`tcp:0x27:chat_item_link`** (phase 4, implemented; 1×, 135 B, 12-26
  02:29:55) — **the chat item-share carrier** ([[re-k384-1-chat-itemshare-clan-shout-iteminfo]]);
  `SocialSystemComponent_C.Client_ExchangeItemRunResult` (phase 4, 8×); `tcp:0x37:event_notify` /
  `event_register` / `event_score_update` (phase 7).
- D/E: same categories as 12-22 (unresolved param layouts; gather-node "no handle table" actors + other TCP
  ports).

## For Phase 9
Across all official sessions the only truly uncatalogued records are the two 12-25 TCP pairs
(`tcp:0x8f/0xd0`, `tcp:0x3f/0x46`) — add them to the catalog. B is the unimplemented-but-live set to
prioritise (AntiCheatMessageToClient, ClientReceiveLocalizedMessage, GiftWidget, Update_DM_LeaderBoard). D
lists param layouts to resolve. The gather-node classes in E (no handle table) are a block of unmodelled
replication worth a catalog pass if gathering is in scope. **Pending:** the G13 never_sent/refused
cross-check (needs phase-9-ahead's catalog additions).
