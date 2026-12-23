# Phase 6 — Mail (finding: no client mail feature)

Static search (2026-12-22). **There is no in-game mail / inbox / post system in this client.** No `Mail`/`Mektup`/`Inbox`/`Postbox`/`Letter` asset, widget, or RPC exists anywhere in the client (only unrelated art), and no native function (`data/ufunction-native-map.json`) matches mail/inbox/post. Like the friends list (`re-friends.md`), this KO-lineage client has **no mail feature** on the client side.

Implication: if the design needs mail (attachments, expiry), it must be **added** (client UI + records) — there is nothing to reverse. Item-granting to an offline/other player today goes through the cash-shop / `ClientUpdateAnimal`-style direct pushes and the auction/stall, not a mailbox. Flag for the design: decide whether to build a mail system (out of RE scope — nothing exists to match). Backlog item #10 = **no client feature** (not static/live/capture; design decision).
