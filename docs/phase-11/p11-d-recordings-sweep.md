# P11 sweep D: what the official recordings settle (2026-12-29)

Rows P11-042, -043, -050, -051, -053, -058, -059, -072, -075 and the measurement rows P11-077 … -088. Every
number below is a count or a value of the own character, taken from the official recordings already in
`captures/` (no new recording). No capture bytes, keys, names, ids of other players or addresses are kept.

## Method

One ordered timeline per recording, both directions: zone TCP records (decoded by the catalog's opcode
tables) and zone UDP calls and property tapes (field indexes from the build layer of the recorded client),
built from `tools/capture-inventory/capture_tally.py` and the `tools/drop-tables` readers (every text
masked), read through `.superpowers/scripts/capture-lock.sh`. Build layers: 2026-12-04 for the recordings of
2026-12-12, 2026-12-17 for 2026-12-22, 2026-12-23 for 2026-12-25 and -26. The scratch script and its
outputs stayed in the worktree's git-ignored `tmp/`.

| Recording | Zone sessions | What it holds for these rows |
|---|---|---|
| 2026-12-12 session A (`phase3-official-…173003`) | 6 | two refused ROW Assistant starts |
| 2026-12-22 (`official-drop-all-MERGED`, 17.0.0) | 3 | 41 own level-ups, 97 stat points, 91 skill point requests, 21 ROW Assistant runs, 611 anti-cheat pairs |
| 2026-12-25 session 1 (`official-20261225-180854`, 17.0.1) | 4 | 8 chest openings through `Server_ExchangeItemRun` |
| 2026-12-25 drops 1 (`official-drops-20261225-185119`) | 2 | 15 player kills in the event zone 18501, one ROW Assistant run |
| 2026-12-26 (`official-backup-20261226-021055`) | 6 | the Land of Despair (15000, Easy) boss kill, a ROW Assistant start in the dungeon |

**Caveat for earlier counts.** `scripts/pcap-rpc-tally.js` of the Node prototype names UDP calls from its own
field tables, which do not follow the 17.0.x build layers: on these recordings it reports, for example,
`SendSkillPoint` 81 times on 2026-12-22 and 44 times on 2026-12-26, where the catalog-indexed decode finds
none (the 44 are `UpdateInventoryNativeRobItemClinet`, 67 bits, field 177), and `ChangeExpClinet` once on
2026-12-26 against 23. The RE answer `72bddbc49` (`docs/phase-9/re-w2-p9-159-actionpoints-levelup.md`) was
built on that tally: its conclusion "a kill never sends `SendClientActionPointsChange`" is wrong for bosses
and player kills (below); its other counts should be read again with the catalog-indexed decode.

## P11-042 and P11-059: `SendMyInfo` and `SendSkillPoint`

Neither record occurs in any of the recordings above. Against that:

| Event (2026-12-22) | Count | The official answer |
|---|---|---|
| a stat point (`PointChangeServer`) | 114 | `PointChangeClinet` 97 times; the 17 others unanswered (no free point) |
| a skill point (`SkillPointChangeServer`) | 91 | `SkillPointChangeClinet` 91 times (20 `succes` true) |
| an own level-up | 41 | `ChangePlayerLvlClinet` (level, awake level, `newPoints`, `newSkillPointFree`, the counter after the level, the next maximum), then `ChangeExpClinet`, `ChangePlayerLevelMulticast` |

So a single point and a level-up carry the new values in their own records; `SendMyInfo` and `SendSkillPoint`
are sent at neither. Built (commit `4a301e5e8`): our server no longer sends them after a single point;
presets and resets keep them (K403 (2), moment `guessed`; no recording holds a preset, a reset, a class
change or an opened character window). Test: `progression::wire::a_spent_point_sends_no_own_values_and_a_preset_does`.

Left: what makes the official server send them: a recording of a stat or skill reset, a preset, a class
change, the character window opened.

## P11-043: action points from kills

| Kill | Recording | Followed by `SendClientActionPointsChange`? |
|---|---|---|
| ordinary monsters | 2026-12-22 (325 experience changes), 2026-12-26 (23) | never |
| the Land of Despair boss, Easy (solo dungeon) | 2026-12-26 | yes, `NewiActionPoints` 10, right after the boss's `DeathNotify`, `UpdateExpClinet` and `ChangeExpClinet` (+1,050,880), before `GiftWidget` (room type 4) |
| 15 players killed in the event zone 18501 | 2026-12-25 | yes, each time; the values 8, 16, 24 … 120 are the running total (+8 a kill); each comes with `SendClinetLoyaltyChange` (+75 or +76 loyalty, monthly +70); 20 other loyalty changes of -30 (the own deaths, by their timing) carry no action points |

This confirms K324 and K327 as built: ordinary monsters give none, a solo dungeon boss on Easy gives 10, a
player kill gives 8, and the record carries the new total (our `show_points`). Nothing to change; the
register rows are marked observed (`docs/phase-3/guessed-values.md`, section "Action points of kills").

Open (question for the user or a later recording): the same character (same ROW Assistant minutes in both)
held 120 action points at 19:19 on 2026-12-25 and 10 after the boss at 02:27 on 2026-12-26. No
`Client_ResetPointCallback` occurs in either recording. Either the points were spent between the sessions
(web shop), or the wallet resets at the daily reset (22:00), not at the month (our `PointCalendar`, U13).

Side find for the death rows: on 2026-12-26 a death in zone 3000 sent `ChangeExpClinet(-44,263,194)`, the
counter falling from 3,914,619,487 to 3,870,356,293.

## P11-050: a running ROW Assistant

21 runs on 2026-12-22, one on 2026-12-25, plus the dungeon start of 2026-12-26:

