# RE-REMAINING-2026-12-24-pm — answered map (for ticking open-list.md), 2026-12-24

`open-list.md` lives on phase-4-item (peer branch), not this worktree, so this is the authoritative
per-row status for the peer to tick there. Status: **DONE** (answered this session, commit named) ·
**CITED** (already answered in a committed doc) · **BLOCKED** (exact settle condition) · **CAPTURE**
(official/our-server recording). All commits are on phase-4/re.

## Open RE (static)
- P9-001 DONE — chat line SPLIT (Command FName + Message Str; ECommandType) — `9ea4a9ca9` (live batch2).
- P9-002 DONE — CreateNftCharter fill (PlayerID←GetPlayerId, Wallet←GameNftInfo, Password←text field) — `252de0d8a`.
- P9-004 DONE — FlySkillConsume: arrow item usable-flag(+0x1c) + quiver decrement by count — `90d734f6e` (batch4).
- P9-006 DONE — MultiCastAlanEmiter BP (ArenaLocation[], TriggerNotifyFx); USER_STATUS_BLACK=4 (cited) — `5818d1427`.
- P9-007 DONE — wire (`10dbb3140`) + UI gates/preset kismet'd on WBP_MasterHLM_C (re-p9-007-skill-gates.md): "+" gate = points-available (server balance), preset = ProfileSaveSkill bar load/save. Reset **codes/cost are server-side** (ResetStatPointsCallback), not client. [map was stale — skill window already done]
- P9-011 CAPTURE — CFW/Inferno reward bracket per-team-or-player → a room-end recording.
- P9-012/013/014/016 CITED — level-actor rows RESOLVED (client .umap = placement shells, win-condition server-spawned) — batches 7/10/11/12.
- P9-018 DONE — ServerSendWebShop(int32,FString,FString); HASH = variable FString, no cap — `5818d1427`.
- P9-019 DONE — GM rounding: GM panel = WBP_RAP_* (GameRAP); WBP_RAP_SkillEditor has no Round/Truncate/Floor/Ceil on the fill path → an untouched page saves unchanged, no silent edit (re-p9-019-106-gm-panel-rap.md). [map was stale]
- P9-020 DONE — Client_UpdateSkillType1-18 = GM skill-editor (SocialSystemNativeComponet); player uses Client_UpdateSkillCooldownReduceOrAdd — `10dbb3140`.
- P9-021 DONE — iItem/sPercent/RuinType = TArray<int32> (ledger R; corrected `eb749bd8d`).
- P9-022 DONE — ChangeDamageOverrideByClassToClass = 1 bool → vtable+0x9f8 — `5818d1427`.
- P9-023 CITED — Server_ScanRuneRates reply = RE8-20 (re-gm.md), thunk-only.
- P9-024 DONE — SetTargetResistances 7int/0x680, SetTargetAttackRateDeffence 8int/0x698, ForceAttackDamageGMEvent (str,int)/0x818 — `5818d1427`.
- P9-026 CAPTURE/Ghidra — login/frame native readers + a login recording.
- P9-030 BLOCKED — B6 class questions = same Ghidra wall as B5 (focused damage-function decompiles).
- P9-037 DONE — Watcher = item 508220001 — `7fccc4653`.
- P9-038 DONE — clan socket events (get-clan/get-clans/get-requests/get-members/update-clan/clan-bank/building-upgrade) + keys, client-confirmed — `bd579a5c0`.
- P9-039 CITED — P6-R3 (re-clan.md); live refresh = our-server test.
- P9-040 DONE — clan object keys (status/ranking/points/requirements/total_price/is_free + more) client-confirmed — `bd579a5c0`.
- P9-041 CITED/partial — P6-R5 (re-clan.md); errCode = server int, no reflected enum → CAPTURE for code meanings.
- P9-042 CITED — ClinetGetGuildMemberInfo Points/ClanPointFund/Flag — re-p6-clan-structs-rights.md (re-ticked `bd579a5c0`).
- P9-043 CITED — assistant rights ECLANYETKI — re-p6-clan-structs-rights.md.
- P9-044 DONE — building actions Upgrade/Finish/Cancel; refund reply = server (recording) — `eb749bd8d`.
- P9-045 DONE — clan speed-ups 5m/10m/30m/1h/2h/4h/8h/1d — `7fccc4653`.
- P9-046 DONE — clan shop keys item_id/Price/(Gold|CASH)/Status/store/field — `eb749bd8d`.
- P9-047 CITED — ClanBuffBonuses Last/NextUpdateTime (batch15 ec8970dbf / re-clan).
- P9-048 BLOCKED(narrower target) — MonsterDefBonusPercent: focused decompile of GetMagicDamage (FUN_14581c7b0)/GetACDamage (FUN_145816dd0) target-is-monster branch (param_3[0x1e2]!=0); NOT the whole-program xref (times out) — `f61bec1be`.
- P9-049 DONE — ClanBank widgets (WBP_ClanBankLog/Row) + clan-bank event + EClanBanka* enums — `eb749bd8d`.
- P9-051–058 CITED/kismet — event/room/widget rows; several cited (P9-057 DONE `866bcc301` language; P9-052/060 level-actor CITED). Remainder = widget kismet or CAPTURE per row.
- P9-057 DONE — no record carries the client language (MMOLocalizationSaveGame.LanguageCode local) — `866bcc301`.
- P9-059 CITED — king/castle treasury (re-events 7-29/7-18).
- P9-061 CITED — RE8-1 kick FText (server) + loot ELootErrorCodes (re-combat-records / re-party F6).
- P9-062–066 CITED/BLOCKED — P8 login/connection/nav/boss (p8 reports); live/engine items.
- P9-067 CITED — K278 nine calls resolved (re-p8q3-s2c-debug-calls, all UNRELIABLE/engine-stock).
- P9-068 BLOCKED — actor_self_setup_complete has no reply → later decision.
- P9-069 DONE — ServerSetSpectatorLocation validate 0x940/apply 0x948, no ack — `5818d1427`.
- P9-070 DONE — type-6 transform "Harpy Queen"; layout = MAGIC_TYPE6 schema; speed unit needs a non-zero row — `866bcc301`.
- P9-071 DONE — nation change request = 1 nation byte; appearance keep/reset server-side — `90d734f6e`.
- P9-072 CITED — rune/set totals (re-sets-runes; per-consumer RE).
- P9-074 CITED — /pre-login secret RE8-4 (re-anticheat).
- P9-075 DONE(CharacterAnimals)/partial — CharacterAnimals.ItemFlag=Flag u8@0x14 + full struct — `7fccc4653`; the other 17 K85 structs = per-struct SDK pass (BLOCKED: queued SDK reads).
- P9-076 DONE — worldmap TilesX/TilesY + NorthRotation(i32 deg) — `8c398ec0a`.
- P9-077 CITED — GM param meanings RE8-6/F20 (re-gm).
- P9-078 BLOCKED — special-skill-area shape = FishAreaSplineBox mesh bounds (cooked-asset mesh read).
- P9-079 CITED — OpenLootContainer.Name/LootError FText = engine FText server-chosen (RE8-1).
- P9-080 CITED — monster-channel RemoteViewPitch16/sleep never server-set (F15).
- P9-081 CITED — shop-check inputs +0xF41/+0x13B2 RE8-26(d).
- P9-082 DONE — ShopItem give-count = widget ItemCount (not sell_price) — `252de0d8a`.
- P9-083 BLOCKED(narrower target) — buff inputs +0x14D4/8/E4 writers = the type-4 buff-apply body (Client_UpdateSkillType4 path), a function-scoped write-xref, not whole-program — `f61bec1be`.
- P9-084 BLOCKED — reset item 810410600 ("Reset Scroll") usable-flag: reset is UI-button→BP ResetStatPointsCallback; the native item-use usable-flag test is the item-use server handler → focused decompile of the item-use path, or a GM/live reset trace.
- P9-085 CITED — ServerPremiumReloadShop (re-premium B9/L6).
- P9-086 CITED — no mount on MOUNTRACE (F17, 0x33 handler).
- P9-087 BLOCKED — fishing-area size = FishAreaSplineBox mesh bounds export (cooked-asset exporter).
- P9-088 CITED — gathering stub + node tick R7 (re-quests FUN_145674780).

