# RE-2.1 — Clan cape window "Gold: N" is the cape's price, not the clan balance

**Build:** 2026-12-23 (live client 3794). **Method:** offline BP kismet of `Cape_Wd` + catalog
socketio (`clan-capes` / `capes_reply`). No client.

## Question

The clan cape window shows "Gold: 200,000,000" on a cape (9 of 87 cape rows carry a price). Is
that the cape's **price** or the clan's **balance**?

## Finding

The cape list is served by the `clan-capes` socket.io event; the reply `capes_reply` (fixed
`capes`) carries per cape: **`{cape_id, type (gold|experience|bp|cash), price, status (0 hides)}`**
(catalog `socketio/events.toml`).

`Cape_Wd_C` (`MMO/Blueprints/UserInterface/Cape/Cape_Wd`) fills each row in its ubergraph (entry
`CapeInitCapeList(JsonObject)`). Per `results[]` entry it reads:

- `cape_id` (number), `grade`, `status` (number; `status == 0` hides the cape),
- **`type`** (string) — compared against `gold` / `experience` / `cash` / `bp`,
- **`price`** (string) — the cape's cost.

Right after reading `price` and branching on `type`, the graph emits the currency **label literals
`Gold` / `Experience` / `Bp` / `Rc`** and formats `<price>` next to the matching label. So the
window renders **`<price> <currency>`** where the currency word is chosen by the cape's `type`
(`gold`→"Gold", `experience`→"Experience", `bp`→"Bp", `cash`→"Rc" = Rise Cash). Nothing in this
path reads the clan's gold/`total_cash`/balance to produce that number.

## Answer

"Gold: 200,000,000" is the **cape's price** — the per-cape `price` from `capes_reply`, shown with
the currency word for its `type` (gold here). It is **not** the clan's gold balance. The "9 of 87"
split is exactly the capes whose `capes_reply` entry carries a non-empty `price` (purchasable);
the rest are free/earned (no price / `status`-gated).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
