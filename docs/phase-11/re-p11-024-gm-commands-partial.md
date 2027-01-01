# P11-024 (partial) — GM commands: ClientCheatFly/Ghost/Walk, GM-mode funcs, param meanings

## ClientCheatFly / Ghost / Walk — UE CheatManager movement commands (CONFIRMED)
`MMO_Native_Player`/Character carries `ClientCheatFly` (UFunction @ live; Func native 0x1429EC150). Decompiled
exec thunk:
```c
void execClientCheatFly(this, stack) { /* P_FINISH */ (**(code**)(*this + 0x9d0))(); }
```
It is a thin exec thunk that dispatches to a virtual method at vtable+0x9D0 (the movement-mode setter). These
are the **standard Unreal Engine CheatManager commands** `Fly` / `Ghost` / `Walk`, delivered as the
`ClientCheatFly` / `ClientCheatGhost` / `ClientCheatWalk` client RPCs:
- **Fly** (ClientCheatFly): movement mode → Flying (fly through the air, collision still on).
- **Ghost**: Flying + collision off → noclip (pass through walls/terrain).
- **Walk**: movement mode → Walking (back to normal).
They are triggered by a GM issuing the fly/ghost/walk cheat (UCheatManager), gated by GM authority; the server
RPCs the client to change its movement mode. Not custom logic — engine cheat-manager behaviour.

## GM-mode function set on MMO_Native_Player (native)
- `OnNewGmMode(NewGmMode: Enum)` / `MulticatNewGmMode(NewGmMode: Enum)` — set/broadcast the player's GM mode
  (the EGmMode enum; authority 0=GM / 250=limited / 1=player / 255=penalty per the gm-authority finding).
- `isGMBp()` / `isLimitedGMBp()` — GM authority predicates (full GM vs limited GM).
- `isCareeringMode()`, `ClientZblockGM()` (GM z-block), `LogDebugMessage(Type, log)` — GM/debug helpers.

## isSummon / ShowTopNotice / ForceKill / AllSsid (G-P8-21, name-based meaning)
These are params of a GM command (the item asks for name-based meaning; not a separate reflected object):
- **isSummon**: summon the target TO the GM (pull them in) vs the GM going to the target.
- **ShowTopNotice**: whether to show a top-of-screen server notice/announcement for the action.
- **ForceKill**: force-kill the target, bypassing normal death gating.
- **AllSsid**: apply to all ssid (every matching NPC/monster) rather than a single target.
(Name-based inference per the row's own framing; the exact owning GM function + /ch and /Teleport handlers are
not yet decompiled — deferred to the next GM-command pass.)

## Still open in P11-024
- `Server_GmGiveRewardEx` refusal path (iRewardType a bare number, RE8-6/RE8-26a).
- What `/ch <name>` does + the direction of `/Teleport <name>` (GM→target or target→GM) — needs the chat
  command handler decompile.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
