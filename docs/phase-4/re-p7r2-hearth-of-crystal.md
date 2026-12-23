# P7-R2 — SocialGameState m_iHearthOfCrystalOwnerClan (static, 2026-12-23)

**Q:** which owner does the client show in `m_iHearthOfCrystalOwnerClan` (+ its alliance field) —
the Crystal Fortress War winner, the Five-Clan (Titan's Arena) crystal, or the castle
"Hearth of the Castle" monument? And which call writes it.

## Answer: the CASTLE "Hearth of the Castle" monument owner; server-replicated  [verified field, inferred which-crystal]

* The fields live on **`MMOGameState`** (the native base of `SocialGameState_C`):
  `m_iHearthOfCrystalOwnerClan` @ **0x408** (int32), `m_iHearthOfCrystalOwnerClanAlliance`
  @ **0x40C** (int32) — SDK header lines 32068-32069.
* They are **replicated properties with an OnRep**: the binary has the FName
  `OnRep_HearthOfCrystalOwnerClan` (+ the `...OwnerClanAlliance` string) and **no
  `SetHearthOf*`** anything (byte search: `SetHearthOf` NOT FOUND). So there is **no client RPC
  that writes it** — the **server sets the GameState member directly and it replicates**; on the
  client the `OnRep_HearthOfCrystalOwnerClan` callback fires and the UI reads it (the
  `OwnerClanText` TextBlock, SDK line 139382). That is "which call writes it": a server-side
  replicated-member write, surfaced on the client only via OnRep → UI.
* **Which crystal:** the name pairs with the native `OwnHearthOfCastleCrystal`
  (MMO_Native_Player) — the **castle's "Hearth of the Castle" crystal/monument**. The other two
  candidates are separate systems in the same binary: `OwnSevenFoldCrystal` (Sevenfold / Crystal
  Fortress War) and the `FiveClan` (Titan's Arena) crystal — neither is this field. So the
  client shows the **clan that owns the castle's Hearth crystal** (the castle-war holder), with
  its alliance id alongside. (Field+OnRep verified; the castle-vs-others attribution is from the
  naming match `HearthOfCrystal` ↔ `OwnHearthOfCastleCrystal` and the distinct Sevenfold/FiveClan
  names — strong, not wire-proven.)

## For the server
Treat `m_iHearthOfCrystalOwnerClan` / `...Alliance` as **GameState-replicated ints the server
owns**: set them to the clan id (and alliance id) that currently holds the castle Hearth, and
they replicate to every client, which displays the owner via the OnRep → OwnerClanText. No
dedicated setter RPC to implement.

Evidence: SDK header (MMOGameState fields), binary FName strings (OnRep_HearthOfCrystalOwnerClan,
OwnHearthOfCastleCrystal, OwnSevenFoldCrystal, FiveClan; no SetHearthOf). RVAs/ids are game data;
no network addresses / player data / keys.
