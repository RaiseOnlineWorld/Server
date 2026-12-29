# G1 — events & rooms RPCs (2026-12-27)

Resolved from the bulk bp-dump (CUE4Parse, `ReadScriptData` on) of `ModularPlayerCharacter`,
`MMOPlayerState`, and `BP_NPC_Base`. Param types/direction from each UFunction's `ChildProperties` +
`FunctionFlags`.

- **`ModularPlayerCharacter_C.OnCollectionRacePlusPartyCountChange`** (BlueprintEvent; the batch's
  "SendClinetCollectionRacePlusPartyCountChange" — actual name is `OnCollectionRacePlusPartyCountChange`):
  params `ScenarioId` (int), `PartySize` (int), **`KillProgress` = `TArray<CollectionRacePlusKillProgress>`**
  (out). → **the KillProgress element type is `CollectionRacePlusKillProgress`.** Fires on a
  Collection-Race-Plus party-count change, carrying per-target kill progress for the scenario.

- **`MMOPlayerState_C.ClientEventStartNotifyMount`** (`FUNC_NetClient | NetReliable`, s2c): param
  **`EventDurationSec` : int = the event-mount duration in SECONDS.** Sent to the client when a timed
  event-mount (the special mount granted during an event) starts; the client runs the mount for
  `EventDurationSec` seconds.

- **`BP_NPC_Base_C.MulticastAgreeReSpawmEmit` / `MulticastAgreeReSpawmNiagara`** (`FUNC_NetMulticast`, s2c
  multicast): params — **`Tringer Notityf Fx`** (sic; "Trigger Notify Fx"): a `ParticleSystem*` for the
  `…Emit` (Cascade) variant, a `NiagaraSystem*` for the `…Niagara` variant; **`ArenaLocation` : Vector** =
  the world position to play it. → a respawn-agree effect multicast to all clients: play the given
  Cascade/Niagara FX at `ArenaLocation` (used for arena/boss respawn-confirmation visuals).
  **Which asset + trigger — asset is dynamic (recording, low priority):** kismet co-location check —
  `ParticleSystem'P_Lullaby_'` is referenced **only in `OnRep_IsNpcSleep`** (the NPC sleep RepNotify), so
  **`P_Lullaby_` is the NPC SLEEP effect, NOT the AgreeReSpawm FX** (confirms the peer's hunch; my earlier
  candidate was wrong). The `MulticastAgreeReSpawm{Emit,Niagara}` calls come from
  `ExecuteUbergraph_BP_NPC_Base`, and that bytecode does **not** reference `P_Lullaby_` or any hard FX import
  — so the `Tringer Notityf Fx` asset is supplied **dynamically** (a variable / data-table / soft ref the
  ubergraph resolves), not a constant in this BP. Open and on the next-recording list: (1) the asset actually
  passed + its package path; (2) which NPCs fire it (every respawn vs scripted/boss only); (3) which point
  `ArenaLocation` is; (4) the Niagara asset's source. The params (`Tringer Notityf Fx` + `ArenaLocation`)
  are settled; the asset binding is recording-gated.

- **`ModularPlayerCharacter_C.playerAt`** (`FUNC_NetServer | NetReliable`, c2s; BlueprintCallable+Event):
  **no params.** A bare client→server reliable notification with no payload. No BP caller (RE 7-33), so it is
  invoked by native code / an external trigger; its effect is entirely the server handler's (there is no
  argument to carry meaning). Phase 9: a no-arg c2s event.

## Not in these dumps — routed
- **`Client_GiveResultEventCompeteMatchReward.rewardList`**: no "CompeteMatch" function in
  ModularPlayerCharacter / MMOPlayerController / MMOPlayerState / BP_NPC_Base. It lives on a different
  event/match Blueprint → a targeted bp-dump of that BP is needed (pending; add filter for the compete-match
  event BP on the next dump pass).
