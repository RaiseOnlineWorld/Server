# Phase-6 sweep — batch 17 (2026-12-24): party target id-kind + party-roll carrier

Answers to peer rows **P6-RE-a** (party target id when targeting a monster) and **P6-RE-b**
(`OnClient_ResultPartyRoll` carrier). Static: the peer catalog (`dev17-41655f58b`, builds
2026-12-04 / 2026-12-17) + SDK header (build-17) + combat/other opcode cross-reference. No PII,
no addresses-of-infra. **Corrects batch15 (1).**

> Address note: the handler/sender addresses below are the **dev17 catalog / live build-17** set
> (e.g. `0x145667DE0`). The locally-loaded Ghidra image is the **2026-11-24** unpacked exe (older
> than both catalog layers); its layout does not line up (spot-check: `0x14565FE00` lands in an
> unrelated string builder there), so these functions were **not** re-decompiled locally — the
> semantics are the catalog's own client-disassembly evidence + SDK + the combat cross-reference.

## P6-RE-a — party target id-kind: two DIFFERENT opcodes were being conflated

The peer paired "c2s 0x27/0x31 and s2c 0x08/0x07", but these are **two unrelated target messages**
with different widths and different resolve paths:

### (A) s2c 0x27 / **sub 0x07** `character_helper_set_target` — the ROW-Assistant (helper) target
Catalog `tcp/opcodes/other.toml` (sub_id 0x07, s2c, phase 6; status guessed):
| Field | Type | Meaning |
|---|---|---|
| `character_id` | **u32** | character id of the helper's **owner** — read by the common sub-op prefix (`0x14563EFC0` reads the u32 before the switch); **the sub-7 path never loads it** |
| `actor_id` | **u64** | `MMORelplicationComponet.IRep` of the new helper target, **looked up in the AIRep registry (kind 1 = monsters/NPC AI)** → `CharacterHelperSystem.CurrentTarget` |

Evidence (catalog): `u64 off6 → MMOClient_ResolveActorByRegistry(mgr, 1 = ReplicationType::AIRep, id)
→ CharacterHelperSystem+0x1A8 CurrentTarget`. SDK confirms `CharacterHelperSystem.CurrentTarget` is
an **object pointer** (`MMO_Native_Player*` @0x01A8), not a stored id.
⇒ **s2c 0x07 carries `{u32 owner character_id (unused by sub-7), u64 target IRep}`; the target is
resolved through the AIRep registry — so for a monster target it is the monster's IRep (u64, full
width).** This is the *helper* (ROWA) target, **not** the party-shared target.

### (B) c2s 0x27 / **sub 0x31** `party_set_target` + s2c 0x31 `party_target_set` — the party-shared target
Catalog `tcp/opcodes/other.toml`:
- **c2s 0x31** `party_set_target` — one field `target_id : **i32**` = `SendPartyTargetId.targetId`,
  value_source "client current target id". Handler `0x145667DE0` ("4-byte write #1").
  status = guessed, **never captured (D1)**, sender body not decompiled in the catalog.
- **s2c 0x31** `party_target_set` — one field `target_id : **i32**` = `OnSetReceivePartyTarget.targetId`,
  "echo of c2s 0x27/0x31 SendPartyTargetId". Handler `0x1456432C0`; closure `0x14562DDD0 →
  FUN_145501C30 = ProcessEvent(FName)` raises the BP event.

**Is the s2c echo the same value?** **Yes** — the catalog names s2c 0x31 the echo of the c2s 0x31
`target_id`; the server re-broadcasts the identical i32 to every member, and the receiver turns it
into `OnSetReceivePartyTarget(targetId:i32)`.

**What is the i32 when the leader targets a MONSTER?**
The three options the peer listed collapse to one: the client has **no separate "NPC actor id"** —
an actor's net id **is** its `IRep` (`actor.toml`: `MMOClient_ResolveActorByRegistry` resolves an
actor *by IRep*). So "the NPC actor id" and "its IRep cut to 32 bits" are the same quantity.
- The client's `CurrentTarget` is a **pawn pointer** (SDK: `MMOCharacter_C* CurrentTarget @0x3530`
  on the player; `MMO_Native_Player* CurrentTarget` on `CharacterHelperSystem`), not a stored id —
  so the i32 on the wire is **read off the selected pawn** at send time.
- The combat layer proves the client's canonical target id is the pawn's **`IRep`**: s2c 0x06
  `TargetLinkPair` and the attack swing both carry `{u8 target_registry (ReplicationType), u64
  target_actor_id}`, and **every captured monster target (42/42) used registry = 1 (AIRep)** with the
  u64 = the monster's IRep. The client does **not** use a character/PlayerID to designate a target.
- A monster has **no** character id / `PlayerID` (that is a player-only identity), so batch15's
  "target_id = character/player id" **cannot be right for a monster** (and is wrong in general: it is
  the pawn identity, not the PlayerID).

