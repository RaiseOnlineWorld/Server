# RE: W3-RE-2 / P9-529 (G-P8-69) — BP_JailEscape_C network setup

Offline: bp-dump (CUE4Parse, StatementIndex/flags) of BP_JailEscape + the build-17 SDK header +
the build-17 filelist. No live client. Image-relative; no PII.

Asset: `/Game/MMO/Blueprints/GateActor/BP_JailEscape` (class BP_JailEscape_C : Actor).
Level instance: `BP_JailEscape_2` placed in `L_IsleOfConquest_Revize` (Death Valley / Exile Island).

## Replication setup

- Class default `Default__BP_JailEscape_C`: **bReplicates = true** (it is a replicated actor).
- **Replicated properties: NONE.** The only own data members are `IsSlected` (bool), `IsShow`
  (bool), `DeltaTime` (double) + component pointers — all plain, no CPF_Net / no RepNotify.
- **RPCs / net functions: NONE.** Every UFunction on the class is a local BlueprintEvent /
  BlueprintCallable, not FUNC_Net: `CloseGate`, `CloseSlectObje`, `LeftClick`, `RightClick`,
  `LoadGatePlayerTown`, `SetPlayerTownIndex`, `ReceiveBeginPlay`, `ReceiveTick`, the capsule
  end-overlap bound event, and `ExecuteUbergraph`.

So the gate is a **replicated-but-static** actor: it exists on clients (relevance/NetGUID) but
synchronises no state and receives no RPCs of its own.

## Does BP_JailEscape_2 resolve by name (no actor channel needed)?

**Yes.** It is a **level-placed** actor, and with `bReplicates = true` and the default
`bNetLoadOnClient = true`, UE gives a placed replicated actor a **stable, path/name-based
NetGUID** that the client already holds from loading `L_IsleOfConquest_Revize` — the server does
**not** need to open a dynamic actor channel for the gate for the client to resolve a reference
to it. (Same mechanism as the castle door: a placed actor is addressable by its static NetGUID.)

## JailEscape(EscapeObje)

`JailEscape(EscapeObje: BP_JailEscape_C*)` is the escape request carrying the gate as an object
reference. It is **not** a function on BP_JailEscape_C (confirmed: no net function on the gate),
so it is a player/controller-side call that names the gate as `EscapeObje`. Because the gate
resolves by its stable NetGUID (above), that object-reference parameter resolves on the receiver
without a per-gate actor channel — exactly the castle-door `ObjecTringerServer(TringerPlayer)`
pattern (the placed actor is the object ref; the player is the RPC subject). The jail-open UI
`NPC_Default_Open_C` holds the gate reference in its `GetJailObject : BP_JailEscape_C*` property,
and the gate's `LeftClick`/`RightClick`/`LoadGatePlayerTown`/`SetPlayerTownIndex` are the local
interaction handlers. (The exact owner/flags of `JailEscape` itself — whether FUNC_NetServer on
MMO_Native_Player/PlayerController — is name-only and not resolvable offline without the dumper;
client-group item. The gate's net setup, the row's core, is fully settled here.)

## Server implication

Keep BP_JailEscape_2 as a placed, replicating actor (so its stable NetGUID is registered) that
syncs nothing; implement the escape as the player-side `JailEscape(EscapeObje)` taking the gate's
static NetGUID. No per-gate actor channel and no gate RPC/replicated property are required.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
