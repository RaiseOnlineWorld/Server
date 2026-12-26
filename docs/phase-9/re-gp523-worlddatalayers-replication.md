# G-P5-23 / Phase-5 audit B-3 — AWorldDataLayers replicated fields (2026-12-25)

**Question:** on the 17.0.0 World Partition levels (Dorion + the REMAKE maps) the official
server opens a `WorldDataLayers` actor we don't. What are its replicated fields? (Static
SDK/dump; recording channel/values if possible.) No live read. No player data.

## The class — `WorldDataLayers : public Info` (engine AInfo)

`AWorldDataLayers` is the UE5 engine World-Partition data-layer manager actor (one per
World-Partition world, reachable from `UWorld`/level at `WorldDataLayers` @0x02C0). It is a
replicated `AInfo` (bAlwaysRelevant, stable NetGUID). SDK layout (size 0x830):

**Replicated fields (the wire-visible state):**

| field | off | type | meaning |
|---|---|---|---|
| `RepActiveDataLayerNames` | 0x4B8 | `TArray<FName>` | data layers the server has set to **Activated** |
| `RepLoadedDataLayerNames` | 0x4C8 | `TArray<FName>` | data layers set to **Loaded** (loaded but not activated) |
| `RepEffectiveActiveDataLayerNames` | 0x618 | `TArray<FName>` | the **resolved** active set (after parent/child inheritance) |
| `RepEffectiveLoadedDataLayerNames` | 0x628 | `TArray<FName>` | the **resolved** loaded set |

So the actor replicates **four `TArray<FName>`** — the names of the World-Partition data
layers in each runtime state. `EDataLayerRuntimeState` = `Unloaded 0, Loaded 1, Activated 2`
(catalog `engine` enums). The "Effective*" pair is what the client actually applies (base
Rep* names combined with the parent hierarchy); the plain `Rep*` pair is the directly-set
state. A client reads these to decide which WP data layers to stream in / activate.

**Supporting (non-replicated) members:** `RootExternalDataLayerInstance` (0x350),
`DataLayerInstances` / `ExternalPackageDataLayerInstances` (`TSet<DataLayerInstance*>`),
`LoadedExternalPackageDataLayerInstances` / `TransientDataLayerInstances`
(`TArray<DataLayerInstance*>`), `WorldDataLayers` (`TSet<DataLayer*>`), and the deprecated
name→instance map. `DataLayer` carries `{DataLayerLabel: FName, bIsRuntime, InitialRuntimeState
(EDataLayerRuntimeState), DebugColor, Parent, Children}`; `DataLayerInstance` carries
`{InitialRuntimeState, Parent, Children}`. These are server-authoritative config, not
replicated per-field.

## How/when it opens (recording side)

`AWorldDataLayers` is a persistent-level, always-relevant actor, so the server opens its
channel as part of the **initial world/level replication** (right after the client's level
loads, before/around the first actor spawns), on the normal UE actor-replication path (not a
game TCP opcode). On open it sends the four `Rep*`/`RepEffective*` FName arrays' current
values; thereafter it sends deltas when the server changes a layer's runtime state. The
exact channel index / frame / the specific layer-name values in the 2026-12-22 official
recording are a **UDP actor-channel decode** that belongs to Phase 8's wire walk (the client
RE here gives the field set and semantics); pin them by decoding the `WorldDataLayers`
channel's property bunches for `RepEffectiveActiveDataLayerNames` /
`RepEffectiveLoadedDataLayerNames`.

## For the server (what we must open)

To match the official server on the WP maps (Dorion + REMAKE), spawn a replicated
`AWorldDataLayers` on the persistent level and replicate the four FName arrays, seeding
`RepEffectiveActiveDataLayerNames` / `RepEffectiveLoadedDataLayerNames` with the map's
server-activated data layers so clients stream the same WP content.

**Method:** SDK `WorldDataLayers` / `DataLayer` / `DataLayerInstance` structs + catalog
`EDataLayerRuntimeState`. No player data, no addresses, no keys.
