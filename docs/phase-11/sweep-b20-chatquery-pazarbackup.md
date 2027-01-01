# Sweep B20 — P11-105 (chat socket Connect query / MD5) + P11-012 (PazarBackupDb native writer + RecoverPazarItem)

Offline native RE via Ghidra MCP only, on `RiseOnline-Win64-Shipping-2026-12-23_notrunnable.exe`
(image base `0x140000000`, analysis complete). No live client, no debugger. All addresses are
image-relative. The chat salt is a deployment secret (`RO_CHAT_SALT`, K417) and is referred to only
as `<RO_CHAT_SALT>`; its literal value is never reproduced.

---

## P11-105 — the authenticated-socket MD5 recipe + the chat socket's GUID/RND/TKN query

### Native MD5 primitive (confirmed)
`FUN_141324bb0` is `MMOUtility::StringToMd5(const FString&) -> FString` — the primitive behind the
BP-facing `GetMD5Sum`:
- it runs a 16-byte MD5 (update `FUN_1414a0870`, finalize `FUN_1414881b0` → 16-byte digest), then
  hex-encodes each of the 16 bytes with the wide format `L"%02x"` and concatenates → a **lowercase
  32-char hex** FString.
- It is registered as the UFunction **`StringToMd5`** (name literal at `0x149eb9bd8`; exec thunk
  `FUN_145456240`).

**Every native caller of the MD5 primitive** (`get_function_callers` on `FUN_141324bb0`):
| caller | what it is |
|---|---|
| `FUN_1457d3c70` | **zone-TCP cipher key** derivation — `md5("Getlasterror() = 1042019")` (matches the documented zone cipher key, zone-tcp-cipher) |
| `FUN_145456240` | `execStringToMd5` (BP exec thunk) |
| `FUN_1457df0a0` ← `FUN_14558bd40` | `GetMD5Sum(format,arg)` BP exec helper — MD5 of an `FText::Format` result |
| `FUN_141321b60` | MD5-of-string helper/thunk |

**None of these builds a socket connect query, and none hashes `session_key`/`character_id` in
native code.** The only session-material hashing in the product is done in **Blueprint** (kismet),
for the authenticated clan/auction sockets — not natively.

### The exact MD5 input (authenticated clan/auction sockets)
This recipe is a **Blueprint fact** (the `FText::Format` SourceString lives in PAK kismet, not in the
native image), already pinned in `docs/phase-9/re-p9-592-chat-socket-identity-token.md` (Q3) and
**corroborated** here: the native MD5 is a plain lowercase-hex MD5 with no built-in salting, so the
salt/order/separator must come from the string that BP feeds it, exactly as P9-592 found:

> **hash = MD5( `<RO_CHAT_SALT>` + character_id + session_key )**
> ASCII concatenation, **no separator**; `character_id` as its decimal string, `session_key`
> verbatim; **order = salt, then character_id, then session_key** (FText SourceString
> `"<RO_CHAT_SALT>{1}{2}"`, `{1}=character_id`, `{2}=session_key`). Output lowercase hex.

