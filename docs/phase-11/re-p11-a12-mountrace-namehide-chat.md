# A12 — Mount Race: client recolors names (RacerPlayerNameColor), does NOT hide them like castle war

**Build:** 2026-12-23. **Method:** offline SDK header + BP kismet (MountRace start/end points) + the E6
finding. No client (L_MountRace was unreachable — the race room cancelled at start).

## Question (events WP-C)
On L_MountRace, does the client itself close chat / the ALT user-list and show "Racer" names, via a
per-map flag like the castle-war name hide (E6)?

## Finding — it's a per-event name COLOR, not a hide

The nameplate colors live in a single client-side table `NamePlateColors NameColors` (@0x0EB0 on the
player controller), with one `LinearColor` per context:
`DefaultCharacterNameColor, Friend, Enemy, Party, Self, Poisonous, **RacerPlayerNameColor**,
DeathMatch, JailIsland, TeamA/TeamB, GameMaster, CastleDefenseWarProtector/Friend,
SevenFoldEnemy/Friend, SnowWar, …`.

So Mount Race is just **one more color context**: while the race is active the client draws every
racer's nameplate in `NameColors.RacerPlayerNameColor`. It does **not** hide the name (unlike
`L_CastleDefenceWar`, E6) and does **not** replace it with a literal "Racer" string — "Racer names"
means names shown in the racer color.

The context is the client-local bool **`bIsRaceEvent`** (MMOPlayerController_C @0x121B) — same
client-local family as E6's `HideNamePlateCpp`/`hideNamePlate`/`IsNamePlateVisible` on the same
controller, i.e. set by the client when the mount-race event is active, not a replicated server value.
The hide/recolor system is therefore **per-event state**, analogous to E6's per-map flag but a recolor
rather than a hide.

## Chat / ALT user-list
A native chat-hide path exists — `HideChat` (bool @0x5AF4), the `onHideChat` multicast delegate, and
`ChatBoxSettings_C Genel_2HideChat` — and `HideNamePlateIcons` is a **user setting**
(`ClientSettingsSave_C` @0x0028), not a map flag. But the `MountRace_StartPoint` / `MountRace_EndPoint`
BPs are only **trigger volumes** (they fire RaceStart/`RaceEnd`); they carry **no chat/user-list/name
logic**. So any auto-close of chat or the ALT user-list on a race is driven by the player
controller/native reacting to `bIsRaceEvent`, not by the L_MountRace level actors.

## Answer
- **Names: recolor, not hide.** The client shows racers' names in `NameColors.RacerPlayerNameColor`
  (one of ~20 per-context nameplate colors), gated by the client-local `bIsRaceEvent` flag. There is
  **no castle-war-style name hide** on Mount Race and no literal "Racer" text replacement.
- **Chat/ALT:** the chat-hide machinery (`HideChat`/`onHideChat`) and a user `HideNamePlateIcons`
  setting exist, but the race's level trigger BPs don't invoke them — if chat/the user-list is
  auto-closed during a race it is a controller/native effect of `bIsRaceEvent`, not a per-map level
  flag. Confirming that specific auto-close needs the MMOPlayerController kismet or a live read while
  racing (the room wouldn't open this session).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
