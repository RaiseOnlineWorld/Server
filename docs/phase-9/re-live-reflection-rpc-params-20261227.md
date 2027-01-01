# Live-reflection RPC params (client up, build 3794, 2026-12-27)

Resolved the RE-BATCH `[[re-live-reflection-worklist]]` native-reflected params from the live client via
ue5cedumper (read-only: no writes/grants/invokes). Method: `read_search_objects <name>` → the UFunction →
`read_function_props` (BP bytecode) or, for native UFunctions with no bytecode, `read_class <func>` to walk
the param ChildProperties. Only param shapes/types/enums and game class names are recorded (no pids, no live
addresses). Build 3794 == the 12-23 Ghidra binary.

## Lucky (G3/G4) — on `SocialSystemNativeComponet`
- `Server_LuckyDrawClose(IsRollAndClose: bool)` — single bool (roll-then-close vs just-close).
- `Server_LuckyDrawSession(LuckySessionID: TArray<int64>, LuckyDrawID: int32)` — **LuckySessionID is an
  array of int64 session ids**; LuckyDrawID is a single int32 draw id.

## Party (G8)
- `ClientPartyListTarget(Level: FText, PlayerName: FString, Texture: UObject*)` and the c2s counterpart
  `ServerPartyListTarget(Level: FText, PlayerName: FString, Texture: UObject*)` — **`Level` is an `FText`**
  (answers the G8 open question), not an int. On `MMOPlayerCharacter_C`.
- `Client_UpdateAcceptedListTarget(IsRemoved?: bool, PlayerId: int32, PlayerJob: Enum, PlayerLvl: u8,
  PlayerName: FString)` — add/remove a player in the accepted party-list.
- `Server_PartyLeaderGetRoll(MinValue: int32, MaxValue: int32)` — the **request** carries a roll range
  (min..max); the result comes back separately.
- `PartyLootNotification(ItemId: int32, Count: int32, Name: FString, slot: int32)` — `slot` is an int32
  (type alone doesn't say loot-box vs inventory; it's a plain int index).
- `autoParty()` — **no params** (a no-arg trigger).

## Combat / monster (G6/G7)
- `ClinetMonsterLocation(ID: int32, MonsterLocation: FVector)` — on `MMOPlayerCharacter_C`; the monster id +
  its world location (FVector, 24 B).
- `Client_UpdateSkillCooldownReduceOrAdd(SkillGroupID: int32, Amount: int32)` — on `MMO_Native_Player`;
  **`Amount` is an int32** (an integer cooldown delta, not a float), keyed by `SkillGroupID`.

## Chat / message (G9)
- `GlobalMessageClinet(MessageLog: FText, Color: FLinearColor)` — on `MMOPlayerCharacter_C`; FText message +
  an FLinearColor tint.
- `ChatWhoResponse(NumberOfPlayers: int32)` — the /who response is just an online-player count.
- `ClientWasKicked(KickReason: FText)` and `ClientReturnToMainMenuWithTextReason(ReturnReason: FText)`
  (P9-504) — both are **stock `Engine.PlayerController`** RPCs, each a single `FText` reason.

## Market / river (G11)
- `ServerPlayerRocoItem(itemslot: u8, ItemNum: int32)` — on `PlayerControllerNative`; the roco(coin) item is
  an item-slot byte + an int32 item number (K210(5)).
- `Server_PossesRiverSlot(PossesObject: MMORiverArea*)` — possess request passes an `MMORiverArea*` object
  ref (not a slot index). `Client_PossesRiverMessage(MessageRiver: FText)` — the river message is an FText.
  (P9-510.)

## Zone (G5) — on `SocialSystemNativeComponet`
- `UpdateZoneBonusByZoneID(ZoneID: int32, eBonusType: GMBonusEventTypes, iBonusRate: int32)`.
- `GMBonusEventTypes` (live enum): `NONE 0, EXPERIENCE 1, COIN 2, BATTLEPOINT 3, GATHERINGXP 4,
  CRAFTINGXP 5, MAX 6`. So `eBonusType` selects which bonus the GM event boosts; `iBonusRate` is the int32
  rate for it.

## P8-N4-2 (premium ActiveServer global) — global is NOT the ServerId
Read the global at image-relative `0x14BEEB514` (module base 0x140000000). Snapshot while in-world: the
dword = `0x08E3C754` (next dword `0x0000000A`). Compared against the live `MMOInstance_C` instance:
**`ServerId` = `1`** (`serverList` holds one entry `{ID=1, Name=Rizeonline}`, `serverKanalId` = `-1`). So the
client's active server id is plainly **1**, and the `0x14BEEB514` global (`0x08E3C754`) does **not** hold it
— the global is **not** the ServerId mirror. Either P8-N4-2's "ActiveServer = server id" identification is
off, or `0x08E3C754`/`0x0A` is a different field (a packed value / low pointer / counter). The "takes the
`/servers` id vs stays 1" question is therefore moot for this address: it tracks neither. (ServerId and
serverList ID are plain ints; the instance's socket URLs were live LAN addresses and are deliberately
omitted.)

**Writer search (row 3, Ghidra):** `get_xrefs_to 0x14BEEB514` returns **no references** in the 12-23 image
— confirming the worklist's note that it is reached via a computed pointer / indexed table, not a direct
store, so the writer is not statically pinnable from the address alone. **Net: P8-N4-2 is closed as
"not the active-server id."** The real active server id is the replicated `MMOInstance.ServerId` (= 1 live);
`0x14BEEB514` holds something else (value `0x08E3C754`, no static writer) and the "ActiveServer = /servers
id" identification should be dropped. Pinning what `0x14BEEB514` actually is would need a live
value-scan/watchpoint, not static RE.

## Not done
- Zone-TCP s2c **opcode→handler map** and the `0x8f/0xd0`, `0x3f/0x46`, `0x81` field layouts (P9-540/541,
  G7): this is raw native TCP dispatch, **not** UE reflection, so ue5cedumper cannot read it; the only route
  is an x64dbg HW breakpoint on the recv dispatch, which halts the live client and isn't read-only. **Still
  open.**
- `TownForce` exact caller: see `[[re-townforce-helper-recall]]` (no UObject caller ref; native-code caller).
