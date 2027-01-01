# RE-B17-5 — Dragon's Lair key gating: server-side (ServerRecvObjeTrigger), no client key-check

**Build:** 2026-12-23. **Method:** decrypted DB tables (ITEMEXT_22, RATE_INFO_MONSTER) + RPC catalog +
BP dumps (EventRoom/dungeon spawner). No debugger. Extends A6 (Dragon's Lair has no door actors).

## The key items (ITEMEXT_22, Kind 104, countable)
- **800010010 "Missing Bones"** — "…activate the gate", IconID 80001001.
- **800010020 "Missing Bones"** — strDesc "Missing part of the skeleton to activate the gate", IconID
  **80001001** (same name/desc/icon as 800010010), Kind 104, Slot 17, Countable.
- **800010030 "Missing Mechanical Part"** — "…for the elevator", Kind 104.

## Drops (RATE_INFO_MONSTER — verified)
- **800010010** ← monsters **90001-90008** and **90060, 90061** (10 rows).
- **800010030** ← **90027, 90028** (Scared Rae).
- **800010020** ← **no drop row** (appears only in ITEMEXT_22; not in RATE_INFO_MONSTER,
  RATE_INFO_EXCHANGE/_POOL, EVENTGIFT_MANAGER, or any other shipped table).

## Q1 — which BP checks the items, with what count
**No client BP checks them.** The ids 800010010/020/030 appear in **no** client Blueprint (not in any
dump), and L_ClanDungeon has no gate/door/trigger actor (A6); Dragon's Lair's own level is not shipped.
There is **no object-requirement table** in the client DB (only EVENTGIFT_MANAGER / MAGIC_TRIGGER
exist, neither keyed to these). So the gate/elevator's required item **and count are server-side
config** — the items are just Kind-104 countable keys in the client; the client holds no threshold.

## Q2 — the request the player sends
**`MMOPlayerController_C.ServerRecvObjeTrigger`** — the c2s RPC "the client reports that the player
triggered a world object" (flags 0xC200040, NetServer/Owning; object types = `EventObjeType`). The
player walks up to the gate/elevator world object and triggers it; the client sends
`ServerRecvObjeTrigger` for that object. It does **not** send or spend the key — the server validates
the player's key count and consumes it. (Not the inventory object-use path; it's the world-object
trigger RPC.)

## Q3 — what a success does
Server-driven (not in client BP), split by the item's purpose:
- **"Missing Bones" (800010010/020, "activate the gate")** → the server **unlocks/advances the gated
  section** — an `EventRoom_Dungeon_C` ForceSpawn/unlock of the next region (the same timed-region
  mechanism as A6, here gated by possession of the bone key instead of only the clock).
- **"Missing Mechanical Part" (800010030, "for the elevator")** → the server performs an
  **elevator / position (town) move** — teleporting the party up/down via the elevator object.
The client only receives the resulting spawn/teleport; the decision + key consumption are server-side.

## Q4 — where 800010020 comes from
**Nowhere in the shipped client data.** It is a second "Missing Bones" id identical to 800010010
(same strName, same gate strDesc, same IconID 80001001, Kind 104) with **no drop / exchange / quest /
craft row**. So it is **server-granted or a reserved/alternate variant** — the player actually earns
the gate key as **800010010** (the one 90001-90008/90060/90061 drop). 800010020 is not obtainable
through any client-visible source; treat it as a server-side duplicate unless the server grants it
directly.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
