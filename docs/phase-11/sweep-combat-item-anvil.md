# Phase-11 sweep — combat / item / anvil recording rows

Date: 2026-12-30. Offline pcap sweep (no ue5cedumper / x64dbg). Read-only on every
capture. **Redaction (K125/R-SEC-1):** zone server IPs shown as the Rise zone `/24`
+ port only; no character names, no keys. Captures live in `C:\riseonlinepoc\captures`;
`session-keys-*` never touched.

## Tools used
- **Zone-TCP:** `scripts/decode-official-session.js <pcap> <ip:port…>` (auto-derives the
  per-stream NONCE8 from the s2c `0x78` LOGIN_SUB_TUNNEL; MAIN key is the fixed md5
  constant). Re-run in an isolated scratchpad copy to avoid the shared `logs/decoded/`
  dir, which had concurrent-run contamination from other sessions.
- **Zone-UDP s2c RPCs:** `scripts/pcap-rpc-tally.js <pcap> <out.csv>` — tallies named
  s2c UE RPCs via the project client-bunch model. **Limitation:** s2c-only; it never
  decodes c2s RPCs, and it can desync on a reliable-channel gap, so an s2c RPC *absence*
  is strong but not absolute, and any **c2s** RPC (roco, item-upgrade, magic-trigger) is
  out of scope entirely.
- Endpoint confirmation: `tshark -r <pcap> -q -z conv,tcp|udp`.
- RPC-name reality check: every name below was confirmed a real `UFunction` in
  `docs/RiseOnline-Win64-Shipping-dump-20261204-105205.jsonl`, so a tally miss is a
  genuine absence, not a naming gap. Wire-direction per `docs/c2s-rpc-registry.md`
  (R = c2s request) and `docs/network-architecture.md`.

## Opcode legend (from `server/components/zone-tcp-server.js` OP table)
`0x18` SKILL_USE · `0x21` TARGETED_SKILL · `0x26` SKILL_EFFECT · `0x23` ACTOR_STATE_FULL
(HP/MP/death) · `0x09` ACTOR_STATE_DELTA · `0x19` INVENTORY_EVENT · `0x34`
INVENTORY_SLOT_UPDATE · `0x31` INVENTORY_FULL_SYNC (inside `0x04` compressed) · `0x25`
INVITATION_RESPONSE (party/trade) · `0x81` GUILD_OR_PARTY.

---

## Verdict table

| Row | Item | Verdict | Capture / evidence |
|---|---|---|---|
| **P11-060** | box cannot open / costume upgrade / anvil ~45 tries | **Recording EXISTS (phase3-anvil) — decode blocked on a c2s-UDP-RPC decoder, NOT a new recording** | anvil session carried on zone TCP `:22000` stream 3 + zone UDP `:2000`; upgrade = c2s RPC `ServerUprageItemBp`/`GetUpgradeRequiredDatas_Server` which the s2c-only tooling can't read |
| **P11-061** | s2c tcp:0x25 magic_type3; tcp:0x81 magic_trigger; `Client_UpdateSkillCooldownReduceOrAdd`; `ClinetMonsterLocation`; `MultiCastWeponDisable`; repair skill (direct type 35) | **NEEDS A NEW RECORDING** | none of the named carriers appear in any available combat capture; `0x25`/`0x81` never decode as magic (they are party/guild) |
| **P11-062** | s2c `ReceiveLoot` / `MoveItemFailed`; c2s `ServerPlayerRocoItem` | **PARTIAL** — `ClientReceiveLoot` settled by phase3-official-173003; `MoveItemFailed` + c2s `ServerPlayerRocoItem` need a new recording | see detail |

---

## P11-060 — anvil / box / costume upgrade

**Capture: `phase3-anvil-20261212-203244_00001_20261212203245.pcapng`** — this *is* the
recorded anvil session (~20:32–21:17, zone Lunaskar). It is the only capture that
contains it. Endpoints: zone **TCP `:22000`** + zone **UDP `:2000`** + login **TCP
`:27000`/UDP `:7000`**. No social TLS ports (2097/8444) are in this capture, so nothing
here rides socket.io.

Where the anvil / box / costume operations live:
- **c2s zone UDP `:2000`** (pcap frames **29554–218990**, 140,750 datagrams; c2s side
  = 85,924 datagrams — a long, active session). The anvil upgrade itself is the **c2s
  UE RPC `ServerUprageItemBp`** (registry idx 306; params `Type, itemslot,
  SlotScrollArray, AnvilActor:Object, PriceType, PriceValue, ExBoosterPercentage`) plus
  **`GetUpgradeRequiredDatas_Server`** (idx 75). Box-open and costume moves are the same
  class of c2s item RPC (`ServerPlayerRocoItem` idx 175, etc.). The `~45 tries` are these
  c2s RPC bursts.
- **s2c zone TCP `:22000` stream 3** (pcap frames **29549–218985**, bulk gameplay): the
  *result* of every try as inventory mutation — `0x19` INVENTORY_EVENT ×155, `0x34`
  INVENTORY_SLOT_UPDATE, and `0x31` full-sync inside `0x04` compressed batches. Sample
  s2c `0x19`: `1900011606…<u64 item-handle><FVector>` (item instance create/consume);
  sample `0x34`: `340006ce2e000002` (slot-id write).

What the tooling could **not** extract:
- The s2c UDP RPC tally decoded cleanly (errors 0, unnamed 0) but produced **no distinct
  upgrade-result RPC** — `Client_ResultUpgradeRequiredDatas` does **not** appear. The
  upgrade/box/costume outcomes reach the client as inventory **property replication** +
  generic system messages, not a named s2c RPC.
