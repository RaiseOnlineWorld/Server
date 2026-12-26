# P9-140 — login values: DT_VerifyIcons indexing, GetPunishmentMessage, PunishmentParameters (2026-12-25)

Three login/profile sub-questions. Client static (DataTable + WBP/ModularPlayerCharacter
Kismet) + one live DataTable read + live ref scan. No player data.

## 1. DT_VerifyIcons is indexed by the raw VerifyRank — yes

`DT_VerifyIcons` (`/Game/MMO/DataTables/Ranking/DT_VerifyIcons`, row struct
`KingTitleIconAssetDBInfo`) has 4 rows keyed by the FName **"0", "1", "2", "3"** (= the raw
`VerifyRank` value), each with an `IconTag` + `SlateBrush IconBrush`:

| row (= VerifyRank) | IconTag |
|---|---|
| 0 | `default` |
| 1 | `VerifiedCharacter` |
| 2 | `VerifiedStaff` |
| 3 | `VerifiedReseller` |

The brushes are loaded by **`InitVerifiedRankBrushesFromAssetDB`** (holds the only live
pointer to `DT_VerifyIcons`), mapping rank → row "N" → `IconBrush`. The widget's `Set Verify
Image` (`Trade_C`) consumes the rank-selected brush and sets the tooltip
`"Verified {verify_type}."` (Character / Staff / Reseller), shown by rank thresholds. So the
icon is keyed by the **raw `VerifyRank`** (a `uint8` ByteProperty on the player /
`MMOPlayerState`), not a remap.

## 2. GetPunishmentMessage and PunishmentEndAt == 0

`ModularPlayerCharacter_C.GetPunishmentMessage` walks `PlayerPunishmentArray`
(`TArray<PunishmentDetails>`), switches on `PunishmentType`, returns a fixed per-type status
string, and for the end time does:

- `Greater_IntInt(PunishmentEndAt, 0)` — is there an end time?
- if **> 0**: `MMOGetUTCFromUnixTimeStamp(PunishmentEndAt)` → the end as a **UTC** datetime,
  injected as the `enabletime` format arg (shows when it lifts).
- if **== 0**: the `> 0` test fails → the `enabletime` branch is skipped → the message shows
  **no end time**, i.e. `PunishmentEndAt == 0` is an **indefinite / no-expiry** entry.

(Side note for D-4/P9-275: the conversion is `MMOGetUTCFromUnixTimeStamp` → **UTC**; the
client does not localise the end time. There is no unix→local helper in the client.)

## 3. What reads PunishmentParameters

`PunishmentDetails` (SDK, size 0x20): `PunishmentGroup` (EPunishmentGroups @0x00),
`PunishmentType` (EPunishmentTypes @0x01), `PunishmentStartAt` (i32 @0x04, unix),
`PunishmentEndAt` (i32 @0x08, unix), `AffectIP` (bool @0x0C), `AffectHardware` (bool @0x0D),
**`PunishmentParameters` (FString @0x10)**.

`GetPunishmentMessage` reads `PunishmentType` and `PunishmentEndAt` only. A scan of every
Blueprint function's bytecode finds **no BP reader of `PunishmentParameters`** — it is
consumed by **native code only** (not surfaced in any Kismet graph). It is a per-entry
free-form FString parameter blob (e.g. a zone list or an event name tied to that entry); the
Blueprint message text does not interpolate it. Its only reader is the native punishment
handler (exact native reader deferred — Ghidra bridge busy this session).

Note: `GetPunishmentMessage` emits one fixed status string per `PunishmentType` value (≈19
types, each the generic "this function is disabled, contact support" form, with the loc keys
captured in the Kismet for GamePlayLocalization). The per-type text is not needed for the
three answers above.

**Method:** live `DT_VerifyIcons` read + live ref scan (`InitVerifiedRankBrushesFromAssetDB`);
cue4parse Kismet of `Trade_C.Set Verify Image` + `ModularPlayerCharacter_C.GetPunishmentMessage`;
SDK `PunishmentDetails`. No player data, no addresses, no keys.
