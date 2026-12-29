# P9-497 — USER_RANKING struct fields (2026-12-27)

From the build-17 SDK header. `USER_RANKING` (size 0x48) is a PvP/loyalty ranking entry, held in four
`TMap<int32, USER_RANKING>` maps on the game-state: `PlayerRankOrc`, `PlayerRankHuman`,
`PlayerRankLunaskarOnlyBowl`, `PlayerRankProteanOnlyBowl` (per-nation + per-"Bowl" event rankings; Orc/Human
are the legacy code names for the Lunaskar/Protean nations).

```
struct USER_RANKING {              // 0x48
    int32   m_socketID;            // 0x00  player's socket/connection id (NOT the character id)
    FString PlayerName;            // 0x08
    int32   m_bEventRoom;          // 0x18  event-room id (ranking context; 0 if none) — an int id, not a bool
    int32   m_bZone;               // 0x1C  zone id (ranking context) — an int id, not a bool
    uint8   m_bNation;             // 0x20  nation (Protean/Lunaskar)
    uint8   m_class;               // 0x21  character class
    int32   m_ClanId;              // 0x24
    FString m_ClanName;            // 0x28
    int32   m_iLoyaltyDaily;       // 0x38  daily loyalty points
    int32   m_iLoyaltyPremiumBonus;// 0x3C  premium loyalty bonus
    int32   m_KillCount;           // 0x40
    int32   m_DeathCount;          // 0x44
};
```

## The two P9-497 questions
- **The two fields "with no meaning" = `m_bEventRoom` and `m_bZone`.** The `m_b` prefix is misleading — they
  are **int32 ids**, not bools: `m_bEventRoom` is the event-room id the ranked player is in (the ranking is
  scoped to an event room when non-zero; 0 = the open-world/none case), and `m_bZone` is the zone id. They
  are the ranking's location context.
- **`m_socketID` is NOT the character id.** It is the player's **socket/connection id** — the same
  `m_socketID` field exists on the live player character (at player+0x1020, beside `PlayerName`/`IRep`/
  `TeamID`), i.e. the connection identifier, not a persistent character id. `USER_RANKING` identifies a
  player by `m_socketID` + `PlayerName` (+ clan), with **no character-id field at all**. So Phase 9 must not
  treat `m_socketID` as a character id; it is the per-session socket handle.

Everything else is clear: nation/class, clan id+name, daily + premium loyalty, and PvP kill/death counts —
i.e. this is the loyalty/PvP leaderboard entry.
