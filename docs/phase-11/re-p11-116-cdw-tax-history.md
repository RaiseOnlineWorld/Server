# P11-116 — CDW_MainTaxMenu history rows: type, entry meaning, reply event

**Build:** 2026-12-23. **Method:** BP kismet of `CDW_MainTaxMenu` (cdwtax dump). No client. Extends
P11-104 (the castle-tax `cdw` socket).

## Reply event
The window emits and reads on the **`cdw`** Socket.IO event (the only socket literal in the window;
`SendGold`/`SendHistory`/`SendStats` all `Emit("cdw", …)`). The reply is its **own `cdw` event**, not a
generic `message` wrapper with an `event` field. Envelope read by `ExecuteUbergraph_CDW_MainTaxMenu`:
`{ type, action, message, balance, clan, results[] }`, where **`type` at the envelope level is the
status** — compared (`EqualEqual_StrStr`) to **`"success"`** (and `"error"` → shows `message`). So:
`{type:"success"|"error", message, balance, clan, results:[…]}`.

## History rows
Each `results[]` entry (SendHistory `{action:"history"}`) carries:
`value` (the gold amount), `created_at`, `clan_name`, `character_name`, and a per-row **`type`**.
- A history entry is a **treasury movement**. The client's only write action is `SendGold`
  (`{action:"manage", q:"withdraw", value}`), so the rows are primarily **withdrawals** (the owner
  clan-leader taking gold from the castle-tax treasury: who = `character_name`, how much = `value`,
  when = `created_at`). The log may also carry **tax-collection** (income) entries the server posts;
  the per-row **`type`** is what distinguishes withdrawal vs collection.
- **The client does NOT hard-compare the row `type` to fixed string literals** (the only StrStr
  compares are the envelope `success`/`error`); the row `type` is taken as a server-provided category
  and rendered (the window has a byte-valued switch, values **1 / 2**, that selects the row's
  display/category). So the exact `type` enumeration is **server-defined** — the client just shows it;
  from the client side it is a small category code (1/2 class, plausibly withdrawal=1 / collection=2)
  rather than a client-fixed string set.

## Answer
- Reply binds to the **`cdw`** event (its own event), envelope `{type(success/error), message, balance,
  clan, results[]}`.
- History rows = `{value, created_at, clan_name, character_name, type}`; an entry is a treasury
  movement — withdrawals (the leader's `q:withdraw` takes) and, where the server logs them, tax
  collections — with `type` as the category.
- The `type` values are server-defined; the client does not enumerate them as fixed strings (it
  switches display on a 1/2 byte), so "both kinds" is the right read: the log holds withdrawals and
  (server-posted) collections, tagged by `type`.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

---
## UPDATE (BATCH21-K) — field read types + the 1/2 mapping
From the CDW_MainTaxMenu BP kismet (ExecuteUbergraph + WCD_Text row), every history field is pulled with
**`GetStringField`** (JSON string), never GetNumberField / GetIntegerField:
- **`type` → GetStringField** — read as **text** ("1" / "2" as strings), not a number.
- **`value` → GetStringField** — read as **text** (a string, displayed as-is; the server should send it
  already-formatted, the client does not GetNumberField it).
- **`created_at` → GetStringField** — read as **text**, shown verbatim; the client does NOT parse it into a
  DateTime, so whatever string the server sends (ISO or formatted) is displayed as-is.
- other row fields (`clan_name`, `character_name`, `balance`, `clan`) are likewise GetStringField; `results`
  is GetObjectArrayField (the row array); the only int-ish compare in the graph is `EqualEqual_StrStr` on
  the response `success`.
- **Withdrawal vs collection (type 1/2):** the client does **not** branch the row on type with its own
  labels/colors — there is no EqualEqual_StrStr / Select on "1"/"2" producing a "withdrawal"/"collection"
  label in CDW_MainTaxMenu or WCD_Text; the row shows the string fields. So the 1↔withdrawal / 2↔collection
  meaning is **server-defined**, not encoded client-side. (The only client "withdraw" token is in SendGold's
  request: `action=manage, q=withdraw` — the withdraw REQUEST, unrelated to the history `type` display.)
  Pinning which number is withdrawal vs collection must come from the server's history writer or a live read
  of a populated CDW tax history.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
