# Four TargetAction-1 skills with no SKILL_QUEST row — how they're "unlocked" (static, 2026-12-24)

Peer found four quest-closed skills (`MAGIC.TargetAction == 1`) with no `SKILL_QUEST` row, so no
quest can learn them. Resolved from the decrypted game DB (`data/database/sqlite-tables-game/`):
**none of the four is a player-learnable skill.** They are item/set/trigger-executed effects, so
they correctly have no SKILL_QUEST row — the player never "learns" them; the engine fires them.

## Onslaught 2 — 30158986 (page 1065) and 30324266 (page 2065) = trigger-executed
Both are the **`ExecuteMagicNum` of a charge-based `MAGIC_TRIGGER`**:
| MAGIC_TRIGGER.BaseNum | BaseType | NeedChargeCount | ChargeCooldown | ChargeType | TriggerSuccessRate | ExecuteMagicNum | ChargeLifeTime |
|---|---|---|---|---|---|---|---|
| 30158987 | 1 | 6 | 2.0 | 2 | 10000 (100%) | **30158986** | 15.0 |
| 30324267 | 1 | 6 | 2.0 | 2 | 10000 (100%) | **30324266** | 15.0 |

So the player learns the **base** skill (30158987 / 30324267) via its own quest; after it builds
**6 charges** (ChargeType 2, 15 s window), the trigger engine auto-executes "Onslaught 2" at 100 %.
"Onslaught 2" (MAGIC_TYPE1 direct damage, SkillLevel 70, Hit 300) is never a book skill → no
SKILL_QUEST. The two ids are two variants of the same executed skill (identical name/level/effect
41047) — the two base chargers 30158987/30324267 (e.g. the two class/nation variants).

## Red Dragon Breath — 30028737 (page 2127) = a weapon-SET proc
`MAGIC.Red Dragon Breath` is **MAGIC_TYPE4** (BuffType 218, Radius 1500, Duration 5 — an AoE
retaliation), and it is the proc skill of the **"Red Dragon Breath" weapon set**:
`SET_ITEM.SetName = "Red Dragon Breath (+7)…(+10)"` with `ReceiveDamageSkillPlayer = 30028737` and
`ReceiveDamageSuccessRatePlayer = 100 / 200 / 400 / 800` at +7/+8/+9/+10 (plus the `_Regenerated`
sub-grade rows). So equipping + upgrading the Red Dragon Breath set makes it fire on receiving
damage. "Red Dragon Breath" is also an **item name** (ITEMBASE has the Red Dragon weapon family:
Breath, Pyrestorm, Claw, Aegis, Ashrend, Bloodfang, Bonehook, Deathsong, Skyrend, Blazetail). Not
learned → no SKILL_QUEST.

## Red Dragon Pyrestorm — 30028740 (page 1108) = an item-bound effect
`MAGIC.Red Dragon Pyrestorm` is **MAGIC_TYPE4** (BuffType 181, Duration 10). It is **not**
referenced by any SET_ITEM.ReceiveDamageSkillPlayer or MAGIC_TRIGGER row (no inbound reference in
the game tables), but "Red Dragon Pyrestorm" is a **weapon item** (ITEMBASE, same Red Dragon
family). So its skill is bound to the item itself (granted on equip/use via the item→skill binding,
which is server/item-driven, not a config-table row). Not learned → no SKILL_QUEST.

Not a transformation: `MAGIC_TYPE6` (transform) has a single row and references none of these, so
the "Dragon-form grants them" theory is ruled out.

## Answer for the server / skill-unlock logic
These four must **not** be put in the learnable/quest-unlock path. The client/server treat them as
available through their own engines:
- **Onslaught 2 (30158986, 30324266):** executed by the MAGIC_TRIGGER charge engine off the learned
  base skill (30158987 / 30324267) — never a learned entry.
- **Red Dragon Breath (30028737):** fired by the SET_ITEM proc engine (`ReceiveDamageSkillPlayer`)
  while the Red Dragon Breath set is worn/upgraded.
- **Red Dragon Pyrestorm (30028740):** granted by the Red Dragon Pyrestorm item (equip/use), not a
  set proc or trigger.
`TargetAction == 1` only marks them as combat skills; the missing SKILL_QUEST row is correct and
expected for item/set/trigger effects. No level rule or awakening/Dragon-form path is involved.

Evidence: `data/database/sqlite-tables-game/` MAGIC / MAGIC_TRIGGER / MAGIC_TYPE1 / MAGIC_TYPE4 /
MAGIC_TYPE6 / SET_ITEM / ITEMBASE (decrypted DB). Skill/item ids are game data; no network
addresses / player data / keys.
