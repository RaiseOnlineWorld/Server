# RE: group-B row 16 — Client_ClanNameChangeResult / Client_UpdateClanNoticeError (native->BP, codes+messages)

Supersedes the "native (SocialSystemNativeComponet) and/or socket-driven, not in any
client BP" note in `[[re-reb2-group-b-status]]`. Live build 3794: UFunction addrs via
ue5cedumper, vtable slots read from a live SocialSystemComponent instance, bodies in
Ghidra; message pool from an offline cue4parse kismet dump of SocialSystemComponent_C.
Image-relative addresses only.

## Dispatch path (both RPCs)

Both are Client RPCs on native **SocialSystemNativeComponet**. Their exec thunks read
the params and call a vtable slot on the SocialSystemComponent instance; each slot is a
jump-thunk into a **native forwarder** that packs the params and calls **ProcessEvent
(vtable+0x250)** on a cached BP UFunction — i.e. the native side only *forwards* to a
Blueprint event; there is **no native switch**.

| RPC | exec thunk | vtable slot | native forwarder | BP event |
|---|---|---|---|---|
| Client_ClanNameChangeResult | FUN_145630280 | +0x6d0 | FUN_145624710 (via thunk 0x14572f000) | OnClanNameChangeResult |
| Client_UpdateClanNoticeError | FUN_145635060 | +0x7a8 | FUN_1456281e0 (via thunk 0x14572fde0) | OnUpdateClanNoticeError |

The BP events copy their params into ExecuteUbergraph_SocialSystemComponent frame vars
and jump into the ubergraph, where the code is handled by an int-equality if/elif chain
(KismetMathLibrary EqualEqual_IntInt), NOT an EX_SwitchValue, and NOT in any widget BP
(hence 0 refs in the 7 clan widgets dumped earlier).

## Client_ClanNameChangeResult — params + codes

Params (resolved; the two previously-unknown trailing params now named from the BP event):

| # | name | type |
|---|---|---|
| 1 | iResultCode | int32 |
| 2 | NewClanName | FString |
| 3 | UsedCouponSlot | int32 (inventory slot of the name-change coupon consumed) |

iResultCode is compared against the set **{0,1,2,3,4}** (frame var K2Node_Event_iResultCode_2),
with a numeric default. Message pool (recovered strings):

- success: `Name change process has successful.`
- `This clan name is already using.`
- `This clan is not exists. Please Re-login game.`
- `The clan name length must be in range 4 - 25 characters!`
- default (unmapped code): `Clan name change error ({err})`  — {err} = iResultCode printed raw

Code 0 = success. The three specific errors occupy codes 1..3/4; the exact code<->string
pairing beyond this set is not fully pinned (BP if/elif compiles with reversed jump order;
jump-target tracing needed to assign each of 1..4 to one string). Any code with no case
falls through to the numeric `Clan name change error ({err})` toast.

## Client_UpdateClanNoticeError — param + codes

Param: **errCode : u8** (catalog-confirmed). Branch on errCode in the ubergraph. Messages:

- success: `Clan announcement updated : {newtext}`
- `You must be a clan leader to change the announcement.`
- `You have entered an announcement that is the same as the active announcement`

errCode 0 = success (announcement updated); non-zero = the two guard errors above (leader-only,
duplicate-text). (`You must be a clan leader...` also gates the *send* side.)

## Bonus (same ubergraph, for other rows)

The SocialSystemComponent_C ubergraph is the catch-all result handler for many social
result RPCs — the dump also yielded the full message tables for: username change
(iResultCode 0..6: `This username is already using.`, `The username length must be in
range 4 - 25 characters!`, `User name change error ({err})`), job/faction/gender change,
character conversion/"digitized" (ResultCode 0..16, wallet/OTP/faction/job errors),
Cross Exchange (ResultCode 0..12, `{errcode}`), spinboard, and Lucky Draw join failures.
Recorded here as a pointer; per-row write-ups can mine the same dump. Recurring INT=324 is
a notification/toast preset id, not a result code.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
