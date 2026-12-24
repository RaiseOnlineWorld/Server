# P9 list — status ledger (loop, 2026-12-24)

Per-row status for every row of `RE-P9-LIST.md`. Legend: **A** answered (cite the doc/commit) ·
**R** resolved in a P9 batch here · **P** partial (core done, named gap) · **B** blocked (why +
what settles it) · **O** open, tractable — queued for a later batch. The static-loop batches are
`re-p9-static-batch*.md`; live rows are batched for the next in-world sitting.

## RE (static)
| P9 | Status | Where / note |
|---|---|---|
| 001 | O | chat command split vs whole — native chat path (Ghidra); queued (A1) |
| 002 | O | CreateNftCharter field-fill — kismet the Export-Char-Scroll widget; queued |
| 003 | A | jail click-distance/item check — `re-build17-crafting-and-class-exports.md`; also RE8-18 |
| 004 | O | item ReqLevel + quiver/arrow `FlySkillConsume` — native (Ghidra); queued |
| 005 | A | pet items 508149410-460 → `re-partA-player-items.md` A2 (DT_PetInfoDB) |
| 006 | P | UserStatus 4 = `USER_STATUS_BLACK` (enums, confirmed); `MultiCastAlanEmiter/Niagra` params/callers = native, queued |
| 007 | O | skill-point copy/gates/reset codes — native (Ghidra); queued (A4) |
| 008 | O | dialog 31 / SkillTransfer / QuestAreaRegion spline — native + asset; partly `re-quests.md` R8/Q1 |
| 009 | A | hired merchant → `re-partA-world-quest-market.md` A6 |
| 010 | A | clan/social + free race change → `re-partA-world-quest-market.md` A7 |
| 011 | B | CFW/Inferno bracket per-team-or-player — 17.0.0 bytecode/recording; base pays per team (A8). What settles: a room-end recording |
| 012-016 | O | P7 sevenfold/castle/kaleb/2ndBoss/dragon = **placed `.umap` actors** — needs cooked-level actor export; queued as a level-read sub-pass |
| 017 | A | deathmatch/narun/mount-race → `re-partA-events.md` A10 |
| 018 | O | HASH length in ServerSendWebShop — native; queued (A11) |
| 019 | O | GM window number-rounding — kismet the GM widgets; queued |
| 020 | O | player vs GM `Client_UpdateSkill…` — client handler; queued |
| 021 | R | iItem/sPercent/RuinType = TArray<int32> — batch 1 |
| 022 | O | Server_ChangeDamageOverrideByClassToClass body — native; queued |
| 023 | A | Server_ScanRuneRates reply → RE8-20 (`re-gm.md`); thunk-only, reply server-side |
| 024 | O | Get/SetTargetAttackRateDeffence/Resistances/ForceAttackDamageGMEvent — native; queued |
| 025 | A | B1 HasActivePremium clock → `re-build17-live-globals-and-clock.md` (PC system time) |
| 026 | B | B2/C3 extra login bytes, s2c end-bytes, 45 frame kinds — native readers (Ghidra); recordings in `C3-recordings.md`. What settles: Ghidra on 17.0.0 + a login recording |
| 027 | A | ctrl calls 111/166 = Server/Client_StatusChangePlayerEquipmentEnabled → `re-c3-new-call-enums.md` |
| 028 | O | B4 AuctionHouse_Remove_Items_Client body — native; queued |
| 029 | B | B5 slow/stun/pin chances, AddDamage halving, crit BuffType 177/178, blind BuffType 20 — Ghidra-deep (analysis wall) or a live sweep. What settles: finished Ghidra analysis / live |
| 030 | B | B6 rest of 16+11 class questions — same Ghidra wall as B5 |
| 031 | O | B7 locked flag / stun-during-cast / MeleAtackSpeed — native 17.0.0; queued |
| 032 | O | B8 RemainingRentalTime after rental end — native; queued |
| 033 | A | B9/C2 23+4 params all uint8 → `re-c2-enum-widths.md` |
| 034 | A | B10 crit gear-score table → `re-build17-live-globals-and-clock.md` / `re-b10-crit-and-formula-impls.md` |
| 035 | P | C4 FISH_* slot read/write fns — structs answered (`re-c4-fish-slots.md`); the read/write fns = Ghidra/live, not blocking |
| 036 | A | C6 ZONE_BONUS → `re-c6-zone-bonus.md` (OFF by K265) |
| 037 | B | "Watcher" scroll (shop product 548) item number — not found in ITEMBASE by name. What settles: `ro-gamedb` name match or a step-22 purchase recording |
| 038 | A | P6-R2 clan socket keys/events → `re-clan.md` P6-R2 (DONE, line in queue-status) |
| 039 | A | P6-R3 join/leave refresh → `re-clan.md` P6-R3 |
| 040 | O | P6-R4 clan object keys (status/ranking/points…) — clan window BP (kismet); queued |
| 041 | P | P6-R5 Server_ClanNameChangeRequest item/codes → `re-clan.md` P6-R5 (partial; item/codes native) |
| 042 | R | ClinetGetGuildMemberInfo Points=ClanPoint i32 / ClanPointFund i32 / Flag u8 — batch 1 |
| 043 | A | P6-R7 assistant rights → `re-clan.md` P6-R3 (ECLANYETKI) |
| 044 | O | clan building-upgrade refund reply — kismet/recording; queued |
| 045 | B | clan speed-ups 607020000-090000 = 8 Kind-191 tiers; reduction server-side — batch 1. What settles: server clan-building config / recording |
| 046 | O | clan shop goods/price/status/history field — clan shop BP (kismet); queued |
| 047 | P | ClanBuffBonuses Last/NextUpdateTime + C2 uint8 confirm — the two update-time fields = receiving BP; C2 uint8 per `re-c2-enum-widths.md` |
| 048 | O | where MonsterDefBonusPercent enters damage — native damage body; queued |
| 049 | O | Clan Bank widgets string-scan + socket pushes — kismet WBP_ClanBankLog/Row; queued |
| 050 | A | leader buys Clan Premium + member reaches bank → Phase 6 tenth round (wired) |
| 051-058 | O | P7 registration/team-rooms/widgets — mix of widget BP (kismet) + record readers; queued |
| 059 | A | king/castle treasury/tax/notices/bonus → 7-29 + 7-18 (`re-events.md`) |
| 060 | O | solo caves/swamp objects — placed `.umap` actors; level-read sub-pass |
| 061 | A | RE8-1 kick text bytes = engine-serialized FText (server-chosen); refused-loot = ELootErrorCodes distribution codes (not text) → `re-combat-records.md` RE8-1 + `re-party.md` F6 |
| 062-066 | O/P | P8 login/connection/nav/boss items — native/engine; several in p8 reports; queued |
| 067 | A | K278 nine never-sent calls → `re-p8q3-s2c-debug-calls.md` (all UNRELIABLE, engine-stock) |
| 068 | B | G-P1-31 actor_self_setup_complete has no reply — client sends nothing. What settles: a later task/decision |
| 069 | O | G-P2-27 ServerSetSpectatorLocation reply — UE5.8 source / native; queued |
| 070 | A | G-P3-18 type-6 transform → `re-mount-pet.md` Q13-4 (Server/Client_UpdateSkillType6 + MAGIC_TYPE6) |
| 071 | O | G-P4-24 nation-transfer appearance keep/reset — native/data; queued |
| 072 | P | G-P4-26 rune/set totals w/o consumer → `re-sets-runes.md` (GearBonuses kept; per-consumer RE) |
| 073 | A | G-P1-25 server timezone → `re-build17-live-globals-and-clock.md` (B1) |
| 074 | A | G-P8-08 /pre-login secret → RE8-4 `re-anticheat.md` (md5(user+salt), salt elided) |
| 075 | R | G-X-08 CharacterAnimals.Flag u8 @0x14 (SDK); client ignores; other structs RE8-19 — batch 1 |
| 076 | A | G-P8-20 worldmap tilesX/Y + NorthRotation → RE8-17 `re-world-item-residues.md` |
| 077 | A | G-P8-21 GM param meanings → RE8-6 + F20 `re-gm.md` |
| 078 | B | G-P3-34 special-skill-area shape — FishAreaSplineBox mesh bounds not in export. What settles: cooked-asset mesh read / observe |
| 079 | A | G-P3-35 OpenLootContainer.Name / LootError FText no codec → RE8-1 (engine FText, server-chosen) |
| 080 | A | G-P3-45 monster-channel RemoteViewPitch16/sleep → F15 (`hdko-npc-ai`/`gap-list`): never server-set (AI-controller/client) |
| 081 | A | G-P3-55 shop-check inputs +0xF41/+0x13B2 → RE8-26(d) `re-gm.md` (writers not static-xref; neutral false) |
| 082 | O | G-P3-59 ShopItem Server_TestShopGiveRewardItem count — kismet ShopItem; queued |
| 083 | O | G-P3-75 buff-held damage inputs +0x14D4/+0x14D8/+0x14E4 writers — native; queued |
| 084 | O | G-P3-104 reset payment item 810410600 usable-flag test — native; queued |
| 085 | A | G-P4-52 ServerPremiumReloadShop/web shop → B9 + L6 `re-premium.md` |
| 086 | A | G-P4-87 no mount on MOUNTRACE → F17 (0x33 handler refuses) |
| 087 | B | G-P4-110 fishing-area size = FishAreaSplineBox mesh — not in export. What settles: mesh-bounds export |
| 088 | A | G-P4-112 gathering stub + node tick → R7 `re-quests.md` (FUN_145674780 decoded) |

