# C-6 / P9-132 — client text of the king-title bonuses (2026-12-25)

**Question:** is there any client text of the king-title bonuses (KingWD tooltips, title
widget strings)? **Answer: the bonuses are pure data (`ExternalTitleBonuses`), rendered as
numeric stat lines via the shared stat-bonus labels; `KingWD` carries king *management*
text, not per-title bonus descriptions.** No player data.

## The titles — EExternalTitleTag (15 titles)

`EExternalTitleTag` (live enum): `None 0, KingTitle_King 1, Queen 2, Prince 3, General 4,
Warlord 5, Archmage 6, Healer 7, Guard_Captain 8, Bounty_Hunter 9, Gatherer 10, Crafter 11,
Gambler 12, Trader 13, Greedy 14, Scholar 15`. So one King plus 14 appointed court roles.

## The bonus payload — ExternalTitleBonuses (data, not text)

Each title's bonus is an `ExternalTitleBonuses` struct keyed by `TitleTag`
(EExternalTitleTag), delivered to the client as `ClientExternalBonusInfo{NewKingBonus:
ExternalTitleBonuses}` (see `re-protocol-stubs-batch.md`). It is a full `ExtraBonusInfo`
stat block — Str/Dex/Hp/Int/Mp, MaxHP/MaxMP, WeightBonus, PhysicalAP/PhysicalDefense,
per-class AgainstWarrior/Rogue/Mage/Priest/AllMonsters AP & Def, Fire/Cold/Light/Magic/
Disease/Poison resistances, Fire/Ice/Lightning/Poison damage, HealingBooster,
BattlePointBonus, Gathering/Crafting/XP bonuses, GoldBonus (each `ExtraBonusInfo` = a
value + how it applies). There is **no descriptive text field** in the struct — the bonus
is numeric.

## KingWD widget text = king management, not bonus tooltips

Decompiling `KingWD` (`/Game/MMO/Blueprints/UserInterface/King/KingWD`): its text strings
are the **king's governance panel**, e.g. "Kingdom Logs", "Kingdom Overview", "Past Kings",
"Lunaskar King: {gold}", "Protean King: {gold}", tax-range setting ("You can set a tax in
this range of values. Min: …", "Limit you can send total … Gold: {n}"). None of these are
per-title bonus descriptions.

## Conclusion

The client has **no bespoke per-title bonus prose**. The king-title bonuses are shown as
numeric stat lines built from the `ExternalTitleBonuses` / `ExtraBonusInfo` fields using the
game's **shared stat-bonus labels** (the same Str / Dex / PhysicalAP / resistance / XP /
Gold labels used for any gear/buff bonus) — so Phase 6/the node server only needs to send
the `ExternalTitleBonuses` values per `TitleTag`; the client already knows how to render
each stat line. The king-title *names* are the `EExternalTitleTag` enum above; the only
king-specific client text is governance (tax / logs / overview / past kings) in `KingWD`.

**Method:** live `EExternalTitleTag` enum; SDK `ExternalTitleBonuses` struct; cue4parse
Kismet of `KingWD`. No player data, no addresses, no keys.
