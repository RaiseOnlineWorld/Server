# P11-010 (was P9-510): Server_PossesRiverSlot has no Blueprint caller — native posses

**Question.** River fishing (new in 17.0.1): when does the client send
`SocialSystemComponent_C.Server_PossesRiverSlot`, and which texts come in
`Client_PossesRiverMessage`? Signatures were already recovered (2026-12-27):
`Server_PossesRiverSlot(PossesObject: MMORiverArea*)`, `Client_PossesRiverMessage(MessageRiver: FText)`.

**Advance (whole-object ref scan on build 3794):** `Server_PossesRiverSlot` has **no
Blueprint caller**. The only references to the UFunction are:
- `SocialSystemNativeComponet.NetFields[135]` — its net-RPC registration (it is a registered
  server RPC), and
- the `Next`-sibling link from `Server_RecastSavedMagic`.

No BP bytecode calls it. So, like `getGatheringToolBonusInfo` (P11-027) and unlike the
Blueprint-driven UI RPCs, the river-slot request is **driven by the native Posses system**
(`SocialSystemNativeComponet`), fired when the player posses-interacts with a `MMORiverArea`
actor — exactly parallel to `Server_PossesFishSlot` (the fishing-slot counterpart). There is
no client-side Blueprint trigger/gate to find; the "when" is the native posses interaction on
a river area.

`Client_PossesRiverMessage(FText)` carries a server-chosen localized text (the FText net form
is already RE'd, re-1701-ftext-rpc-net-serialization). Which exact texts the official server
sends, and the precise moments, still need a river-fishing recording — RE has taken it as far
as the client allows (native posses, no BP flow).

Source: live ue5cedumper (`read_search_objects`, `read_find_refs` across 264,960 objects).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
