# RE-5.8 complete (Arcstone kind-192 + cost/level) and B1 (CDW MinTaxPercent)

**Build:** 2026-12-23 / live client 3794 (local dev). **Method:** dumper re-anchor (MMOUtility
UFunctions → code_addr) + Ghidra decompile + live read. Read-only. Completes db581ff8c.

## RE-5.8 — Arcstone accept test and the cost's level read (native, now decompiled)

Re-anchored via dumper: `MMOUtility:isUpgradeableRuneStone` → body `FUN_1457ee4d0`;
`MMOUtility:getJewelryUpgradeCost` → body `FUN_1457ed590`.

**Accept test (kind 192 confirmed):** `isUpgradeableRuneStone` returns
`*(char*)(item + 0x34) == 0xC0` — i.e. the item is accepted iff its **Kind byte == 192 (0xC0)**.
So yes, AccessoryUprageUI accepts an Arcstone exactly when its item Kind is **192**.

**getJewelryUpgradeCost — what it reads as the "level":**
- For the Arcstone/coin item ids `0x1e49c161..0x1e49c166` (508210001–508210006): the cost is
  **`(level % 100 + 1) * 100000`**, where `level` is the passed-in value (param_4) — i.e. the cost
  scales linearly with the Arcstone's **level** (level 1→200k … capped by `%100`).
- For a jewelry accessory being upgraded: it reads the item's **grade** byte `item+0xDC`
  (`0x02` = Epic, `0x03` = Unique, plus `0x22`/`0x25`/`0x28` tiers) and an **upgrade-step index**
  0–5 from `FUN_1457ebae0`, indexing a gold-cost table (e.g. Epic: 2M/8M/32M/… ; Unique:
  10M/40M/100M/200M/400M ; higher tiers up to 500M). A lucky-charm/scroll bool (param_3) collapses
  the gold cost to the small Arcstone price (100k/200k/400k) or 0.

So the Arcstone's **level** drives its own cost as `(level%100+1)×100k`; when an Arcstone upgrades a
jewelry item, the jewelry's **grade+step** drive the gold cost, reduced by the lucky-charm flag.

## B1 — CDWOptions.MinTaxPercent (live)

`SocialGameState_C.CDWOptions` (struct @ +3896) live:
`{ MinTaxPercent=0, MaxTaxPercent=0, MaxTaxGoldBalanceValue=0, OwnerClanId=-1,
OwnerClanAllianceID=-1, TaxGoldBalance=0 }`.

So **MinTaxPercent = 0** right now because the castle is **unowned** (`OwnerClanId = -1`). The
min/max tax percents and the gold-balance cap are the castle-war tax window's bounds, set when a clan
owns the castle (both 0 while unowned). The struct members (MinTaxPercent, MaxTaxPercent,
MaxTaxGoldBalanceValue, OwnerClanId, OwnerClanAllianceID, TaxGoldBalance) are the CDW tax config the
client holds.

## B2 note

The in-world character is unchanged from the earlier read (m_sMaxWeight 8420, bonus 720 → base 7700
at STR 60 / level 80), so it does not separate `55×(STR+level)` from `50×STR+50×level+700` — both
still give 7700. A second **distinct** (STR, level) — a different character or a respec/level change —
is still needed to decide; `55×(STR+level)` remains the simpler exact fit (see re-p11-re34).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
