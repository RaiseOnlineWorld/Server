# G5 — castle war / Sevenfold / king / zones (2026-12-27)

From the bulk bp-dump + the SDK.

## Resolved
- **`MMOPlayerState_C.OnKingTitleChange`** (BlueprintEvent, s2c): **`nTitleID` : ByteProperty (uint8, 1 byte)**
  (P7-C9). It is the king-title slot id — which of the 16 titles on `SocialGameState_C.KingTitleOwnerInfo`
  (per nation): King, Queen, Prince, General, Warlord, Archmage, Healer, GuardCaptain, BountyHunter, Gatherer,
  Crafter, Gambler, Trader, Greedy, Scholar, Foolish. So `nTitleID` width = 1 byte, meaning = the title index
  whose holder changed.
- **`SetFiveClanCrystalClass`** object param: the Five-Clan crystal is held as
  `SocialGameState_C.FiveClanCrystal` = **`MMO_Native_Player*`** (SDK @ 0x2F0), i.e. the crystal is a
  player-type unit actor; `SetFiveClanCrystalClass`'s object is that `MMO_Native_Player` crystal actor.

## Routed
- `UpdateZoneBonusByZoneID` (`eBonusType` — which enum, `iBonusRate` — unit): native/BP not in this dump →
  **live reflection** (client up) for the param enum; `iBonusRate` is a rate (percent — confirm against the
  ZONE_BONUS table in `data/database`).
- `Client_CastleDefenseWarStatusUpdate`, `Client_SevenFoldStatusUpdate`: G5 fills these from
  `re-rpc-enums.md:39` + `re-events.md` — the field meanings are already catalogued there; confirm against
  that, not re-derived here.
- `Client_KingTitleChange` wire record (vs the BP event above): the s2c carrier — confirm the
  catalog record carries the single `nTitleID` byte.
