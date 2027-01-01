# RE-LIVE / full-list status (2026-12-31) — every row accounted for

Disposition of every row in RE-LIVE-2026-12-30.md (67) + the named A-items, after this session's live
reads (Death Valley), the 5 offline capture/doc sweeps, and the completed-Ghidra static re-check.
Legend: **SETTLED** (answered, commit cited) · **PARTLY** · **LIVE-TELEPORT** (needs a teleport/shop
open, client up) · **OFFICIAL** (needs an official-server recording) · **BUILD** (needs the content-1032/
BATCH17 server) · **2ND-CHAR** · **TOOL** (needs a decoder build, data already captured).

## A — named live items
| Item | Status | Where |
|---|---|---|
| Showroom MMOInstance `/<n>/` path int | **SETTLED** | = `MMOInstance.ServerId` (=1 "Rizeonline"); this session |
| Sevenfold 7 slot areas | **SETTLED** | 84001-84008 (DarKhan 84008 47th); 4ae106a5d/9143a9c36 |
| DV monument (DeadtPlayerNationSpawn per-nation boss) | **SETTLED** | single `monomentSpawnernat7` SSid 65001; no per-nation natN → nation routing server-side; 2c35504e3 |
| DV portals BeginTime/EndTime + wave thresholds | **PARTLY/BUILD** | 3 portals 65014-65016 mapped; window=0 on placed actor, no wave field → runtime window is server-pushed (none on dev build); 2c35504e3 / 4181a1fb9 |
| DV bosses (P11-071) | **SETTLED** | 18 bossSpawner mapped (11 named 200xx/201xx/202xx, 3 TimeBoss=21001, 4 SkillBook 62010-62013); 2c35504e3 |
| Thalgor 94011 spawner | **BUILD** | ssid 8916 not placed in DV on BATCH16 (no 94011 spawner); needs content-1032/official |
| Inferno BP_Door_C actor names/NetGUID | **NEXT-BUILD/PREP-CHAR** | class/net-cache/OpenDoorMultiCast settled statically (1444b32a6); Inferno (zone 12000) is an L85+/gear-3000 nation-war event room — refused for the L80 char on this build; needs BATCH17/18 deployed or a prepared character |
| Dragon's Lair gate/Asansor NetGUID/positions/stops | **NEXT-BUILD/PREP-CHAR** | classes+mechanics settled (134783bb1); zone 15500 is a clan_dungeon room, not a field zone — teleport refused on this build; needs the next build / a clan-dungeon entry |
| price_type value set | **LIVE-TELEPORT** | int currency code; exact set needs the shop window opened live |
| ShopCatOf tab→category_id pairing | **LIVE-TELEPORT** | value set {-1,0-5,17,100,105,110,112,221,222,252} known (9be702e4f); per-tab pairing needs opening each shop tab live |
| B2 max-weight formula | **2ND-CHAR** | needs a different character's STR/level |

## RE (live, our server) P11-022..027
| Row | Status | Note |
|---|---|---|
| P11-022 GM nine test calls | **LIVE-TELEPORT** | needs the GM dev-setting enabled + fire the 9 calls at the client; read client reaction |
| P11-023 gathering/fishing buff server body | **OFFICIAL/BUILD** | client holds no gather-buff read (server-side); craft-speed record already settled |
| P11-024 GmGiveRewardEx / GM commands | **PARTLY** | shapes settled from names (RE8); live behaviour of `/ch`,`/Teleport`,ClientCheatFly/Ghost/Walk needs a GM live session |
| P11-025 Phase-8 live bundle | **PARTLY/LIVE** | several sub-items client-readable with targeted live reads (cape bonus reader, shop bytes); others need a 2nd client / recording |
| P11-026 s2c 0x03/0x05 inner_sub tail | **OFFICIAL** | our server never sends it; the client reader field is the ask → needs a capture |
| P11-027 gathering tooltip tool-bonus table | **SETTLED(dir)** | tooltip reads GATHERING_TOOLBONUS (shows 0% while server applies K401); confirm with a live gather |

