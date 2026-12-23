# A2 — items: which questions are data vs Blueprint/native (2026-12-23)

A2 asks which of the 11 item questions are Blueprint-shaped. Classification + the data bits
answerable from the decrypted DB (ITEMBASE: cols Num/Ext/strName/strDesc/IconID/TextureID/
Kind/Race/Slot/Class/…).

## Data (answerable from ITEMBASE) [verified]
* **Arrows / quiver**: `391010000` "Arrow" and `391020000` "Arrow Pack" — both **Kind 120**
  (the arrow/ammo kind, only 2 items). The "quiver check" is the client verifying it holds a
  Kind-120 arrow item (391010000, and the specific 391010101 noted in A1-Q4) before a bow/fly
  skill — see FlySkillConsume (A1-Q4; native/BP, below).
* **Pet items**: the range `508149410..508149460` is **not present in ITEMBASE** (0 rows). The
  nearby real items are `508149000` "Rhinosaur" (Kind 22 = mount/pet) and `508150000`
  "RuneBases" (Kind 97). So those pet-item ids are either a different sub-table (pet variants
  are CharacterAnimals entries keyed by ItemId, see B8) or the range is approximate — the base
  pet/mount items live in ITEMBASE Kind 22. (If the peer has exact ids, they resolve against
  ITEMBASE Num / the CharacterAnimals pet records.)
* Item Kinds seen: 120 arrows, 22 mount/pet, 97 runes/runebases, 95/97/98/110 large consumable/
  misc groups, 150-157 gathering-tool kinds (ties to A5).

## Blueprint / native (NOT data — binary BP, this pass memory-blocked)
* **item use dialog** (the confirm/qty window on use) — a UMG widget graph.
* **ReqLevel check in the window** (does the client grey-out / block use below ReqLevel) —
  client-side UI/BP check against ITEMBASE level fields; the authoritative check is server-side.
* **quiver check in FlySkillConsume** (does the client count arrows 391010101 itself) — a
  native MMO_Native_Player path (A1-Q4). The item data (Kind 120, 391010000) is above; whether
  the client pre-checks the count is the native body (reachable once analysis settles / live).
These three are the "Blueprint-shaped" ones in A2; the rest reduce to ITEMBASE data + the
server authority.

Evidence: decrypted DB ITEMBASE. Item names/ids/kinds are game data; no network addresses /
player data / keys.
