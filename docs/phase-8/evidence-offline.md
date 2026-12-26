# Phase 8 Task 28a: what the official recordings prove

Written 2026-12-22. No build and no Rust test was run for this task (K225). Sources: the recordings of 2026-12-06, -10 and -12 (client build 2026-12-04) and the recording of 2026-12-22 (build 2026-12-17: rogue, level 15 to 26, XP premium). Read with `ro-pcap` and `tools/drop-tables`. No player's name, id or address is in this file.

## 1. Open rows and guesses the recordings answer

Sorted by what a player notices. "Row" = `docs/phase-1/gap-list.md`; "line" = `docs/phase-3/guessed-values.md`.

| Subject | Row or line | Answer | Evidence |
|---|---|---|---|
| Several levels in one gain | line 102 | **Ours is wrong.** One gain = one level; the rest of the exp is kept uncut | 28 of 28 level-ups exact, the last 23 with hundreds of millions of exp left over |
| HP at a level-up | line 103 | **Ours is wrong.** HP is filled to the old maximum, then the maximum rises. MP undecided (it was full) | the first 9 level-ups looked at; in 8 HP was below the maximum |
| `newExp` of a level-up | line 99 | the maximum of the new level | 28 of 28 equal `LEVEL_UP` |
| Pet | G-P4-83 | spawned by the server as an actor (`Pet_C`), driven and looting by the server; summoned and dismissed by the same skill cast | 7 summons, 6 dismissals, 194 pick-ups |
| Drop chances | G-P3-143 | one official table: monster 50036 has group 3 at 300, Aarvad Essence at 1500, group 8001 at 30 of 10,000 | 1 message, section 3 |
| Monster regeneration interval | G-P3-131 | 9 s, as we have it | 29 intervals between ticks: median 9.01 s, 8.58 to 9.27; 73 of 79 rises are exactly 5 % of the maximum, 5 stop at the maximum, 1 is neither |
| Monster respawn | `spawn_point_entry` | field monsters 9.0 to 12.4 s after the death (nine kinds, build 2026-12-17); Mountain Harpie 46.0 s | 232 and 15 |
| Running ROW Assistant | G-P4-130 | start: s2c 0x83 with `mode` 1, `is_active` 1; stop: `mode` 2, `is_active` 0; in between nothing is pushed. The two bought times (`helper_premium_current_minutes`, `helper_power_total_minutes`) fall by the minutes used, seen at the stop; `helper_premium_power_limit` rises by the same number, `helper_premium_limit` stays | 17 starts, 16 stops |
| Refusal text of the assistant | G-P4-131 | "ROWA is unavailable for non-Premium and Elite Premium users." The two texts the row asks for (channel, no time) were not seen | 2 |
| Use of a Magic Puppet | G-P4-132 | `ServerPlayerHelperUpdate(itemslot)`, then the weight and the removed item. No text | 1 |
| `RemainingRentalTime` | G-P4-07 | an end time in seconds: delivery + 7 days, on bound shop pieces | 4 pieces |
| Sale of several items | G-P3-56 | one request; one `UpdateInventoryNativeRobItemClinet` per slot, then ONE `ChangeGoldClinetSend` with the sum | 1 sale of 16 slots |
| Monster skills | G-P3-51 | captured now: `AIFlyAtack` (new index 188, 29 calls), `MultiCastAgreeAlanSkill` (191, 33) and `MultiCastAgreModePlayAnim` (194, 32) on monster channels, in the same block behind an `hp` update. Names by the +10 shift; their parameters are NOT decoded yet | 94 calls, from 20:42 on |
| Loyalty from monsters | G-P3-106 | still never sent | no call after more than 200 further kills with exp |
| `ClinetSendPlayerLevel` | G-P3-100 | still never sent | none at 9 more level-ups |
| `mana` / `MaxMana` | G-P2-18 | supported again: only the own pawn's open carries them | 16 pawn opens |
| Arrival in Death Valley | G-P2-32 | yaw 90.2 degrees | 1 arrival (2026-12-06) |
| A sent `FText` | G-X-01, part | flags u32 (8), history type u8 (0), namespace, key, source text; only the form with a key | 4 calls of `AddInfoLogWindow`, 986 bits |

