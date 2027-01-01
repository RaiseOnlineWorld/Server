# P11-021 / W4-RE1: the client never reads PunishmentDetails.PunishmentParameters

**Question.** Which native function reads `PunishmentDetails.PunishmentParameters`
(the FString at +0x10 of the 0x20-byte struct) and what does it expect there? We send
it empty (guessed).

**Answer: nothing reads it for display.** The punishment-message builder never
consumes `PunishmentParameters`; it only frees it. Sending it empty is correct and has
no client-visible effect.

## The reader chain (build 3794, Ghidra on the 2026-12-23 binary)

`MMOUtility.GetPunishmentMessage(PunishmentDetails, bool bDisabled)` (exec `0x1455853D0`)
copies the struct and calls the real builder **`FUN_14554d2e0(out, &details, bDisabled)`**.
That builder:

- Switches on the **punishment type byte at `details + 0x01`** (`EPunishmentTypes`) to pick
  a fixed message pair (one string for disabled, one for re-enabled), e.g.:
  - 2 chatting · 3 private chat · 4 chatting-except-PM · 5 attack/ability · 6 trade+merchant ·
    7 trade · 8 merchant · 9 some teleport · 10 gathering · 11 fishing · 12 loots ·
    13 crafting · 14 upgrade · 15 NPC sell · 16 NPC buy · 17 exchange item · 18 XP gain ·
    19 BP gain · 20 event gift · 21 party · 22 dismantle · 23 spin · 30 warehouse ·
    default → empty string.
  - `bDisabled` picks the "…are disabled. You can't …" vs "…are currently enabled again." text.
- When `bDisabled` and the message is non-empty, appends an expiry: it reads the
  **end time at `details + 0x08`** (unix **seconds**: `DateTime(1970,1,1) + seconds*10^7` ticks)
  and formats `"%sUntil %s"` (message + "Until " + the formatted datetime).
- Finally it **frees the FString at `details + 0x10`** (`PunishmentParameters`) and returns.
  That +0x10 field is read ONLY to destruct it — it is never inserted into the message.

## Conclusion

`PunishmentParameters` (+0x10 FString) is dead for display in this build: the punishment
message is composed entirely from the **type byte (+0x01)** and the **unix-seconds end time
(+0x08)**. Our server can keep sending `PunishmentParameters` empty — there is nothing the
client formats from it. This sharpens P9-140's "pass-through" note to "unused by the message
builder" and re-confirms the struct layout (+0x01 type, +0x08 EndAt unix seconds, +0x10
FString params). If a future build wires it in, it would appear as a new consumer of +0x10.

Source: live ue5cedumper (`read_search_objects`, `read_function_code`) to resolve the clean
exec-thunk entry; Ghidra decompile of `GetPunishmentMessage` and `FUN_14554d2e0`.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
