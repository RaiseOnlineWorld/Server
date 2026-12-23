# Premium: values per type (Phase 4 Task 14)

Research of 2026-12-19. Shop prices: [cash-shop.md](cash-shop.md). RE notes: [re-premium.md](re-premium.md). Table documentation: [premium_type.md](../data/tables/premium_type.md).

**Result:** our imported tables `content.premium_type` and `content.premium_exp` agree with the official shop text on every compared value except two: the Elite experience bands and the Craft auction limit (section 4). **For both the server follows the shop text (K189)**, in override tables; sections 2 and 4 show the client's own rows as B. re-premium.md Q14-2 asks for a row dump; it already exists (source B).

## 1. Sources

| Id | Source | Kind |
|---|---|---|
| A | Official shop, premium category with tooltips. HTML pasted by the user on 2026-12-19, kept only locally as `docs/research/shop/premium-category.html` (git-ignored) | official |
| B | `data/builds/2026-12-04/live_ram_PREMIUM_ITEM.jsonl` (9 rows) and `live_ram_PREMIUM_ITEM_EXP.jsonl` (31 rows); `content.premium_type` and `content.premium_exp` hold the same rows | client memory |
| C | the fan guide; its values are not in the repository (K220 (4)): local files `docs/research/local/guide-tables/09-premium-benefits.csv` and `docs/research/local/guide-tables/_original/premium-research.md` | fan site |
| D | https://www.oyunsoft.com/haberler/rise-online/rise-online-mobile-cash-ve-premium-rehberi-n-64 | reseller guide, mobile version |
| E | https://www.oyunsoft.com/haberler/rise-online/rise-online-premium-ozellikleri-n-32 (2025-01-20) | reseller guide, weak |

## 2. Values per type

Values are from B unless a cell names another source. "A" in the last column means the official tooltip states the same values.

| Type | Shop id | Price (RC) | XP bonus | Drop | Gold | BP per kill | NPC sell | Repair discount | Death XP loss reduced by | Free stat and skill reset | Checked |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 0 None | - | - | 0 | 0 | 0 | 0 | 0 | 0 | 0 | no | B only |
| 1 Elite | 285 | 900 | 100 / 50 / 20 / 15 / 10 / 5 % (the server: 100 / 50 / 20 / 10 / 5 % at 1-30 / 31-50 / 51-60 / 61-75 / 76-85, K189) | 5 % | 20 % | 5 | 10 % | 50 % | 50 % | no | A |
| 2 Royal | not sold | 3350 (historic) | 300 / 250 / 200 / 150 / 70 % at levels 1-30 / 31-50 / 51-60 / 61-75 / 76-85 | 0 | 10 % | 5 | 10 % | 30 % | 50 % | yes | B only |
| 3 Farm | 304 | 3980 | 50 % | 100 % | 100 % | 10 | 15 % | 50 % | 50 % | no | A |
| 4 XP | 306 | 4340 | 500 / 400 / 300 / 200 / 150 / 100 % | 20 % | 80 % | 10 | 10 % | 50 % | 80 % | yes | A |
| 5 Battle | 305 | 4700 | 100 % | 20 % | 25 % | 20 | 10 % | 50 % | 50 % | yes | A |
| 6 Craft | 329 | 4900 | 50 % | 20 % | 20 % | 0 | 10 % | 50 % | 90 % | yes | A |
| Complete | 307 | 6150 | that of the active type | - | - | - | - | - | - | - | A |

Six XP values stand for levels 1-30 / 31-50 / 51-65 / 66-75 / 76-80 / 81-85. One value applies to levels 1-85.

| Type | Upgrade discount | Rune discount | Teleport discount | Crafting cost discount | Weight | AH limit | Crafting speed / XP | Gathering speed / XP |
|---|---|---|---|---|---|---|---|---|
| 1 Elite | 0 | 0 | 0 | 0 | 0 | 0 | 0 / 0 | 0 / 0 |
| 2 Royal | 15 % | 15 % | 25 % | 20 % | 20 % | 12 | 20 / 20 % | 20 / 20 % |
| 3 Farm | 0 | 0 | 25 % | 10 % | 10 % | 16 | 10 / 10 % | 10 / 10 % |
| 4 XP | 0 | 0 | 25 % | 0 | 10 % | 16 | 10 / 10 % | 10 / 10 % |
| 5 Battle | 15 % | 15 % | 25 % | 20 % | 20 % | 16 | 0 / 0 | 0 / 0 |
| 6 Craft | 10 % | 10 % | 30 % | 20 % | 50 % | 16 (the server: 20, K189) | 30 / 30 % | 50 / 30 % |

