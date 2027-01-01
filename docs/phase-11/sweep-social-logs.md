# Phase-11 sweep: decrypted social socket.io logs (auction / clan / chat)

Source: `C:\riseonlinepoc\logs\pcap\{auction,clan,chat}-*.jsonl` (prototype proxy, decrypted
socket.io plaintext; the pcaps themselves carry only TLS so they are useless for this).
Directory **exists and is populated** (empty 0-byte files are per-session stubs and are skipped).

Record envelope: `{"ts":<ms>,"dir":"c2s|s2c","sid":"<socket id>","ev":"<event>","args":[...]}`.

Event inventory mined (non-empty files only):
- **auction**: `pazarMessage` (c2s 21 / s2c 9), `pazarItems` (c2s 5) — 35 records total.
- **clan**: `message` (s2c), `lucky-message` (s2c), `get-server`/`clan-symbol`/`teleport-event`/
  `buffs`/`lucky`/`get-members`/`friends`/`buy-market-blacklist`/`update-member`/`quit-clan` (c2s),
  `notice-message`/`shout-iteminfo`/`shout-monsterinfo` (s2c) — 1251 records.
- **chat**: `chatMessage` (s2c 704 / c2s 15), `pmBlock` (c2s 44), `ClientRegistration` (c2s 23) — 786 records.

Redaction: actual IPs, character/player names, clan names, `session_key`, and auth `hash`
are redacted to `<ip>`/`<char>`/`<clan>`/`<token>`/`<id>`. Protocol constants
(`MessageType`, `PazarType`, etc.) are kept verbatim — they are the payload we want.

---

## P11-029 market (socket part) — **mostly NOT present → needs recording**

**File group:** `auction-*.jsonl` (non-empty: `-1796576241419`, `-1796576528619`,
`-1796924194579`, `-1796929672037`).

What the auction logs **do** contain is only the **read/browse** envelope:

- Open a player's personal stall (right-click a player):
  `c2s pazarMessage [{"MessageType":1,"PazarType":2,"RightClickedPlayerId":<id>,"ZoneId":7000}]`
  (`RightClickedPlayerId:0` = open the general market with no specific player).
- Request the full market list (auction-house / "all items"):
  `c2s pazarMessage [{"MessageType":1,"PazarType":1,"ZoneId":<zone>}]`
- Authenticated item fetch that accompanies a browse:
  `c2s pazarItems [{"character_id":"<id>","hash":"<token>","session_key":"<token>"}]`
- Server replies, one per `PazarType`:
  `s2c pazarMessage [{"data":[{"PlayerID":<id>,"ZoneID":<zone>,"MerchantInfo":"<stringified JSON>"}],...}]`
  where `MerchantInfo` decodes to `{"pazarItemler":[{"price":"<gold>","items":{"itemNum",...,"ruin":{slot1..}},...}]}`;
  and `s2c pazarMessage [{"data":[...],"opType":"GetAllItems","PazarType":1}]` for the list form.
- Close the stall/market panel: `c2s pazarMessage [{"MessageType":0}]`.
- A live decrement was captured (amount 27 → 26 in a follow-up `s2c pazarMessage`), i.e. someone
  else bought while browsing — but no c2s buy/sell from the observation account.

The three specific P11-029 socket actions are **absent**:
- **"My Orders" taken back (one, then all)** — no withdraw/cancel event; no `order`/`emir` event name
  exists anywhere in the logs (keyword scan: 0 hits).
- **Goods given to a buy order (fulfil a buy order)** — not present; no sell-into-order event.
- **Hired merchant (type 1) click** — only `PazarType:1`/`2` *browse* opens were captured; no
  merchant-hire/placement management event (`hire` keyword: 0 hits; "merchant" hits are all the
  `MerchantInfo` browse field, not a hire action).

**Verdict:** carrier events are `pazarMessage`/`pazarItems`, but the buy-order management and
merchant-hire write-paths were never exercised on a captured socket → **needs recording**.
(These are "Pazar" management ops; re-record with the observation account performing each action.)

---

## P11-030 party & trade — **NOT present → needs recording**

**Files checked:** all `clan-*.jsonl` and `chat-*.jsonl`.

- **Party invite / refuse / accept / shared kills / leave** — no party event exists on socket.io.
  Keyword `party` matches only chat *text* ("ogre party 1 adet priest lazim", a zone-chat ad) and
  the chat-channel label `MessageType 4` below; there is no party-management socket event. `group`:
  0 hits. Party membership/EXP-share is a **Zone-TCP** feature, not socket.io.
- **Trade done / cancelled** — no trade event. Keyword `trade`/`takas` match only base64 bytes inside
  `clan-symbol` PNG data, never an event name. Player↔player trade is likewise **Zone-TCP**, not socket.io.

The closest socket relatives present (for reference, not a match): `c2s friends [{"action":"invite","name":"<char>"}]`
→ `s2c message [{"event":"friends","action":"invite",...}]` (friend request, not party); and clan
membership ops `update-member` / `quit-clan`.

**Verdict:** **needs recording** — and it needs a **Zone-TCP** capture (decode-official-session.js /
pcap-rpc-tally), not these socket.io JSONL, because party and trade do not ride socket.io at all.

---

## P11-034 clan bank — **NOT present → needs recording**

**File group:** `clan-*.jsonl` (all non-empty swept).

No clan-bank event of any kind. Keyword `bank` matches only a player name ("BagBANK") inside stall
data; `warehouse`/`depot`/`deposit`/`withdraw`/`storage`: **0 hits each**.