- A start (`StartHelperServer(true)`) is answered by s2c 0x83 sub 1 (`new_is_start` 1, mode `PremiumMode`,
  `is_active` 1) within 0.2 s, then `ChangePlayerHelper(true)`. A stop is answered by 0x83 sub 0 (mode
  `StopMode`, `is_active` 0), then `ChangePlayerHelper(false)`. Sub 1 is the start answer, not a running
  tick: no record comes while it runs (runs of up to about 250 s).
- `helper_total_daily_minutes` counts **seconds** of today's use (+5 for a 5.6 s run, +215 for 217 s); it was
  0 at the first start of 2026-12-25 and -26 (a daily counter). The premium minutes and the power minutes
  fall together, about one a running minute. Our wire already sends `used_today_s` there.
- An item use (`ServerPlayerHelperUpdate(itemslot)`) raised `helper_total_minutes` from 749 to 1169 (+420)
  and the premium minutes at the next start.
- Observers: 7 `ChangePlayerHelper` of 2026-12-22 came without an own answer (other players' helpers).
- In Land of Despair (15000) the start was answered by sub 1 and at once by sub 0 (`StopMode`, 13 bytes
  longer: a message), with `ChangePlayerHelper` true then false: the official server stops the assistant in
  that dungeon. Our rules (`helper/rules.rs`) have no such stop; one sample, the text masked. Question for the
  user: stop the assistant at once in dungeons (with our own text, `guessed`)?
- The 2026-12-12 refusals: sub 0 of 145 bytes (a long message), no `ChangePlayerHelper`.

Left: the time modes other than Premium (a free-time run), the end of the minutes while running.

## P11-051: observers of a name, nation, race or class change

No recording holds such a change (no `Client_CharacterNameChangeResult`, no nation or class change). Stays a
recording row: an official name or class change seen by a second client.

## P11-053: refusal codes of `Client_ExchangeItemRunResult`

2026-12-25, 8 chest requests (`Server_ExchangeItemRun`): 5 opened (`ResultCode` 0 with the won lot), 2
refused with **2** while the bag was full (the player destroyed two stacks and the same chest then opened),
1 refused with **4** for an item that is not a chest (an equipment piece, `Mage Imperial Gloves (+1)`).
Our server sends 2 for a full bag (`ChestResult::BagFullOrWeight`): matches. For an item that is no chest
it sends 3 (`Mismatch`); the client shows the same text for 3, 4 and 5 (RE8-14), the official server sent 4.
Follow-up (code, needs a catalog fact and codegen): a request naming an item without an exchange group
answers 4. The open-list text "the server sends 1 for every refusal" is out of date.
Loot refusals (`LootError`): none in any recording; K404 (2) stands.

## P11-058: `AntiCheatMessageToClient`

The exchange runs in some zone sessions only (2026-12-22: the first of three; 2026-12-25: two of four,
zone 6000 and the second visit of 7000; 2026-12-26: the first of six). Where it runs, the server sends the
first message 0.2 to 1.2 s after `Client_SetAutoLootingOptionsResult`, always 209 bits. It is not one
reply per message: 2026-12-22 holds 611 each way in bursts (a run of server messages, then client ones),
the client answering within 1.6 s (median); sizes vary (147 distinct; 209 bits on both sides most often,
the client's largest 4,113). Stays the EOS research row (K368 (3)); nothing is sent.

## P11-072: the `PawnAtack` trigger

The 64 monsters with a `PawnAtack` trigger (17.0.1 data: 11001-11035, 12028, 12034, 12037-12039,
95011-95030, 97005-97008, 97105, 891500, 891700) include none of the 59 monsters the recordings show
(`docs/phase-9/k357-data/k357-monsters-seen.csv`). Stays a recording row (Skeleton 97005 in Svaland, Giant
Spider 12037 in Kaleb's dungeon).

## P11-075: experience at an awake upgrade, the level cap

No awake upgrade and no gain at the cap in any recording. At an ordinary level-up the counter keeps the
remainder (`ChangePlayerLvlClinet.exp` 30 after level 16, 162 after level 17). Stays a recording row.

## P11-077 … P11-088: guessed values

| Row | Result |
|---|---|
| P11-077 copied effect rows | none of the 20 copied skills (dragon 2995107x-2995109x, Hatred 30249182, Thunder Shock 30319608) is cast in any recording; the Land of Despair boss fight shows only player casts. Open |
| P11-078 clan bank | no clan bank record in any recording. Open (steps 19, 22) |
| P11-079 lucky draw / spin board | numbers left to the draw recordings (events agent has the rules); nothing new here |
| P11-080 Phase 7 event values | the death match of 2026-12-25 (zone 18501) gives: a kill +75/76 loyalty (monthly +70), a death -30 loyalty, 8 action points a kill (see P11-043); the events agent owns the rules |
| P11-081 server limits | needs our own measurement session. Open |
| P11-082 boss waits | the only recorded boss fight (Land of Despair Easy) shows no boss skill cast in the zone records. Open |
| P11-083 chest chances | 5 opened chests on 2026-12-25 (385053000 gave 146110041 and 379016000; 385062000 gave 389155000 and 389156000; 385061000 gave 265004001): a sample, not chances. Open |
| P11-084 Narun Tower | never recorded; no official text found online. Open (step 23) |
| P11-085 gathering | no decodable gather request or tool wear record in the recordings. Open (steps 2, 20) |
| P11-086 Superior Impact | needs casts at fixed spacing. Open |
| P11-087 craft bonuses | no `Client_CraftingProcessSpeedChange` in any recording (33 craft status changes, 1 craft). Open |
| P11-088 item units, gold cap | no capped wallet in any recording. Open |
