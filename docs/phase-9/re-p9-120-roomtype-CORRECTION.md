# P9-120 CORRECTION — the ClientEventStartNotify wire enum is the category `RoomType`, not EEVTRoomType (2026-12-25)

**Supersedes the wire-enum claim in `re-p9-120-roomtype-enum.md` (7ba6baaca).** That doc
asserted "the start-notify's `RoomType` is the **EEVTRoomType**." That was an inference,
not a read of the RPC parameter, and it is **wrong**. Phase 7 was blocked on this; peer
(rizeonline-ca) flagged that a 3-bit wire field cannot carry a value like 201.

## Two distinct 1-byte enums (client dump, 17.0.0)

- **`RoomType`** (`//Script/RiseOnline/RoomType`) — the **category** enum:
  `Event 0, PvP 1, PartyvsParty 2, ClanvsClan 3, Dungeon 4, None 5, RoomType_MAX 6`.
  Max enum value 6 ⇒ UE bit-packs it in **3 bits**. (This matches the catalog's "3-bit"
  reading. Note: in the first P9-120 doc I mis-ordered this enum as "None 0…"; the dump
  shows `Event = 0`, `None = 5`.)
- **`EEVTRoomType`** (`//Script/RiseOnline/EEVTRoomType`) — the **event-identity** enum:
  `None 0, CastleDefenseWar 1, MountRace 2, BloodValley 3, CrystalFortress 4,
  InfernoTemple 5, Deathmatch 6, SnowballWar 7, NavalBattle 8, DungeonsBase 100 …
  ClanDungeon 105, OthersBase 200, ClanBoss 201, RoomTypeMax 255, EEVTRoomType_MAX 256`.
  Max 256 ⇒ needs **8+ bits**. A value of 201 is impossible on a 3-bit field.

## Which enum the wire carries → `RoomType` (category, 3-bit)

`ClientEventStartNotify` is an `MMOPlayerState_C` s2c NetClient RPC. Its `RoomType` param
is the category enum, on a consistent evidence chain:

- The **sibling** RPC param, `ClientEventStartNotifyMount.MyRoomType`, is explicitly
  typed `enum:RoomType` in the catalog (`udp/rpcs/mmo_player_state_c.toml`).
- The **receiving HUD** widget `EventProgress_C.EventType` (@0x520) is typed `RoomType`
  (category), and the player's `MMO_Native_Player.CurrentRomType` (@0xFB4) is `RoomType`
  (category) — the fields this notify feeds are all the category enum.
- 3-bit width (enum max 6) is structurally incompatible with EEVTRoomType's 201/256.

Caveat on the catalog: the top-level `udp/rpcs/mmo_player_state_c.toml` still records
`ClientEventStartNotify.RoomType` as `type = "unresolved:EnumProperty"` / status
"guessed" ("the sources do not name the enum"). The dump evidence above resolves it to
the category `RoomType`; the 17.0.0 build `rpcs.toml` the peer read types it the same.
The one check neither of us can do statically with the game closed is reading the
`FEnumProperty->Enum` pointer and bit-width off the live `UFunction` param — that is the
final belt-and-braces confirmation, but the 3-bit width already rules EEVTRoomType out.

## Which property feeds it → `MMOEventRoom.RoomType_0` (category)

The event-room actor hierarchy carries **both** enums as separate fields:

- `MMOEventRoom` (Actor) → `RoomType RoomType_0` @0x2CC — the **category** field (feeds
  the wire / the HUD).
- `NativeEVTRoomBase : MMOEventRoom` → `EEVTRoomType EventRoomType` @0x899 — the
  **event-identity** field (CFW/DM/Mount…), internal; **not** the replicated category.

So the EEVTRoomType value map from the original P9-120 is still correct **for the
`EventRoomType` identity field** — but it is NOT what `ClientEventStartNotify` sends.

## Impact on Phase 7

- Send the **3-bit category `RoomType`** on `ClientEventStartNotify`:
  `Event 0 / PvP 1 / PartyvsParty 2 / ClanvsClan 3 / Dungeon 4 / None 5`.
  Do **not** send EEVTRoomType event-ids (CrystalFortress 4, Deathmatch 6, …) on this
  param — on the 3-bit field "4" means `Dungeon`, not CrystalFortress.
- The per-event-room **category default** (which of Event/PvP/PartyvsParty/ClanvsClan the
  `RoomType_0` CDO holds for CFW / DM / Mount rooms) is a class-default value that did not
  surface in the static property export — it remains a live CDO read (game currently
  closed). The enum-identity blocker (this doc) is resolved; the per-class category
  default is the only residual, and it is a value, not an enum question.

**Method:** client static only — 17.0.0 object dump (both enum value tables + the
property types/owning classes), SDK header offsets, catalog net-field tables. No player
data, no addresses, no keys.