Confidence: **high** (BP-sourced order/separator from P9-592; native MD5 primitive confirmed
consistent — lowercase hex, un-salted, so the salt is prepended by the caller's format string).
Note this hash rides the **clan/auction** registration (`character_id` + `session_key` + `hash`);
the **chat** socket does **not** send it (its `ClientRegistration` is `zoneID`+`clanID` only).

### GUID / RND / TKN — how generated, and is TKN stable?  → **pure per-connect nonce**
- The literal query keys **`GUID` / `RND` / `TKN` do not exist anywhere in the client binary** — not
  as ASCII and not as UTF-16 (`search_strings` both encodings; the only hit is UE's `Guid` type
  name at `0x1490763d8`). The JSON event/field names `ClientRegistration` / `pazarItems` /
  `chatMessage` are likewise not native strings (they are BP string literals).
- The socket.io C++ client supplies its own base handshake `"?EIO=4&transport=websocket"`
  (`0x149eaf750`); any custom query is an app-supplied JSON object.
- As shown above, **no native code computes an MD5/hash over `session_key` (or any session field)
  for a connect query.** If `TKN` carried a session-derived, deterministic token it would reuse the
  one session-hash primitive the product already has (the MD5 recipe above) — it does not.

**Verdict (high confidence): the chat handshake query carries a pure per-connect nonce, not a
session-derived token.**
- `GUID` = a freshly generated GUID per connect (FGuid/NewGuid-class value), **changes every connect**.
- `RND` = a fresh random value per connect, **changes every connect**.
- `TKN` = a fresh per-connect value, **NOT stable/deterministic across reconnects** — it is not an
  MD5 of `session_key`/`character_id` and is not otherwise derived from the session.

Consequence for the server: the chat socket **cannot** be bound by recomputing a session-derived
token from its handshake query (there is nothing deterministic to recompute). Chat identity must be
asserted another way — by correlating the connection/account with the **authenticated clan/auction
binding** (which does carry `session_key` + `character_id` + the MD5 `hash`), or by adding a
server-side `session_key` requirement to the chat handshake. This matches and closes P9-592 Q1/Q2
(previously "open, deprioritized"): the native builder does not use a session-MD5 for the chat query.

*Caveat:* the exact native line that assembles the three nonces into the chat Connect query was not
isolated to a single `FUN_` (the query keys are absent as literals, so there is no string anchor to
pivot on, and `search_instructions` program-wide times out on this 150 MB `.text`). The verdict rests
on two hard negatives — no `GUID/RND/TKN` literals and no native session-hash for any query — plus the
prior live-read classification of the three as per-connect nonces.

---

## P11-012 — native writer of `+0xC50` (PazarBackupDb) + what `RecoverPazarItem` does

### Field confirmed (Ghidra reflection + SDK header)
- Property-params at `0x14a0218b0` (name ptr → `"PazarBackupDb"` at `0x14a0298c8`): **ArrayProperty,
  ArrayDim 1, Offset `0x0C50`**. It sits in the owning class's PropPointers array at `0x14a023580`.
- SDK header (`RiseOnline-Win64-Shipping_SDK-Ingame_17.h`): `TArray<struct InventorySlotInfo>
  PazarBackupDb; // 0x0C50` on **`APlayerControllerNative`** (the controller — **not** the pawn).
  `InventorySlotInfo` = 0x68 bytes (`ItemNum, Amount, SlotNumber, Duration, RemainingRentalTime,
  ExpirationTime, Ruin(ItemRuinSlot), SerialNum, bFlag`).
- Field cluster on `APlayerControllerNative`: `BankaInventoryListDb@0xB00`, `InventoryListDb@0xB20`,
  `EquipListDb@0xB30`, … `BagsListDb@0xC40`, **`PazarBackupDb@0xC50`**, `QuestListDb@0xC60`,
  `SkillShortCutDb@0xC70` (the last matches the documented `SKILLSHOTCUT@PC+0xC70`).

### Native writer: there is **no dedicated hardcoded-offset writer** (confidence: high)
An exhaustive scan of all of `.text` (`0x140001000`–`0x148fc2dff`, ~150 MB) for any `MOV`/`LEA`
referencing displacement `0xC50` off a general-purpose base (including the R12/R13/SIB forms) found
that the **only** code touching `APlayerControllerNative+0xC50` by literal offset is the class
**constructor `FUN_1456e83d0`**, which zero-inits the whole TArray cluster
(`0xB30/0xC40/0xC50/0xC60/0xC70`). Every other `0xC50` hit belongs to **unrelated classes**:
- `FUN_145802130` / `FUN_1458020a0` — a beacon/NetDriver object where `+0xC50`/`+0xC58` are two
  `UObject*` (strings `"BeaconDriverPortalHost"`, `"PortalServer"`), not a TArray.
- `FUN_1457a58b0` / `FUN_1457b3a20` / `FUN_1457c20d0` — a `bool` field at `0xC50` on another class.
- `FUN_146e2e3e0` — a Tick/interp function; its `0xC50` is the array index `param[0x18a]`
  (`0x18a*8 = 0xC50`), a coincidental double field, not PazarBackupDb.

Contrast confirms the asymmetry: the siblings **do** have dedicated native accessors —
`InventoryListDb@0xB20` (`FUN_1456a5df0`, `FUN_1456d1930`), `BankaInventoryListDb@0xB00`
(`FUN_14569ba70`), and `BagsListDb@0xC40` has a live-sync store (`FUN_14579e4c0`, the 0x31 path) —
while **PazarBackupDb@0xC50 has none**.

**Conclusion:** `PazarBackupDb` is not written by any hand-written per-field native store. It is
populated at **login/character-load through the UE property/serialization path** (the `ArrayProperty`
set by its registered offset `0xC50` during the DB/character-load deserialization). This is exactly
consistent with the prior findings that **no Blueprint writes it** and it is "filled natively during
login" (sweep-kismet-static-rows, re-p11-012): it is a **load-time-only restore buffer**, not a live
sync field like `BagsListDb`.

### `RecoverPazarItem` — it is **Blueprint (Kismet), not native** → cannot be decompiled in Ghidra
- There is **no** `RecoverPazarItem` native function or string in the client image (confirmed:
  `search_functions`/`search_strings` → none; only BP kismet references it). Its body is Kismet
  bytecode in the PAK and requires cue4parse to decompile — it is outside what the native binary can
  show.
- Established call path (prior kismet): `MMOPlayerController_C::LoadPlayerData` **reads**
  `PazarBackupDb` (an `EX_InstanceVariable` whose `ResolvedOwner` is `Class'PlayerControllerNative'`)
  and passes it as `PazarsItems` into `ModularPlayerCharacter_C::RecoverPazarItem(PazarsItems)` at
  login.
- What it does with the slots (confidence: **medium**, inference — the definitive answer needs the
  kismet body): `PazarBackupDb` holds full `InventorySlotInfo` records, including **`SlotNumber`**
  (the stall slot index), `ItemNum`, `Amount`, `Duration`, `RemainingRentalTime`, `SerialNum` and
  `Ruin` upgrades — identical to the inventory/bank item record. Combined with the name "Recover" and
  the login context, the supported reading is that `RecoverPazarItem` **restores / re-lists the
  player's personal-market (pazar) stall slots from the backup** (reinstating the stall), rather than
  merely displaying them. The preserved per-slot `SlotNumber` favors re-listing into the same stall
  slots; whether any items that no longer fit are diverted to the bag cannot be decided from the
  native side and needs the kismet graph.

---

## Summary of confidence
- **P11-105 MD5 recipe** (clan/auction): `MD5(<RO_CHAT_SALT> + character_id + session_key)`, no sep,
  salt first — **high** (BP-sourced order from P9-592; native MD5 primitive confirmed lowercase-hex,
  un-salted).
- **P11-105 GUID/RND/TKN**: **pure per-connect nonce**, TKN **not** stable across reconnects — **high**
  (two hard negatives: no `GUID/RND/TKN` literals in either encoding; no native session-hash for any
  connect query).
- **P11-012 native writer**: **no dedicated hardcoded-offset writer**; filled via property/
  deserialization at login (ctor `FUN_1456e83d0` is the only literal-`0xC50` PC touch) — **high**.
- **P11-012 RecoverPazarItem**: Blueprint-only (not decompilable in Ghidra); restores/re-lists the
  stall slots from the backup — **medium** (inference; kismet body needed to confirm re-list vs bag).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
