# G-P5-23 / R-PROTO-1 — WorldDataLayers handle 5: the 31-bit payload (2026-12-25)

Follow-up to re-p9-datalayer-ayazata-quest.md. Decoded from the official 17.0.1 session (session-1) with
ro-pcap `walk-zone`; class field list from the 17.0.1 SDK header. No ids/names/IPs (the NetGUIDs below
are static-level-actor guids, already in 075f05d50).

## The 31 bits are a FIXED-WIDTH payload — NOT the layer-name string
`WorldDataLayers` (archetype `0xec2f5987`, "class not in the catalog") opens 4 times across the session,
each time sending **only RepLayout handle {5}**, and **every handle-5 update is exactly 31 bits**:

| frame | NetGUID / channel | zone | handle-5 updates | each | sum |
|---|---|---|---|---|---|
| 10172 | 39 / ch49 | Death Valley | 1 | 31 bits | 31 |
| 65505 | 37 / ch15 | (Dorion area) | 3 | 31 bits | 93 |
| 137160 | 37 / ch9 | " | 5 | 31 bits | 155 |
| 169282 | 37 / ch24 | " | 1 | 31 bits | 31 |

Then the actor goes **Dormant**. The width is **constant 31 bits in every zone** — Death Valley and the
Dorion area have different effective active layers (e.g. DorionNewYear), yet the size never changes and is
re-sent once per World-Partition cell crossing (1 / 3 / 5 updates per open).

**A `TArray<FName>` serialized with name *strings* could not be constant** — "DorionNewYear" alone is
~130 bits and would differ per zone. So the FName is **not** sent as a string. The fixed 31-bit width means
handle 5 carries, within the RepLayout handle framing (handle 5 + property blob + 0-handle terminator),
the active layer as a **fixed-width reference**: the FName as a hardcoded / name-table **index** (or a
NetGUID to the `UDataLayerInstance`), with a small array count — **not** the literal name. That answers
the peer's question: *array-count + FName-as-index*, not a string, and not a variable-length array.

## The class's replicated fields (17.0.1 SDK header)
`struct WorldDataLayers : public Info` (`//Script/Engine/WorldDataLayers`) declares four replicated
`TArray<FName>` layer-name arrays (plus the AActor/AInfo base replicated props):
- `RepActiveDataLayerNames` @0x04B8
- `RepLoadedDataLayerNames` @0x04C8
- `RepEffectiveActiveDataLayerNames` @0x0618  ← **handle 5** (the one on the wire)
- `RepEffectiveLoadedDataLayerNames` @0x0628
plus `TSet<DataLayer*> WorldDataLayers` @0x0468 (not replicated). It is an **engine** class (UE5.8), so
**17.0.0 and 17.0.1 share the same layout** — the patch did not change the engine WorldDataLayers; only
handle 5 is ever observed on the wire in either.

## Exact bit split — remaining step
ro-pcap reports the block size (31 bits) and first handle (5) but cannot decode the value because
WorldDataLayers is not in its catalog. To read the actual index/GUID value inside the 31 bits (and confirm
index-vs-NetGUID), add `WorldDataLayers` to the ro-codegen catalog with handle 5 =
`RepEffectiveActiveDataLayerNames : TArray<FName>` and re-run walk-zone; the build layer will then print
the decoded element. The structure is settled here (fixed-width index, not a string); only the literal
value is pending that catalog entry.