More detail: the quests and items in the reports of Phase 5 (`p5-quest-evidence-official.md`) and Phase 4 (`item-use-evidence-official.md`), both kept outside the repository.

**Still open, looked for and not found:** the ranged montage (G-P3-145), the refusals of the shop (G-P3-56, the rest), reasons 1 and 3 of a refused town return (G-P3-90), a resurrection offer (G-P3-134), stun records (G-P3-87), a special box (G-P3-122), a costume enhancement (G-P4-170).

## 2. Goldens

**Cut** (`tools/drop-tables/cut_goldens.py <capture directory> [--new <recording>]`; ids replaced, names scanned for):

| Fixture | Holds | Read by |
|---|---|---|
| `2026-12-04/phase8/tcp-rows` | 69 zone TCP records of 14 kinds, among them those of G-P3-33: s2c 0x21, 0x25/0x01, 0x26, c2s 0x22, 0x18/0x00, 0x18/0x03 | `ro-protocol::recorded_rows_golden` |
| `2026-12-04/phase8/npc-updates` | 48 property updates of monsters: hit, regeneration, death, corpse end, respawn (G-P3-48) | the same |
| `2026-12-04/phase8/udp-rows` | 78 calls of 17 kinds, parameters only | no test yet |
| `2026-12-17/udp-params` | 71 calls of 13 kinds of the new build, parameters only: quests, level-ups, refusal text, bag, loot | no test yet |

**Not cut, because they name players** (they need a converter that replaces the name): `UpdatePazarPreview`, `AuctionHouse_Buy_Items`, `ServerPazarKurNativeV2`, `Client_GetPlayerRanking`, `Client_SyncDPSMeter`, `ClinetSendPartFrame`, `Client_SyncPartySkillDepot`.
**Not cut on purpose:** `Client_GetItemDropInfoOnServer` (section 3).
**Seen in recordings without a golden and left for their phase:** `event_notify` (2), `Client_GetDailySignInRewardItemResult` (11, always code 103), `Client_UpdateSequentialDetails`, `ClientExternalBonusInfo`, `UpdateAcceptedCompletedQuests`, `player_change_mount`, `gate_teleport_request`, `channel_change_request`, `write_log_from_server`.

## 3. The one official drop table

`Client_GetItemDropInfoOnServer`, recording phase3-anvil-20261212-203244, frame 219928, 1,234 bits, read to the last bit.

**How it came about:** not by play. The prototype's proxy ran that evening with a rewrite that turned the client's NPC requests into `Server_GetItemDropInfoOnServer`. No other recording holds a request or an answer. Asking again that way is ruled out: requests are never rewritten.

**Independent check:** with +20 % premium as a percentage of the chance, 1500 becomes 18 %. Over nine other monster kinds on 2026-12-22 Aarvad Essence was in 42 of 231 boxes: 18.2 % (95 %: 13.7 to 23.7). That each of them has 1500 is not shown.

## 4. The client build 2026-12-17

`tools/drop-tables/builds/2026-12-17.toml` lists the moved indexes; the catalog stays at 2026-12-04. Functions were added and removed in `ModularPlayerCharacter_C` (shifts -1, +6, +10, +6, +5 along the list) and `MMOPlayerController_C` (+2 to +6); no shift was seen in `SocialSystemComponent_C`. All parameter and property layouts that were read are unchanged. In zone TCP the records s2c 0x01, own spawn 0x03/0x01, 0x35/0x01 and a part of 0x03/0x06 no longer read with our layouts.

## 5. The scripts (`tools/drop-tables`, plain Python)

| Script | Does |
|---|---|
| `find_field_map.py` | finds which old function each field index of another build is |
| `drop_tables.py` | per monster: boxes, loot, gold, exp, pick-up, respawn; stops when a layout does not fit |
| `drop_info.py` | prints official drop tables, if a recording holds one |
| `cut_goldens.py` | cuts the fixtures of section 2 |
| `zone_udp.py`, `zone_tcp.py`, `layouts.py`, `masking.py` | the readers; every text is masked as it is read |
| `test_masking.py` | proves the masking |

Not built: damage taken and effects put on the player as tables. The records for them are read (`zone_tcp.py`), the tables are not written.