- The decisive side is **c2s**, and `pcap-rpc-tally.js` has no c2s decoder.

**Verdict:** the recording exists and contains the anvil session on the correct
transports — **no new recording is needed**. Field-level proof of "box cannot open /
costume upgrade / 45 tries" is blocked on building a **c2s UDP UE-RPC decoder**
(server-view mirror of `client_bunch_model`, collecting `ServerUprageItemBp` /
`ServerPlayerRocoItem`), not on more capture.

---

## P11-061 — combat records

Cleanly decoded combat zone streams (isolated re-decode, own nonce each):
`official-session-20261226` TCP `:22000` s317 (frames 88079–110985);
`phase3-official-173003` TCP `:22000` s3/s9/s15 (frames 4891–216775); anvil TCP
`:22000` s3.

- **s2c tcp:0x25 "magic_type3 (stun/time/damage/actor)"** — **NOT FOUND** in any combat
  zone stream. `0x25` decodes only in party/guild contexts as a 6-byte frame
  `25 01 <u32 actorId>` (e.g. `25015872c901`) — i.e. the OP-table `INVITATION_RESPONSE`,
  **not** a stun/time/damage struct. The row's `tcp:0x25 = magic_type3` attribution is
  **not supported by any capture**.
- **s2c tcp:0x81 "magic_trigger_update_base/_clear/_execute"** — **NEVER decodes** in any
  file across every capture swept. Not captured; attribution unsupported.
- The real magic carriers are **c2s UE RPCs** `Server_UpdateSkillType3` (idx 159, struct
  `MAGIC_TYPE3`) and `Server_UpdateMagicTrigger` (idx 154, struct `MAGIC_TRIGGER`) — c2s,
  not tool-decodable.
- **`Client_UpdateSkillCooldownReduceOrAdd`**, **`ClinetMonsterLocation`**,
  **`MultiCastWeponDisable`** (all real s2c UDP RPCs) — **none appear** in the s2c RPC
  tally of either `official-session-20261226` or `phase3-official-173003`, although both
  tallies did catch plenty of mid-session gameplay RPCs (e.g. `InitNpcClinet`×176,
  `SendSkillPoint`×22, loot RPCs), so coverage was real.
- **repair skill (direct type 35)** — a client skill-data id; a cast would surface only
  as generic `0x18`/`0x21`; no distinct packet observed.
- Combat traffic that *is* present (for reference, not the row's claims): `0x18`
  SKILL_USE, `0x21` TARGETED_SKILL, `0x26` SKILL_EFFECT, `0x23` ACTOR_STATE_FULL, `0x09`
  ACTOR_STATE_DELTA.

**Verdict: NEEDS A NEW RECORDING.** None of the row's named carriers (tcp:0x25, tcp:0x81,
the three s2c RPCs) are present in any available combat capture, and the tcp:0x25/0x81
attribution is almost certainly wrong (those are party/guild). A new recording must
deliberately trigger: a type-3 magic skill, a magic-trigger proc (base/clear/execute), a
cooldown-reduce/add buff, a monster-location update, a weapon-disable multicast, and a
direct-type-35 repair — with **both** zone TCP and UDP captured. To read the c2s magic
structs, a c2s UDP RPC decoder is also required.

---

## P11-062 — loot / item-move

- **s2c `ReceiveLoot`** — **SETTLED** by **`phase3-official-20261212-173003`**. Its s2c
  UDP RPC tally contains `ClientReceiveLoot`:1, and the wider loot flow
  `OpenLootContainer`:5, `UpdateInventoryNativeRobItemClinet`:36, `DropItemSucces`:2
  (zone UDP). Inventory writeback is visible on zone TCP `:22000` stream 3/stream 9
  (frames 4891–65460): `0x34` INVENTORY_SLOT_UPDATE ×166/×93, `0x19` INVENTORY_EVENT
  ×159/×43.
- **s2c `MoveItemFailed`** — **NOT captured.** Absent from both tallies.
  `official-session-20261226` has the neighbouring failures `InventoryFullError` and
  `DestroyInventoryStack`, but not `MoveItemFailed`. **Needs a new recording** of a
  rejected item-move (e.g. move into an invalid/locked slot).
- **c2s `ServerPlayerRocoItem`** (idx 175, params `itemslot:Byte, ItemNum:Int`) — c2s UDP
  RPC, **out of scope** for the s2c-only tally; not confirmable from any capture with
  current tooling. Needs either a **c2s UDP RPC decoder** run over `phase3-official-173003`
  (the roco/loot session) **or** a new recording that also captures the roco UI; its s2c
  effect is inventory property replication.

**Verdict: PARTIAL.** `ReceiveLoot` settled (phase3-official-173003); `MoveItemFailed`
needs a new recording; c2s `ServerPlayerRocoItem` needs a c2s decoder or new recording.

---

## Note on socket.io / TLS
None of these three rows rides socket.io — anvil, combat and loot are all zone TCP+UDP
and were captured in cleartext (zone TCP is the K125 XOR mixer; zone UDP is plain UE5
bit-stream). So no row is a socket.io/TLS-unrecoverable case. (The anvil capture contains
no social TLS ports at all; the proxy's chat/auction were not part of these sessions.)

## Cross-cutting gap
Two of the three rows are blocked by the **same missing tool**: a **c2s UDP UE-RPC
decoder** (server-view mirror of `tests/pcap-golden/lib/client_bunch_model.js`). Building
it would let the existing `phase3-anvil` and `phase3-official-173003` captures settle the
anvil c2s upgrade RPCs and `ServerPlayerRocoItem` **without any new recording**.
