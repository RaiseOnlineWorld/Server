# P11-068 (follow-up) — `LuckyDrawResultType` enum values recovered from Ghidra

Closes the one open item in `re-p11-068-luckydraw-interplay-rolling-result.md`: the `Status` `int32`
carried by `LuckyDrawRollResult` / `LuckyDrawStartResult` / `LuckyDrawRegisterResult` (and the roll/
interplay replies) is the native C++ enum **`LuckyDrawResultType`**. It is not a UserDefinedEnum asset
(so it is absent from the paks), but the UE reflection enumerator table is in the image and gives the
exact name→value map.

**Method:** Ghidra on the unpacked build-17 image (2026-12-23). The enumerator-name strings
`LuckyDrawResultType::*` live at 0x149f9f330‥0x149f9ffe8; the `FEnumeratorParam {const char* name; int64
value}` array is at **0x149f9e740** (16 entries × 16 bytes). Read the array and matched each name pointer
to its int64 value.

## `LuckyDrawResultType` — authoritative value map
| value | name |
|------:|------|
| 0 | Unknown |
| 1 | InvalidItem |
| 2 | InvalidItemAmount |
| 3 | InvalidCharacterStatus |
| 4 | InvalidRegisterCooldown |
| 5 | AlreadyMaximumTicketBuyed |
| 6 | EventRegisterLimitIsFull |
| 7 | EventNotActive |
| 8 | NotEnoughCoins |
| 10 | Success |
| 11 | EventStarted |
| 12 | EventEnded |
| 13 | EventRegistirationDisabled |
| 14 | PlayerWalletNotRegistered |
| 15 | LuckyProcessError |
| 16 | RegistrationError |

**Note:** value **9 is unused** — the enumerator array jumps from 8 (NotEnoughCoins) straight to 10
(Success), so a server that sends 9 maps to no enumerator (treat as Unknown/error). Spellings are verbatim
from the binary (`AlreadyMaximumTicketBuyed`, `EventRegistirationDisabled` — the game's own typos).

## Reading it on the wire
- A successful roll / register / start reply carries `Status = 10 (Success)`; the reward/participant lists
  are then meaningful. Any value 1–8 or 13–16 is a refusal whose meaning is the name above (bad item,
  wrong amount, character-status gate, register cooldown, ticket cap, register-limit full, event not active,
  not enough coins, registration disabled, no wallet, process error, registration error). 11/12
  (EventStarted/EventEnded) are lifecycle states. 0 (Unknown) and the 9 gap are the catch-all error.

## Verdict — **P11-068 now settled** (was "partly")
The shapes were already settled (SDK structs); with this enum the `Status` codes are fully mapped from the
client binary. The only thing still live is the **send timing** (when the official `subevent` Socket.IO
service pushes each reply) — that is server behaviour, so that sub-point remains recording-only, but the
record + its code meanings are settled.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
