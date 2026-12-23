# Guide data (source: `guide`)

Game data scraped from the community site **riserehberi.com** (Rise Rehberi), stored as the raw JSON the site serves (UTF-8). Per decision **K286** this data may enter the repository, marked as source `guide`.

Collected by section into `docs/research/guide/<section>/<slug>.json`.

**Privacy:** no player names, character/clan names, account ids, user comments or IP addresses are stored. The site's profession/gathering data carries none; if a later section does, those fields are dropped before saving.

**Not official:** riserehberi.com is a fan database, not Roko Game Studios. Values here are a third-party reference and are treated as `guessed` until confirmed against official sources/recordings.

---

## life-skills

All 18 professions from `https://riserehberi.com/tr/db/life-skills`. Fetched **2026-12-23**.

Each `<slug>.json` holds `{ "skill": {...}, "data": {...} }` exactly as the detail page loads it:
- `skill`: slug, name, category (`crafting`/`gathering`), crafterKey/materialKey, toolSubCategory, accent, iconKey, maxLevel, bilingual description, relatedSlugs.
- `data.recipes`: crafting recipes — level, reqCharLevel, reqLifeSkills, craftingExp/Time/Cost/Quantity/Cooldown, runeSlotUnlocked, `materials[]` (name, itemId, source, quantity, mutuallyExclusive), outcomes.
- `data.materials`: items the profession uses/produces (category, subCategory, quality, reqLevel, stats).
- `data.tools`: gathering tools by quality tier (durability, attackPower, requiredSkillLevel, and `stats.baseGrades[]` upgrade table with `bonus<Skill>GatheringEXP` / `bonus<Skill>GatheringSpeed`).
- `data.usedInRecipes`: recipes a gathered material feeds into.
- `data.gatheringObjects`: world nodes — `variants[]` per zone with `outcomes[]` (drops: itemId, chance %, quantity, group), respawnTime (s), gatheringExp, gatheringTime by rarity, actionsPerSource, minLevel/maxLevel, isRare, zones.

`index.json` — the overview list page summary (two categories, per-profession level range, description, recipe count / material count / tool count).

| File | URL |
|------|-----|
| index.json | https://riserehberi.com/tr/db/life-skills |
| alchemy.json | https://riserehberi.com/tr/db/life-skill/alchemy |
| armor-smithing.json | https://riserehberi.com/tr/db/life-skill/armor-smithing |
| blacksmithing.json | https://riserehberi.com/tr/db/life-skill/blacksmithing |
| carpentry.json | https://riserehberi.com/tr/db/life-skill/carpentry |
| cooking.json | https://riserehberi.com/tr/db/life-skill/cooking |
| jewel-crafting.json | https://riserehberi.com/tr/db/life-skill/jewel-crafting |
| leatherworking.json | https://riserehberi.com/tr/db/life-skill/leatherworking |
| stonemasonry.json | https://riserehberi.com/tr/db/life-skill/stonemasonry |
| tailoring.json | https://riserehberi.com/tr/db/life-skill/tailoring |
| weapon-crafting.json | https://riserehberi.com/tr/db/life-skill/weapon-crafting |
| archaeology.json | https://riserehberi.com/tr/db/life-skill/archaeology |
| fishing.json | https://riserehberi.com/tr/db/life-skill/fishing |
| harvesting.json | https://riserehberi.com/tr/db/life-skill/harvesting |
| herbalism.json | https://riserehberi.com/tr/db/life-skill/herbalism |
| mining.json | https://riserehberi.com/tr/db/life-skill/mining |
| quarrying.json | https://riserehberi.com/tr/db/life-skill/quarrying |
| skinning.json | https://riserehberi.com/tr/db/life-skill/skinning |
| woodcutting.json | https://riserehberi.com/tr/db/life-skill/woodcutting |

---

## gathering-map

`zones.json` — the zone list embedded in the public `https://riserehberi.com/tr/gathering-map` page. Fetched **2026-12-23**. Each zone: slug, bilingual name, zoneKey, map imageUrl + width/height, order, isActive, nodeCount.

Zones captured: dorion (303 nodes), lunaskar-kingdom (263), haddar-lighlands (310), narungard (8), death-valley (610).

**Per-zone node data NOT collected.** The map loads node markers from `GET /api/gathering-map/<slug>` → `{ zone, objectsById, poolObjectsBySkill, nodes }`, but that endpoint returns `{"error":"forbidden"}` to a plain request (it requires browser-origin headers). Those headers were **not** spoofed. Most per-node drop/chance/exp/respawn/zone data is already present in `life-skills/<gathering-skill>.json` under `data.gatheringObjects[].variants[]`; only the map x/y marker coordinates are missing.

---

## bosses

The site classifies only **5 mobs** as boss type (`mobType: "mini_boss"`). Saved from `https://riserehberi.com/tr/db/mob/<slug>`. Fetched **2026-12-23**.

Each file holds the full mob detail object: slug, bilingual name, mobType, race, level, hp, exp, coinMin/coinMax, attackType, isAggressive, respawnSeconds, zones[], weaknesses[], resistances[], `drops[]` (itemId, bilingual name, minQty/maxQty, upgradeLevel, dropRate %, note) and `spawns[]` (zone + map x/y % coordinates, shapeType, note).

| File | Boss | Lvl | HP | URL |
|------|------|-----|-----|-----|
| orc-commander.json | Orc Commander | 86 | 160000 | https://riserehberi.com/tr/db/mob/orc-commander |
| bone-dragon.json | Bone Dragon | 88 | 164000 | https://riserehberi.com/tr/db/mob/bone-dragon |
| lord-of-the-undead.json | Lord of the Undead | 90 | 180000 | https://riserehberi.com/tr/db/mob/lord-of-the-undead |
| quest-bloodspiller.json | Bloodspiller | 92 | 240000 | https://riserehberi.com/tr/db/mob/quest-bloodspiller |
| hellfire.json | Hellfire | 94 | 280000 | https://riserehberi.com/tr/db/mob/hellfire |

`respawnSeconds` is `null` for all five (the site does not list respawn timers for these). The broader mob roster (291 mobs incl. high-level non-boss-typed creatures like Archdemon) belongs to the `monsters` section — the same `/tr/db/mob/<slug>` detail shape applies.