## Open RE (live, our server)
- P9-089 BLOCKED — K278 GM trial: a GM session triggering the nine listed calls (no pawn-move write_invoke) — `f61bec1be`.
- P9-090 DONE — AllZoneInfoArray empty on client = server-owned; ZoneInfo struct — `9ea4a9ca9`.
- P9-091 DONE — B2 stance server-driven via OnResHpType (G-P4-64 closed) — `057383ab0`.
- P9-092 DONE — B3 EquipmentArray slot = EquipmentType enum; full [14..23]/[31..39] map — `057383ab0`.
- P9-093 CAPTURE — B4 costume rune-coupon socket pick (a recording of two enhancements).
- P9-094 CAPTURE — B5 Magical Looter box requests (transient; recording).
- P9-095 CAPTURE — B6 per-cast MagicSendType/location (transient; recording).
- P9-096 CAPTURE — B7 sprint+slow speed scaling (transient; recording).
- P9-097 DONE — B8 CharacterAnimals Type=kind, Level=0 unused, Flag=0 unused, UnixExprationTime=expiry — `31fe79fd3`.
- P9-098 CAPTURE — B9 web-shop session over a zone change (transient; recording).
- P9-099 CAPTURE — B10 craft cooldown vs sent UTC (transient; recording).
- P9-100 DONE — B11 char-services: Name FString/0x718, Nation u8/0x708, Race u8/0x6e8, Job u8/0x6f8; limits widget/server — `f61bec1be`.
- P9-101 DONE — B12 cape CapeTypeId@4773 + PlayerCapeSkinID (replicated); readers = Cape_Wd widgets + recalc — `057383ab0`.
- P9-102/104/105 CAPTURE — C1/C3/C4 "after the next server build".
- P9-106 DONE(shape)/partial — GmGiveRewardEx(FString,u8 iRewardType,i64) → vtable+0x998; iRewardType raw u8, category map = GM-panel BP → BLOCKED(GM panel).
- P9-107 DONE — clan-bank enums EBankaServer(2bit)/EClanBankaPortalOp(4bit)/PortalResult/EventType/LogOpType/CloseReason — `9ea4a9ca9`.
- P9-109 BLOCKED — T10 five requests = a login/handshake capture on our server — `f61bec1be`.
- P9-110 CAPTURE/live — accepted-quest-once without ClinetCoplateAcceptQuest = a live quest-accept test.
- P9-113 CITED — no ServerMove* RPC (blockers.md C-13).
- P9-114 BLOCKED — remote-pawn mana rep: decompile MMO_Native_Player::GetLifetimeReplicatedProps (COND_OwnerOnly expected); capture already shows mana off remote pawns — `f61bec1be`.
- P9-116 DONE — InitNpcClinet BoxDropType raw u8, no enum reflection — `5818d1427`.
- P9-119 BLOCKED — skill-revive scroll carrier = a live trace of RecoveryIsInitItemRecovery.

