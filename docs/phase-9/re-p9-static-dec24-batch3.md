# Phase-9 static batch 3 (2026-12-24): type-6 transform skill, client language

Offline static (decrypted MAGIC tables + build-17 SDK). No game needed.

## P9-070 — the one type-6 skill (transform), G-P3-18
`MAGIC_TYPE6` has exactly **one row**: `iNum 30056957 "Harpy Queen"` — `Size 180, TransformID 2200,
Duration 3600` (seconds = 1 h), `Class 1111, UserSkillUse 1, NeedItem 2, MonsterFriendly 1`, and **all
stat columns 0** (`MaxHp/MaxMp/Speed/AttackSpeed/TotalHit/TotalAc/TotalHitRate/TotalEvasionRate` + the six
resist totals). ⇒
- **It now names a skill** ("Harpy Queen", transform model id 2200) — the earlier "names no skill" was a
  stale/empty table; the current build-17 DB has it.
- **`Server_`/`Client_UpdateSkillType6` layout = the MAGIC_TYPE6 schema** (26 columns: iNum, Name,
  Description, Size, TransformID, Duration, MaxHp, MaxMp, Speed, AttackSpeed, TotalHit, TotalAc,
  TotalHitRate, TotalEvasionRate, TotalFire/Cold/Lightning/Magic/Disease/PoisonR, Class, UserSkillUse,
  NeedItem, SkillSuccessRate, MonsterFriendly, Nation). The GM skill-editor pushes this row via
  `Client_UpdateSkillType6` (batch 3: on SocialSystemNativeComponet).
- **The transform speed unit stays unprovable from data**: the only row has `Speed = 0` (no speed delta),
  so there is no non-zero example to tell flat-vs-percent. Resolved: layout + the named skill; speed unit
  needs a non-zero MAGIC_TYPE6 row or the type-6 apply body. (It is a transform buff of duration 3600 s
  granting model 2200; with every stat 0 it only changes appearance/size, not stats or speed.)

## P9-057 — does any record tell the server the client's language? (T6)
**No.** The only language state in the client is a **local SaveGame**: `MMOLocalizationSaveGame`
(`: SaveGame`) with a single field **`LanguageCode : FString`** — i.e. the UI language persisted to disk on
the client — plus the UI toggle `bAllowMatureLanguage`. Neither is a member of any login HTTP body, any
character record, or any c2s TCP/UDP gameplay record. ⇒ the server is **never told the client's language**;
localisation is entirely client-local (the client picks its own strings from `LanguageCode`). So no
language/locale field needs to be served or stored per session.

---
Rows ticked: P9-070 (named + layout; speed unit pending a non-zero row), P9-057 (full — no language record).
Evidence: `MAGIC_TYPE6.jsonl`, SDK header build-17 (`MMOLocalizationSaveGame`). Game data only; no network
addresses, no player/character data, no keys.