What the clan logs **do** carry (none of which is the bank open/put/take/log/close flow):
- `s2c message` handshake: `{"type":"success","event":"character","sub_type":"handshake_login",
  "character":{...},"clan":{id,flag,nation,name,description,total_cash,total_price,total_bp,
  total_action_point,leader,points,ranking,passives,...}}` — clan treasury **totals** only.
- `c2s buffs [null]` → `s2c message [{"results":{"buffs":[...],"passives":[...],"active_buffs":[]},"event":"buffs"}]`.
- `c2s get-members` → `s2c message [{"members":[{...,"donated_gold","donated_cash","donated_bp",...}]}]`
  — per-member *donation* counters, not a bank ledger.
- Membership admin: `c2s update-member [{"character_id":"<id>","role":"0"}]`,
  `c2s quit-clan [{"character_id":"<id>","type":"kick"}]`, `s2c message {"type":"role_change"|...}`.
- `c2s clan-symbol [{"action":"get","clans":[{id,version}...]}]` → `s2c message` with base64 PNG symbols.
- `c2s teleport-event`, `c2s get-server`, `s2c lucky-message`, `s2c notice-message`,
  `s2c shout-iteminfo` / `shout-monsterinfo` (world shout broadcasts).

**Verdict:** **needs recording** — no bank open/deposit/withdraw/log/close/timeout events were
captured. (Donation/treasury *totals* exist but are not the item+gold bank operations wanted.)

---

## P11-038 s2c whisper shape — **c2s captured, s2c whisper NOT captured → needs recording**

**File group:** `chat-*.jsonl`.

The `chatMessage` **MessageType enum** is fully resolved — the tester conveniently typed each
channel's name as the message body to self-label it:

| MessageType | Channel | c2s targeting field | s2c captured? |
|---|---|---|---|
| 1  | All / General | `IRP` = array of in-range player ids | yes (n=7) |
| 2  | Zone / local  | `IRP` | yes (n=691, the bulk) |
| 4  | Party         | — | **no** |
| 5  | Clan          | — (s2c `channelId` = clan id) | yes (n=1) |
| 6  | **Whisper / PM** | `RMP` = single recipient id | **no** |
| 8  | Global        | — | yes (n=5) |
| 12 | Alliance      | — | **no** |

- **c2s whisper IS present** (`chat-1796929285264.jsonl`):
  `c2s chatMessage [{"Message":"sa","MessageType":6,"RMP":"<recipientId>"}]` — whisper is
  `MessageType 6`, addressed by `RMP` (recipient id), and carries **no** `IRP`.
- **s2c whisper is NOT present.** The s2c `chatMessage` MessageTypes captured are only 1, 2, 5, 8 —
  there is **no `s2c MessageType:6`** record (whisper delivery goes to the *recipient's* socket, which
  this capture did not sit on).

The general s2c `chatMessage` envelope **is** known (from MT 1/2/5/8), so the whisper s2c would very
likely reuse it:
`s2c chatMessage [{"PlayerId":"<id>","PlayerName":"<char>","PlayerNation":<n>,"channelId":"<id>",
"isGM":0,"MessageType":<n>,"Message":"<text>","address":"<ip>:<port>"}]`
— note the `address` field leaks the sender's real socket IP:port (consistent with the known
production chat IP-leak; redact in any artifact).

**Verdict:** s2c whisper shape **needs recording** — capture on the *recipient* account to get the
`MessageType:6` s2c frame. The c2s whisper shape (MT6 + `RMP`) is settled by the record above.

---

## P11-069 item-link in chat (tcp:0x27 `chat_item_link`) in Say & Clan — **NOT present (by design) → needs recording**

**File group:** `chat-*.jsonl` (all swept).

No item link appears in any socket.io chat message. The only bracket-bearing messages are decorative
spam shouts (`<><>ACIL_SATILIK_ITEMLERINIZ_ALINIR<>...`, plain text, not an item reference).
`item-link`/`itemlink`: 0 hits; message bodies are plain `Message` strings with no embedded item
payload/itemNum.

This is expected: the task itself tags it `tcp:0x27`, i.e. the item-link rides the **Zone-TCP**
channel (opcode `0x27`), not the socket.io chat bus. Socket.io `chatMessage` only transports the
plaintext string a player types; a shift-clicked item link is encoded in the TCP chat opcode instead.

**Verdict:** **needs recording** via a **Zone-TCP** capture (decode-official-session.js on a session
where an item is link-clicked into Say and into Clan chat). Nothing in these socket.io JSONL settles it.

---

## Summary table

| Row | Verdict | Settled by |
|---|---|---|
| P11-029 market (socket) | browse envelope only; the 3 write-ops absent → **needs recording** | `auction-*.jsonl` (`pazarMessage`/`pazarItems` browse flow present; withdraw/fulfil/hire not) |
| P11-030 party & trade | **needs recording** (not a socket.io feature; Zone-TCP) | neither clan nor chat jsonl has party/trade events |
| P11-034 clan bank | **needs recording** | `clan-*.jsonl` has treasury totals + donations, no bank open/put/take/log/close |
| P11-038 s2c whisper | c2s whisper settled (`MT6`+`RMP`); s2c whisper **needs recording** | `chat-1796929285264.jsonl` (c2s MT6); no s2c MT6 exists in any chat jsonl |
| P11-069 item link | **needs recording** (Zone-TCP `0x27`, not socket.io) | no item-link payload in any `chat-*.jsonl` |

**Bonus resolved along the way:** the full `chatMessage.MessageType` enum (1=All, 2=Zone, 4=Party,
5=Clan, 6=Whisper, 8=Global, 12=Alliance), the whisper target field `RMP` vs proximity field `IRP`,
and the s2c `chatMessage` envelope (incl. the `address` IP-leak field).