⇒ **Answer: the c2s 0x31 `target_id` (and its s2c 0x31 echo) is the selected target pawn's
replication id — `MMORelplicationComponet.IRep` narrowed to i32 (the low 32 bits).** It is the same
actor id the combat layer sends as the u64 `target_actor_id`, just packed into one i32 for the
shared-target UI frame; it is **not** a character/player id, and there is no distinct "NPC actor id"
apart from the IRep. (IRep for session actors is small — high dword 0 — so the i32 round-trips to the
u64 the registry resolver expects.)

**Reading function (quote):** the catalog's cited evidence is the sender `0x145667DE0` ("4-byte write
#1" = the i32) and the receiver closure `0x14562DDD0 → ProcessEvent` → `OnSetReceivePartyTarget`; the
registry resolve shared with the helper path is `MMOClient_ResolveActorByRegistry` (`0x14565FE00` in
the dev17 set). These are dev17/live addresses (see address note); the 2026-11-24 local image does
not match, so the exact pawn offset the sender reads and the registry the party-frame **receiver**
assumes (AIRep vs PlayerRep — there is no registry byte in 0x31, unlike combat 0x06) are the one
remaining byte-level open item → **live read_function_code(0x145667DE0) on the in-world client, or a
0x31 capture, settles it.**

### Correction to batch15 (1)
Batch15 §(1) said the party target_id / helper target "carry the character id of the targeted
member". **Superseded:** (i) the party target (0x31) is the pawn **IRep-as-i32**, not a character id
(a monster has no character id); (ii) the *helper* target (0x07) is a **u64 IRep** via the AIRep
registry, and its `character_id` field is the **owner's** id and is **unused by sub-7**. The
PlayerID-as-key statement from `re-party.md` R2 stands only for the **party-frame roster** records
(`ClinetSendPartFrame`/`UpdatePartHp_Mp`), which are keyed by PlayerID — that is a different channel
from the shared-target opcode.

## P6-RE-b — `OnClient_ResultPartyRoll` carrier: local BP event, NOT a net field

**Confirmed in no class net field table (both layers).** The authoritative class net cache
(`class-net-field-tables.json`, from the client object dump) for `SocialSystemComponent_C` contains
no `OnClient_ResultPartyRoll` and no `Client_*Roll` / multicast-roll entry in either the
**2026-12-04** or the **2026-12-17** layer. What the net cache **does** hold:

| RPC | Dir / kind | Net index (2026-12-04) | Net index (2026-12-17) | Flags |
|---|---|---|---|---|
| `Server_PartyLeaderGetRoll` | c2s server, reliable | **133** | **133** | `0x4220CC0` = NetReliable\|NetServer (defined on native base `SocialSystemNativeComponet`) |
| `Server_ExecutePartyCommand` | c2s server, reliable | **196** | (present) | — (BP `PartyCommand` name-switch; only the "Roll" case has a body → calls `Server_PartyLeaderGetRoll`, per `re-party.md` Q8) |

⇒ **Answer (the either/or):** `OnClient_ResultPartyRoll(RollerName:FString, min:i32, max:i32,
result:i32)` is **not** its own net field in either layer — it is a **local Blueprint event** on
`SocialSystemComponent_C` (BlueprintImplementableEvent-shape, no net flags). It is **raised by another
call**: the result rides the **native party channel (TCP 0x27 family)** — party core is native
(`re-party.md` Q8/Q9), the roll is the one live party path — and the native s2c handler invokes the BP
event locally via `ProcessEvent`, the same mechanism the party-target echo uses (closure →
`ProcessEvent(FName)`). The c2s request `Server_PartyLeaderGetRoll` (idx 133) / `Server_ExecutePartyCommand`
(idx 196, "Roll" case) "wait on" that native broadcast, not on a replicated client RPC.

**Residue (one gap):** the catalog has **no s2c 0x27 sub-op** for the roll result yet (no roll entry
in `tcp/opcodes/*`), so the exact sub-op id and the `(RollerName, min, max, result)` byte layout are
uncatalogued → **needs a capture of a party /roll, or a live break on the 0x27 roll handler.** The
*carrier class* (native TCP 0x27 → local BP event, not a net RPC) is settled.

---
Evidence: peer catalog `dev17-41655f58b` `tcp/opcodes/other.toml` (0x07, 0x31 c2s+s2c),
`tcp/opcodes/combat.toml` (0x06 TargetLinkPair + attack swing: registry+IRep, 42/42 monster=AIRep),
`udp/rpcs/social_system_component_c.toml` + `builds/2026-12-04|2026-12-17/udp/rpcs.toml`
(`Server_PartyLeaderGetRoll` idx 133, `Server_ExecutePartyCommand` idx 196; no roll Client RPC),
SDK header build-17 (`CharacterHelperSystem.CurrentTarget` @0x1A8, player `CurrentTarget` @0x3530),
`re-party.md` (Q8/Q9, R2). Game data; no network addresses / player data / keys.
