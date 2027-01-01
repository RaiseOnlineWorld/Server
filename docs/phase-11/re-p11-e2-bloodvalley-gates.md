# E2 / RE-A1 — Blood Valley monument gates: which actors, and the jump request

**Build:** 2026-12-23 (live client 3794). **Method:** offline level-actors export
(`data/builds/2026-12-23/.../level-actors.jsonl`) + BP kismet of `AbysActor` (cue4parse-export,
usmap Ingame_1701). No client.

## Question (RE-A1 / WP-A 7)

Blood Valley gates (left/central/right monument): which actors of `L_BloodValley` are they
(6×`NPC_C`, `AbysActor_C`×2, `BookMark`?), and which client RPC/opcode asks for the jump
(an NPC dialog id?).

## Finding — the gates are the 2 `AbysActor_C`, not the NPC_C

Placed actors of interest in `L_BloodValley.umap` (500 exports total):

| count | class | names | role |
|------:|-------|-------|------|
| 2 | **`AbysActor_C`** | **`Gate1_0`, `Gate1_1`** | **the gates** (class lives in `MMO/Blueprints/GateActor/AbysActor`) |
| 6 | `NPC_C` | LunaskarBanka, LunaskarPotion, LunaskarSundriest, ProteanBanka, ProteanPotion, ProteanSundriest | **nation vendors** (bank / potion / sundries ×2 nations) — NOT gates |
| 1 | `BookMark` | BookMark_0 | editor camera bookmark — not gameplay |
| 3 | `EvennRoomActorSpawner_C` | — | event-room spawners |

So the peer's "6×NPC_C are the gates" hypothesis is **wrong**: those six are the two nations'
vendor trio. The gates are the **two `AbysActor_C`** named `Gate1_0`/`Gate1_1`. (The level has
exactly 2 gate actors, not 3 — the "left/central/right monument" framing does not map to three
distinct gate actors; see below.)

## How the gate jump works — no gate-specific client RPC

`AbysActor_C` functions: `GateInit`, `GetGateInfo`, `GetTeleportZoneIndex`, `LoadGatePlayerTown`,
`SetPlayerTownIndex`, `ToggleGate`/`CloseGate`, `LeftClick`/`RightClick`/`FopenButton`/
`FNpcShowMenu`/`CloseSlectObje`/`IsGatehowPlayer`, overlap begin/end + capsule OnClicked.

Interaction path: overlap/click → `FopenButton` → `FNpcShowMenu` shows a menu whose action is
**"Pass through"**, with validation branches **"Gate is not selected"** and **"The gate is too
far"**. `GetTeleportZoneIndex` loops a `GatePlayetTown` list, matching the gate's `GateName`
(string) → a destination town/zone index (`GatePlayetTown`); `SetPlayerTownIndex` /
`LoadGatePlayerTown` set that index on the player (error strings "Town Zone index bulunamadi",
"Town Set Edilmemis", "Town LevelNumber Yanlis").

**The `AbysActor` ubergraph contains no `SocketIOClientComponent:Emit`, no `Server*` RPC, and no
`SetActorLocation`** — its only notable library call is `IsDedicatedServer`. So the gate does
**not** send a gate-specific client request or NPC-dialog opcode for the jump. It resolves and
sets the player's **town/zone index** locally ("Pass through"); the actual relocation rides the
game's generic town/zone-move path keyed by that index, not a per-gate RPC.

## Answer

- **The gate actor is `AbysActor_C`** (`Gate1_0`, `Gate1_1` in `L_BloodValley`). The 6 `NPC_C`
  are nation vendors (Banka/Potion/Sundriest × Lunaskar/Protean); `BookMark` is an editor marker.
- **No gate-specific RPC/opcode and no NPC dialog id** drives the jump. The gate's "Pass through"
  action resolves a destination via `GetTeleportZoneIndex` (`GateName`→`GatePlayetTown`) and sets
  the player's **town/zone index** (`SetPlayerTownIndex`/`LoadGatePlayerTown`); the jump then uses
  the generic town/zone-move path.

**Open:** only 2 `AbysActor_C` exist, so mapping them to left/central/right monuments needs the
placed gates' `GateName`/`GatePlayetTown` values (and the monument-capture actors) — a follow-up
read of the two gates' instance properties (level export carried no per-instance location/props
here; a live dumper read or a deeper umap property export would give `GateName`→town per gate).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
