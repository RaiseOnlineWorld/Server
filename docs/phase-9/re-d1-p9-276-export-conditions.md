# D-1 / P9-276 — does the Export-Character "Conditions" panel name a wait between exports? (2026-12-25)

**Question:** does the Export-Character "Conditions" panel (NFT_WD / NftCharacherInfo)
name a wait between exports/transfers? **Answer: No. The client export UI names no wait /
cooldown / time-between-exports; its only condition text is a same-character block.** No
player data.

## Evidence (cue4parse Kismet)

The character-export UI assets under `/Game/MMO/Blueprints/UserInterface/NFTScroll/`:

- **`NftCharacherInfo`** (the main export widget, 1162 functions) — its only user-facing
  strings are **`"EXPORT"`** and **`"You cannot export the character you're on."`**. A scan
  for wait / cooldown / hour / day / time / "once" / "per" / limit / remaining / transfer
  text returns **nothing** beyond those two.
- **`NFTRequirements`** and **`NftCharacterDetay`** (the "Conditions"/requirements and
  detail panels) carry **no text string constants at all** in their bytecode — they are
  layout/visual widgets populated from data, not from inline strings, and in particular hold
  no wait-time or cooldown string.

## Conclusion

The client **does not** display a wait/cooldown between character exports or transfers. The
only export condition surfaced client-side is that you cannot export the character you are
currently logged in on (`"You cannot export the character you're on."`). Any time-based
restriction between exports/transfers (if one exists) is **server-side** and is not named in
the client's Conditions panel — the panel would show only whatever the server returns, and
the shipped widget has no bespoke "wait N hours/days" text.

**Method:** cue4parse Kismet of `NftCharacherInfo`, `NFTRequirements`, `NftCharacterDetay`;
full string-constant scan. No player data, no addresses, no keys.
