# K384.2 — Clan nation change + clan name change (research + best-guess shape, 2026-12-27)

Built per the peer's ask: assemble from the client (BP/SDK/strings + the captured socket model) and
public official sources, give the best-guess socket shape for Phase 9 to implement, and mark clearly what is
**researched fact** vs **best guess**.

## The two nations
RiseOnline has two nations/factions: **Protean** and **Lunaskar** (FACT — official homepage headline
"LUNASKAR AND PROTEAN"; SDK has `KingNationalBonusesProtean` / `KingNationalBonusesLunaskar` on the king
bonus struct, and a `Nation` EnumProperty used across the SDK: `TownNation`, `SafeNation`, `PlayerNation`,
`m_bNation`, `KillNation`/`DeadNation`, the `ZF_*SameNation`/`*OtherNation` zone flags, etc.). A clan belongs
to one nation; `nation-change` switches it between the two.

## Two DIFFERENT "faction change" features — do not conflate
- **Character faction change** (NOT this row): `EPlayerInfoChangeType::FactionChange = 2` (enum also has
  None=0, NameChange=1, JobChange=3, GenderChange=4). FACT (official forum): a **Faction Change Scroll**,
  **2400 Rise Cash**, Shop page 3; used at NPC **[Master] Rise in Dorion City** → "Change Character Info" →
  "Faction Change"; on success the character is disconnected to the Login Screen. Requirements: no character
  on the account in any clan, unequip all, cancel active quests, move off race-specific maps, costumes are
  race/gender-locked.
- **Clan nation change** (THIS row, the `nation-change` socket event): a whole-clan operation from the Clan
  window, below.

## `nation-change` — clan nation (faction) change
**Researched facts** (official Rise Online World forum, "how to change clan race" / clan window):
- Initiated from the **Clan window → "Clan Faction Change"** button (far right). Leader-driven (implied; not
  stated explicitly).
- **Cost: the clan must hold "a sufficient amount of Rise Cash as a Clan Donation."** The official text gives
  **no fixed number** — consistent with a server-config value, and indeed no clan-faction-change price is in
  the client datatables (`data/database`), so the amount is **not client-side**.
- Requirements: **every member** must have **no equipped items** on main OR sub characters (incl. cosmetics &
  gathering tools); any member whose **sub-character is in a different clan must leave it** first; during the
  change **nobody in the clan can log in for ~10 minutes**; after the change members must **re-unlock the
  skills of the new race** (skills already unlocked for the old race are lost/do not transfer).
- Confirm via a **"Change"** button once enough Rise Cash is present. No result wording is published.

**Best-guess socket shape** (the event was NOT in the local captures — `clan-social-server.js` local mode has
only get-server/get-members/buffs/teleport-event/lucky/message + s2c message/lucky-message/shout-iteminfo —
so this is inferred from the peer's observed `{action: price}` + the forum flow; Phase 9 to confirm against a
live capture):
- c2s `nation-change { action: "price" }` → server replies the current Rise Cash cost + the clan's current
  donation balance (a "can I afford it" query; matches the forum's "once there is enough Rise Cash").
- c2s `nation-change { action: "confirm" | <target nation> }` → server validates the requirements above and,
  on success, debits the donation, flips the clan `Nation` (Protean↔Lunaskar), and begins the ~10-min lockout.
- Reply shape (best guess): `{ result: <code>, price?, balance?, nation? }`; failures map to the requirement
  checks (items equipped / sub-char in another clan / insufficient Rise Cash).

## `clan-name-change`
**Researched facts:**
- The s2c side already exists in the catalog (`docs/PROTOCOL-SPEC.md` §5.3, clan social socket, dispatch
  `OnClanWebSocketEvent`): **`Client_ClanNameChangeResult`** (success/failure of a rename) and
  **`Client_ClanNameChangeInfo`** (the post-rename broadcast carrying the new clan name). So the feature is
  real and server-acked; the result + broadcast are named.
- **No public price** for clan name change was found (official forum/site silent; the only published
  name-change price, 2750 Rise Cash, is the **character** Name Change Scroll, a different feature). Not in
  client datatables either → treat the clan-name-change cost as server-side/unknown.

**Best-guess socket shape** (c2s not in captures):
- c2s `clan-name-change { name: "<newName>" }` (leader-only) → server validates (uniqueness, length, profanity,
  cost) → emits `Client_ClanNameChangeResult { result }` to the requester and, on success,
  `Client_ClanNameChangeInfo { clanId, name }` to all members.

## For Phase 9 (R-/K- row build)
Implement `nation-change` and `clan-name-change` on the clan social socket with the shapes above; the two
result/broadcast s2c names for the rename are fixed (`Client_ClanNameChangeResult`/`Info`), the rest is
best-guess pending a live capture of these two actions. The Rise Cash **prices are not in the client** — they
must come from server config (or a future capture of the `action:"price"` reply). Nations are Protean /
Lunaskar. Keep this separate from the character-level `EPlayerInfoChangeType` scroll flow.
