# G5E — Crystal Fortress / Five-Clan crystal event: design (public sources, 2026-12-27)

Design research (the user didn't remember how the event works) to complement the actor RE in
`[[re-g5e-q1-castlewar-actors]]`. All facts are from **official** sources (riseonlineworld.com + its forum);
each is dated. The event has been reworked repeatedly, so older rules may be stale — current build is 17.x
(Dec 2026) and no 15.x–17.x restatement of these exact numbers was found, so live numbers may differ.

The internal assets map to a **cluster** of related clan-PvP content on the `L_CrystalFortress` map, all built
around a crystal objective (`BP_CastleDefenseWarCrystal` = the in-game **"Hearth of the Castle"** crystal):
- **Castle Defense War (CDW)** — one central crystal, clan siege (matches the single-crystal actors).
- **Five-Clan variant** — 5 clans / 5 bases / 5 crystals, elimination (matches `FiveClansGameMode` /
  `FiveClansTownArena`).
- **Crystal Fortress War** — an older score-based team-PvP arena.

## Schedule
- **CDW:** every **other Saturday, 21:30**, a **60-min** fight after a **10-min prep** period (forum thread
  20959, 28 Feb 2025; duration also in patch 10.0.0 item 18).
- **Five-Clan / Crystal Fortress War:** specific current days/times **not found** in official pages/patch
  notes (mechanics given, calendar not).

## Participants
- **Clan-only** — characters with no clan are ejected when the event starts (thread 20959; patch 10.0.0).
- Qualify by **clan ranking, race-agnostic ("common" ranking)**:
  - **Five-Clan mode:** the **top 5 clans** regardless of race (patch 10.0.0 item 32) — matches
    `FiveClansGameMode`.
  - **CDW:** the **top 15 clans** in the common ranking (patch 10.0.0 item 18).
- **Level / nation requirements: not found** (ranking is explicitly race-agnostic). No separate registration
  — eligibility is automatic from clan rank; you must be **present in the room at event end** to get rewards
  (AFK players are removed).

## How it is won
- **CDW (single "Hearth of the Castle" crystal):** destroy the central crystal → the destroying clan then
  **controls the castle gates** (open/close) and its respawn moves to one of **4 interior points**. **Early
  win:** defend the crystal **30 uninterrupted minutes**; if another clan re-destroys/captures it, that
  30-min timer **resets**. **Timeout win:** at 60 min, **the clan that destroyed the crystal last wins**.
  Gates respawn each time the crystal is destroyed. (thread 20959 + patch 10.0.0)
  - **Ties to the RE:** this is exactly `[[re-g5e-q1-castlewar-actors]]` — the crystal is an AI pawn with
    replicated HP + `OnDeathServer` (destroy objective), and the door is server-authoritative with a
    replicated `DoorStatus` the winning clan toggles ("controls the castle gates").
- **Five-Clan variant (5 crystals):** 5 bases, a crystal in front of each. Destroying a clan's crystal
  **kills all that clan's players** (back to base) and costs the clan **1 death right**. A clan may lose its
  crystal **3×**; on the **3rd loss it's removed from the room for 5 hours**. Per-player cap **5 deaths** →
  5-hour removal; staying dead >2 min or in-base >120 s = removed/auto-killed; boss-HP gates control
  re-entry (<50% no outside entry, <20% only the clan with the most players stays). The explicit single
  win-line isn't stated — last-crystal-standing clan wins is **inference, not confirmed** (patch 10.0.0 item
  32).
- **Crystal Fortress War (older PvP arena, 2021):** win = highest score at time, or **first to 50 points**;
  a side needs **≥25 points** to qualify for its chest.

## Rewards
- **CDW winner → castle tax income** ("entitled to daily tax income"); **11.0.0:** only the **clan leader**
  withdraws the accumulated treasury (NPC-key taxes accrue to the "Royal and Castle War treasury"); a **Nyra
  Boost Chest** from the in-CDW "Kill" mission.
- **Crystal Fortress War → chests at the Fortune Teller NPC:** (2021) winner Gold / draw Silver / loser
  Wooden; **11.0.0** prize pool = Gold Chest, Celestial Chest, Golden Jade Chest, Royal Chest, 250× Great
  Mana Potion, handed **randomly to 0–3 players** left in the room at end.
- **Five-Clan variant rewards: not stated** in the 10.0.0 patch note.

## Sources
- Event page "Crystal Fortress War" (2021-05-09): riseonlineworld.com/events/crystal-fortress
- Forum "Castle Def War Etkinliği" (2025-02-28): forum.riseonlineworld.com/konular/castle-def-war-etkinligi.20959
- Patch 10.0.0 (item 18 CDW top-15; item 32 five-clan top-5/5 crystals): riseonlineworld.com/en/patch-notes/10-0-0-patch-note
- Patch 11.0.0 (CFW prize pool / 0–3 winners; CDW treasury; Nyra chest): riseonlineworld.com/en/patch-notes (11.0.0)
- Older forum guide threads 12820, 16284.

**Confidence:** high for clan-only + ranking qualification (top-5 / top-15), the crystal destroy/defend
objective, CDW schedule, and the tax-vs-chest reward split; version-dependent/possibly-stale for the exact
chest lists and the 2021 score rules; **unknown** = level reqs, current (2026) five-clan schedule, the
five-clan win-line and reward list, any registration step. (Delegated web research; official sources only.)
