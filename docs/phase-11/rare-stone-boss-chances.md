# Rare-stone boss chances of 2023 (WP-1.7, K411 (6))

The user's choice K411 (6) (2026-12-29): the boss chances of the rare-stone tier groups that the official forum published in 2023 are used now, as research values with their source. This page says where each number went and what could not be placed.

## Sources

| Source | Date | What it gives |
|---|---|---|
| Official forum F 17981 (English) / F 17980 (Turkish), the boss table (image) | 2023-06-01 | per boss and map: the tier group it drops and the chance of that group |
| F 17980, the tier image | 2023-06-01 | the stones of each tier and each stone's share inside its tier |
| F 17981, the post text | 2023-06-01 | the other monsters: spheres and Poison Essence 0.1 to 0.2 %, Death Valley Tyrant A tier 0.2 %, the other stones 0.01 to 0.04 % (not part of this work) |
| Client build 2026-12-23 (`ITEMEXT_22`, `RATE_INFO_MONSTER`, `RATE_INFO_MONSTER_POOL`); builds 2026-12-04 and 2026-12-17 for the lists | — | the stone item numbers, the pools that hold the tier groups, the boss lists |

The post says the content belongs to the early access and may change. The research summary is `docs/research/guide/forum-2026-12-29.md`, section "Rare stones and shards".

## What the client holds

**The stones** (all `ITEMEXT_22`, kind 100): Agility Stone 650007160, Stone of Might 650007170, Stone of Magic 650007180, Stone of Faith 650007190, Stone of Life 650007200, Stone of Focus 650007210, Purifying Stone 650007260, Stone of Grace 650007270, Stone of Protection 650007280, Fury of Goliath 650007290, Aegis Stone 650007300, Piercing Stone 650007310, Bloodstone 650007320, Manastone 650007330, Soulstone 650007340, Luna's Tear 650007350 (client name "Lunas Tear"), Stone of Valor 650007360, Unbroken Fortitude 650007370, Stone of XP 650007380, Stone of Fortune 650007390, Stone of Glory 650007400. The four "gem crafting" stones 650003020..650003050 (Courage, Agility, Wisdom, Faith) are other items.

**The tier groups are client pools.** `RATE_INFO_MONSTER_POOL` holds five pools with exactly the stones of the forum's tiers, the same rows in all three builds:

| Pool = our group | Tier | Members in the copy's order (member 1, 2, ...) |
|---|---|---|
| 15001 | S+A | Bloodstone, Manastone, Soulstone, Glory, Agility, Might, Magic, Life |
| 15002 | A | Agility, Might, Magic, Life, Glory |
| 15003 | B | Luna's Tear, Valor, Unbroken Fortitude, Faith, Focus, Aegis, Piercing |
| 15004 | C | Protection, XP, Fortune |
| 15005 | D | Purifying, Grace, Fury of Goliath |

