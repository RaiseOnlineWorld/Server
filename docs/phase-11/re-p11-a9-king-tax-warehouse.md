# A9 — King events (RE-2.4) + warehouse slots (RE-2.3): what the client data/BP holds

**Build:** 2026-12-23. **Method:** SDK header structs + BP kismet constants of `KingWD` and
`ClanWareHouse` + the phase-9 socket catalog. No debugger.

## RE-2.4 — King events: per-kind prices, min/max rates, send_gold_limit

The king UI (`KingWD`) talks to the social server over the `kingdom` / `kingdom-system` socket (the
`is_king` / `king_current` / `king_list` replies; c2s `kingdom` with `action` =
current/next/applicant/kingdoms/titles/logs/buffs/**options**/join/vote/manage). The treasury/tax/
send-gold operations ride the `options` + `manage(do=…)` payloads. The constants baked into `KingWD`
expose the exact keys:

- **`min_tax`, `max_tax`** — the allowed **tax-rate range** the client enforces on the king's tax.
- **`send_gold_limit`** — the **cap on the king's send-gold** action.
- `notice_limit`, `notice_time`, `notice_message` — the king-notice constraints.
- `min_value`, `max_value` — generic bound pair echoed with the option.
- display: `"Lunaskar King: <Gold_1>{1}</>"`, `"Protean King: <Gold_1>{1}</>"`, `is_king`,
  `UI.Data.King.ClanKingList`, `UI.Data.King.IsKing`.

**Per-kind prices (the tax split):** SDK `KingSystemTaxInfo` = `{ TotalTaxPrice, RepairTaxPrice,
GateTaxPrice, NpcBuyTaxPrice }` (int64 each) — the king's tax income broken out by kind: NPC repair,
gate use, and NPC purchases. The current **rate** is `KingDetails.TaxValue` (int) per nation
(`KingSystemInfo` = Lunaskar/Protean `KingDetails{CharacterId, TaxValue}`).

So the client **holds the keys and enforces the ranges** (`min_tax`/`max_tax`/`send_gold_limit`), and
knows the per-kind tax buckets (repair/gate/npc-buy) and the current `TaxValue`; the **numeric values**
of min_tax/max_tax/send_gold_limit are delivered by the server `options` reply at runtime (not baked
into the client). Court-title bonuses are `KingSystemTitleBonusKeyValueInfoDB.TitleBonuses`
(`ExtraBonusInfo{Tag, Value, IsPercent}`).

## RE-2.3 — Warehouse "Item slot +N on base of 6"

The clan warehouse (`ClanWareHouse`) BP holds only three payload keys: `resource_id`,
`resource_quantity` (the materials, read with `all`), and **`warehouse_slot`** = "how many kinds the
warehouse holds" (phase-9 catalog `warehouse_reply`/`get-warehouse`). There is **no `6` base-slot
constant and no `+N` expansion constant in the client BP** — the client simply renders
`warehouse_slot` kinds as the server reports them. So the "base of 6, +N" rule is **server config**,
not client data: the client holds the per-request `warehouse_slot` count (and the material id/qty
pairs), nothing more.

## Answer
- King (RE-2.4): client holds `min_tax`/`max_tax` (rate bounds) + `send_gold_limit` + notice limits as
  enforced keys; per-kind tax = `KingSystemTaxInfo` (Total/Repair/Gate/NpcBuy); rate = `TaxValue` per
  nation. The actual bound values come from the server `options` reply.
- Warehouse (RE-2.3): client holds `warehouse_slot` (kind count, server-provided) + `resource_id`/
  `resource_quantity`; the base-6 and +N expansion are server config, not in the client.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
