# 17.0.1 — FText RPC param net serialization (Posses fish/river messages) (2026-12-25)

17.0.1 changed `Client_PossesFishMessage.MessageFish` from `FString` to **`FText`**, and the new
`Client_PossesRiverMessage` also carries an `FText`. This documents how an `FText` RPC parameter
serializes over the net.

## Signatures (Ingame_1701 dump)
- **`Client_PossesFishMessage(MessageFish : FText)`** — s2c, flags `0x5020CC0` (NetClient|NetReliable,
  Owning), parms_size 16 (an `FText` is a 16-byte `TextProperty`: a `TSharedRef<FTextData>` ptr + flags).
- **`Client_PossesRiverMessage(MessageRiver : FText)`** — s2c, same flags, parms_size 16.
- `Server_PossesObject(PossesObject : NativeObjeActor)` and `Server_PossesRiverSlot(PossesObject :
  MMORiverArea)` — c2s, object params (the gather request; `Server_PossesRiverSlot` is one of the +2
  SocialSystemComponent_C net functions that shifted `Server_PossesObject` to #136 — see
  `re-1701-net-layout-diff.md`).

## FText net serialization (UE5.8 engine path — `FTextProperty` → `FText::SerializeText`)
UE5 has **no bitwise `NetSerialize` specialization for `FText`**: `FTextProperty` serializes the value
through the normal archive path (`FText::SerializeText`) written into the RPC's net bunch
(`FNetBitWriter`). So the **net bytes equal the standard archive `FText` serialization** (not a
compacted net form). Layout:

1. `int32 Flags` — the FText flags (`ETextFlag`: Transient / CultureInvariant / …).
2. `int8 HistoryType` — `ETextHistoryType`: **None = -1**, Base = 0, NamedFormat = 1, OrderedFormat = 2,
   ArgumentFormat = 3, AsNumber = 4, AsPercent = 5, AsCurrency = 6, AsDate = 7, AsTime = 8,
   AsDateTime = 9, Transform = 10, StringTableEntry = 11, TextGenerator = 12.
3. Per history type:
   - **None (-1):** `uint8 bHasCultureInvariantString`; if 1, an `FString` (the culture-invariant
     display string).
   - **Base (0):** `FString Namespace`, `FString Key`, `FString SourceString`.
   - (Other types serialize their own operands; the fish/river messages use None or Base — see below.)

`FString` on the wire = `int32 Len` (positive ⇒ ANSI/UTF-8 of `Len` incl. null; negative ⇒ UTF-16 of
`|Len|` incl. null) + the characters + null terminator.

Confidence: the format above is the UE5 engine standard (same across UE5.x) and matches the peer's
outline; the "no distinct net path" point is the engine default and should be **confirmed on a capture**
(the stripped, Themida-packed exe + the ban on a whole-program Ghidra search mean I can't decompile
`FText::SerializeText` by address here, and the Ingame_1701 symbols are only a UObject name list).

## Which history type the server sends — client-handler evidence points to None (-1)
The client reply handlers are **`SocialSystemComponent_C.OnPossesFishMessage(MessageFish)`** and
**`OnPossesRiverMessage(MessageRiver)`** (kismet). Each consumes the FText purely as **display text**:
it calls **`Conv_TextToString`** (FText→FString) on the message and feeds it to a `SetText` sink — it
never reads the FText's namespace/key and never re-formats it with arguments. A client that only
ToString's the text wants a ready-to-display string, which is what `FText::FromString` produces on the
server: a **None (-1)** history with `bHasCultureInvariantString = true` + the string. So the most
likely wire form is **HistoryType = -1** + the culture-invariant display string.

Not yet byte-confirmed. Two authoritative confirms: (a) the peer reads their dev-server encoder for
`Client_PossesFishMessage` (it is the sender) and reports the history it builds; (b) capture one
`Client_PossesFishMessage` s2c bunch and read byte 4 (the `int8 HistoryType`) — the cleanest single
check. A localized Base (0) text would also survive `Conv_TextToString`, so the handler evidence is
strong but not conclusive on its own.