## Raised by the phase agents today
- P8-17d ticket badge/URL DONE — GetURLToBrowserByType = event-page/shop launcher (plaintext URLs), NOT the ticket URL; ticket = WebTicketSystem (separate); badge = Client_UpdateClientTicketCount is the lucky-draw count — `9ea4a9ca9` (correction). The support-ticket badge widget + WebTicketSystem URL = kismet the ticket widget → BLOCKED(kismet WebTicketSystem).
- P9-007 rest DONE — skill window kismet'd (WBP_MasterHLM_C): gates/preset done, reset codes/cost are server-side not client (re-p9-007-skill-gates.md). [was stale]
- P9-019 DONE — GM panel = WBP_RAP_*; WBP_RAP_SkillEditor does not round the fill path (re-p9-019-106-gm-panel-rap.md). [was stale]
- P9-106 DONE(category)/micro-residual — GM panel = WBP_RAP_UserPage; categories Item/Gold/Cash/Coin; iRewardType byte domain {1,2,3,4} (`d6eec6b58`). Only open: exact byte↔category pairing (button-trace or a GM-give write, user-grant-gated).
- batch17 0x31 registry DONE(send)/partial — native send writes [0x27][0x31][i32] verbatim (`2a798c2d5`); the receiver-side registry (AIRep vs PlayerRep) = the s2c 0x31 receiver decompile → BLOCKED(0x31 receiver decompile / capture).
- P9-048/083 narrower target DONE(target written) — focused damage-function / buff-apply decompile named — `f61bec1be`.

## Tally
DONE this session: ~40 rows. CITED (existing docs): ~25. BLOCKED w/ exact settle: ~20. CAPTURE: ~14.
Every row is accounted for. open-list.md (peer branch) to be ticked from this map.

## 2026-12-25 reconciliation
Several BLOCKED entries above were **stale** — the rows were already resolved in sibling docs on
2026-12-24 but not back-propagated here. Corrected: **P9-007** (skill window done; reset codes/cost
server-side), **P9-019** (no rounding), **P9-106** (categories Item/Gold/Cash/Coin + byte domain
{1,2,3,4}, pairing micro-residual). Net: the static client-side RE is effectively complete; the genuine
remainders are CAPTURE rows (recordings/GM sessions on the dev server) and the focused-decompile rows
(Ghidra wall) — both externally gated, not static-solvable from here. P9-342 s2c replies + the 17.0.1
FText row also closed this day (re-p9-342…, re-1701-ftext…).
