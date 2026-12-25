# Phase-9 live batch 3 (2026-12-24): GM-vs-player skill RPCs, GM give-reward, skill-point wire

Same live sitting (our dev server, client 17.0.0, DLL build 3794, pid 22396, in-world). Passive reads +
Ghidra decompile of live `code_addr`s. No writes, no dev-DB writes, no player/character data.

Two components matter here (resolved live):
- **`SocialSystemNativeComponet`** (class @0x7FE8DDFCC330) — the native base of `SocialSystemComponent_C`;
  holds the GM/admin + social command RPCs (`Server_Gm*`, `SetTargetResistances`, `ChangeDamageOverride`,
  and `Client_UpdateSkillMain`/`Type1..18`).
- **`MMO_Native_Player`** (class @0x7FE8DDFC4560) — the player pawn; holds the per-player skill RPCs
  (`Client_UpdateSkillCooldownReduceOrAdd`, `AllSkillPointChangeClinet`, `SkillPointChangeClinet`,
  `FlySkillConsume`).

## P9-020 — a normal player's client does NOT use `Client_UpdateSkillType*`
The 12 `Client_UpdateSkill*` RPCs split by owner:
- On **`SocialSystemNativeComponet`**: `Client_UpdateSkillMain`, `Client_UpdateSkillType1`, `Type2..9`,
  `Type18`. These are the **GM skill-editor pushes** — the server sends an updated skill-DB row of a given
  skill *type* to the client that is editing skills (the GM panel). They sit on the same component as every
  `Server_Gm*` admin RPC. A normal gameplay client has no reason to receive them (skill *definitions* don't
  change for a player mid-session).
- On **`MMO_Native_Player`**: `Client_UpdateSkillCooldownReduceOrAdd` (code 0x1455678E0) — the per-player,
  buff-driven cooldown change; plus the skill-point RPCs below.
⇒ **Answer:** `Client_UpdateSkillType1..18`/`Main` are the **GM's** rows (skill-editor on the social
component); a player's client uses `Client_UpdateSkillCooldownReduceOrAdd` + the skill-point RPCs on the
pawn. The player does not consume `Client_UpdateSkillType*`. (`Client_UpdateSkillType6` = the type-6
transform row of G-P3-18 — same GM-editor path.)

## P9-106 — `Server_GmGiveRewardEx` signature (iRewardType is a raw u8)
`Server_GmGiveRewardEx` (code 0x145649D90) deserializes **(FString, u8, i64)** → `vtable+0x998`:
- **FString** = the target/label (the recipient name or reward tag),
- **u8 `iRewardType`** = the reward category,
- **i64** = the amount.
There is **no reflected enum** for `iRewardType` (only `EPlayerSolaceCoinRewardType` and
`ECollectionRacePlusRewardType` contain "Reward", and neither is the gold/Cash GM set) — it is a plain
uint8. ⇒ the signature and widths are pinned (so the call need no longer be blanket-refused for a bad arg
shape), but the **value→category map (gold / Cash / item / …) lives in the GM panel BP that fills it**, or
in the `vtable+0x998` server impl → needs the GM-panel WBP bytecode or a GM session on our server to
enumerate. Partial: shape done, type values pending.

## P9-007 — client skill-point update RPCs (wire shapes)
- **`AllSkillPointChangeClinet`** (code 0x14555C2E0): **(u8, u8)** → `vtable+0xd28` — the full skill-point
  refresh (two bytes: the class/points pair).
- **`SkillPointChangeClinet`** (code 0x1455BFD00): **(bool, u8, u8, u8)** → `vtable+0xd48` — a single
  skill-point change (a flag + three bytes: add/ok, slot/skill, new level, points-left).
- **`SendSkillPoint`** (Blueprint, batch 1): **(Class:ByteProperty, SkillPoint:ArrayProperty)** — the
  client→server skill-point submit carrying the class byte + the per-skill array.
⇒ the skill-point sync wire is decoded (client receives `AllSkillPointChangeClinet(u8,u8)` /
`SkillPointChangeClinet(bool,u8,u8,u8)`; submits `SendSkillPoint(class, points[])`). The remaining P9-007
items (the "+"-button gates, reset callback codes, redistribution cost, preset absolute-vs-additive) are
**skill-window BP node logic**, not these native thunks → next kismet pass of the skill window.

---
Rows ticked: P9-020 (full), P9-106 (shape; type values pending GM panel), P9-007 (wire shapes; window
gates pending). Evidence: live `read_function_code`/`read_class` on pid 22396 (build 3794) + Ghidra
decompile. Binary addresses only; no network addresses, no player/character data, no keys.
