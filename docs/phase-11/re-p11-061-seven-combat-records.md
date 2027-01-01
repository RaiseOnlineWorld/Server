# P11-061 — the seven phase-8 combat records: client-side shapes settled (2026-12-31)

(was P9-505; `docs/phase-8/closing-scan.md` §7, K379, Phase 8 Task 26b/26e; `docs/phase-8/pending-combat.md` rows 3,5,6,23–26.)
Static, client offline. Build 17.0.x / exe 3794 (== 2026-12-23 Ghidra image). Sources: catalog
`tcp/opcodes/combat.toml`, `udp/rpcs/modular_player_character_c.toml`; matrix-86 RE
(`re-matrix86-modularplayer-31-45.md`, `-46-59.md`); SDK header. Image-relative addresses only.

Each record's client consumer, shape and trigger below; a bold verdict per record and a roll-up at the end.

---

## 1. s2c `tcp:0x25:0x03 magic_type3_stun_time_damage_actor`
- **Client consumer:** native handler **`0x145640B70`** → raises `MagicType3DamageEvent(SkillID, Stun=true,
  TimeDamage=true)`; its Blueprint calls **`ClinetType3Stun`** (the client stun visual), docs/phase-4/re-combat.md.
- **Shape (3 fields, byte-order as read):**
  | field | type | meaning |
  |---|---|---|
  | `actor_id` | u64 | network id of the affected actor |
  | `actor_realm` | u8 (enum `ReplicationType`: 0 PlayerRep, 1 AIRep, 2 OtherRep, 3 DisableRep) | actor-table realm key; handler resolves `(realm, id)` via the actor lookup |
  | `skill_id` | i32 | `MagicType3DamageEvent.SkillID`, a MAGIC table number (content.magic) |
- **Semantics:** the combined variant — when ONE landing gives a target both a damage-over-time **and** a stun of
  the same skill, the affected player receives `0x25/0x03` in place of `0x25/0x01` (time_damage_self) + `0x25/0x02`
  (stun_actor); observers of the stun get `0x25/0x02`. The stun itself is a **buff entry `BuffType` 47** (the freeze
  slot) — see re-combat-records RE8-12.
- **Trigger:** server combat event (a MAGIC_TYPE3 skill that carries both DoT and stun). No client/BP caller — it is
  a pure s2c push.
- **Verdict: settled** (client shape + consumer + the buff-47 meaning). The receiver set (does the stunned player get
  `0x03` while observers get `0x02`?) and the timing are a **server choice → needs recording** for confirmation
  (G-P3-87); but the client decode is fixed.

## 2. s2c `tcp:0x81:0x01 magic_trigger_update_base`
- **Client consumer:** native dispatch handler **`0x145647460`**, sub-opcode `0x01` → posts lambda `0x14562F920`
  → BP **`OnUpdateMagicTrigger(TriggerBaseNum, TriggerChargeStatus=0)`** (the charge is forced to 0). BP consumers
  drive only the `ChargeSkill_C` widget + chat log.
- **Shape (1 field):** `trigger_base_num : i32` — a magic-trigger base number from the client's trigger table
  (SDK `MAGIC_TRIGGER.BaseNum`; see `re-p7-t38-magic-trigger-set-proc.md` for the proc/charge system). No u8 type byte.
- **Semantics:** tells the client a trigger's charges went back to NONE (it fired, a clearing trigger took them, or its
  owner died) — `OnUpdateMagicTrigger(base, 0)`.
- **Verdict: settled** (shape + consumer). Built in phase 9 (K383/G7). Whether the official server uses `update_base`
  vs `update_charge` with charge=0 is a server choice → recording-only.

## 3. s2c `tcp:0x81:0x02 magic_trigger_clear`
- **Client consumer:** handler `0x145647460`, sub `0x02` → lambda `0x1456304F0` → BP **`OnClearMagicTrigger`**.
- **Shape (3 fields, param order):**
  | field | type | meaning |
  |---|---|---|
  | `trigger_clear_type` | u8 (code) | `OnClearMagicTrigger.TriggerClearType` — which trigger state is cleared |
  | `who_is_called` | string, len-prefix u16, **ansi widened to TCHAR** (no UTF-8 decode) | caster name that caused the clear |
  | `caller_skill_id` | i32 | the skill (MAGIC table number) that caused the clear |
