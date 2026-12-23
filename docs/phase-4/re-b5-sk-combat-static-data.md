# B5 + SK-1..SK-7 — static DB-backed data (2026-12-23)

The static-data half of B5 and the skill audit (SK-1..SK-7), answered from the now-decrypted
client DB (`data/sqlite-extracted/pakchunk0-game.decrypted.sqlite`, round-41). The native
"who reads / order of halving / client-enforced status" halves and the DT_SkillActorInfo
DataTable stay for Part B (combat bodies) / the live batch — noted per item. Values are the
raw table columns (MAGIC_TYPE4 stat columns are percent multipliers where **100 = unchanged**;
rate columns are basis points /10000). All `verified` from the DB unless marked.

## B5 — MAGIC_TYPE1 AddDamage / ComboDamage and the player (PvP) scaling  [verified]
`MAGIC_TYPE1` (276 rows) columns: `HitRate, Hit, Delay, AddDamage, ComboCount, ComboDamage,
ComboType, Range` + **per-target-class** `sHitForWarriors/Rogues/Mages/Priests/Kurians/
PriestAttacker` and `sAddForWarriors/…/PriestAttacker`. The per-class `sHitFor*`/`sAddFor*`
columns hold the value used **against a player of that class** — i.e. the "halving against
players" is data-driven: the native body selects `sHitFor<targetClass>` / `sAddFor<targetClass>`
when the target is a player instead of the base `Hit`/`AddDamage` (which apply vs monsters).
In the sampled rows the per-class values equal the base (no halving configured there), so the
reduction is per-skill in these columns. **Which column the body picks and the exact order of
the halving = the native combat body → Part B / live.**

## SK-3 / B5 — Blind (BuffType 20)  [verified data; behaviour → live]
`MAGIC_TYPE4 WHERE BuffType=20`: 2-second (`Duration=2`) AoE (`Radius` 750 or 1000) debuff.
All stat-percent columns are 100 (neutral) except a subset with **`AvoidRate=50`** (avoid/
evasion halved). The "what a blinded unit cannot do" (attack/cast block) is **not** in this
table — it is a client-enforced status driven by `UserStatusBlind`; when that status is sent
and what it gates → live/Part B (SK-3).

## SK-5 — hidden TYPE4 rows + AnimBreakSuccessRate  [verified]
* `MAGIC.AnimBreakSuccessRate`: **exactly 361 of 1894 rows non-zero** (confirms the "361
  rows"). Distinct values (count): 5000(226), 2000(51), 4000(48), 3000(27), 7000(7), 8000(2)
  — basis points /10000, i.e. 20 %–80 %. **Meaning: the chance the skill's cast animation can
  be broken/interrupted** (per-skill). Exact use (who rolls it, on what event) → combat body.
* `MAGIC_TYPE4 BuffType=7`: 30 rows — a **Strength buff** (`Str` 20/30, `Duration` 400–700).
  (Marauder/Ripper's hidden BuffType 7.)
* `MAGIC_TYPE4 BuffType=2`: 99 rows — AC/attack buff (`AC=250`, `Attack=10`, `Duration=15`,
  all Special*Amount=100). Monster 29951059's BuffType 2 is one of these.

## SK-4 — Confuse / Warrior's Surge / Mark the Weakling  [partial]
* **Confuse** (iNum 30326630, 30161350): `Type1=4` (a TYPE4 buff; BuffType 215 per the audit).
  "Does the client shuffle the skill bar on 0x23?" is a client body behaviour → live.
* **Mark the Weakling** (iNum 30161359, 30326639): `Type1=18`, `SuccessRate=100` → a **TYPE18
  placed-skill-actor** record (SK-4 "action 255"); the mark is the TYPE18 actor
  (`MAGIC_TYPE18`: skillID, skillType, lifreTime, radious). **not found** for "Warrior's
  Surge (220)" by name — the `Surge` rows are mage Ice/Fire Surge (`Type1=3`); Warrior's Surge
  needs its exact iNum/BuffType (→ skill-coverage-audit cross-ref / live).

## SK-7 — Resurrection / Rampage / Vital  [partial]
* **Resurrect** (iNum 30156973, 30155861, 30322637, 30321653): `Type1=5` → **TYPE5** (matches
  "TYPE5 kind 4"), `SuccessRate=50`. The Resurrection Scroll item uses this TYPE5 skill.
* **Rampage** (iNum 30324581, 30159301): `Type1=4`, `Succ=100` → a TYPE4 buff; its
  critical-damage part is a MAGIC_TYPE4 column value (crit not a standalone column here) →
  confirm the exact stat/body (live).
* **Vital/Vitality** (Type1=4, Succ=50). "Vital Surge radius" → its MAGIC_TYPE4 `Radius` /
  TYPE18 `radious` once the exact iNum is pinned.

## SK-1 — placed skill actors (TYPE18)  [data verified; actor numbers → DataTable]
`Type1=18` skills confirmed as placed actors: **Whirlwind** (30324274, 30158994), **Healing
Circle** (30156643, 30322307), Mark the Weakling, etc. `MAGIC_TYPE18` (226 rows) gives
`skillID, skillType, lifreTime, radious` per placed actor. The **per-actor spawn numbers and
`DT_SkillActorInfo`** are a pak DataTable, not this SQLite DB → CUE4Parse DataTable export
(see data/database/pak_mmo_datatables.jsonl) / Part A, not blocked on Ghidra.

## SK-2 / SK-6  → not DB-backed
* SK-2 (accessory/set procs, `EquipmentGroupDataExArray` writer, proc chances, BuffTypes
  236-251): the proc **chances** and the writer are a native body / recording → Part B / live.
  (SET_ITEM/SET_ITEMEXTRA give the set rows; the proc BuffTypes resolve against MAGIC_TYPE4.)
* SK-6 (stun 0x25/0x02, 0x25/0x03, 0x81 subs, IsNpcSleep, Client_TeleportBlockStatusRep):
  presentation records on the wire → recording / live (recording plan item 24).

Evidence: decrypted DB tables MAGIC, MAGIC_TYPE1/4/18, MAGIC_TRIGGER (round-41). Skill iNums,
BuffTypes and the monster id are game data. No network addresses / player data / keys.
