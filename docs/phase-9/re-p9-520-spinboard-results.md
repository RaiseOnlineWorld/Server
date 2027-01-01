# P9-520 / P7-C4 — SpinBoard result RPCs + is there a UDP spin-start

Build 3794. Resolved **statically** from the net cache / catalog UDP RPC registry
(`catalog/builds/2026-12-23/udp/rpcs.toml`, `catalog/udp/rpcs/social_system_component_c.toml`),
the `SocialSystemComponent_C` BP bytecode (CUE4Parse kismet), the SDK header, and
`catalog/enums/rise/trade_economy.toml`.

## Ownership correction

`Client_SpinBoardFailResult` / `Client_SpinBoardSuccessResult` are on **`SocialSystemComponent_C`**
(net owner `SocialSystemNativeComponet`), not `ModularPlayerCharacter_C`. Net-cache handles:
`Client_GetSpinboardGroups` 34, `Client_SpinBoardFailResult` 52, `Client_SpinBoardSuccessResult` 53,
`Server_GetSpinboardGroups` 103.

## (1) Params and what the client does

- **`Client_SpinBoardSuccessResult(DroppedItemInfo)`** — param is `struct InventorySlotInfo` (the won
  prize as an inventory slot: item id / amount / slot / ruin, the normal inventory-slot struct). The BP
  event `OnSpinBoardSuccessResult` routes into `ExecuteUbergraph_SocialSystemComponent`, which drives the
  spin widget: **`SpinBoardShowRollResultByID`** (land/show the won item on the wheel) and
  **`SpinBoardSetIsSpining`** (clear the spinning state).
- **`Client_SpinBoardFailResult(ResultCode)`** — param is `enum ESpinBoardFailTypes` (7 bits). Values:
  `0 SPB_TRANSACTION_ALL_SUCCESS`, `100 SPB_RESPONSE_ERROR`, `101 SPB_EVENT_DISABLED`,
  `102 SPB_INVALIDDATA_FROMNODE`, `103 SPB_MAX`. The BP event `OnSpinBoardFailResult` → ubergraph stops
  the spin (`SpinBoardSetIsSpining` false) and surfaces the failure by code (EVENT_DISABLED / server
  error / bad node data).
- (Context) **`Client_GetSpinboardGroups(GroupDetails)`** — `array<struct SpinBoardSpinGroupInfo>`
  (per wheel: number, name, currency, price of one spin). `OnGetSpinboardGroups` → ubergraph →
  **`SpinBoardLoadGroupsAndShow`** (populate the wheels).
- All three Client_ events are thin stubs that jump into `ExecuteUbergraph_SocialSystemComponent`; the
  widget functions above are the client's actual reaction. So the handlers are **wired/live** on the
  client — the client is ready to receive these.

There is also a **plain BP function** `OnSpinBoardResultCallBack(resulCode: int, DropItemInfo: struct)`
on `SocialSystemComponent_C` — it is **not** a UDP RPC (absent from the net cache / catalog). This is
the **socket (socket.io) result callback** (int code + item), the path the socket-served spin uses, as
distinct from the two UDP Client_ result RPCs.

## (2) Is there a client→server UDP call that starts a spin?

**No.** The complete UDP RPC registry for build 2026-12-23 has exactly four spin-board RPCs, all on
`SocialSystemComponent_C`:
- `Server_GetSpinboardGroups` (c2s) — the **only** client→server spin UDP call; it only **fetches the
  wheel config**. Catalog: "Sent by `WBP_RAP_SelfPage` when the GameRAP self page opens (RE 7-32);
  answered with `Client_GetSpinboardGroups`."
- `Client_GetSpinboardGroups`, `Client_SpinBoardSuccessResult`, `Client_SpinBoardFailResult` (s2c).

There is **no `Server_SpinBoard` / `Server_StartSpin` / `Server_Spin*`** anywhere in the registry (the
only other "spin" RPCs are `Server_/Client_CanSpinRandomDynamicQuest` on `MMOPlayerController_C`, an
unrelated random-dynamic-quest feature). So **the client cannot start a spin over UDP** — the spin is
started over the clan socket (socket.io), matching the server team's observation.

## Verdict for the two UDP result RPCs

- `Server_GetSpinboardGroups` + `Client_GetSpinboardGroups` are **live over UDP** (self-page open fetches
  the wheels).
- The spin itself (start **and** result) round-trips over the socket: start = a socket emit; result =
  the plain BP `OnSpinBoardResultCallBack` (int code + item). With **no UDP spin-start** and the result
  delivered on the socket, the two UDP result RPCs **`Client_SpinBoardSuccessResult` /
  `Client_SpinBoardFailResult` are a parallel/legacy UDP path that the client can receive but that the
  flow never triggers** — they are good candidates for **`never_sent`** (the client handlers exist, but
  nothing in the UDP path causes the server to send them; the socket path carries the real result).
  Proving the official server never emits them would need a live spin capture, but the static evidence
  (no UDP trigger + socket-served spin + a separate socket result callback) supports marking them
  `never_sent`.

## Status
- (1) params + client behaviour — **done**: Success = `InventorySlotInfo` (won item) → `SpinBoardShowRollResultByID`
  + stop spinning; Fail = `ESpinBoardFailTypes` enum → stop spinning + error-by-code.
- (2) UDP spin-start — **done**: none exists; only `Server_GetSpinboardGroups` (config). Spin is socket-served.
- The two UDP `Client_SpinBoard*Result` RPCs: client handlers are wired, but with no UDP start and a
  socket result callback (`OnSpinBoardResultCallBack`), they are **candidates for `never_sent`** over UDP
  (confirm with a live spin capture).