- **Verdict: partly.** Shape, encoding (ANSI→TCHAR widening via `0x141418080`→`0x141320400`) and consumer are
  **settled**. The **`trigger_clear_type` code VALUES** are not enumerated anywhere in the reflection dump →
  **needs recording** of a real clearing-trigger event (a Rogue's trigger skill, never captured; G-P3-85).

## 4. s2c `tcp:0x81:0x04 magic_trigger_execute` (G-P3-85 / -87)
- **Client consumer:** handler `0x145647460`, sub `0x04` → lambda `0x1456313E0` → BP **`OnExecuteMagicTrigger`**.
- **Shape (3 fields, param order):**
  | field | type | meaning |
  |---|---|---|
  | `trigger_exec_type` | u8 (code) | `OnExecuteMagicTrigger.TriggerExecType` |
  | `base_trigger_num` | i32 | the trigger's base number |
  | `target_name` | string, len-prefix u16, ansi→TCHAR | the target the trigger fired on |
- **Verdict: partly.** Shape + encoding + consumer **settled**; the **`trigger_exec_type` code VALUES** (and how they
  map to `MAGIC_TRIGGER.ExecuteType` 1/2/4/100) are not in the dump → **needs recording** (G-P3-85).

## 5. `ModularPlayerCharacter_C.Client_UpdateSkillCooldownReduceOrAdd` — the cooldown delta **unit**
- **Client consumer:** **native** receiver on `MMO_Native_Player` (flags `0x1020CC0` NetReliable|NetClient). Matrix-86
  #40: **no BP body and no `On<Name>` BP event** in leaf or parent. Catalog note (K403, peer RE 1e26f8aab):
  **the client receiver is an EMPTY native stub** — it decodes the two ints and does nothing with them.
- **Shape (2 fields):** `SkillGroupID : i32` (the skill group whose cooldown changes) + `Amount : i32` (the cooldown
  delta, reduce or add — an **int32, not a float**).
- **The unit question (ms? %?):** **cannot be resolved from the client.** Because the native handler is an empty stub,
  there is no client code that interprets `Amount` as milliseconds, ticks, or percent — the client stores nothing and
  renders nothing from it. `Amount` being an `i32` (not a float/percent-byte) is consistent with a **raw
  millisecond/tick delta** the *server* keeps, but the client itself never reads it, so the unit is a server-internal
  semantic.
- **Verdict: partly → effectively needs-recording for the unit.** Shape (i32/i32) is **settled**; the client does
  **not** consume it, so the client reveals no unit. The unit is a **server-only value**: only an official capture of a
  cooldown-changing skill (and the server's own cooldown arithmetic) can pin "ms vs %". Our build treats it as a
  no-op-on-client reduce/add; there is nothing to port on the client side. *(No native address to decompile — the stub
  is confirmed empty.)*

## 6. `ModularPlayerCharacter_C.ClinetMonsterLocation` — what request drives it
- **Client consumer:** **parent BP `MMOPlayerCharacter_C`.** Stub sets `ID, MonsterLocation` →
  `ExecuteUbergraph_MMOPlayerCharacter(82310)`. Handler body @**82310** (OBSERVED): `GetPlayerController` →
  cast to `MMOPlayer_Controller` → **`CreateNavigationPath(MonsterLocation, …)`** → draws a navigation/guide path to
  the monster's world location. No branch.
- **Shape (2 fields):** `ID : i32` (the monster whose location is given) + `MonsterLocation : vector` (world location,
  Unreal units).
- **What drives it:** **a client-local quest-tracker path draw**, not a server push. Catalog K403: **`never_sent`, a
  client-local call of the quest tracker, no server trigger**; 0 calls in the 15-session RPC counts. It is wired to
  draw the on-screen guide line to a tracked monster; it may *pair with* a quest-slot teleport that carries a monster
  id (`Server_TeleportQuestSlot`, a Phase 5 row) but no s2c record was ever observed carrying it.
- **Verdict: settled** (client consumer + shape + driver = local quest tracker; not a server s2c). No recording needed
  for the client half; there is no server send to capture.

## 7. `ModularPlayerCharacter_C.MultiCastWeponDisable`
- **Client consumer:** declared on **`ModularPlayerCharacter_C`** (NetReliable|NetMulticast, flags `0xC0040C0`). Apply
  handler reached from ubergraph offset 102302: on `IsDisable=true` it calls **`SilahCompenet*.HidingWeapon()`** on the
  pawn's weapon components (`SilahCompenet_C`, "Silah" = weapon; left + right); `false` re-shows them. **No switch — a
  one-bool apply.** Broadcaster: BP event **`OnWeponDisable`** re-emits the multicast to all observers (ubergraph
  102326 → `MultiCastWeponDisable`).
- **Shape (1 field):** `IsDisable : bool` — true sheathes/hides the pawn's weapons, false restores. The multicast
  carries the resulting flag, not a cause.
- **Trigger:** INFERRED — a change of the pawn's weapons-disabled state (`MMO_Native_Player::m_bWeaponsDisabled`, a
  combat recalc term). The exact official send condition is unknown; catalog records **0** of 15 sessions carrying it
  (12 equipment changes included). K401: `never_sent` candidate — apply + broadcaster both wired, so it is receivable.
- **Verdict: settled** (client consumer + one-bool shape + apply path). The **official send condition** (what toggles
  `m_bWeaponsDisabled`) is a server choice → **needs recording**.

---

## Roll-up (P11-061, 7 records)
| record | client shape | verdict |
|---|---|---|
| 0x25/0x03 stun+DoT actor | actor_id u64, actor_realm u8(ReplicationType), skill_id i32; stun=BuffType 47 | **settled** (receiver set/timing recording-only) |
| 0x81/0x01 update_base | trigger_base_num i32 (charge→0) | **settled** |
| 0x81/0x02 clear | clear_type u8, who_is_called str(u16,ansi), caller_skill_id i32 | **partly** — clear_type code VALUES need recording |
| 0x81/0x04 execute | exec_type u8, base_trigger_num i32, target_name str(u16,ansi) | **partly** — exec_type code VALUES need recording |
| Client_UpdateSkillCooldownReduceOrAdd | SkillGroupID i32, Amount i32 | **partly** — client stub is empty; the **unit is server-only → needs recording** |
| ClinetMonsterLocation | ID i32, MonsterLocation vector | **settled** — client-local quest-tracker path draw, no server send |
| MultiCastWeponDisable | IsDisable bool | **settled** — official send condition needs recording |

Native addresses already read (no new Ghidra needed): stun handler `0x145640B70`; magic-trigger dispatch
`0x145647460` (sub-lambdas `0x14562F920`/`0x1456304F0`/`0x145630790`/`0x1456313E0`); cooldown receiver = confirmed
empty native stub (no address to decompile). Leak-safe: no player data, no live/heap addresses, no keys.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
