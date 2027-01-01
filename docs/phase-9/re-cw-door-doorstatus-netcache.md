# RE: CW-DOOR — BP_CastleDefenseWarInteractableDoor_C DoorStatus net cache

Live build 3794, in the castle-war room (zone 5000, event castle_defence_war). ue5cedumper
read-only reflection of the live door instances + class. Image-relative addrs only; no PII.

## DoorStatus field (the replicated open/closed state)

Class `//Game/MMO/AI/BP_CastleDefenseWarInteractableDoor/BP_CastleDefenseWarInteractableDoor_C`
(super **AICharacter_C**; own block offsets 14104..14184, props_size 14185).

| field | type | offset | flags | notes |
|---|---|---|---|---|
| DoorStatus | BoolProperty (bool_native, 1 byte bitfield) | **14169** | **0x8001140010225** | **CPF_Net (0x20) + CPF_RepNotify (0x100000000)** + Edit/BPVisible/ZeroConstructor/DisableEditOnInstance/IsPlainOldData/NoDestructor |

So DoorStatus is a **replicated, RepNotify bool** → the server owns it and the client runs
`OnRep_DoorStatus`. Semantics: **false = closed (default/start), true = open**.

Live values at war start (run 13, room 1, zone 5000): all **4** placed door instances
(`BP_CastleDefenseWarInteractableDoor_C_1.._4`) read **DoorStatus = false** (closed).
(A 5th instance is the CDO.)

## Net cache / NetworkChecksum

The door's class net cache = the full **AICharacter_C** replicated-field chain with the own
block appended; the own replicated field is **DoorStatus** (the only CPF_Net property added by
this class — the rest of the 81-byte own block is non-replicated BP vars). So:

    NetworkChecksum(BP_CastleDefenseWarInteractableDoor_C)
        = StrCrc32( fold( AICharacter_C_base_checksum, DoorStatus ) )

fold input for DoorStatus (per tools/build-layer/class_checksum.py convention: lower(name) +
lower(cpp_type) + str(ArrayDim)):  name=`doorstatus`, cpp_type=`bool`, dim=`1`.

**Final checksum not computed here**: AICharacter_C's base NetworkChecksum is not in our
records (network-checksum memory has ModularPlayerCharacter_C=0xbe8ab91b, MMOHud_C/AActor=
0x295e1466, BehaviorComponent/UActorComponent=0xcaaaee3e, SocialSystemComponent=0xa012a0a3,
MerchantProxyLite_C=0x19cb6a25 — not AICharacter_C), and live read_class can't page the full
~599-field chain (truncates at 251). The peer's build layer should compute it by regenerating
class-net-field-tables.json for this class from a full dump, or by folding DoorStatus onto
AICharacter_C's base once that base is known. The *field* side (what to replicate: one
RepNotify bool at the end of the net cache) is fully pinned above.

Handle: DoorStatus is the last entry of the net cache (own block, after the entire AICharacter_C
chain) → its rep handle = (count of all inherited CPF_Net fields) + 1.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
