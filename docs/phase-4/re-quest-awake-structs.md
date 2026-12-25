# Quest structs + awake-level request shapes (pure-Ghidra, 2026-12-21)

Static decode (no client), from the reader/sender exec-thunks the peer pointed at.

## Quest — `QuestTaskStatus` struct + wire format (peer item 13)

**Wire:** `PlayerControllerNative.SendClinetUpdateQuestTask` @0x14555DA30 is an exec-thunk that reads **`int questId`** + **a `QuestTaskStatus` struct** (`&UNK_149e99bc8`, the FStructProperty marshaller; struct ≈ 0xA0 bytes), then forwards to vtable+0xE30. So a quest-task update carries **both an int quest id AND the full `QuestTaskStatus` struct** — not an int alone.

**`QuestTaskStatus` layout** (from `MakeKillQuestTaskStatusCPP` @0x14554DAD0, which builds one and copies it field-by-field — offsets are authoritative):
- `+0x08 … +0x6c` — **26 × int32** (contiguous, 4-byte stride). The kill-quest task fields (counts/targets/ids per objective).
- `+0x70` — int64
- `+0x78` — int64
- `+0x80` — int32
- `+0x88` — int64
- `+0x90` — int64
- `+0x98` — int32
- `+0x9c` — byte (flag)
- size ≈ **0xA0 (160 B)** (matches the peer's "~164 B"); the first 8 bytes (+0x00) are a header/first field not copied by the builder.

`MakeKillQuestTaskStatusCPP(questId:int, questInfo:struct&UNK_149e99bc8, int, int)` → builds the `QuestTaskStatus` via `FUN_145747800` and returns it. So a **kill** task status is built from the quest id + quest info + two ints.

**`NewQuestDurum`**: related quest-state struct (peer-named); not yet decoded — no single reader isolated it this pass. Its offsets would come from the function that marshals it (a `read_class` live, or its own CPP builder).

## B6a — awake-level request shapes (peer item 10 / A7 tail)

Both are client→server exec-thunks (the **bodies run server-side / behind the vtable**; the client only marshals the request):
- **`PlayerControllerNative.Server_UpgradeAwakeLevel`** @0x1455539C0 — **parameterless** send: advances the FFrame and tail-calls **PlayerControllerNative vtable+0xFF8**. So the client sends no args; the awake level + eligibility are decided server-side from the character. The real body (checks, level/exp after-effect, `IsResetQuest`) is `Server_UpgradeAwakeLevel_Implementation` at **vtable+0xFF8** — resolving it needs the PlayerControllerNative C++ vtable base.
- **`SocialSystemNativeComponet.GetUpgradeRequiredDatas_Server`** @0x1455DFD90 — sends **`(int, int, IsOnlyGradeUpdate:bool)`** (two int readers + one bool reader), forwards to vtable+0x648. The 3rd bool is **`IsOnlyGradeUpdate`** (the SDK's name, as in `catalog/udp/rpcs/social_system_component_c.toml` and `docs/phase-4/enum-review.md`): it asks for the grade scrolls only. It is not the awake table's `CharacterAwakeData.IsResetQuest` flag; an earlier version of this note misnamed it so (Phase 4 closing audit A-5, P9-318).

## The two vtable bodies — RESOLVED (vtables read live, 2026-12-21)

RTTI is Themida-stripped (no class-name strings), so the C++ vtable base came from a **live read of an instance's first qword** (fixed `0x149Exxxxx` addresses; module base is fixed `0x140000000`):
- **`MMOPlayerController_C` (→ `PlayerControllerNative`) C++ vtable = `0x149EC3460`** (read from live PC @0x7FF33F246800).
- **`SocialSystemNativeComponet` C++ vtable = `0x149F099A8`** (read from `Default__SocialSystemNativeComponet` @0x7FE8DE7CF940; CDO vtable = class vtable).

(Note: the RPC exec-thunks also appear in a separate `.rdata` **native-function registration table** of (code,data) pairs around `0x149EB8xxx`/`0x149F0Axxx` — that is *not* the C++ vtable; don't confuse the two.)

### B6a — `Server_UpgradeAwakeLevel` has NO client body (server-only) — DONE
`*(0x149EC3460 + 0xFF8)` = **`0x1412B41B0`** = the **shared no-op stub** (an `asio` detail function reused as the empty body; confirmed by decompile — it just `return`s). So the awake-upgrade logic (eligibility checks, level/XP after-effect, `IsResetQuest` handling) is **server-authoritative and absent from the client binary**; the client only sends the request. Request shapes (above) are the whole client side: `Server_UpgradeAwakeLevel()` parameterless + `GetUpgradeRequiredDatas_Server(int, int, IsOnlyGradeUpdate:bool)`. B6a is closed as far as the client can give — T27's body is a server concern, not a client decompile.

### Pet trigger — advanced, still not a direct wire→spawn
`*(0x149F099A8 + 0x838)` = **`0x1456C4260`** = the real `Client_UpdateSkillType18` handler. It reads 5 int32s from the answer struct (`+8,+0xc,+0x10,+0x14,+0x18`) and calls `FUN_1456d8830`, which **only updates `g_MAGIC_TYPE18_TMap`** — a client array of 256 TMaps keyed by `skillId & 0xff`, storing the 4 payload ints into the matched entry. It does **not** call `OnSpawnPetActor`/`MMOSpawnPet` or spawn anything. So the MAGIC_TYPE18 s2c answer just populates client-side per-skill state (read by UI / GM tooling / skill logic), consistent with the earlier "Client_UpdateSkillType18 = GM editor" read. **The pet-on-screen trigger (`OnSpawnPetActor`) is therefore NOT the skill-18 answer** — it remains the §18 residual (shared BIE thunk defeats xref; no dedicated pet opcode). Best remaining leads: a reader of `g_MAGIC_TYPE18_TMap` that reaches `MMOSpawnPet`, or a **capture of the official server's pet-summon packet** (the definitive answer). The actionable server conclusion is unchanged: emit whatever record the official server sends on a pet cast so the owner client runs `OnSpawnPetActor`; the rest of the pet path exists client-side (§16).