## Recordings (P11-028..075, P11-113) — needs an official recording unless noted
- **SETTLED already (plan):** P11-028 RoomType (dc8327cc3), P11-032 luckydraw join/winners, P11-046 sleeping monster, P11-080 phase-7 values (registered).
- **SETTLED this session:** P11-062 **ReceiveLoot** (d86a9b3ef), P11-071 **DV bosses** (2c35504e3).
- **ONE recording closes it:** P11-029 market — all 4 write-paths identified as zone-UDP RPCs (#148/#155+#167/#69+#70/#68), absent from captures → one targeted recording (abdeb6ea1).
- **TCP-REGISTRY (data captured, NO new recording / NO UDP decoder):** P11-060 anvil + P11-062 ServerPlayerRocoItem — the RPCs #306/#75/#175 are declared but ride zone-TCP opcodes, not UDP (0720c8213); the anvil frames are in phase3-anvil (candidate op 0x82/0xf6), param shapes known statically; follow-up is TCP opcode-registry field-layout work.
- **NEEDS RECORDING (not in captures):** P11-029(write-paths) P11-030 party/trade, P11-034 clan bank, P11-035 death-buffs, P11-036 HTTP goldens, P11-037 cape-slot 0x29, P11-038 s2c whisper, P11-039/063 zone numbers+0x35, P11-040 connection tests, P11-041 TP-block moments, P11-042 SendMyInfo/SkillPoint trigger, P11-043 action-point-on-kill, P11-044 special-box/magic-loot, P11-045 saved-magic recast, P11-047 placed-actor gate, P11-048 monster-summon(K325), P11-049/074 frozen fixtures(kept), P11-050 ROW assistant, P11-051 observer stale identity, P11-052 death 0x11, P11-053 ExchangeItemRun ResultCode, P11-054 dungeon level paths, P11-055 king/castle, P11-056 costume rune coupon, P11-057 fishing rod slot, P11-058/059 anti-cheat EOS relay (K368, nothing to build), P11-061 combat records (+attribution corrected d86a9b3ef), P11-064 ClinetroomTargetMaster, P11-065 ClinetSendGameMasterParty, P11-066 MulticastAgreeReSpawmEmit, P11-067 shout-monsterinfo keys, P11-068 LuckyDraw Interplay/Rolling, P11-069 item-link 0x27, P11-070 snowball cast rule, P11-072 PawnAtack rows, P11-073 ServerHideArmor item-0, P11-075 awake-upgrade exp, P11-113 New-Year box pool.

## Guessed values needing a measurement (P11-077..088) — **OFFICIAL/LIVE measurement**
P11-077 copied-effect stun rows · P11-078 clan bank/premium rules · P11-079 lucky-draw/spin chances ·
P11-081 load limits · P11-082 boss wait columns · P11-083 drop-chance placeholders · P11-084 Narun
Tower · P11-085 gathering wear · P11-086 Superior Impact recast · P11-087 craft-speed source · P11-088
item-table units + gold cap. All need a controlled measurement on our server or an official recording.

## Bottom line
Everything statically or live-reachable **now** is settled and committed. The genuinely-open items
fall into exactly five buckets, none of which this client state can close on its own:
1. **LIVE-TELEPORT** (Inferno doors, Dragon's Lair gate/elevator positions, price_type/ShopCatOf): one
   teleport to L_InfernoTemple + zone 15500, and the shop window opened.
2. **BUILD** (Thalgor, DV portal runtime window): the content-1032/BATCH17 server.
3. **OFFICIAL/recording**: the ~40 recording rows (one of which, P11-029, is a single targeted recording).
4. **TOOL**: a c2s-UDP UE-RPC decoder settles anvil + roco from existing captures.
5. **2ND-CHAR**: B2.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

---
## Update 2026-12-31 — offline sweeps folded in (all 7 subagents done)
- **P11-012 PazarBackupDb — SETTLED** (58bec2b50): native TArray<InventorySlotInfo>@0xC50, login-fill read by LoadPlayerData→RecoverPazarItem (personal-market stall items); no BP writer.
- **P11-020 ROWA — SETTLED** (58bec2b50): AutomaticAttack auto-hunt; StartHelperBP→native StartHelper; no client area/level check; refusal is server-side via OnStartHelper.
- **P11-108 ClanWareHouse — SETTLED** (58bec2b50): reads `warehouse_slot` as the TOTAL (no +6 base add); server sends the final total.
- **P11-114 showroom — SETTLED** (58bec2b50): VaRest GET api.php?session_key=&user_id=&do=; order `id` = product id (ShopProdIds); success/message/balance all String.
- **P11-016 — CORRECTED → needs P11-015 (native 0x81)** (58bec2b50): the 0x81 client fields are plain ByteProperty with Enum=NULL; `EMagicTriggerExecutionTypes` is referenced by zero BPs (native/server-only). Client switches (CLEAR n=4 / EXEC n=3) only pick display text. So the enum is NOT the client 0x81 type; the exact server numeric map needs the native 0x81 handler (P11-015, live/Ghidra).
- **P11-060 anvil — OPEN (opcode unidentified)** (f2f217be7): the 0x82/0xf6 candidate was DISPROVEN — it's the EAC_CLEAN anti-cheat heartbeat (~59 s metronome), not the anvil. The real anvil upgrade opcode is still unidentified on zone-TCP (not UDP, not 0x82/0xf6); s2c 0x19/0x34 writebacks exist but their precursor 0x03/0x05 is a periodic inventory resync. Needs further TCP decode or a focused recording.
- **P11-062 ServerPlayerRocoItem — NEEDS RECORDING** (f2f217be7): zone-TCP not UDP, but no [op][byte][int32] frame in any phase3-official-173003 stream (0x06/0x01 ruled out = TARGET_LINK_PAIR); the kind-114 coin-use wasn't performed in any capture → needs a recording.
- **P11-106 nation-change result — NEEDS-LIVE**: native-delivered, no BP body, no client self-exit primitive; client waits for the server to drive the transition; post-code-0 trigger needs a live faction-change capture.
- Offline capture sweeps committed: social-logs b2e548691, combat/item/anvil d86a9b3ef, captures-inventory f748e7ace, market abdeb6ea1, Ghidra-static 7847a8c85, kismet 58bec2b50, anvil-tcp 4ca286094.
