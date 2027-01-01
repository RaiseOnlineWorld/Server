> **CORRECTED by sweep-anvil-correlation-roco.md (f2f217be7):** the 0x82/0xf6 candidate below is WRONG.
> Timestamped c2s↔s2c correlation shows **0x82/0xf6 = EAC_CLEAN anti-cheat heartbeat** (server OP table
> names it; constant "CLEAN" payload; strict ~59 s metronome) — NOT the anvil request. The "ticking
> level/stat" was a one-time frame1→2 flip then frozen; the 41-count is the heartbeat rate, not ~45 tries.
> The real anvil upgrade opcode is still unidentified on zone-TCP (but NOT 0x82/0xf6). The catalog note
> for #306/#75/#175 (declared RPC, not on UDP, carried over zone-TCP) still stands.

# P11-060 — anvil upgrade rides zone-TCP (candidate op 0x82/0xf6); + catalog note for #306/#75/#175

**Build:** 2026-12-23. **Method:** decoded phase3-anvil-20261212-203244 zone-TCP (:22000, per-stream
nonce from s2c 0x78) with scripts/decode-official-session.js. Server IP redacted. No client, no commit-of-IPs.

## Catalog-marking note (apply to the catalog)
Mark these three declared client RPCs as **"declared RPC, not observed on zone-UDP; carried over
zone-TCP"** so the UDP path is not re-chased (0720c8213):
- `ModularPlayerCharacter_C.ServerUprageItemBp` #306
- `SocialSystemComponent_C.GetUpgradeRequiredDatas_Server` #75
- `MMOPlayerController_C.ServerPlayerRocoItem` #175

They are in class-net-field-tables.json (NetReliable|NetServer) but appear **0×** on the zone-UDP
NetConnection in every capture, while the UDP decoder healthily decodes dozens of other c2s RPCs. Their
transport is the zone-TCP opcode stream (:22000), same capture-wins pattern as drop-preview.

## Anvil upgrade c2s — candidate opcode **0x82 / 0xf6** (38-byte frame)
In the anvil session (phase3-anvil, Lunaskar :22000 stream 3) the c2s histogram has **0x82/0xf6 × 41**
— matching the player's ~45 anvil tries. The s2c side returns the result as **0x19 INVENTORY_EVENT**
(×155) + 0x34/0x14 slot updates.

Frame layout (38 bytes, little-endian; example hexes verbatim from the capture):
```
try#1: 82 f6 ae01 00 01 00 01 000000 0500 43 4c 45 41 4e 01 00 000000000000 46852745 46852745 46852745
try#2: 82 f6 ae01 00 01 00 01 000000 0500 43 4c 45 41 4e 01 01 000000000000 47852745 46852745 46852745
off  meaning (proposed)
0    0x82 op
1    0xf6 sub
2-3  u16  context/handle (0x01ae)
4-10 header/flags (00 01 00 01 00 00 00)
11-12 u16 string length = 5
13-17 FString "CLEAN" (the item/anvil type token; constant across all tries)
18   byte (01)
19   byte **upgrade level/count** — 00 on the first try, 01 from the second on (ticks up)
20-25 reserved/pad (zero)
26-29 float32 stat #1 — ~2680.33; low byte ticks 46->47 after the first try (stat growing)
30-33 float32 stat #2 (~2680.33)
34-37 float32 stat #3 (~2680.33)
```
The incrementing level byte (off 19) + the stat float ticking up across consecutive tries is consistent
with an anvil-upgrade progression carrying the item's current level + its preview stats. This aligns
with the static #306 shape (Type/itemslot/SlotScrollArray/AnvilActor/PriceType/PriceValue/
ExBoosterPercentage) at the field level, though the on-wire 0x82/0xf6 layout is the TCP opcode form,
not a 1:1 of the RPC params.

**Honesty caveat:** 0x82/0xf6 also appears at low rate (2-3×) in non-anvil streams of the same capture
(streams 2/4/5), with the same near-constant "CLEAN"+stats payload. So 0x82/0xf6 may be a **dual-use
client item/stat report** (a periodic "CLEAN" integrity+stat sync that also fires per anvil try) rather
than an anvil-only opcode. Pinning it anvil-exclusively needs c2s↔s2c timing correlation against the
0x19 results (the decoder currently emits no per-frame timestamp — a small tooling add), or matching a
non-anvil 0x82/0xf6 to a non-anvil action. The count (41≈45 tries) + the incrementing level/stat is the
strongest evidence it carries the anvil upgrade.

## ServerPlayerRocoItem #175 — still pending TCP decode
#175 {itemslot:Byte, ItemNum:Int32} (kind-114 "use coin" item) also rides zone-TCP, not UDP. Its
opcode in phase3-official-173003 (:22000 / main zone) is not yet pinned — a short c2s frame carrying
one byte + one int32; needs the same decode+correlation pass. Left as a TCP-opcode-registry follow-up;
no new recording required (the action is in that capture).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
