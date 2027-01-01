# P11-029 — Market/pazar flow sweep (capture mining)

**Date:** 2026-12-30 · **Scope:** find the four still-missing MARKET flows in the pcap captures.
Already-settled flows (plain pazar purchase, "click on a figure"/view, "not enough gold") were **not** re-done.

Redaction: real server IPs and LAN IPs → `<ip>`; player/char names → `<char>`; player/seller ids → `<pid>`.

---

## TL;DR verdicts

| # | Flow | Verdict | Evidence |
|---|------|---------|----------|
| a | HIRED merchant (type 1) | **PARTIAL → needs new recording** for *type 1* | Hired/offline-merchant proxy is captured, but only `PazarType` 2 (SellPazar) & 3 (BuyPazar); **type 1 (EPazarOpType::Normal) never seen**, and the dedicated hire-purchase RPC `ServerBuyPazarKurNative#148` is absent from every capture. |
| b | OWN stall set up **and taken down** | **PARTIAL → take-down needs new recording** | Set-up is captured (`ServerPazarKurNativeV2#155`, multiple captures) but **always offline** (`IsOfflinePazar=1`); an online personal stall (`IsOffline=0`) and the **take-down `ServerOflinePazarClose#167` are absent from every capture**. |
| c | Own order taken back (one, then all) | **NOT present → needs new recording** | `AuctionHouse_Remove_BuyPazar_Items#69` / `AuctionHouse_Remove_Items#70` absent from every capture. (Recoverable on zone-UDP — see note.) |
| d | Goods given to a buy order | **NOT present → needs new recording** | `AuctionHouse_Give_Items#68` absent from every capture. (Recoverable on zone-UDP — see note.) |

---

## Important method correction (read this)

The task brief said the player pazar "rides the custom zone-TCP, opcodes ~0x6x". **That is not where these flows live.**
Decoding the zone-TCP of every real-server capture with `scripts/decode-official-session.js` shows the TCP opcode set is
`0x02/0x03/0x04/0x12/0x18/0x19/0x23/0x27/0x29/0x35/0x78/0x80…` — **no 0x6x family at all**. (The only `0x6x`
frames anywhere in `logs/decoded/` are leftovers from an unrelated Dec-12 decode of a `<ip>:22000` UDP-dropinfo
proxy run.)

