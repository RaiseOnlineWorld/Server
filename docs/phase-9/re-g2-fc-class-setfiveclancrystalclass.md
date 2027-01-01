# G2 — FC-CLASS: `SetFiveClanCrystalClass(CrystalClass)`

Build 3794 (== 2026-12-23 Ghidra binary == usmap `Ingame_1701`). Resolved **offline** from:
the committed net cache (`cache-2026-12-23.json`), the build-17 SDK header, the BP CDO/property
exports and Kismet bytecode (CUE4Parse), and the `L_ClanBoss_5v5` level-actor export. Two precise
sub-points need the native function body (live reflection → Ghidra when a client is next in-world);
they are called out below.

## Summary

`SetFiveClanCrystalClass` is a **net RPC at handle 170 on the native `MMO_Native_Player`**
(`/Script/RiseOnline.MMO_Native_Player`), inherited by every descendant
(`ModularPlayerCharacter_C`, `NPC_C`, `BP_NPC_Base_C`, `Pet_C`, …). Its parameter `CrystalClass`
is a **`TSubclassOf<MMO_Native_Player>` (ClassProperty) — a class reference, NOT an actor pointer.**

## 1. What the parameter is, and the field question

- **Type: class reference, not an object/actor pointer.** The catalog's "object (the crystal actor,
  inferred from `SocialGameState_C.FiveClanCrystal`)" is **incorrect** for this RPC. The reflected
  `ClassProperty` is right. Confirmed from two independent sources:
  - SDK header: `FiveClanGameMode.CrystalClass` is `TSubclassOf<class MMO_Native_Player>` (ClassProperty, offset 0x760).
  - `BP_FiveClansGameMode_C` CDO default `CrystalClass = ATeam_Kristal_C` (a BlueprintGeneratedClass ref).
  → On the wire, G2 must send a **class reference** (object export / class path or NetGUID of the
  `UClass`), not an actor NetGUID.
- **It is NOT the same as `FiveClanCrystalVisability`.** `FiveClanCrystalVisability` is a *separate*
  replicated `int32` at **handle 60** on `MMO_Native_Player`, with its own RepNotify
  `OnRep_FiveClanCrystalVisability` (both confirmed: cache + the `OnRep_FiveClanCrystalVisability`
  string in the binary). So the RPC does not write that int; they are two distinct members.
- **Exact client field written by the RPC — needs the native body.** `SetFiveClanCrystalClass` has no
  BP body (the parent `MMO_Native_Player` is native; the 392 BP functions of `BP_FiveClansGameMode` +
  `FiveClansTownArena` reference neither the RPC nor `CrystalClass`). Its `_Implementation` is native.
  Its most likely role: hand the client the crystal's `UClass` so the client can spawn/identify the
  five-clan crystal locally (there is no persistent `CrystalClass` field on `MMO_Native_Player` in the
  SDK header — the only `CrystalClass` field is on `FiveClanGameMode`).

  **RESOLVED LIVE (2026-12-28, in-world build 3794).** The exec thunk `execSetFiveClanCrystalClass`
  (`FUN_1455bad90`, UFunction code @ `0x1455BAD90`) unpacks the class param and calls the virtual
  `_Implementation` at vtable offset `+0xab8`. Resolving that slot from the live player vtable
  (`0x149FF42A0` + 0xab8) gives `SetFiveClanCrystalClass_Implementation` @ **`0x1458620F0`**
  (`FUN_1458620f0`), which does:
  - `param_1[0x596] = *param_2;` → **stores the received `UClass` into a player field at object
    offset `0x2CB0`** (an 8-byte class pointer; the Ingame_17 SDK header shows this inside
    `Pad_2CA0[0x28]`, i.e. a field present in live 1701 but not individually named in the 17 dump).
  - then fetches a related object and, on a flag bit (`+0xd8 & 0x80`), calls one of two virtuals
    (`vtable+0x250` or `vtable+0xac0`) to **apply** the class (spawn/refresh the five-clan crystal
    representation / visibility).
  So the RPC writes a **crystal-class field at player+0x2CB0** — it does **NOT** write
  `FiveClanCrystalVisability` (the separate replicated int at ~0x2C20/live 0x2C98, which is driven by
  its own RepNotify). Confirmed on the live player: `FiveClanCrystalVisability = 0` when not in a
  five-clan event (0 = default/hidden).

