# Clan buildings

Pages read on 2026-12-22. Evidence, not a decision. Rows of the fan guide are kept outside the repository, in `docs/research/local/guide-tables/` (K220 (4)).

| File | Rows | Content |
|---|---|---|
| `01-clan-buildings.csv` | 346 | 15 buildings, every level, Aarvad and Galantis apart: effect, prerequisites, gold, battle points, blueprints, time in seconds |
| `01-clan-building-materials.csv` | 2528 | long form: one row per material, `purpose` = upgrade or repair |

## Notes

- Levels 1 to 12; the Mercenary Camp has 5 levels. The first upgrade is printed as "0 -> 1" and stored as level 1.
- Main Hall, Warehouse and Marketplace are passive: the page says they need no repair, so they have no repair rows.
- The effect is the total at that level, except the Main Hall, whose member slots are added per level (24 in all).
- Material names are kept as printed. "Onyx Block" and "Onyx Stone", "Tanned Leather (Bear)" and "Tanned Bear Leather", "Soulsage" and "Soulsage Lumber" are probably the same items.
- Checked against the Turkish twin thread F 30894: all 346 rows are equal. Galantis = 20 x gold, 2 x battle points, 4 x materials and blueprints, 2 x time of Aarvad, without exception but one: **Tavern level 1 on Galantis is printed "0,2 (1 sn)"**, stored as 1 second in the CSV and in migration content/0260; the rule gives 12, which content/1006 stores (WP-2.8, 2026-12-29).
- The fan guide gives other stone and marble or granite amounts for the Main Hall on Galantis, levels 7 to 10 (local file `01-main-hall-guide-version.csv`). The official numbers follow the 4 x rule.

## Not on the pages

- how long an activated bonus runs, and whether activation costs more than the repair materials
- what the Marketplace discount applies to

## Sources

| Key | Title | Date | Certainty |
|---|---|---|---|
| `F31129` | [Guide - Clan Buildings & Requirements](https://forum.riseonlineworld.com/konular/clan-buildings-requirements.31129/) | 2026-11-12 | official |
