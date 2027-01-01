# E6 — Castle War hidden names / chat / awake symbol / regalia: client-side, not server-emptied

**Build:** 2026-12-23 (live client 3794). **Method:** offline SDK header + reflection dump
(`dump-20261204-105205.jsonl`, prop_flags) + BP kismet of `ChatAreaMaradon`. No client.

## Question (WP-E RE-1/2)

On `L_CastleDefenceWar`, names are hidden (PN 10.0.0) and the awake symbol / regalia are hidden
(PN 10.0.6 / 11.0.2). Does the **client** hide them itself by map (a level/area flag, the
`ChatAreaMaradon` area), or does the **server** send empty names / no regalia?

## Finding — the hide is client-local native state (not replicated), so the client does it

The nameplate (name + awake symbol + regalia + rank/king brushes) is drawn by the native
`PlayerNamePlate` widget (`//Script/RiseOnline/PlayerNamePlate`, no BP asset) via per-character
brush maps on the player class: `NamePlateAwakeLevelBrushes` (awake symbol),
`NamePlateRegaliaBrushes` (regalia), `NamePlateKingTitleBrushes…`, rank brushes — all client data.

The hide is gated by three native bool flags, and **none of them is replicated** (checked
`prop_flags`, `CPF_Net=0x20`, in the reflection dump):

| flag | owning class | offset | CPF_Net |
|------|-------------|-------:|:-------:|
| `HideNamePlateCpp` | `PlayerControllerNative` / `MMOPlayerController_C` | 0x08D8 | **False** |
| `hideNamePlate` | `MMOPlayerController_C` | 0x1609 | **False** |
| `IsNamePlateVisible` | `MMO_Native_Player` (all character subclasses) | 0x0CDF | **False** |

Because none is replicated, the server cannot be flipping them over the wire — they are
**client-local** state the client sets itself (the `…Cpp` suffix marks native-set). So the client
hides names/awake/regalia **by itself**; the server is **not** sending empty name/regalia values to
achieve it. (User-facing HUD toggles `HideNameSelf/Party/Enemy/Friend/Monster` exist separately and
are also client-local.)

The chat-area actors are `ChatArea_Base_C` / `ChatAreaMaradon_C` (`LevelBoundActor`, with a
`FName AreaName`). **`ChatAreaMaradon_C` has no hide-name logic** — its only function is
`UserConstructionScript`; it just carries an `AreaName`. So the area actor itself does not hide the
plate; it only labels the region. The map→hide binding (what sets `HideNamePlateCpp` on
`L_CastleDefenceWar`) is in native code, keyed off the map/area, not the area BP.

## Answer

- **Client-side.** Names, the awake symbol and regalia on `L_CastleDefenceWar` are hidden by the
  client through **non-replicated native flags** — `HideNamePlateCpp` / `hideNamePlate`
  (`PlayerControllerNative`/`MMOPlayerController_C`) and `IsNamePlateVisible` (`MMO_Native_Player`).
  The server does **not** send empty names / no regalia to achieve the hide (the flags carry no
  `CPF_Net`, so replication isn't the mechanism).
- The `ChatAreaMaradon_C` area actor does **not** perform the hide (no logic; it only holds an
  `AreaName`). The name/awake/regalia visuals come from client-side per-character brush maps
  rendered by the native `PlayerNamePlate`.

**Open (native, Ghidra):** the exact native setter that flips `HideNamePlateCpp`/`IsNamePlateVisible`
when the player is on `L_CastleDefenceWar` (the map/area test). The identities, offsets, and the
decisive non-replication fact above are authoritative now; the trigger site is confirmable by
decompiling writers of PlayerControllerNative+0x08D8 once Ghidra analysis completes, or a live read
of the flags while on the castle map.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
