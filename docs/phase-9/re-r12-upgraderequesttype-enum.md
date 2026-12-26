# R12 (P9-301) — EUpgradeRequestType: names vs. the anvil's inverted usage (2026-12-25, corrected)

Research-A R12. **Correction to my first pass:** I wrongly called the catalog's "1 Confirm / 2 Preview" an
error. The peer's play-verified anvil reading is right — the anvil window **inverts** the enum names on the
wire. From the 17.0.0 client object dump (enum) + the `AnvilUprageUI_C` ubergraph + the peer's offset/play
evidence. No player data.

## Two separate facts — don't conflate them
1. **The enum definition** (client object dump): `EUpgradeRequestType = { None 0, PreviewNextItem 1, UpgradeItem
   2, _MAX 3 }` — dump: `"PreviewNextItem","value":1`, `"UpgradeItem","value":2`. The *names* are fixed.
2. **What each upgrade window puts on the wire** does **not** follow those names uniformly:
   - **Anvil** (`AnvilUprageUI_C` → `ServerUprageItemBp`): the ubergraph (obj 287) has **both** `UprageType ← 1`
     and `UprageType ← 2`, and two functions **`UprageItem`** (the upgrade/Confirm path) and
     **`UprageItemPreview`** (the preview path). Per the peer's offsets + play: **Confirm (do the upgrade) writes
     `UprageType = 1`** (0x139E) and **Preview writes `UprageType = 2`** (0x1132) — i.e. **inverted vs the enum
     names**. This is play-verified (K309 +9 / grade announcements seen when upgrading with Confirm→1).
   - **Accessory** (`AccessoryUprageUI_C`): matches the names — **Confirm → 2** (UpgradeItem, 0x15E5),
     **Preview → 1** (PreviewNextItem, 0x1669).

## Conclusion (retraction)
**The catalog is NOT wrong.** Its `ServerUprageItemBp.TypeValue` note "1 = Confirm, 2 = Preview" correctly
describes the **anvil's** on-wire values (play-verified). The enum *names* (1 PreviewNextItem / 2 UpgradeItem)
are real, but the **anvil sends them inverted**, so for the anvil path `1 = do the upgrade (Confirm)` and
`2 = preview`. The accessory path follows the names. ⇒ keep **P9-301's register row at "1 Confirm / 2 Preview"
for the anvil** (backed by play); note that the *enum names* describe the accessory path. The two windows use
the same enum with opposite value→action mappings, so the server's anvil handler must read `1` as the upgrade
and `2` as the preview — a per-window inversion, not a catalog or enum error. My earlier "catalog is wrong"
statement is **withdrawn**.

---
Row: R12 / P9-301 — enum names {1 PreviewNextItem, 2 UpgradeItem} are correct, but the ANVIL window inverts them
on the wire (Confirm→1, Preview→2; play-verified, offsets 0x139E/0x1132), so the catalog's "1 Confirm / 2 Preview"
is RIGHT for the anvil; the accessory window matches the names (Confirm→2, Preview→1). Keep P9-301 as 1 Confirm /
2 Preview (anvil). Evidence: client object dump + AnvilUprageUI_C/AccessoryUprageUI_C ubergraphs + peer play
evidence. Game data only; no player data, no network addresses, no keys.
