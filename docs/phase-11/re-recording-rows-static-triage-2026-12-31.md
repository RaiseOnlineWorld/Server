# Recording rows → static triage (2026-12-31 evening)

Classifying the 50 rows of `RE-RECORDING-ROWS-STATIC-2026-12-31.md` into: already-answered,
genuinely recording-only (why), and statically-tractable (assigned to a worker). The client is
closed; all remaining work is offline (WBP/kismet, SDK header, paks/locres, Ghidra on the
unpacked build-17, catalog).

## Already answered (no work)
- **P11-028** RoomType 3-bit category — RE dc8327cc3.
- **P11-032** Lucky-draw join/winners — RE re-c3-p9-131.
- **P11-046** sleeping monster (SleepNpc behaviour, not replicated) — RE re-r5-p9-172.
- **P11-053** Fortune-Teller ExchangeItemRun ResultCode — RE8-14 (re-traced 2026-12-24).

## Genuinely recording-only / server-side (static cannot settle — reason given)
- **P11-033** protocol-matrix re-check rows — each needs a live trial on 17.0.0.
- **P11-036 / P11-049 / P11-074** HTTP golden byte-exact / frozen fixture / can't-regenerate — official bytes; two are permanently frozen (source logs overwritten).
- **P11-040** connection tests (network drop, server restart with 2 clients) — live.
- **P11-050** running ROW Assistant — never captured (needs premium); only live.
- **P11-051** observers keep old name/nation after a change — 2-client live.
- **P11-052** which death sends s2c 0x11 buff-end — two official deaths differ; recording.
- **P11-058** AntiCheatMessageToClient official send-counts — recording (the *shape* is RE8-5; the counts are the server's).
- **P11-075** exp counter at awake-upgrade / level-cap message — recording.
- **P11-117** c2s 0x18/0x03 stand-up golden — no stand-up in the captured session; recording.
- **P11-039 / P11-063** (zone-number + 0x35 halves) — live observation per zone; the Exile-Island gate net-data and `/playerinfo` fill are also live. (Any client-readable zone constants a worker finds get noted, but the 0x35 values are the server's.)
- **P11-043** whether the official server follows a kill with SendClientActionPointsChange — recording (our build is K324/K327).

## Statically tractable — assigned to workers (each: find the WBP/BP/native consumer, settle the shape/fields/codes/texts, mark settled/partly/needs-recording; one doc per row or small group)
**Worker A — market & items:** P11-029 (hired merchant + stall + buy-one + own-stall + My Orders shapes), P11-034 (clan bank open/put/take/log/close), P11-060 (refused NPC buy/sale, empty/unopenable box, costume upgrade, mana/armour-hide shapes), P11-062 (ReceiveLoot / MoveItemFailed / ServerPlayerRocoItem), P11-044 (TryToLootBoxSpecialbox / LootItemSpecial / TyLooatMagic / ItemBoxRec), P11-073 (ServerHideArmor item-0 two meanings), P11-056 (costume rune coupon — which of 4 sockets).

**Worker B — social / chat / events:** P11-038 (s2c whisper shape), P11-069 (tcp:0x27 chat_item_link in Say + Clan), P11-064 (ClinetroomTargetMaster — which event + DefenseString), P11-065 (ClinetSendGameMasterParty — which event), P11-066 (NPC MulticastAgreeReSpawmEmit — which NPCs + ArenaLocation), P11-067 (clan socket shout-monsterinfo keys + rare-drop shout-iteminfo), P11-068 (Client_LuckyDrawInterplayResult / RollingResult — when sent).

**Worker C — combat / magic / buffs:** P11-061 (7 combat records: 0x25 stun, 0x81 magic_trigger_update_base, magic_trigger_clear/execute, Client_UpdateSkillCooldownReduceOrAdd, ClinetMonsterLocation, MultiCastWeponDisable), P11-045 (saved-magic recast calls {magicId@0,endTime@8}), P11-041 (teleport-block push true/false + punishment kinds 9/24), P11-035 (death with skill+scroll buff, logout-while-dead, the 0x11 end records), P11-059 (SendMyInfo/SendSkillPoint send trigger; StartHelperClinet), P11-042 (SendMyInfo/SendSkillPoint — what makes the server send).

**Worker D — king/castle, party/trade, dungeons, zones:** P11-055 (king treasury/tax/notices/bonus + clan-boss entry price — client consumer side), P11-030 (party invite/refuse/accept/leave + trade done/cancel shapes), P11-031 (event-zone wire numbers T3/T10/T23a + Svaland entry rule — client-readable constants), P11-054 (dungeon 15000/15500 level — paks already show no cooked umap; confirm + mark partly), P11-047 (placed-actor gate-0 refusal), P11-048 (monster-summon sigil list), P11-037 (cape-slot 0x29/0x02 shape), P11-070/071/072 (Snowman cast window / Death Valley spawn timings / PawnAtack trigger — note the client-readable half, mark the server-data half).
- **P11-113** New-Year broken-item pool — data-table (event_broken_item): I take this inline.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