- **Craft only:** crafting cooldown -20 %; fishing speed, XP and success +30 % each; 30 seconds instead of 120 between different gathering objects (A, B). Double gathering drop 20 %, double gathering XP 20 %, double crafting XP 10 % (B; not in the tooltip).
- **Royal only:** Solace item bonus 10 % (B).
- **Legacy types:** 200 "Old Premium" and 201 "Old Elite Premium" are in B with their own rows and are not in the shop.

### Additional rewards

| Product | Rewards (A) |
|---|---|
| Elite | 350 RC |
| Farm | Arcana Scroll 1x, Magic Puppet 1x, Repair Hammer 10x |
| XP | Magic Puppet 2x, Power Up Scroll 1x, Repair Hammer 10x, Mega Mana Potion 1000x, Mega HP Potion 1000x |
| Battle | Mega Mana Potion 2000x, Mega HP Potion 2000x, 2500 HP Scroll 50x, 300 AC Scroll 50x |
| Craft | Material bag (30 days), Mount (30 days) |
| Complete | none |

### Access

- Dungeons: every premium (A); without one the entries do not come back (patch note 7.0.0).
- Election vote: every premium except Elite (A lists it for Farm, XP, Battle, Craft, Complete).
- Inferno Temple: Farm, Battle, Craft or XP (official forum thread 18698).
- Elite cannot use the buy merchant or R.O.W.A. (A).
- Auction sale duration: 48 h for Craft and Complete (A). `auction_house_expiration_hours` is 0 in every row of B.

### Duration

**30 days (720 hours) for every premium (K199).** The client's own premium items say so for Elite, Farm, XP, Battle and Complete (`content.item` 810410100, 810416100 to 810416400: `duration` 720); D says the same for the mobile version. The official tooltips give no duration, and Craft has no client item, so its 30 days are the user's decision. The shop header counts premium in days ("Premium: 0 Gün").

## 3. Complete and clan premium

- **Complete** is not an `EPremiumType` value. Official text: "You can switch between Farm, Battle and XP Premium", AH limit 15, AH sale duration 48 h (A). D adds that it does not include Craft.
- **Inference, not observed:** a purchase grants types 3, 4 and 5 as separate owned entries, and the player changes the active one. This fits `PremiumInfoAll` (one entry per owned premium) and `Client_SwitchPremiumResult`. How the AH limit of 15 is applied is unknown.
- **Clan premium:** none found in A, B or C.

## 4. Comparison with `premium_type` and `premium_exp`

Every numeric row of C was compared with B by script, and every tooltip line of A by hand. All values not listed here agree. What C says is in the local files.

| # | Value | Our table (B) | Official tooltip (A) | Status |
|---|---|---|---|---|
| 1 | Elite XP bands | 1-30: 100, 31-50: 50, 51-65: 20, 66-75: 15, 76-80: 10, 81-85: 5 | 1-30: 100, 31-50: 50, 51-60: 20, 61-75: 10, 76-85: 5 | **Decided (K189, 2026-12-20): the shop text (A).** `content.premium_exp_override`, migration `content/0050` |
| 2 | Craft AH limit | 16 | 20 | **Decided (K189, 2026-12-20): 20.** `content.premium_type_override`, migration `content/0050` |
| 3 | Complete AH limit | no row (types 3, 4, 5: 16) | 15 | **conflicting** |
| 4 | Battle crafting cost discount | 20 % | 20 % | A and B agree; only C differs |
| 5 | AH limit for None and Elite | 0 | not stated | **conflicting** with the general limit of 8 in patch note 4.3.0; 0 may mean "no change to that base" (inference) |

- **Death XP loss:** C has a value for each type (local files). They fit the formula with `experience_restore_percent` that K142 marks as guessed, for every type.
- **Repair:** the tooltips say "Discount on item repair: 50%". At 50 both readings of open question 1 in premium_type.md give the same cost, so this does not settle types 2, 200 and 201. The repair body does (re-premium.md, second pass): the percent is taken off.
- **Source E** differs from A, B and C in several cells (for example Craft BP 20 and Craft upgrade discount 15 %). It is not used.

## 5. History

| Date | Version | Change | Source |
|---|---|---|---|
| 23 Mar 2023 | 5.0.0 | Royal Premium added; the old premium renamed to Elite Premium | patch note 5.0.0 |
| 16 Nov 2023 | 8.0.0 | EXP, Farm and Battle added; Royal removed | patch note 8.0.0 (new premiums, Royal no longer sold); which ones: C |
| 21 Aug 2024 | 9.5.0 | Craft added | patch note 9.5.0 |

The Royal price of 3350 comes from a search-result summary of https://shop.riseonlineworld.com/bundles, with no capture date.

## 6. Open

1. The duration of Craft Premium from an official source (the others: section "Duration").
2. The open conflicts in section 4 (rows 3 and 5; rows 1 and 2 are decided by K189). Each needs an observation on the official server.
3. What the client receives after a Complete purchase.
