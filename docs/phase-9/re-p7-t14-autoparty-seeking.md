# Phase 7 T14 — autoParty + Seeking-Party (LFG) system (2026-12-26)

The "find/seek party" (LFG) system, from the 17.0.1 SDK header + the official-session capture.

## Transport: the MMOOnlineBeacon (cross-zone), plus MMOGameState for results
The seeking-party list is held on the **online beacon** connection (cross-zone), not the zone TCP/UDP:
- `MMOOnlineBeaconClientServer.SeekingPartyHostClient : TArray<FindPartyInfo>` @0x03E0 — the client-visible
  host list on the beacon client.
- `MMOOnlineBeaconHostObjectServer.SeekingPartyHostServer : TArray<FindPartyInfo>` @0x0490 — the
  server-authoritative aggregate (all zones' seekers).
- `MMOGameState.PartyFindArray` @0x1670 and `CurrentZonePartyFindArray` @0x1680 (both `TArray<FindPartyInfo>`)
  — the replicated result lists the client renders (all results / current-zone-only), alongside
  `GamePartyAll : TMap<int32,GamePartyInfo>` @0x1578 (live parties).
- `isPartySeeking : uint8` — the "I am looking for a party" flag.

## FindPartyInfo (0x58) — one LFG listing / seeker entry
`UserId`, `fdtRegisterDate` (DateTime), `iUserZone`, `epcUserClass` (EPlayerClass), `iUserLevel`,
`fstrUserName`, `fstrUserMessage` (the seeker's note), `iFindType`, `enNation`, `ClassIndex`, `MinLevel`,
`MaxLevel`, `ePartyType` (EFindPartyType). So a listing carries who/where/class/level/the wanted
level-and-class range + a free-text message.

## SeekingPartyFilter (0x20) — the query the client sends
`userNation`, `FindType`, `byMinLevel`, `byMaxLevel`, `bLocationIndex`, `byClassType`,
`bySearchPageStartIndex` (paging), `ePartyType`. The client fills this to query the host list; the results
come back in `PartyFindArray` / `CurrentZonePartyFindArray`.

## autoParty — the auto-match request
`MMOPlayerController_C.autoParty` is a **c2s RPC** (confirmed on the wire: fired 1× in each captured
official session — see walk-zone c2s rpc counts). It is the "match me into a party automatically" trigger
(the server picks from the seeking pool), distinct from the manual browse-and-join of the filter/list above.

## UI
`/Game/MMO/Blueprints/UserInterface/PartySekking/` — `SeekingPartyLineInfo_C` (one row of the LFG list;
`SelectPartyLineVar` is the selected row), `Left_Button_PartyMatching`, the `PartyMatching*` text/font/color
fields + `PartyMatchingTextDelegate` on the party-match widget, `ShowPartyMatchText`.

## Open / not in the SDK type dump
- **EFindPartyType / EPlayerClass enum values** — EnumProperty refs not expanded in the header or
  game-enums.txt; EPlayerClass is the four classes (warrior/rogue/mage/priest), EFindPartyType (party vs
  raid vs …) needs a reflection/enum dump.
- **removeAllPartyTournement** — not in the SDK type dump (BP-only: a PartyTournament cleanup that clears the
  tournament party list); its body needs a targeted kismet decode if required.
- autoParty's parameter list (if any) — the RPC is param-light; a reflection dump of the live UFunction
  would confirm whether it carries a filter or is a bare trigger.
