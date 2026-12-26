# P6-C15 — which ZoneDefinition field means "PVE zone" for Friend Teleport (analysis)

Friend Teleport Scroll: MAGIC `30028185` (`UseItem 810411100`), type 8 **warp_type 25** ("jump to a
friend"), `Range 10000`. Description (MAGIC row): **"Teleports you to your friend on PVE zones."**
Server side (`ro-game/src/magic/type8.rs`) builds warp-25 to the target's position and does **not yet**
gate on zone — so the "PVE zone" restriction is unimplemented server-side; this note identifies the
client field it should map to.

## The candidate fields (client struct ↔ server column, RE'd)

Client `ZoneInfo : TableRowBase` (SDK-17) carries the per-zone attributes; server `ZoneDefinition`
(`ro-content/src/zone.rs`, loaded from the zone DB table) mirrors them 1:1:

| server column | client field (offset) | notes |
|---|---|---|
| `zone_type` | `m_zoneType` @0x0008 (`ZoneAbilityType`) | **sent to the client in opcode 0x35** |
| `room_type` | (RoomType; event-room category, not a zone PvP flag) | |
| `is_attack_same_nation` | `ZF_AtackSameNation` @0x003F | players of same nation can attack |
| `is_attack_other_nation` | `ZF_AtackOtherNation` @0x0040 | players of other nation can attack |
| `is_war_zone` | `ZF_WarZone` @0x0041 | CSW / siege war |
| `is_player_kill_zone` | `ZF_PkZone` @0x0045 | free-PK |

`ZoneAbilityType` enum (live dump): `ZoneAbilityNeutral 0`, `ZoneAbilityPVP 1`, `Spectator 2`,
`Siege1..3 3-5`, `SiegeDisabled 6`, `CaitharosArena 7`, **`ZoneAbilityPVPNeutralNPCs 8`**, `_MAX 9`.

## Status: OPEN — no single ZoneDefinition field is the gate (empirically disproven)

An early lean that `zone_type` was the discriminator was **ruled out** by the peer's zone_definition
rows (client-data import). The empirical values:

- `zone_type` is **0 for every zone** except Titan's Arena 2500 (=1). So it does not separate PvP&PvE
  from anything — ruled out.
- **Arden Valley 3500** and **Death Valley 6000** (the "PvP&PvE" zones): `zone_type 0, room_type 5,
  is_attack_same_nation f, is_attack_other_nation t, is_war_zone f, is_player_kill_zone t`. This is the
  **same** flag set as Haddar/Hagard (3000/4000), Narungard 5000, Exile Island 5500, and the dungeons.
- Towns/safe zones — Lunaskar 2000, Dorion 7000, Sevenfold 7500, Narun Tower 19000, Land of Despair
  15000 — have all those flags **false**.

So "PvP&PvE" is **not** distinguished from the other open-field/PK zones by any single candidate field
(zone_type / room_type / the two attack flags / is_war_zone / is_player_kill_zone). The Friend-Teleport
"PVE zones" restriction therefore reads something **outside** the ZoneDefinition flags — most likely a
**per-item allowed-zone list**, the **magic row's target rule**, or a **server-side zone list**.

**Left OPEN** (peer decision): not resolvable from the ZoneDefinition flags, and the client-side gate
could not be pinned statically (no `WBP_*Friend*`/`*Teleport*` by name; a full `zendecoded/` scan times
out). Needs the **live ue5cedumper** to trace the actual Friend-Teleport gate — parked on the same
dumper dependency as the reflection diff (task 2). Do not spend more on it statically.
