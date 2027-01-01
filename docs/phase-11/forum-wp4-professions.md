# Phase 11 forum work package group 4: professions and services (2026-12-29)

What the official forum facts of `docs/research/guide/forum-2026-12-29.md` Part 4 changed in the server, under the
user's choices K411 (16)–(18) and K411's last sentence (values the forum states and the user did not overturn are
applied with their source). Branch `phase-11/forum-professions`. Nothing here is copied from the forum; every
value names its thread (`F n` = `forum.riseonlineworld.com/konular/<slug>.<n>/`) and date.

## 1. Built

| WP | What the server does now | Source | Code | Still guessed |
|---|---|---|---|---|
| 4.1 Grandmaster | The grand master level is the lowest of the ten crafting professions / 10, 0 to 6. The grade selects the `specific_title_bonus` row of rank type 4, whose bonuses join the external bonuses in the recalc; the Ancient nodes' "grand master level 3" is checked against it; a profession change that moves the grade runs the recalc. GM6 needs level 60, out of reach while the curves end at 50 | F 20932 (2024-12-25) | `ro_game::craft::grandmaster`, `player/derived.rs`, `gathering/rules.rs`, `instance/craft.rs` | which profession level the client's `0x145778A90` reads (RE question 1) |
| 4.2 Legendary tools | Every node that lists a tool gets an entry for each Legendary tool family (`ItemLevel` 40) with the official turn of its material level and profession; experience and drops are those of the node's best listed entry; never slower than that entry. A Mythic tool (level 50) takes the best entry not above it, now the Legendary one | F 30893 (2026-07-14, edited 07-16) | `ro_content::gathering::official` (`LEGENDARY_TURN_S`), loader `load/gathering.rs` | the copied experience and drops; the Mythic rule |
| 4.3 Ancient nodes | The seven Ancient nodes teach 1000 a turn (K411 (16)) and draw from the seven official pools, each item as often as its rate out of 100 (K239 (4)); the client names map to the item rows listed in the code | F 30986 (2026-10-01) | `ro_content::gathering::official` (`ANCIENT_POOLS`, `ANCIENT_EXPERIENCE`) | the pieces per turn (the ordinary 1 to 3, K298 (2)) |
| 4.4 Fishing | The Elite rod catches every Death Valley fish (the tiers above its own join it, in every area that takes it); the Haddar and Hagard weights (Shrimp 12, Skipjack 4, Carp 4, Bluefin Tuna 3, Squid 4, Cod 2, Stingray 2, Lobster 1) and the Death Valley weights of the guide; a Shrimp teaches 32 (client 50). Dorion and the kingdoms already equal the official shares: `map_fishing_area_fish.drop_count` is verified there | F 20948 (2024-12-24), F 31235 (2026-12-23) | `ro_content::fishing::official`, loader `load/fishing.rs` | Mystic Leviathan, Mussels, Scallops keep the client's weights (no published rate) |
| 4.5 Gift ban | Premiums 285, 304-307, 329, Magic Puppet 265, Power Up 334, Redemption Scroll 321 cannot be given (the Turkish list of 2023-01, K411 (17)); gold-coin goods and action-point premiums already fail the currency check | F 16524 (2023-01-07) | migration content 1015 | none |
| 4.6 Gathering captcha | The 50th gathered material (a turn that gave an item) asks for the captcha `PossesNativeObjects`, ends the gathering and starts the count again; gathering is refused (`BusyOrDead`) while it waits; not while the assistant plays (PN 3.0.1) nor in Death Valley (PN 6.0.0). Every captcha but the macro report (40 s) now gives the official 60 s (was a guessed 120 s) | F 17072 (2023-03-04, EN F 17291) | `captcha::GATHERED_FOR_CAPTCHA`, `captcha::DEADLINE`, `instance/policy/captcha.rs`, `instance/gathering.rs` | a turn counts one material whatever its pieces; the refusal code; the count lives in the stay only |
| 4.7 Upgrade action points | An anvil attempt whose success raises the whole grade of an Epic or Unique armour or weapon from +7, +8 or +9 pays Epic 5/15/100 (fail) or 10/30/200 (success), Unique 8/30/150 or 16/60/300, after the commit, with `SendClientActionPointsChange` | F 31048 (2026-10-25) | `ro_game::upgrade::action_points`, `instance/upgrade.rs` | which attempt counts on the refined ladder; the accessory and relic windows pay nothing |
| 4.8 The Hunt | Scenario 1 may be finished by the same character more than once, up to the run's total | F 31119 (2026-11-06) | migration content 1016 | the scenario itself (K391 (1)) |
| 4.9 Market and meter | An auction search needs 3 letters, as the client window says (K413 (2), over the 4 of F 20464); only the party leader resets the DPS meter (a member's reset changes nothing) | client window, K413 (2); F 30901 (2026-07-16) | `ro_social::auction::SEARCH_MIN`, `ro_game::party::meter::Meter::reset_by` | none |

Why the gathering and fishing values are overlays in the loader and not rows: the operator tables `gathering_item`
and `gathering_item_group` carry foreign keys to the imported `gathering_object` and `item`, which are empty when the
migrations run (ruling P70), and the level tables are re-imported from the client; the overlay keeps the client's
rows and states each official value in one place with its source.

## 2. Not built

- **The 33 level-50 Death Valley nodes without a listed tool** (`BP_Lvl50Craft_GoldenRainTree_C` ×30,
  `BP_Lvl50Craft_DreamTree_C`, `Mythril_C` ×2): F 30893 gives their Legendary time (wood 15 s, mining 21 s), but no
  source gives their drops or experience. Recording steps: with a Legendary axe and pickaxe, Craft Premium on, gather
  each kind to its end (3 turns each), note the item and pieces of every turn (`Client_ObjectEventLogMessage`, the
  item records) and the profession experience before and after each turn (`Client_CraftSytemXp`).
- **Key spin wheels (K411 (18), check only).** The 17.x client data (`data/builds/2026-12-23`) has no key wheel: the
  spin board holds three `SpinBoardSpinGroupInfo` assets, First, Second and Third Group, all paid in gold (1,000,000,
  5,000,000, 10,000,000); `SpinBoardPriceType` knows None, Gold, Experience, Battle Point and Rise Cash, no key; no
  Bronze, Silver, Gold or Platinum key item is in the item rows (the only keys are the two dungeon keys, Rare Key,
  Royal Key and Keystone); the web shop copy of 2026-12-20 sells only the Spin Coin Key (products 320, 322, gold
  coins, the Coin Spin of content 0543). The 2023 wheels of F 17979 are not in the client: nothing to build.

## 3. Open questions

User questions (answered 2026-12-30, K413):

1. ~~Level-5 nodes that list Unique or Rare tools~~ answered K413 (1): the client's entries stay and the Legendary
   entry is added, as built.
2. ~~The auction search minimum~~ answered K413 (2): 3 letters, as the client window.

RE questions (for the controller to send to the peer):

1. `0x145778A90` (grand master title in the recalc): which profession level does it read for "the profession level /
   10": the lowest crafting level (forum), the highest, or a field of its own (and which offset)?
2. ~~`ECaptchaType::PossesNativeObjects` (4): window and gathering block~~ answered by RE A11
   (`docs/phase-11/re-p11-a11-captcha-kind4.md`, branch phase-4-item 2dddef46a): `Client_ForceCaptchaReason(4)` opens
   the same `MacroProtection_C` puzzle as every kind, and its `ForceLock` blocks the player's input (gathering
   included) until it is solved or its countdown ends. The build matches; the server's own refusal while it waits
   stays as the guard against a client that sends anyway (R-PROTO-7).