The **player market / pazar / auction-house actions ride the UE5.8 net-connection over zone-UDP** (TCP port `270xx` ↔ UDP
port `70xx` = TCP−20000), as `ModularPlayerCharacter_C` / `MerchantProxyLite_C` / `SocialSystemComponent_C` **RPCs and
replicated properties**, exactly like every other gameplay action (per the repo's own note "world gameplay rides the UE
netcode, capture wins"). They are decoded with the project's UE5.8 bunch model + rpc_walker, **not** the TCP opcode decoder.

Only the **auction order-LIST display** ("My Orders" panel contents) is Socket.IO/TLS (`<ip>:2097`), via the
`pazarMessage {data,opType,PazarType}` event (docs/phase-2/official-session.md §S3.4) — that payload is not recoverable
from the pcap. The **action RPCs** (buy/give/remove/kur) are UDP and *are* recoverable; proof below.

### Tooling (idempotent scripts, POC repo)
- `scripts/extract_zone_udp_datagrams.js <pcap> <serverip> <udpport> <out.jsonl>` — tshark → `{dir,hex,frame,t}` jsonl.
- `scripts/decode_udp_rpcs_bidir.js <datagrams.jsonl> [classRegex]` — learns channel→class from the s2c `client_bunch_model`,
  then walks **both directions** with `rpc_walker` (resolves sub-objects such as `SocialSystemComponent_C`), printing the
  RPC tally and, for the filter, every hit with FClassNetCache index + decoded params + pcap frame.
- `scripts/decode_live_udp_session.js <datagrams.jsonl> --json …` — s2c replicated-property / RPC event stream (used here
  for `MerchantProxyLite_C.PazarType` + `PazarPreviewItem`).

---

## Captures examined (zone endpoints decoded)

| Capture | Zone UDP decoded | Pazar content |
|---|---|---|
| `session2-game.pcapng` (Dec-10 S2) | `<ip>:7000/7001` (Dorion 1/2), `<ip>:2000` (Lunaskar) | hired-merchant proxies only (types 2/3), `UpdatePazarPreview` |
| `official-20261225-180854_…pcapng` | `<ip>:7000` (Dorion) | **richest**: own offline stall set-up, buy ok/fail, proxies |
| `official-session-20261226-021003_…pcapng` | `<ip>:7000`, `<ip>:7003` | own offline stall set-up ×2 channels |
| `official-drops-20261225-185119_…pcapng` | `<ip>:18501` | own offline stall set-up |
| `official-drop-all-MERGED.pcapng` | `<ip>:7000` | own offline stall set-up, many `AskServerIfPazarCreationAllowed` |
| `proxy-20261206-195717_…pcapng` | `<ip>:7000`, `<ip>:7000` (Dorion) | **auction-house BUY** (`AuctionHouse_Buy_Items#67`), own stall set-up |
| `session1-game.pcapng`, `official-session-cont-…pcapng` | `<ip>:7000/7001`, `<ip>:3000` | no pazar actions |
| `proxy-20261210-214036_…pcapng` | — | full-proxy loopback only; no real zone traffic present |

EPazarOpType (docs/protocol/enums.md): **0 Offline, 1 Normal, 2 SellPazar, 3 BuyPazar.**

---

## Flow (a) — HIRED merchant (type 1)

**What it is on the wire:** a hired (offline) shop is the `MerchantProxyLite_C` actor that stands in town for an offline
seller. It **replicates** `{PlayerID, PlayerName(<char>), PlayerRace, PazarType(EPazarOpType), PazarPreviewItem[]}` and
multicasts `MerchantProxyLite_C.UpdatePazarPreview#15`. Creating one is the hire-purchase RPC
`ServerBuyPazarKurNative#148` (`network-architecture.md`: *"Pazar kur satın alma"*).

**What the captures contain:**
- The hired-merchant proxy actor is captured **abundantly** with a cleanly decoded item list, e.g. `official-25`
  `MerchantProxyLite_C` properties: `PazarType=2`, `PazarPreviewItem.arrayNum=3`, element `ItemId=330160256, Duration=1,
  Ruin.Slot1…` (+ `PlayerID=<pid>`, `PlayerName=<char>`). `UpdatePazarPreview#15` multicasts seen e.g. `official-25`
  s2c **frame 69298 / 73453 / 80377 / 80444 / 82593** (ch 170/167/253/60…); `session2-game` s2c **frame 5059 / 5268**.
- **`PazarType` across every capture is only 2 (SellPazar) or 3 (BuyPazar)** — histograms: official-25 `{2:1343,3:92}`,
  official-26 `{2:364,3:24}`, drop-all `{2:414,3:45}`, session2 `{2,3}`. **`PazarType=1` (Normal) never appears.**
- `ServerBuyPazarKurNative#148` — **absent from every capture decoded.**

**Verdict:** the hired-merchant *mechanics/preview* are fully captured, but a **type-1 (Normal) merchant** and the dedicated
**hire-purchase RPC #148** are **not in any capture → needs a new recording** of hiring a merchant (ideally a Normal-type
one) on zone-UDP. (The field-level `PazarPreviewItem`/`newPazarItemler` array element is still the known unresolved "?"
inner-type gap — a hire recording would also finally give its c2s bytes.)

## Flow (b) — OWN merchant stall set up and taken down

**What it is on the wire:** set up = `ModularPlayerCharacter_C.ServerPazarKurNativeV2#155(IsOffline, newPazarItemler[])`
(preceded by `AskServerIfPazarCreationAllowed#260`, and accompanied c2s by `SetPazarPlayerClinet#307(TargetPazarItemler,
IsOfflinePazar)`); take-down = `SocialSystemComponent_C.ServerOflinePazarClose#167` (unreliable, no params).

**What the captures contain — SET-UP (present):**
`ServerPazarKurNativeV2#155` on the player's own channel:

