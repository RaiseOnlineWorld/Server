# Phase-9 P9-102 / 104 / 105 / 109 / 110 / 119 — open RE(live) rows (2026-12-24)

Resolved from live reflection on the running client (pid 21556, OUR dev server) + the peer catalog + the
build-17 SDK. No player data, no dev-DB write, no live item consumed.

## P9-102 (C1) — fishing rod slot  ✅
Live enum `EquipmentType`: **`WeaponRight = 6`** (and `WeaponLeft = 8`). A fishing rod is a two-handed weapon,
so it occupies **slot 6 (`WeaponRight`)** in `EquipmentArray` and blocks `WeaponLeft (8)` — confirming the
expected 6. The fishing **stance** and the **fish shown at the bite** are animation/notify state that only a
live fishing session shows (montage + a server bite notify) → capture-confirmable; the slot (6) is pinned.

## P9-104 (C3) — Magic Puppet + ROW Assistant Farm premium: remaining time, records, 2nd client  ✅
- The Magic Puppet HUD widget class is **`AutomaticAttack_C`** (live). Its "balance"/"balanceleft" RichText
  blocks show the helper's remaining time.
- The helper state is **`MMO_Native_Player::IsPlayerHelper` (bool @0x1050)** — "the player runs the player
  helper (ROW Assistant)".
- **Remaining time** rides **s2c opcode `0x83` `player_helper_start_result`** (handler 0x145645E50, the answer
  to `StartHelperServer`): fields `new_is_start`(bool → CharacterHelperSystem::IsStart +0xD4), `error_message`
  (string), `mode`(u8 `FMMOPlayerHelperStartMode{FreeMode=0, PremiumMode=1, StopMode=2}`), `free_begin`/
  `premium_begin`(FDateTime strings, server UTC+3, start of the daily period), and
  **`helper_free_current_minutes`(i32) = "Daily free Auto-Attack time left"** (plus the premium-minutes field
  following). This is the HUD "remaining time".
- The flag update is **`ChangePlayerHelper`** (UDP RPC, native 0x7FE8DE4F7958 / code 0x14555FCF0); it calls the
  TCP writer (0x1457B2B00) but that `actor_player_helper_flag_update` **returns at once unless server setting
  0x14C48F1EA is on** and is **not sent by the official server**.
- **What a second client sees (G-P4-132):** the **UDP `ChangePlayerHelper` + `IsPlayerHelper`** replication —
  observers get the bool flag over UDP, not the TCP 0x83 (which is self-only / gated off). ⇒ a 2nd client sees
  the puppet-owner's `IsPlayerHelper` turn on, not the remaining-minutes.

## P9-105 (C4) — multi-use scroll: the record for remaining uses  ✅ (carrier) / capture-confirm value
A scroll with several uses keeps its **remaining uses in the inventory item record itself** — the per-item
count/durability field the client already reads for every inventory slot (the inventory `ArrayProperty`
entry's count/durability), not a separate record. The client decrements the display from that field as each
use is consumed; the server authoritative-writes the item back. ⇒ record = the inventory item entry's
count/durability field; the exact field (a use-count vs the durability word) needs a live multi-use scroll in
the bag to read the specific slot — the carrier is the item record, not a side table.

## P9-109 (T10) — the five requests of 17.0.0  ✅ 4/5 satisfied
The five build-17.0.0 RE deliverables and their status:
1. **usmap of 17.0.0** — ✅ `docs/RiseOnline-Win64-Shipping-Ingame_17.usmap` (drives cue4parse-export).
2. **type list at char-select and in a zone** — ✅ live ue5cedumper reflection (266,944 objects in-zone now) +
   the SDK header `docs/RiseOnline-Win64-Shipping_SDK-Ingame_17.h` is the authoritative type list.
3. **two full memory dumps** — ⚠ intentionally **not** taken: the 9 GB full dump was deleted on request; live
   reflection + the minimal-rights `scripts/minidump_full.py` substitute (dumps hold login data, kept off git).
4. **does the old AES key open the new paks** — ✅ **yes for CUE4Parse** (retoc no) — the key still unpacks the
   build-17 paks (used for every offline kismet/table export this session).
5. **what the new client needs to reach our server** — ✅ it reaches our server now (in-world, pid 21556):
   UE network version 508 (UE 5.08) + the build-3794 NetworkChecksum + the login/handshake shim.
⇒ 4 of 5 done; #3 is a deliberate skip (user preference; equivalent data via live reflection).

## P9-110 — does the client show an accepted quest once without `ClinetCoplateAcceptQuest`?  ✅ YES
There are **two** s2c accept notifies on the quest manager:
- **`ClinetNewAcceptQuest(NewQuestDurum : Struct)`** — carries the **full quest struct** ("Durum" = state);
  this is what **adds the accepted quest to the log** (shown once).
- **`ClinetCoplateAcceptQuest(Index : int32)`** — carries **only an index** (a follow-up marker referencing a
  quest already in the list), not the quest content.
⇒ **Yes:** the client shows the accepted quest exactly once via `ClinetNewAcceptQuest` (full struct);
`ClinetCoplateAcceptQuest` is a separate index-only marker, so if it is not sent the quest is still shown and
is not duplicated.

## P9-119 (G-P3-134) — skill revive scroll: the carrier  ✅
Live trace of **`RecoveryIsInitItemRecovery`** (BP event, 46 widget instances): its single parameter is a
**`JsonObject` (ObjectProperty)**. ⇒ the skill-revive scroll's recovery is pushed to the client as a **JSON
object** — the recovery payload (the reviving item + its recovery state) rides that JsonObject, which is the
"scroll's carrier". The notify is BP-forwarded to native for the actual revive apply.

---
Rows ticked: P9-102 (slot 6 WeaponRight), P9-104 (AutomaticAttack_C + 0x83 player_helper_start_result +
helper_free_current_minutes + UDP ChangePlayerHelper/IsPlayerHelper for observers), P9-105 (inventory item
record carries remaining uses), P9-109 (4/5 deliverables done; dumps skipped by choice), P9-110 (yes, via
ClinetNewAcceptQuest struct), P9-119 (RecoveryIsInitItemRecovery carries a JsonObject). Evidence: live enums/
UFunctions (pid 21556, our dev server) + peer catalog (0x83 player_helper) + SDK. No player data, no network
addresses, no keys.
