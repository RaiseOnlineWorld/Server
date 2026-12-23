# Magic-loot timing — why the official loot box "opens a little later" (looter worn on both)

The user confirmed the **Magical Looter was worn on the official server too**, so the looter-vs-manual explanation is out. Measured on the common capture clock (`phase3-official-20261212-173003...pcapng`, tshark frame times).

## What stands (solid)
- **death → `DropBox_C` channel open: median 31–32 ms** (clean cluster 15–36 ms, n≈23; see RE-live-results.md). The box channel opens on the client's connection within ~a net tick of the `DeathNotify`. Because this IS the open of the box channel on the client, **the box is already relevant to the client that fast — "becomes net-relevant later" is NOT the gap.**
- **`DropBox_C` client Blueprint, Magic-Hand (Magical Looter) branch has NO timer.** ReceiveTick: `IsDedicatedServer? → skip` (the reveal/loot tick is client-only), then `IsValid(LocalPlayer)` → `IsHideLoot?` (ownership) → **`Is Magic Hand`** → `MagicOpen?` → when not yet looted: `VSize(box − player)`, and **if distance ≤ 2000 uu → `BI_TyLooatMagic(self)` → `MagicOpen = true`** (fires once per box). No `GetRealTimeSeconds`/`OpenTime`/`BI_GetBoxTime`/box-age/death-state gate on the magic path. (Those `≤300 uu` + `BI_GetBoxTime` + `OpenTime = now+3` gates are on the **manual** F-key path only.) `BI_TyLooatMagic`/`BI_GetBoxTime` are native (no BP body, no name string).

## Corrections — three earlier claims RETRACTED (per peer)
An earlier version of this note mis-identified the records; corrected here:
1. **`UpdateInventoryNativeRobItemClinet` is NOT loot.** Per `formulas-progression-loot.md §5.6` ("the RobItem* family is not loot") and this repo's own kind-255 note, the RobItem family reports items **used up** (arrows, potions, kind-255 uses), not loot received. So the 77 RobItem records and their ~4131 ms median say **nothing** about loot timing. Retracted.
2. **TCP opcode 0x29 is NOT the loot request — it is `equip_item`** (`catalog/tcp/opcodes/inventory.toml`: id 0x29, sub 0x00 `send_unequip_item`, sub 0x01 `send_equip_item`). So the ~83 ms c2s→s2c round-trip measured on 0x29 is an **equip** latency, not a loot latency. Retracted. (The loot calls we know are UDP: `TryToLootBox`, `LootItem`, `TyLooatMagic`.)
3. **"Becomes net-relevant later" cannot be the gap** (see "What stands": the measured box times ARE the client-side channel opens, 15–36 ms after death). Also the 117 `DropBox` opens vs 37 deaths may be **other players' kills nearby**, not relevancy re-opens of the same box — so no conclusion is drawn from that ratio. Retracted.

## The real loot records (reported, but this capture can't isolate the magic path)
The actual loot s2c records are in `udp-loot.jsonl`: `ClientReceiveLoot` (5), `OpenLootContainer` (38, the manual box UI), `DropItemSucces` (21). Nearest-after-box deltas (loose matching, uncontrolled grind — the player moves between boxes, so these are NOT a per-box delay):
- box → `ClientReceiveLoot`: n=5, 1818 / 2134 / 2232 / 4838 / 5194 ms (median 2232).
- box → `OpenLootContainer`: n=28, median 1050 ms.
- box → `DropItemSucces`: n=21, median 1917 ms.
These are too few / too loosely matched (`ClientReceiveLoot` n=5) to claim a magic-loot delay. **This session is not a controlled looter test**, so box→magic-loot cannot be cleanly separated here.

## Open question → the 23 December official recording (hand to the recording list)
To settle whether the official magic-loot has a real gap and where it is, the 23 Dec official capture needs a **looter segment**. Steps for the user, in order:
1. **Equip the Magical Looter.** Stand still in a field spot with a steady mob spawn (e.g. Dorion Mountain Harpie).
2. **Kill ~20 mobs one at a time, standing still** (do not walk to the boxes — let the looter pull them), pausing ~1–2 s between kills so each kill's records are cleanly separable.
3. **Unequip the Magical Looter**, then **kill ~10 more** the same way (manual, standing still) for the baseline.
Capture (decoded from the pcap): per kill — the **`DeathNotify`** frame, the **`DropBox_C` channel open** frame, the **c2s `TyLooatMagic`** (UDP) request frame, and the **`ClientReceiveLoot`** frame. Then separate: death→box, box→c2s `TyLooatMagic` (does the looter wait?), c2s→s2c (server), and compare looter-on vs looter-off.

**Guidance so far:** death→box is immediate (~31 ms) and the client Magic-Hand BP path has no timer; no record here shows the server delaying loot. Whether a real gap exists, and whether it is the looter cadence or the server, is the open item for the 23 Dec recording. Do not add a server-side loot delay on the strength of this capture.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
