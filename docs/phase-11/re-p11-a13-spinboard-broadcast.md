# A13 — SpinBoard prize notice (RE-5.4): no dedicated broadcast; the record is the per-player spin_won

**Build:** 2026-12-23. **Method:** phase-9 socket catalog + BP kismet of `WBP_SpinBoard` / `Spin_List`
/ `Spin_List_Items`. No debugger.

## Question (forum-world RE-5.4)
What is the s2c record / socket event of the SpinBoard "broadcast" (the spin prize notice)?

## Finding — the spin has only per-player replies, no global broadcast
The spin board runs on the **clan** socket (`spin` c2s with `action` = games/balance/history/`play`,
reply event `spin-message`). Its s2c records are all **per-player answers to that player's request**:
- `spin_games` — the wheels: `{action:"games", games:[{id, pool:[{icon_id, reward_qty, DURATION, EXP, RENTAL, FLAG}]}]}`.
- `spin_balance` — the balances (`coin`/`free`/`bronze`/`gold`/`platinum`), also re-sent after a won spin.
- **`spin_won`** — the result of a `play`: `{action:"play", reward:{icon_id, reward_qty, DURATION, EXP, RENTAL, FLAG}}` — the item won, delivered **only to the player who spun**.
- `spin_history` — that player's last results (`results[]`).
- `spin_line` — an error popup (`{type:"error", message}`).

The spin BPs (`WBP_SpinBoard`, `Spin_List`, `Spin_List_Items`) carry only the 5 wheel labels — **Free
Spin / Bronze Spin / Silver Spin / Gold Spin / Coin Spin** (+ `OpenSpin`) — and **no broadcast /
announce / "someone won" / all-player string or event binding**. There is no SpinBoard socket event
addressed to everyone.

## Answer
**There is no dedicated SpinBoard broadcast record.** The only spin result is the per-player
`spin_won` (`spin-message`, `action:"play"`, `reward{icon_id, reward_qty, DURATION, EXP, RENTAL,
FLAG}`); it is sent to the spinner alone. If the live game shows a global "player X won item Y" prize
notice, it is **not** a spin-specific socket event — it would ride the generic system-notice / chat
broadcast channel (a server-side announcement), which the SpinBoard itself does not emit. So RE-5.4's
"SpinBoard broadcast" resolves to: no spin-specific broadcast; the authoritative spin record is
`spin_won` per player. (Contrast the lucky-draw winners list, which is a separate subevent-socket
system — `Client_LuckyDrawResult` — not the SpinBoard.)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
