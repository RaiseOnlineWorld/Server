# W2-RE2: `Default__DropBox_C` +0x184 / +0x188 are the standard Actor relevancy knobs

**Question.** What are the two `DropBox_C` CDO fields at +0x184 and +0x188
(DropBox relevancy, RE8-10 / G-P3-35)?

**Answer (live read of the CDO on build 3794, `Default__DropBox_C`):** they are the
stock `AActor` replication fields, not DropBox-specific logic:

| Offset | Field | Type | CDO value |
|---|---|---|---|
| +0x184 (388) | `NetCullDistanceSquared` | float | **225000000** (= 15000² uu; cull radius 15000) |
| +0x188 (392) | `NetUpdateFrequency` | float | **100** (Hz) |

Surrounding replication defaults on the same CDO confirm plain distance-based
relevancy (no owner/always-relevant special case):

- `bAlwaysRelevant = false`, `bOnlyRelevantToOwner = false`
- `bNetLoadOnClient = true`, `bReplicates = true`
- `NetDormancy = DORM_Awake`, `MinNetUpdateFrequency = 2`, `NetPriority = 1`
- `RemoteRole = ROLE_None` on the CDO (set to SimulatedProxy on a spawned, replicated instance)

## Meaning for the server

A `DropBox_C` (loot box) is net-relevant to any client whose pawn is within
**15000 uu** of it (`NetCullDistanceSquared` = 15000²), updated at up to 100 Hz,
with no owner-only or always-relevant override. This matches 225000000 being the
engine default, so the box uses the default relevancy rule; our server's drop-box
relevancy should gate on this 15000-uu radius (distance-based), not owner identity.
(DropBox's own gameplay state — `IsOpen`, `BoxType`, `BoxInventory`, `LootRights`,
`IsHideLoot`, `OwnerID`, `OwnerParty`, `PlayerSpecialItem` — sits at +0x2E0.. and is
server-authoritative; see RE8-10 / the special-box note for those.)

Source: live ue5cedumper CDO read (read-only); field offsets are CDO-relative and
match the live layout.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
