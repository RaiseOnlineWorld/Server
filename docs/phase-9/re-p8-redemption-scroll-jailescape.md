# Phase-8 RE — Redemption Scroll (389041000) + JailEscape, R1/R2/R3 (2026-12-24)

Static first: kismet of `BP_JailEscape_C` + the `JailEscape` RPC (live client pid 21556, our dev server), the
peer catalog, and the decrypted DB. K312. No player data.

## The item (authoritative = ITEMEXT_22, Ext 22)
`389041000` = **"Redemption Scroll"**, strDesc **"Needed to leave Exile Island."**, **Kind 97, Slot 17**,
Weight 20, **Countable 1** (stackable), BuyPrice 2400, and **Duration 0, Effect1 0, Effect2 0, ItemType 0,
GiveItem 0** — i.e. **no use-effect of any kind**.
> Note: `ITEMBASE` lists 389041000 as "Lightning Resistance Potion" (a stale/placeholder strName); the
> `ITEMEXT_22` row ("Redemption Scroll" / "Needed to leave Exile Island") is the authoritative build-17
> display and matches K312. Trust ITEMEXT_22 for this item.

## How escape actually works (not via the scroll's "use")
- **`BP_JailEscape_C`** (`/Game/MMO/Blueprints/GateActor/BP_JailEscape`) is a **cosmetic gate/portal actor**:
  its `ExecuteUbergraph` only does GetPlayerPawn / GetActorLocation / distance (VSize) / MapRangeClamped /
  MakeTransform / Niagara + Decal show-hide, `IsDedicatedServer`-gated. **No inventory op, no time gate, no
  item check** — pure VFX (the meteor-portal effect).
- Escape is a **c2s request**: `JailEscape(EscapeObje)` — catalog `MMOPlayerController_C.JailEscape`, flags
  **0xC200040 = net NetServer**, one object param `EscapeObje` (the gate object). The client BP `JailEscape`
  is a thin stub that forwards `EscapeObje` to native and the RPC goes to the server. **The request carries
  no item reference.**
⇒ the player leaves by stepping into the jail gate → the client sends `JailEscape(EscapeObje)`; the **server**
decides. The scroll is a passive carried requirement, not a "used" item.

## R1 — is the scroll taken, or only checked as carried?
**Client side: never taken.** The scroll has no use-effect (ITEMEXT_22 Effect/Duration/ItemType/GiveItem all
0) and the `JailEscape` request carries no item — so the client performs **no inventory removal**. Whether the
**server** consumes it on a successful escape is a server-side decision in the JailEscape handler (not
observable from the client). The client-side evidence (no use-effect, no item in the request, cosmetic gate)
is **consistent with "checked as carried, not consumed"** — matching the guessed reading of notice 20149
("while it is carried"). ⇒ R1: the client does not take it; the consume/keep decision is server-side, and all
client evidence supports *check-carried, not used up*. (Authoritative keep-vs-consume = our server's
JailEscape handler.)

## R2 — can it release before 10/30/60 min, or only once time is served?
**Server-gated; the client cannot release early.** The client only *requests* (`JailEscape(EscapeObje)` when
the player enters the gate); the gate BP has **no release-time check** (its only time math is MapRangeClamped
for the portal VFX). So the "time served" gate lives entirely on the **server**, which must see **both** the
served time **and** the carried scroll before it grants the escape. ⇒ R2: only once the time (10/30/60 min) is
served — the client has no path to leave early; it just asks, and the server enforces time-served AND
scroll-carried.

## R3 — does right-clicking the scroll (Kind 97, Slot 17) open a window or send a request?
**Neither a dedicated window nor a meaningful request.** The scroll has **no use-effect** (Effect/Duration/
ItemType = 0), so the client's item-use handler has nothing to trigger; there is no `OnRightClick` UFunction
and no scroll-specific window. Right-clicking shows only the standard item tooltip / context menu
("Needed to leave Exile Island") — it does **not** send a use/escape request. Escape is triggered at the jail
**gate** (`JailEscape` RPC), never by using the scroll. ⇒ R3: right-click = tooltip/context only; no window,
no server request.

---
Rows settled: R1 (client never takes it; server-side keep/consume, evidence = not consumed), R2 (server-gated
on time-served + carried; no client early-release), R3 (no window, no request — passive carried item; escape
is the gate's JailEscape RPC). Evidence: `BP_JailEscape_C` kismet + `JailEscape` RPC (net NetServer, pid
21556) + catalog `mmo_player_controller_c.toml` + DB ITEMEXT_22. Game data only; no player data, no network
addresses, no keys.
