# P11-035 — death with skill+scroll buff, logout-while-dead, login after a pause: the 0x11 end-record set + saved-magic persistence (2026-12-31)

(was P9-136; `RECORDING-PART2.md` step 21; gaps G-P4-196, G-P3-95, G-P3-110.) Static, client offline.
Build 17.0.x / exe 3794. Sources: catalog `tcp/facts.toml`, `tcp/opcodes/combat.toml`, `tcp/opcodes/other.toml`,
re-combat-records RE8-22, SDK header. No player data, no keys.

## Scenario
A death carrying **both a skill buff and a scroll buff**, a **logout while dead**, then the **login after a pause**.
Settle (a) the s2c **0x11 buff-end** record set the client expects, and (b) the **saved-magic persistence** shape
the client expects (the client-readable half). The **official which-buffs-end decision** is marked needs-recording.

## (a) The s2c 0x11 buff-end record set — client-readable, settled from captures + handler

**Record:** s2c **`0x11 bp_u8_u32_u8_update`** — native handler **`0x145643100`**. Three fields:
| field | type | meaning |
|---|---|---|
| `slot_flag` | u8 | which lifecycle/slot event (see table) |
| `item_instance_id` | u32 | the **skill** (MAGIC table number) whose buff ended |
| `kind` | u8 | the ended **BuffType** (the s2c 0x23 `kind`/buff_type byte) |

**`slot_flag` values (observed):**
| slot_flag | meaning | `kind` | evidence |
|---|---|---|---|
| **4** | **buff (MAGIC_TYPE4) end** — the skill in `item_instance_id`, its BuffType in `kind` | the ended buff type | every captured buff end: 14 own Sprint ends (observation-offline §5); 85 Sprint + 10 Undying + 1 Aarvad's Myth natural ends, 4 cancels, **5 ends in the death frame** (official-session-mining §5) |
| **3** | **damage-over-time (MAGIC_TYPE3) end** — the skill in `item_instance_id` | **0** | 7/7 type-3 (Curse I/II) ends, 0.1–1.9 s after the cursing monster's death; same for the Snowman's two skills (2026-12-22). Carried in the frame that also holds s2c 0x08/0x03 `UserStatusCure` |

**Companion record in the same frame:** s2c **0x08/0x04 → `NativePlayerState.OnClinetSendUserStatusUpdate(ID, Type,
Status)`** (opcode 0x08, handler `0x14563EFC0`) accompanies each captured buff end (31 of 31 captured buff ends,
solo characters included) — it updates the **party-frame member status**; `OnPartyPlayerRemoveSkill.SkillNum` =
the MAGIC skill whose buff ended on the member. So the client-expected **death-buff-end set per ended buff** is:
one `0x11` (slot_flag 4 for a type-4 buff, or 3 for a type-3 DoT) + the companion `0x08` status update; on death,
**5 buff ends arrived in the death frame** in the mined official session.

**For the scenario:** at death, each active buff (the skill buff AND the scroll buff) that the server decides to end
is reported by its own **`0x11 slot_flag=4`** (skill id + BuffType in the record); any active DoT ends with
**`0x11 slot_flag=3`** (`kind=0`). The player-side display clears the icon for `item_instance_id`'s buff; observers
see nothing (0x11 is to the owning player). ⇒ the client decode is **settled**.

## (b) Saved-magic persistence — client-readable half, settled from the SDK
At **login after a pause**, the client expects its saved set from its **own local SQLite DB** staged into
`MMOPlayerState_C` (`: NativePlayerState`):
```
TMap<int32_t, struct DateTime> DbLoadSavedMagic;   // offset 0x0558 — map magicId:i32 → DateTime(i64 ticks, absolute expiry)
```
and kept at runtime in the native map at **`MMO_Native_Player + 0x1910`** (0x18-byte entries `{magicId@0 u32,
expiry@8 i64}`). The server does **not** push a saved list; at login it **re-applies** the still-valid saved buffs,
each with its **time-left in s2c 0x23 magic_type4_damage** (K158), and may trigger a native recast via
`Server_RecastSavedMagic(name, BuffType=0=all)`. Full shape + recast wiring in `re-p11-045-saved-magic-recast.md`.
⇒ the client-readable persistence shape is **settled** (map `magicId:i32 → DateTime i64`); each re-applied buff
reaches the client as a 0x23 with remaining duration, not as a saved-list record.

## Logout-while-dead
No distinct client record set exists for "logout while dead" beyond the above: the death buff-end 0x11s fire on the
death event (whichever buffs the server ends), and on the next login the surviving saved buffs re-apply via 0x23.
Which buffs survive death vs end at death is **the server's decision**, not a client shape.

## Verdict
**Settled (client-readable halves):**
- The **0x11 buff-end set**: `bp_u8_u32_u8_update(slot_flag u8, item_instance_id u32=skill, kind u8=BuffType)`,
  **slot_flag 4** = MAGIC_TYPE4 buff end, **slot_flag 3** = MAGIC_TYPE3 DoT end (kind 0); companioned by the
  **0x08/0x04 `OnClinetSendUserStatusUpdate`** party-status record in the same frame. Handlers `0x145643100` /
  `0x14563EFC0`.
- The **saved-magic persistence shape** the client expects: map `magicId:i32 → DateTime(i64 ticks)`
  (`DbLoadSavedMagic` @ `MMOPlayerState_C+0x558`; runtime `MMO_Native_Player+0x1910`). Re-apply rides s2c 0x23.

**Needs recording (official server decision — mark explicitly):** *which* buffs end at death vs persist — the
two official deaths cited (P11-052 / G-P4-196) differ, so which skill/scroll buffs the server ends (and thus which
0x11 set a specific death emits) is a **server choice that only a recording settles**. The client decodes whatever
set arrives; it does not decide the set.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