The copy (`ro-import copy-drops`) writes every pool as a group with the K172 placeholder weights, so these groups exist in every copied database. Pools 15006..15019 and 11014 mix single stones with potions (the ordinary monsters' pools of the same post); no list names them either.

**No list names them.** No monster list of builds 2026-12-04, 2026-12-17 or 2026-12-23 names one of these pools or a stone directly. So the copy gives no boss a stone slot, and the research note "drop chances are 0 until measured (K238)" understated it: there was no slot to hold a chance.

## How it maps

A slot fires with its chance, then draws one member of its group by weight (`monster_drop_slot.md` 2c, `monster_drop_group_item.md` 2c). So a tier group's boss chance is the slot chance, and the shares are the member weights of the 10,000 cells.

`decided-chances.csv` cannot carry the slots: `tools/capture-content` takes only slots of the client's lists and refuses any other (`values.slot_key`), and it writes only migrations of the block 9000..9999. The rows are therefore hand-written: migration **content 1002** (`migrations/content/1002_rare_stone_boss_chances.sql`), register `data/official-values/research-stone-slots.csv` and `research-stone-weights.csv` with the same rows (a Python test keeps them equal).

| Boss (forum) | Map (forum) | Our monster = drop table | Group | Chance (basis points) |
|---|---|---|---|---:|
| Overlord | Death Valley | 20104 | 15001 S+A | 800 |
| Phoenix | Death Valley | 20106 | 15001 S+A | 800 |
| Centaur Chieftain | Death Valley | 20101 | 15002 A | 720 |
| Lizard Dragon | Death Valley | 20102 | 15002 A | 640 |
| Cobra King | Death Valley | 20103 | 15002 A | 560 |
| Bloodspiller | Death Valley | 20105 | 15002 A | 480 |
| Wyvern | Death Valley | 20007 | 15003 B | 400 |
| Spider Queen | Death Valley | 20109 | 15003 B | 400 |
| Thunderbreath | Death Valley | 21001 | 15002 A | 500 |
| Frosthorn | Death Valley (Monument of Fate) | 20012 | 15002 A | 500 |
| Gor'Khan | Death Valley (Monument of Fate) | 20013 | 15002 A | 500 |
| Naiad | Death Valley | 20208 | 15004 C | 400 |
| Chupabat | Death Valley | 20209 | 15004 C | 400 |
| Razor Claw | Death Valley | 20008 | 15005 D | 400 |
| Revenant | kingdoms | 21011 | 15004 C | 300 |

The Death Valley numbers are the monsters the level spawners of Death Valley place (`L_IsleOfConquest_Revize`, `L_DeathValleyClassic`, `L_65LVLMap`; `docs/phase-9/k357-data/k357-coverage.csv`); Frosthorn and Gor'Khan are summoned by the Monument of Fate (P11-071) and have lists of their own. Revenant 21011 is the only Revenant of the client and has a list; no level places it in 17.0.1.

Member weights (F 17980; group 15001 K412 (4)), written where the whole group still holds the copy's placeholder:

| Group | Weights |
|---|---|
| 15001 S+A | Bloodstone 1,667, Manastone 1,667, Soulstone 1,666 (S: 5,000 together); Glory, Agility, Might, Magic, Life 1,000 each (A: 5,000 together) |
| 15002 A | every stone 2,000 (the copy's placeholder already) |
| 15003 B | Luna's Tear, Valor, Unbroken Fortitude 2,000; Faith, Focus, Aegis, Piercing 1,000 |
| 15004 C | Protection 5,000; XP 2,500; Fortune 2,500 |
| 15005 D | Purifying 4,000; Grace 4,000; Fury of Goliath 2,000 |

**Choices (guessed, server's):**

- Every slot is position **12**, the last one. No list of the three builds has more than 10 rows, so the copy never numbers a client row there and a list a patch makes longer keeps its own positions. Each slot is rolled on its own, so the position changes no chance; only the order of the draws.
- Status `guessed`, `verified_on` NULL. K239: research is no recording. The table is from 2023 and older than the client's lists, which no longer give these bosses the groups; the README's rule for a value a patch may have changed is `guessed`. K411 (6) calls them research values. A recording replaces them (K238).
- **The S+A split** (K412 (4), user 2026-12-30, guessed): the forum gives each stone's share inside S (33 % each) and inside A (20 % each), not how an S+A draw splits between the tiers. The user chose half and half; inside each tier the stones are equal. Three S stones cannot share 5,000 cells evenly, so the first two take one cell more (as the copy fills its placeholder). The cells of a group are 10,000 in all: weights above that sum would cut the last members (`monster_drop_group_item.md` 2c), so the A stones get 1,000, not more.
- The migration writes only into a database the copy filled: the boss's own drop table row (K143) and the group must exist. A slot 12 that holds anything else, or a group in which an operator changed a weight, is left as it is, with a WARNING.

## Not mapped

| Forum row | Why |
|---|---|
| Hagard: Lizard Dragon, Centaur Chieftain, Cobra King, Bloodspiller, B 3 % | the Hagard levels place no boss in 17.0.1 (of these names only the field Bloodspiller 70024, rank 0, with a one-row list); the boss copies 20201..20204 have no list, so the copy gives them no drop table, and nothing says which copy Hagard used |
| Narungard: Spider Queen, B 4 % | `L_Narungard` places only the event NPC Santa Claus 62005 in 17.0.1; the Spider Queens 91025..91028 and 91228 are solo-dungeon monsters |
| Kingdoms: Wyvern, C 3 % | the Wyvern 20210 has no list (20007 is the Death Valley Wyvern); the kingdom levels of 17.0.1 place the Lizard Dragon 20002 (Protean) and the Undead Champion and Skeleton 20114, 20115, none of them in the 2023 table |

## Open points

1. **A new database gets none of it.** Migrations run before the copy, so content 1002 finds no group on a new database, and the copy starts only the slots of the client's lists (drop chances and weights from `drops::official`). The same holds for the tier weights. Proposal (no schema change): `ro-import copy-drops` reads the two register files as server-owned additions, starting the slots and the weights the way it starts the chances of `drop-chances.csv`, and lists them as its own rows instead of "other rows kept". Until then a database built new needs content 1002 run again after the copy.
2. **Hagard, Narungard, kingdom Wyvern** (user or RE): whether these 2023 rows still mean anything in 17.x and, for Hagard, which boss copies they would be.
3. The ordinary monsters of the same post (spheres, Poison Essence, Tyrant's A tier, the 0.01 to 0.04 % stones) are not built here: no list names those pools either.
