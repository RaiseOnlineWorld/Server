# Build 17.0.0 — buffs/stun (task-38b monsters-buffs): ClinetType3Stun

2026-12-23. Source: build17 net-class export (ownership) + kismet bytecode disassembly of the OLD-build (zendecoded) ModularPlayerCharacter.uexp. The function + Stun bool exist identically in the 17.0.0 net export, so the logic is the same; confirm on 17 when Ghidra is back. No player names/addresses (K125).

## ClinetType3Stun — client-side stun effect on ModularPlayerCharacter_C
- **Ownership**: `Function ClinetType3Stun(SkillID)` on `ModularPlayerCharacter_C` (export E66), plus `BoolProperty Stun` and the ubergraph local `K2Node_Event_Stun`. Flags 0x0c000000 = Public|Final — it is **NOT net-replicated** (no Server/Client/Multicast RPC bit); it is a local client event the ubergraph calls.
- **Trigger path**: `MagicType3DamageEvent` sets `K2Node_Event_Stun = Stun` (the skill/magic "type 3" damage event carries a Stun bool). In the ubergraph, `popIfNot(K2Node_Event_Stun)` gates the branch — if Stun is false, skip; if true → call `ClinetType3Stun(SkillID)`. So "Type 3" is the magic/skill category that can stun, and the Stun bool on that damage event decides whether the stun fires.
- **Effect body** (ubergraph node ClinetType3Stun jumps to, decoded):
  1. `PlayerSkillPanelAddSureli(SkillID, 3, <duration>)` — adds a **timed** ("Süreli") debuff icon to the skill/buff panel, category **3** (= stun), with a computed duration (a `Multiply_Double` of GetMagic3TypeBP data × a factor).
  2. `GetMagic3TypeBP(SkillID)` → reads the magic-type-3 row (its `Attribute`).
  3. `CharacterMovement.StopActiveMovement()` — halts current movement.
  4. `MaxWalkSpeed = (Attribute == 3) ? 0.0 : 200.0` — when the magic3 Attribute is **3** the player is **fully rooted (walk speed 0)**; otherwise walk speed is clamped to **200** (a heavy slow). So "stun" here is movement-root + a timed panel debuff, driven entirely client-side off the Stun bool on the type-3 damage event.

Open: the exact duration factor (the Multiply operand) and the GetMagic3TypeBP row values live in the magic/skill DataTable (MAGIC_TRIGGER / skill-effects) — read those for per-skill stun seconds. Whether the server authoritatively enforces the root (vs client-only) needs a capture of a type-3 stun skill.

## task-38b monsters-buffs — "For the RE peer" answers (client bytecode, kismet on zendecoded ModularPlayerCharacter/SkillPanel)

**Q1 — which record starts ClinetType3Stun / what the server must send.** The stun is raised entirely off the `Stun` bool carried by `MagicType3DamageEvent`. That event is a BP **Event** (flags 0x08020800, NOT a net RPC — no Server/Client/Multicast bit), so it is dispatched by NATIVE code (MMO_Native_Player), which is why no BP calls it. Its signature is the field list the server's magic-type-3 damage record must carry:
- `MagicType3DamageEvent(SkillID: int, Stun: bool, TimeDamage: <DoT param>)` → ubergraph: `if Stun → ClinetType3Stun(SkillID)` (the freeze); TimeDamage drives the damage-over-time display.
- `MagicType3DamageRemoveEvent(SkillID: int, Hepsi: bool)` ends it (`Hepsi` = "all" → clear all magic3 effects of that skill).
So: the server's s2c magic3 record needs **SkillID + a Stun flag + TimeDamage**; the client freezes purely because the Stun flag is set. Which TCP opcode the native dispatcher maps to this event (the task's 0x25/0x02 vs 0x25/0x03 vs 0x23-kind-47 candidates, and the "stun byte" of 0x23) is a NATIVE question — not in BP; resolve in Ghidra (down this session) or by a stun capture. The BP side cannot distinguish the opcode; it only sees the decoded Stun bool.

**Q2 `DeBuffAgreeMode` / Q3 `RangeAgree`+`RangeAgreeDistance` / Q4 wait-column unit & cooldown.** None of `DeBuffAgreeMode`, `RangeAgree`, `RangeAgreeDistance`, or wait-column names appear anywhere in the client BP bytecode (grepped ModularPlayerCharacter). These are **server-side monster-AI table columns** — the client never reads them, so "what reads it / when it fires / min-or-max distance / wait unit / whether a turn asks the skill cooldown" is entirely server-AI behaviour (your ai/turns.rs domain + the monster DataTable), not answerable from client RE. A boss capture is the way to pin their runtime meaning (as the task note says).

**Q10 — BuffType 20, 23, 177, 215, 220: does the client block or show?** There is **no per-BuffType switch** in the client. Neither ModularPlayerCharacter nor the SkillPanel widget references BuffType or those numbers; SkillPanel is a generic icon panel (`MoveSkillIcon`, `RemoveSkill`) and buffs are added generically via `PlayerSkillPanelAddSureli(SkillNo, SkillType, SkillDuration)` → the panel shows whatever icon/duration the buff row carries. So the client does **not** block or special-case 20/23/177/215/220 in UI; whether one "shows" depends solely on the server sending the buff-add and the row having icon data. (Consistent with the task's "72 kinds count as debuff because no column is set" — that gating is server-side.)
