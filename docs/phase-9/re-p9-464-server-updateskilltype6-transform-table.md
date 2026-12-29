# P9-464 — Server_UpdateSkillType6 = the transform/polymorph skill table (2026-12-27)

`Server_UpdateSkillType6` pushes a type-6 skill row; the type-6 table is **MAGIC_TYPE6**
(`data/database/sqlite-tables-game/MAGIC_TYPE6.jsonl`, from the KGG-decrypted Content/Database SQLite,
[[db-pak-cipher-cracked]]). Type 6 = **transform / polymorph** (the caster becomes a monster model). Column
units, from the live rows:

- `iNum` — skill id.
- `Name` / `Description` — display text.
- **`Size`** — the transformed model's **scale, as a percent** (100 = unchanged; e.g. `180` = 180% for the
  "Harpy Queen" transform). ← the batch's `size`.
- `TransformID` — the monster/model id the caster turns into (e.g. `2200` = Harpy Queen).
- **`Duration`** — transform lifetime in **seconds** (e.g. `3600` = 1 hour). ← the batch's `duration`.
- `MaxHp`, `MaxMp`, `Speed`, `AttackSpeed`, `TotalHit`, `TotalAc`, `TotalHitRate`, `TotalEvasionRate`,
  `TotalFireR` / `TotalColdR` / `TotalLightningR` / `TotalMagicR` / `TotalDiseaseR` / `TotalPoisonR` —
  stat overrides applied while transformed; `0` means "no override / keep base".
- `Class` — class restriction bitmask/id (e.g. `1111`).
- `UserSkillUse` — whether the player may use skills while transformed (1 = yes).
- `NeedItem` — required/consumed item count.
- **`SkillSuccessRate`** — the skill's success chance as a **percent** (0 in the sampled row; the column is a
  percent). ← the batch's `skill_success_rate`.
- `MonsterFriendly` — whether monsters treat the transformed player as friendly (1 = yes).
- `Nation` — nation restriction (0 = none; else Protean/Lunaskar).

So for the row: **`size` = model scale %, `duration` = seconds, `skill_success_rate` = percent**. Server
builds the type-6 push from this MAGIC_TYPE6 row; Phase 9 reads the same table.
