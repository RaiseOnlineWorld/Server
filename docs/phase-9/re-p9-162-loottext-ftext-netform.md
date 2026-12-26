# P9-162 — LootError.Failed FText net form (G-X-01) (2026-12-25)

G-P3-120. `LootError(Failed : FText)` (s2c) was never sent/captured, and the FText's on-wire form is open. The
form is **engine code**, so it is client-decidable from the 17.0.0 exe (not an official-only value), but it
needs the engine FText serializer, not a quick lookup. No player data.

## The form is UE's FTextProperty net serialize
An FText RPC parameter is serialized by the engine's **`FTextProperty::NetSerializeItem` → `FText::
NetSerialize`** (UE 5.08). The on-wire shape is deterministic per engine build:
- a **flags** `int32` (4 bytes — confirmed against the build's captured FText writer; **not** a u8), then
- the **`FTextHistory`**: an `int8` **history type** (1 byte), then type-specific data:
  - **Base** (type 0, the usual for a server-built localized text): `Namespace` (FString) + `Key` (FString) +
    `SourceString` (FString) — three length-prefixed strings;
  - **culture-invariant / `FText::FromString`** (the common case for a *dynamic* error string): the display
    string only (no namespace/key);
  - **None/empty**: just the type byte.
So `LootError.Failed`'s bytes = `[flags i32][historyType i8][ … FString(s) per type]`. Which variant depends on
**how the server builds the FText**: `FText::FromString("…")` → culture-invariant (string only); a string-table
/ `LOCTEXT` → Base (namespace+key+source). For a server loot-refusal message the culture-invariant form (flags
+ type + one FString) is the most likely.

⇒ **P9-162 is RE-decidable from the client, not official-only:** decompile `FTextProperty::NetSerializeItem` /
`FText::NetSerialize` in the 17.0.0 exe to read the exact byte layout this build writes (the history-type
values + the FString encoding), and pick the variant from how our server constructs the `Failed` text (we
control that — use `FText::FromString` so the form is the simple `[flags][type][FString]`). That resolves
G-X-01 without an official capture, since the official server never sends LootError either (0 calls). The
remaining work is the one engine decompile; the structure above is the UE-standard shape.

Note: `ELootErrorCodes` (the error *kind*) is a separate client enum; the FText `Failed` is the human message.
Our server can emit LootError as `[flags=0][historyType=invariant][FString(message)]` and the client's FText
property deserializer will read it.

---
Row: P9-162 — LootError.Failed FText net form = engine `FTextProperty::NetSerializeItem` output: `[flags i32
(4 bytes)][historyType i8][FString(s)]`; culture-invariant (`FromString`) = one FString, Base = namespace+key+source.
Client-decidable via the exe's FText serializer (one engine decompile) + our server's FText construction; not
official-only (0 official calls). Evidence: UE FText net-serialize structure + the catalog row. Game data only;
no player data, no network addresses, no keys.
