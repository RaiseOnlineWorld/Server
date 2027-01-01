# P11-060 / P11-062 — anvil & `ServerPlayerRocoItem` are NOT zone-UDP RPCs on the wire (capture, 2026-12-31)

**Answer (settles both items): `ServerUprageItemBp` (#306), `GetUpgradeRequiredDatas_Server` (#75) and
`ServerPlayerRocoItem` (#175) are declared, reliable client→server UFunctions in the client (they exist in
`class-net-field-tables.json` with `NetReliable|NetServer` flags), but they DO NOT appear on the zone-UDP
NetConnection in ANY captured session.** The c2s UDP RPC decode does not "fail" — the decoder is healthy and
decodes dozens of other c2s RPCs end-to-end in the very same captures. These three simply were never sent as
UE RPCs. This is the same pattern already recorded for item-drop preview and for world gameplay in general:
the client carries these actions over the **zone-TCP** stream (opcodes), not over the UDP NetDriver. Capture
wins over static RPC-index inference. (cf. `[[verify-wire-claims-against-capture]]`, and the anvil capture's
own README key finding that the drop preview is client-side.)

Scope rules honoured: read-only; captures only (no new recording); no ue5cedumper / x64dbg; IPs/char-names/
account-ids/per-session nonces redacted; session-keys never touched. Decode artifacts live in the session
scratchpad, not the repo.

## What was decoded and how
- Tooling (already present): `scripts/extract_zone_udp_datagrams.js` + `scripts/decode_udp_rpcs_bidir.js`
  (learns channel→class from the s2c `client_bunch_model`, then walks **both** directions with
  `tests/pcap-golden/lib/rpc_walker.js`), and `scripts/decode-official-session.js` for the zone-TCP side
  (per-stream nonce auto-derived from the s2c `0x78` frame; solved XOR mixer in `zone-tcp-server.js`).
- Each UDP session was extracted **per client-port 4-tuple** (not merged by ip:port) so the s2c channel model
  is learned from one clean handshake. A standalone field-index scanner walked every reassembled **c2s**
  reliable bunch and counted field indices 306 / 175 / 75 directly, reporting walk errors.

### Target RPC param shapes (static, client-authoritative — from `data/class-net-field-tables.json`)
Wire order per RPC = `RepLayout::SendPropertiesForRPC`: a `BoolProperty` is one value bit; every other param
is one *send* bit, then the value only if that bit is set.

| RPC | class | idx | flags | params (in order) |
|---|---|---|---|---|
| `ServerUprageItemBp` | `ModularPlayerCharacter_C` | 306 | `0xC6000C0` (NetReliable, NetServer) | `Type: Byte`, `itemslot: Byte`, `SlotScrollArray: Array<?>`, `AnvilActor: Object(Bp_Anvil_C)`, `PriceType: Enum(SpinBoardPriceType)`, `PriceValue: Int32`, `ExBoosterPercentage: Double` |
| `GetUpgradeRequiredDatas_Server` | `SocialSystemComponent_C` | 75 | NetServer (reliable) | `ItemId: Int32`, `ScrollID: Int32`, `IsOnlyGradeUpdate: Bool` |
| `ServerPlayerRocoItem` | `MMOPlayerController_C` | 175 | NetServer (reliable) | `itemslot: Byte`, `ItemNum: Int32` |

Two fields would additionally block a *value* decode even if an instance existed on the wire:
`ServerUprageItemBp.SlotScrollArray` has no `inner_type` recorded in the net-field table (the inner Cmd is
needed per `ArrayProperty` element — almost certainly `int32` scroll item-IDs), and `PriceType` is
`SpinBoardPriceType` whose enum value list is not in the build-17 header dumps (the struct dumps only show it
as a 1-byte `EnumProperty`), so its net bit-width (`CeilLogTwo(MaxEnumValue+1)`) is unknown. Both gaps are
moot here because no instance is ever transmitted.

## Evidence — UDP

### P11-060 anvil capture `captures/phase3-anvil-20261212-203244_00001_...pcapng`
Zone **Lunaskar Kingdom 1** = UDP `<ip>:2000` ↔ TCP `<ip>:22000` (confirmed via `tshark -z conv,udp/conv,tcp`;
6 reconnect sessions share the ip:port). Five UDP c2s sessions decoded (client ports redacted):

| session | c2s reliable bunches walked | walk errors | `#306` | `#175` | `#75` |
|---|---|---|---|---|---|
| main (longest, ~1884 s) | 21 | 0 | 0 | 0 | 0 |
| loot-heavy A | 309 | 0 | 0 | 0 | 0 |
| loot-heavy B | 1811 | 0 | 0 | 0 | 0 |
| short C | 21 | 0 | 0 | 0 | 0 |
| short D | — | 0 | 0 | 0 | 0 |

`walk errors = 0` everywhere → the absence is real, not a swallowed decode exception. Only the control channel
(ch 0, hardcoded name 255) was ever unmapped on c2s; every actor channel the client wrote to resolved to a
known class, so no anvil bunch was hiding on an unlearned channel.

**c2s UDP RPCs that DO ride the NetConnection** in these sessions (so the decoder clearly sees c2s traffic):
`AntiCheatMessageToServer#95`, `AuthorizeEnterGame#181`, `ClinetGameEventEnter#120`,
`ServerAcknowledgePossession#68`, `ServerCheckClientPossessionReliable#73`, `ServerGetNpcClinet#169`,
`ServerSetSpectatorLocation#80`, `ServerShortTimeout#82`, `ServerVerifyViewTarget#90`,
`Server_SetMyMacAddressAndHardwareID#158`, `autoParty#96`, `MMOPlayerState_C.ServerGetEventStatusMap#44`,
`ModularPlayerCharacter_C.ChangeCapeSkinBonusType#76`, `GetServerQuest#205`, `HelmetHidingEquip_Server#276`,
`ServerHideHelmet#301`, `Server_SetDisableXPGain#145`, `ServerhideWing#302`, and in the loot-heavy sessions
`SocialSystemComponent_C.Server_GetItemDropInfoOnServer#97`. No `Bp_Anvil_C` channel is ever opened and no
`ShowAnvilFx`/upgrade-result RPC appears s2c.

### P11-062 roco capture `captures/phase3-official-20261212-173003_00001_...pcapng`
Main zone = UDP `<ip>:3000` (≈120 k datagrams) + a second zone `<ip>:2000`. Field-index scan of the main-zone
c2s: `#175 = 0`, walk errors `= 0`. The c2s UDP RPC set there is the same family as above, plus `LootItem#211`
and `TryToLootBox#250` — so loot *is* a UE RPC, but the "use coin" action (`ServerPlayerRocoItem`) is not.
(The sibling capture `...191847...` contains no zone traffic at all — LAN/SSDP/NBNS noise only — so it is not
usable for this.)

### Decoder-health proof (same class, same decode path as `#306`)
Fully decoded c2s RPC *values* from the same captures, on the same `ModularPlayerCharacter_C` channel and the
identical content-block → field → `decodeRpcParams` path that `ServerUprageItemBp#306` would traverse:
```
c2s ModularPlayerCharacter_C.HelmetHidingEquip_Server#276 {"ItemId":1,"SlotItem":15}
c2s MMOPlayerController_C.ServerGetNpcClinet#169           {"NPC":{netGuid:1,flags:5,outer:{netGuid:3},path:"Bogar",checksum:...}}
c2s MMOPlayerController_C.ServerGetNpcClinet#169           {"NPC":{netGuid:287}}
```
If `#306` (same channel class) were on the wire it would be tallied and its `Type`/`itemslot` bytes decoded;
it is not. Conclusive.

## Where the anvil / roco actions actually go — zone-TCP
Decoding the anvil pcap's TCP `<ip>:22000` (5 streams, nonce auto-derived per stream) gives a clean opcode
stream. `data/tcp-field-layouts/op01-op09-login-actors.json` already annotates inventory fields as
`"item upgrade/ruin slot"`, i.e. upgrade state is TCP-carried. Main-gameplay stream c2s opcode histogram:

```
0x02/0x22 ×373   0x80/0x02 ×186   0x03/0x05 ×102   0x18/0x01 ×57   0x82/0xf6 ×41
0x02/0x1f ×27    0x02/0x13 ×27    0x18/0x00 ×24    0x19/0x01 ×5    0x3e ×1   0x01/0xce ×1 (login)
```
`0x02/*` = movement (float triples), `0x80/0x02` = keepalive counter, `0x18/*` = small toggles. The strongest
anvil/item candidate is **`0x82/0xf6` (×41)** — 38-byte frames carrying ASCII `"CLEAN"` plus repeated 4-byte
stat floats (an item-detail/enchant-state shape, plausibly the item-browse/upgrade-preview feed) — but **no
decoded c2s TCP opcode matches the full `ServerUprageItemBp` parameter shape** (byte type + slot + scroll
array + anvil-actor ref + price-type + price + booster). Mapping `0x82/0xf6` (and `0x19/0x01`) to the upgrade
flow needs the TCP opcode registry / field-layout work (`scripts/build_tcp_opcode_registry.js`,
`data/tcp-field-layouts`), which is the correct next step for P11-060 rather than more UDP decoding.

## Precise blocker / disposition
- **P11-060 (anvil):** cannot extract a per-try UDP param instance because `ServerUprageItemBp#306` and
  `GetUpgradeRequiredDatas_Server#75` are **not emitted as UDP RPCs**. The per-try sequence therefore has no
  UDP form to pair with the TCP `0x19`/`0x34` result. Follow-up must decode the zone-TCP upgrade opcode (lead:
  `0x82/0xf6` ×41) — not the NetConnection.
- **P11-062 (`ServerPlayerRocoItem`):** likewise **not emitted as a UDP RPC** in the kind-114 "use coin"
  capture; the "use coin" action is TCP-carried. Static shape (`itemslot: Byte`, `ItemNum: Int32`) is the
  client declaration only.
- Static param shapes above are authoritative from the client; they are *declarations*, not observed wire
  instances. Any catalog entry for these three should be marked **"declared RPC, not observed on UDP;
  carried over zone-TCP"** so a later reader does not re-chase the UDP path.

## Artifacts (scratchpad, not repo)
- Extracted per-session UDP datagram JSONL + `scan_c2s.js` / `scan_unknown.js` under the session scratchpad
  `.../scratchpad/anvil/`.
- Zone-TCP decode output: `C:\riseonlinepoc\logs\decoded\official-<ip>-22000-s*-{c2s,s2c}.jsonl`.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
