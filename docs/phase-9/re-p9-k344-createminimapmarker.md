# K344 — SocialSystemComponent_C.CreateMinimapMarker: definition + caller (2026-12-25, interim)

BP Kismet decompile (cue4parse-export `kismet`, build 17.0.1, usmap Ingame_1701) of
SocialSystemComponent + the on-disk UI bytecode dump. No ids/names/IPs.

## Definition (resolved)
`SocialSystemComponent_C.CreateMinimapMarker(Location: Vector, ToolTipOnHover: Text)`
(asset `//Game/MMO/AdvancedSocialSystem/Blueprints/Social/SocialSystemComponent`). Body:
1. `MMOUIManager::Get(self)` → `MMOUIManager::GetHUDRoot()` (a UserWidget).
2. Dynamic-cast that HUD root to `ExampleLayout1_C` (`//Game/MMO/Blueprints/UserInterface/UI_Kit/Widgets/ExampleLayout1`).
3. On success: `ExampleLayout1_C.MMOMinimap (MMOMinimap_C, //Game/UI/SenToRiousMinimap/MinimapComponent/MMOMinimap)
   .AddMinimapMarkir(Location, ToolTipOnHover)`.

So CreateMinimapMarker is a thin wrapper that drops a world-space marker (with a hover tooltip) onto the
HUD minimap widget via MMOMinimap_C.AddMinimapMarkir. It takes only a Vector + a Text — no network data of
its own; whoever calls it supplies the location/tooltip.

## Caller (pending a broad scan)
CreateMinimapMarker is **not called inside SocialSystemComponent_C's own functions** (all 442 of its
UFunctions were decompiled — it appears only as the definition) and **not in the on-disk UI BP dump**
(`data/re/ui-bp-bytecode.jsonl`, where it likewise appears only as the SocialSystemComponent definition).
So the caller — the `Client_*` RPC / multicast / socket-event handler that the K344 question asks for — is
in some other gameplay BP (candidates: MMO_Native_Player / the PlayerController / a socket-event handler
that is not a SocialSystemComponent method). Finding it needs a broad kismet decompile across the gameplay
BP set and a grep for a call to `Function'SocialSystemComponent_C:CreateMinimapMarker'`.

That broad decompile mounts the paks (several GB) and is **paused during the current RAM crisis** (peer's
Phase-6 close run must not OOM). It resumes once the peer signals RAM is clear; this doc gets the caller
appended then.

## Status
Definition: RESOLVED (→ MMOMinimap_C.AddMinimapMarkir, Location+ToolTip). Caller: narrowed to "outside
SocialSystemComponent and the UI BPs"; exact `Client_*`/multicast/socket caller pending the broad BP scan
(RAM-blocked).
