# Phase 7 T38 follow-up — set proc on damage received: SET→trigger link RESOLVED (2026-12-26)

From the decrypted 17.0.1 DB (`SET_ITEM` full schema + the Red Dragon Breath example). Supersedes the two
open points in eb88e4107.

## 1. The proc CONDITION is a SET_ITEM column, not MAGIC_TRIGGER.ChargeType
A set's proc trigger is encoded by WHICH SET_ITEM column holds the proc skill — the condition is the
column's meaning, so no ChargeType enum is needed for it:
- **`ReceiveDamageSkillPlayer` / `ReceiveDamageSkillMonster`** = proc **on damage received** (from a player
  / from a monster) ← this is "set proc on damage received".
- `CauseDamageSkillPlayer` / `CauseDamageSkillMonster` = proc on **dealing** damage (to a player / monster).
- `UseSkillHP10` / `UseSkillHP20` = proc at the **HP 10 % / 20 %** threshold.
- `UseAutomaticAntiDefSkill` = the automatic anti-defence skill.
Each proc skill column pairs with a rate column: `ReceiveDamageSuccessRate{Player,Monster}`,
`CauseDamageSuccessRate{Player,Monster}`.

`MAGIC_TRIGGER` (+ its `ChargeType`) is a SEPARATE charge-accumulation system, used only by the **41**
SET_ITEM rows with a non-zero **`TriggerExtrasID`** (build N charges of ChargeType, then fire
ExecuteMagicNum). The direct Receive/Cause-damage procs do NOT use ChargeType, so T38's premise that
ChargeType means "on damage received" was off: that condition lives in the column, and ChargeType only
sequences the TriggerExtrasID charge triggers. (ChargeType's 1/2/4 enum is still not in the reflection
dump, but it's irrelevant to the damage-received proc.)

## 2. SET → trigger link (RESOLVED) — Red Dragon Breath example
The "Red Dragon Breath" set attaches its proc directly: **`ReceiveDamageSkillPlayer` = 30028737** (the
Red Dragon Breath MAGIC iNum), with **`ReceiveDamageSuccessRatePlayer`** scaling by upgrade:
**+7 → 100, +8 → 200, +9 → 400, +10 → 800** (×2 per level; at the /10000 scale MAGIC_TRIGGER uses, that
is 1 % / 2 % / 4 % / 8 %). `TriggerExtrasID = 0` → a direct proc, not a charge trigger.

Population in SET_ITEM (non-zero): ReceiveDamageSkillPlayer 99, CauseDamageSkillPlayer 171, UseSkillHP10 17,
UseAutomaticAntiDefSkill 15, TriggerExtrasID 41 (charge triggers). ReceiveDamageSkillMonster /
CauseDamageSkillMonster 0 (no monster-side procs). **`SET_ITEMEXTRA` has none of these (all 0)** — set
procs live only in `SET_ITEM`.

## 3. Client or server rolls the proc?
Damage is server-authoritative (the HP delta is computed server-side), so the server rolls the
`ReceiveDamageSuccessRate*` chance and applies the proc magic; the proc then reaches the client as an
ordinary s2c skill effect (0x14 / 0x23) right after the wearer takes damage. Server-rolled is the only
consistent reading (the client cannot authoritatively decide a proc off a damage event it doesn't
compute); confirmable by a capture of a set-wearer taking a hit and the proc magic appearing s2c.

## Status
RESOLVED: set procs are SET_ITEM columns — on-damage-received = `ReceiveDamageSkill{Player,Monster}` +
`ReceiveDamageSuccessRate{…}`, scaling with upgrade (Red Dragon Breath 100→800 at +7→+10); charge-based
procs link via `TriggerExtrasID` → MAGIC_TRIGGER; server rolls the chance. Open only: the exact
rate-unit confirmation (1 %/2 %/4 %/8 % vs raw) and ChargeType's 1/2/4 enum (needed only for the 41
TriggerExtrasID charge triggers, via the proc code or a capture).
