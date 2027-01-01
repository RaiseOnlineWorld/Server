# W3-RE-3: /playerinfo (view-equipment) refusal enum + throttle

Target: the `/playerinfo` feature (request another player's equipment). Live build
3794 + Ghidra on the 2026-12-23 binary.

## The RPC family (native class `NativePlayerController`-side, BP events on `MMOPlayerController_C`)

| Direction | RPC | Notes |
|---|---|---|
| c2s | `Server_GetPlayerEquipmentInformation(target)` | request by selected player |
| c2s | `Server_GetPlayerEquipmentInformationByName(name)` | request by name (`/playerinfo <name>`) |
| s2c | `Client_GetPlayerEquipmentInformation(data: PlayerEquipmentInfoData)` | success |
| s2c | `Client_GetPlayerEquipmentInformationError(Reason)` | **refusal — one byte** |
| BP event | `OnGetPlayerEquipmentInformation` / `OnGetPlayerEquipmentInformationError` | on `MMOPlayerController_C`, display only |

## Wire form of the refusal (RE'd)

`Client_GetPlayerEquipmentInformationError`'s exec thunk (image-relative
`0x145632330`) reads a **single byte** off the FFrame and forwards it to the impl
(`this->vtable[0xFA8](this, byte)`). So the error record is exactly one byte =
an `EPlayerEquipmentInfoReason`:

```
EPlayerEquipmentInfoReason (//Script/RiseOnline, members 0..7):
  0 None
  1 AuthorityError
  2 InvalidPlayer
  3 DistanceError
  4 NeedEquipmentViewCoupon
  5 DisabledEquipmentRequests
  6 Cooldown
  7 SelfTarget
```

## The throttle

The `/playerinfo` **throttle is server-side**: the server returns
`EPlayerEquipmentInfoReason::Cooldown` (6) when a request comes too soon. Every
member of the enum is a server validation outcome (authority, target validity,
distance, the view coupon, a server-disabled switch, the cooldown, self-target) —
the client cannot know coupon/authority/cooldown state authoritatively, and the
client-side send path (`Server_GetPlayerEquipmentInformation*`) marshals the
request with no pre-send gate of its own in the RPC path. The client's only job on
refusal is to display: `OnGetPlayerEquipmentInformationError(Reason)` maps the byte
to a localized message. Our server already owns the cooldown interval and the
coupon/disabled policy; it should send this one-byte reason on refusal.

## Texts

The user-facing strings are localized (GamePlayLocalization locres), keyed off the
reason; the enum member names above are the authoritative semantics. Exact en/tr
UI strings are a separate locres extraction (the standalone CUE4Parse locres tool),
not needed to build the record or the server rule.

Source: live ue5cedumper (`read_list_enums`, `read_search_objects`,
`read_function_code`) + Ghidra decompile of the error exec thunk.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