## 2. Which class(es) the server sends

The five-clan crystal classes live in `/Game/MMO/AI/`, all BP subclasses of `AICharacter_C`
(chain `AICharacter_C → MMOCharacter_C → MyCharacter_C → MMO_Native_Player`, so all are valid
`TSubclassOf<MMO_Native_Player>`):

| class | path | SpawnSSid | KillPoint |
|---|---|---|---|
| **`ATeam_Kristal_C`** | `/Game/MMO/AI/ATeam_Kristal` | 4311 | 25 |
| **`BTeam_Kristal_C`** | `/Game/MMO/AI/BTeam_Kristal` | 4311 | 25 |
| `Buyuk_Kristal_C` ("big crystal") | `/Game/MMO/AI/Buyuk_Kristal` | 4311 | 15 |

- `BP_FiveClansGameMode_C`'s configured default is **`CrystalClass = ATeam_Kristal_C`**.
- `L_ClanBoss_5v5` is a **two-team (A vs B) 5v5** arena. The two team crystals `ATeam_Kristal_C` /
  `BTeam_Kristal_C` → the server almost certainly sends **one team crystal class per team**
  (A-team clients get `ATeam_Kristal_C`, B-team get `BTeam_Kristal_C`), i.e. a **team variant**, not
  one-class-per-clan and not a single base. `Buyuk_Kristal_C` (lower KillPoint 15) is the "big crystal"
  variant (used elsewhere / as a base), not the per-team arena crystal.
- `FiveClanGameMode` (native) config also sets `TownAreaClass = FiveClansTownArena_C`,
  `GameStateClass = SocialGameState_C` (matches the catalog's `SocialGameState_C.FiveClanCrystal`
  provenance), `DefaultPawnClass = ModularPlayerCharacter_C`.

## 3. When it is sent

The crystals are **spawned at runtime by the server (native `FiveClanGameMode`)**, not placed in the
map: `L_ClanBoss_5v5` contains **no** `*_Kristal` actors — only a `bossSpawner_C` (ZoneID 2500,
IsFinalBoss=false) and 5 `PlayerTown_C`. So the server instantiates the crystal from `CrystalClass`
when the arena/match is set up, and `SetFiveClanCrystalClass` tells clients which class was spawned so
they can represent it.

- Therefore it is sent **at crystal-spawn / match-setup time in the 5v5 arena (ZoneID 2500)**, per
  team (A/B) — **not** map-static, and **not** from any BP event (the BP gamemode only holds the
  config default).
- The exact native trigger point (gamemode `BeginPlay` vs an explicit match-start handler) is in the
  native `FiveClanGameMode` caller; **confirm via Ghidra on the native caller when a client is up.**

## Status

- Parameter is a **class reference** (`TSubclassOf<MMO_Native_Player>`), not an actor pointer — catalog
  correction — **done**. RPC handle 170; distinct from the `FiveClanCrystalVisability` int (handle 60,
  own OnRep) — **done**.
- Candidate classes: `ATeam_Kristal_C` / `BTeam_Kristal_C` (per-team) + `Buyuk_Kristal_C`; gamemode
  default `ATeam_Kristal_C` — **done**.
- Timing: runtime-spawned by native `FiveClanGameMode` in the 5v5 arena (not map-placed), sent per
  team at spawn/match-setup — **done** (static).
- Client field written — **RESOLVED live (2026-12-28)**: `SetFiveClanCrystalClass_Implementation`
  (`0x1458620F0`) stores the `UClass` into **player+0x2CB0** (a crystal-class field), then applies it
  via a virtual update; it does **not** touch `FiveClanCrystalVisability` (live default 0). **done**.
- Residual: only the exact native server-side caller/trigger point (where the game mode invokes the
  RPC) — still needs the native `FiveClanGameMode` caller in Ghidra or a live observe during a 5v5.