## Resolution
The dev server now sends **HistoryType = None (-1)** with the culture-invariant string (FromString),
registered as **guessed** — matching the client-handler evidence above. There is no official byte to
read from our own 17.0.0 server because it still sends the old `FString` form; only an **official**
`Client_PossesFishMessage` s2c bunch (byte 4 = the `int8 HistoryType`) would upgrade this from guessed
to confirmed.

## Official capture CONFIRMS Base (0) — refutes the None(-1) guess (2026-12-25)
An official 17.0.1 s2c capture of `Client_PossesFishMessage` was decoded (raw param bytes via a
ro_pcap-internal dumper; the field is a 1-bit-offset LSB bitstream — de-shift 1 bit to byte-align). All
observed messages are **ETextHistoryType = Base (0)** — a *localized* FText with **Namespace, Key and
SourceString**, NOT None(-1)/FromString:
- key `PossesPlayer_Log09` → source `"Equipment Error"` (fishing with no rod / too low)
- key `PossesPlayer_Log12` → source `"Bait not found."` (no worms)
- key `PossesPlayer_Log13` → source `"Start Fishing Mode"`
all under Namespace **`MMOFishingArea`**. So the official server sends `FTextHistory_Base`
(namespace+key+source), **not** a culture-invariant FromString. This **refutes** the dev server's
guessed None(-1) resolution above — to match official exactly the encoder should emit Base(0) with
`Namespace="MMOFishingArea"`, `Key="PossesPlayer_Log<NN>"`, and the English source as the fallback. The
net wire for Base(0) = int32 flags, int8 history(0), then FString Namespace, FString Key, FString
SourceString (each a UE-net FString; the bunch bit-packs the field so it is 1 bit off byte alignment).

Exact field values (parsed after de-shift, anchored on the ns string):
- **Flags = 0x00000008 = IMMUTABLE** (ETextFlag::Immutable) — confirms the encoder's guessed value 8.
- **history = 0 (Base)**, immediately followed by the ns FString length — i.e. **bHasCultureInvariantString
  is NOT written in the Base form** (that bool belongs only to the None(-1) form). So Base = flags(4) +
  history(1) + 3× FString, no bool.
- FStrings are ANSI, length-prefixed incl. the null: ns `MMOFishingArea` (len 15), key `PossesPlayer_Log09`
  (len 19), source `Equipment Error` (len 16). Keys observed on the wire: 09→"Equipment Error",
  12→"Bait not found.", 13→"Start Fishing Mode".
- The full 03..15 key→source table is **server-side content, not recoverable from the client**. Checked:
  it is NOT in the game `.locres` (the only game target is `GamePlayLocalization`, whose namespaces are
  `MMONativePlayer`, `LoginGate`, `PlayerControllerNative`, `MagicInstance`, `NativePlayerState`,
  `Recovery`, `SlateNamePlatev3`, `UMG`, `System Requirements` — **no `MMOFishingArea`**), NOT in the
  datatables, and NOT in the client exe strings (ASCII or UTF-16, unpacked dump). The client receives the
  full Base FText (ns+key+source) from the **server** per message and just `Conv_TextToString`'s it, so
  the client has no local `MMOFishingArea` table. Only wire-observed keys (09/12/13) are client-knowable;
  the encoder's 03..15-by-text-order map is confirmed for those three and otherwise a server-content guess.
  (Tool: added a `locres` mode to `cue4parse-export` for the .locres namespaces.)

## Status
RESOLVED by official capture: `Client_PossesFishMessage` FText = **Base (0)** (namespace `MMOFishingArea`
+ key + source), not None(-1). The earlier server "guessed None(-1)" decision should be corrected to
Base(0). Client handler still just `Conv_TextToString`'s it for display (so either history displays, but
the wire form is Base(0)).
