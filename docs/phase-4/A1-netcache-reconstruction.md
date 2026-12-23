# A1 — net-cache verification: catalog ↔ class-net-field-tables.json (2026-12-22)

Done as a **check**, not a reconstruction (peer: the authoritative `C:\riseonlinepoc\data\class-net-field-tables.json`, 2026-12-06, already holds the FClassNetCache order per class). I compared every catalog RPC (`catalog/udp/rpcs/*.toml`) for the six A1 classes against that file, proved the file against the two capture anchors, and assessed guessed→verified. **No catalog file was edited.**

## Is the file's build the one we serve?
Yes. `_source = RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl` → the **2026-12-04** client, i.e. the served build.

## Anchors (file proven against captures)
- **ClientSetLocation = index 12** on **`MMOPlayerController_C`** (rpc, NetReliable|NetClient|NetValidate) ✓ — the G-P2-31 anchor "12" is on the *controller*, not the character (index 12 on the character is the Pawn property `PlayerState`; RPCs on the character start at 26). No contradiction once the class is right.
- **MulticastResetLocation = index 216** on **`ModularPlayerCharacter_C`** (`MMOPlayerCharacter_C`, NetMulticast, param Transform) ✓.

Both anchors land exactly. The file's field list begins with the Actor replicated-property block (index 0 `bReplicateMovement`, 1 `bHidden`, 2 `bTearOff`, …) then walks the chain `Object→Actor→Pawn→Character→MMO_Native_Player→MyCharacter_C→MMOCharacter_C→MMOPlayerCharacter_C→ModularPlayerCharacter_C`, exactly the base→derived net-cache order.

## Catalog ↔ file comparison (841 RPCs over the 6 classes)
| class | catalog rpcs | file rpcs | notes |
|---|---|---|---|
| ModularPlayerCharacter_C | 268 | 268 | 1:1 |
| MMOPlayerController_C | 179 | 179 | 1:1 (ClientSetLocation@12) |
| MMOPlayerState_C | 44 | 44 | 1:1 |
| NPC_C | 141 | 141 | 1:1 |
| SocialSystemComponent_C | 207 | 207 | 1 name differs (below) |
| MMOOnlineBeaconClient | 2 | — | **class absent from the file** (file has 5 of the 6) |

**Agreement across all 841:**
- **Direction (kind) mismatches: 0.** Every catalog `kind` (server/client/multicast) matches the file's `net` flags.
- **Reliability mismatches: 0.** Every `reliable` matches the file's `NetReliable`.
- **Param arity (count/order) mismatches: 0.**
- 748 rows are byte-for-byte clean; the remaining differences are **catalog refinements, not conflicts** (see below).

### The ONE genuine discrepancy
- `SocialSystemComponent_C`: catalog **`ClientUpdatePlayerAuthorityBp`** vs file **`ClientUpdatePlayerAuthority`** (no `Bp` suffix). Same slot/role, name label differs — one is stale. The file (2026-12-04 dump) says `ClientUpdatePlayerAuthority`; the catalog should likely drop the `Bp`. Flag for the implementer.

### Not conflicts — catalog is a strict refinement of the file's generic UE types
- **Param name labels** where the dump is generic: catalog `TypeValue`→file `Type` (×31), `UpgradeRequestType`→`Type` (×8), `BankaServer`→`Type` (×4), `ItemFlag`→`Flag` (×2), `CaptchaType`/`UserStatus`/`GuildInfoFlag`→`Type`/`Flag` (×1 each). Same position + UE type; catalog is more descriptive.
- **60 "type" differences are refinements of the same UE type**, e.g. the `ServerMove*` family: catalog `vector_q10`/`vector_q100`/`server_move_packed_bits` vs file `StructProperty` (the quantized movement structs); `BuyingError`/`SellingError.ErrorLog` catalog `enum:BuyingErrorCode`/`SellingErrorCode` vs file `IntProperty`; `OpenLootContainer.Name` catalog `ftext_empty` vs file `TextProperty`; `SetFiveClanCrystalClass.CrystalClass` catalog `object` vs file `ClassProperty`. In every case the underlying UE family agrees; the catalog adds wire precision.

## guessed → verified (task 3)
**On the strength of this file alone: none.** Reasoning:
- At the **RPC level the catalog has zero `guessed` rows** for the six classes — every RPC is already `verified`/`observed`, and its `source` line already cites `class-net-field-tables.json`. So the catalog's RPC existence/index/direction/reliability/param-arity were *built from this same file*; the check confirms integrity (0 direction/reliability/arity conflicts, 1 stale name) rather than unlocking upgrades.
- The **336 param-level `guessed` statuses** are semantic (meaning / value-source / range — e.g. "meaning read from the parameter name and type only; no body/capture/live read gives it"), ~190 explicitly about meaning. The file carries only **name + UE type + order**, no meanings/values, so it cannot flip a semantic guess to verified.

**Usable outcome for the implementer:**
1. The file is confirmed authoritative for the 2026-12-04 build (both anchors exact, 0 structural conflicts over 841 RPCs) — safe to keep citing as the structural source for direction/reliability/param-type/order.
2. One fix: `ClientUpdatePlayerAuthorityBp` → `ClientUpdatePlayerAuthority` in `social_system_component_c.toml`.
3. `MMOOnlineBeaconClient` (2 RPCs) is **not** in this file — its indices cannot be backed here; needs its own dump/capture.
4. Param *meaning* guesses stay guessed until a capture/body gives the meaning — the net-cache file is not evidence for them.