## RE (live, our own local server) — batched for the next in-world sitting
| P9 | Status | Note |
|---|---|---|
| 089 | live | K278 trial (9 debug calls sent to own client) — needs the static P9-067 (done) + a GM test sitting |
| 090 | live | A11 AllZoneInfoArray live read |
| 091 | live | B2 sit/stand m_bResHpType (G-P4-64) — partly A1 `re-combat.md` Q-SIT (needs server to replicate) |
| 092 | live | B3 costume/bag/badge/bangle/gorget slot codes [14..23]/[31..39] |
| 093 | live | B4 costume rune coupon socket pick (G-P4-170) |
| 094 | live | B5 Magical Looter box requests (G-P4-88/89) — partly §17 `re-mount-pet.md` |
| 095 | live | B6 MagicSendType/location per cast (G-P3-146/130) |
| 096 | live | B7 sprint+slow speed scaling (G-P4-19/20) — partly A4 `re-combat.md` T29 |
| 097 | live | B8 P-window reads CharacterAnimals.Level/Type/Flag (K202) — offsets done (P9-075); value meaning live/capture |
| 098 | live | B9 web shop bridge/session over zone change |
| 099 | live | B10 craft cooldown display vs sent UTC |
| 100 | live | B11 char-services windows fields/limits (G-P4-150) |
| 101 | live | B12 cape bonus source byte/readers (G-P4-90) — partly RE8-26(c) |
| 102 | live | C1 fishing rod slot (next build) |
| 103 | A | C2 tool slots 24-29 → `RE-live-results.md` |
| 104 | live | C3 Magic Puppet/ROWA HUD time (next build) |
| 105 | live | C4 multi-use scroll remaining-uses record (next build) |
| 106 | live | A9 GM reward types — GM panel bytecode / GM session |
| 107 | A | C5 clan bank Type = EBankaServer 2-bit → `re-live-batch-20261223.md` (live-read) |
| 108 | live | C7 server-side gather/fish buff read |
| 109 | live | T10 five 17.0.0 requests |
| 110 | live | accepted-quest-once w/o ClinetCoplateAcceptQuest |
| 111 | A | RE8-9 monster navmesh height → `RE-live-results.md` A3 |
| 112 | A | C1 client-17 vs local server → `re-build17-live-session-20261223.md` |
| 113 | A | G-P1-28 no ServerMove* RPC → blockers.md C-13 (answered area) |
| 114 | live | G-P2-18 remote-pawn mana rep — FRepLayout live / Ghidra |
| 115 | A | G-P2-19 0x02 angular-velocity → `RE-live-results.md` A3 |
| 116 | A | G-P3-19 BoxDropType enum ptr → L4 (plain u8, no enum) |
| 117 | A | G-P2-31 net indices 12/216 → batch 4-D (all 857 proven) |
| 118 | A | G-P3-37 DropBox relevancy → `RE-live-results.md` A2 |
| 119 | P | G-P3-134 skill revive → L5 `re-world-item-residues.md` (scroll carrier = live trace) |

## Tally (this ledger)
- **A (answered, cited): ~40 rows** closed by mapping to existing committed docs.
- **R (resolved here): 2** (021, 042, 045, 075 counted in batch 1 — 045/075 partly blocked).
- **P (partial): ~8.**
- **B (blocked, why stated): ~8** (011, 026, 029, 030, 037, 045, 068, 078, 087 — recordings / finished Ghidra / server config).
- **O (open, tractable, queued): ~35** static → worked in the next batches (kismet widgets, native Ghidra bodies, `.umap` level reads).
- **live: ~22** → next in-world sitting.

Next static batches target the **O** rows by method: (b2) kismet widget cluster (002, 019, 040, 044, 046, 049, 082), (b3) `.umap` level-actor reads (012-016, 052, 060), (b4) native Ghidra bodies (004, 007, 018, 022, 024, 028, 031, 048, 069, 083, 084).

No network addresses / player data / keys in this ledger.