| Capture | c2s frame (own chan) |
|---|---|
| official-25 (`<ip>:7000`) | **65692** (ch 9) |
| official-26 (`<ip>:7000`) | **10036** (ch 39) |
| official-26 (`<ip>:7003`) | **4235** (ch 114) |
| official-drops-25 (`<ip>:18501`) | **92397** (ch 29) |
| drop-all (`<ip>:7000`) | **191** (ch 28) |
| proxy-06 (`<ip>:7000`) | **64553** (ch 57), preceded by `AskServerIfPazarCreationAllowed#260` frame **63615** |

Each set-up is immediately followed c2s by `SetPazarPlayerClinet#307 {TargetPazarItemler:null, **IsOfflinePazar:1**}` ×4–5
(e.g. official-25 frames 65692/65980/66200). **`IsOfflinePazar` is `1` in 100% of occurrences across all captures** —
i.e. every captured own stall is an **offline** stall; **no online/personal stall (`IsOffline=0`) was ever recorded.**

**What the captures LACK — TAKE-DOWN (absent):**
`ServerOflinePazarClose#167` is **not present in any capture** (checked with sub-object resolution on
`SocialSystemComponent_C`, which does resolve other social RPCs in the same streams). The s2c `PazarItemlerBitti#292` /
`PazarItemCekilldi#291` seen afterwards are *item-sold-out / item-withdrawn* broadcasts on other players' channels, **not**
the owner's close.

**Verdict:** set-up is settled (offline variant); the **take-down (`#167`) and an online personal stall (`IsOffline=0`)
are missing → needs a new recording** that explicitly closes an own stall (and sets up an online one).

## Flow (c) — own order taken back (one, then all)

**What it is on the wire:** `ModularPlayerCharacter_C.AuctionHouse_Remove_BuyPazar_Items#69(RemovedItem:InventorySlotInfo)`
(cancel a single buy order) and `AuctionHouse_Remove_Items#70(RemovedItem)` (remove listing / bulk). Both exist on
`ModularPlayerCharacter_C` and on `NPC_C` (the auctioneer).

**What the captures contain:** **nothing** — `#69` and `#70` have **zero occurrences in every capture decoded** (both
directions, player and NPC channels).

**Verdict: not present in any capture → needs a new recording.** Recoverable on zone-UDP — see the note below.

## Flow (d) — goods given to a buy order

**What it is on the wire:** `ModularPlayerCharacter_C.AuctionHouse_Give_Items#68(RequesterId:i32, Adet:i32,
ItemToSell:PazarSlotInfo)` — handing goods to fulfil someone's buy order.

**What the captures contain:** **nothing** — `#68` has **zero occurrences in every capture decoded.**

**Verdict: not present in any capture → needs a new recording.** Recoverable on zone-UDP — see the note below.

---

## Note: (c)/(d) are zone-UDP-recoverable, not TLS-blocked

The sibling `AuctionHouse_Buy_Items#67` **was** captured and decoded **byte-clean over zone-UDP** in `proxy-06`
(`<ip>:7000`, c2s **frame 43284**, ch 57):
`{SellerId:<pid>, Adet:1, ItemToBuy:{Price:995, Items:{ItemNum:650011100, Amount:329, SlotNumber:8, Duration:0,
RemainingRentalTime:0, ExpirationTime:0, Ruin:{…}}}}`, with s2c `ClientRefreshAuctionHouse#103 {}` reply frame **43330**.

Because the whole `AuctionHouse_*` family is UE RPC on `ModularPlayerCharacter_C`/`NPC_C`, flows (c) and (d) will be captured
by an ordinary **zone-UDP** recording of the action — they are **not** Socket.IO-only. The Socket.IO/TLS limitation
(official-session.md §S3.4) applies only to the **order-list display** (`pazarMessage.data`), not to the give/remove
*actions*. So (c)/(d) are "needs a new recording" of the action on zone-UDP, not "unrecoverable (TLS)".

## Suggested single recording to close all four
One zone-UDP capture in a Dorion channel where the character: (1) hires a **Normal/type-1** merchant (`#148`); (2) opens an
**online** personal stall then closes it (`ServerPazarKurNative#154/V2#155 IsOffline=0`, then `ServerOflinePazarClose#167`);
(3) posts a buy order, then removes one order and then all (`#69`, `#70`); (4) gives goods to another player's buy order
(`#68`). All four ride the UE netcode on `<ip>:70xx` and decode with the two scripts above.
