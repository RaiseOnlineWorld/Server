# K363b — player report/support menu + duplicate-login prompt (2026-12-26)

Two user RE asks, from the SDK, the RPC registry, the captures, and the client locres.

## 1. Right-click player → report / support
**Report player** is the c2s RPC **`MMOPlayerController_C.ServerReportingPlayer`** (index 192,
NetReliable|NetServer):

| field | type | meaning |
|---|---|---|
| `TargetPlayerCharacter` | object | the reported player's pawn (the right-clicked target) |
| `ReporterId` | i32 | the reporter's own id |

Wire-confirmed: it fired once in the 2026-12-22 capture (`official-drop-all-20261222…200912`, c2s rpc
counts). No dedicated s2c reply is observed — the acknowledgement rides the generic
`Client_ReceiveSystemMessage` notice path (same as other confirmations), not a `Client*ReportResult`.

**"Macro report"** is not a separate player-report: it is the anti-macro system (K363) —
`ClientReceiveMacroReporting` (s2c notice) + the `OnClientRandomMacroCaptcha` captcha. The right-click
"report" entry proper sends `ServerReportingPlayer`.

**Support ticket** is **not a c2s RPC** — the menu entry opens a web page:
`https://riseonlineworld.com/ticket?session_key={sessionKey}&user_id={userID}&loc…` (also the generic
`{weburl}?session_key={sessionKey}&user_id={userID}`), in a browser/webview. Locres texts: **"SEND A
TICKET"** (TR "DESTEK TALEBİ GÖNDER"), **"Ticket Status & Submission"**, **"Need support?"**, and the
party/self split **"Support (for the party)"** / **"Support (for me only)"**.

**Open:** the context-menu widget and the report dialog are Blueprint UMG widgets — not named in the SDK
type dump, and my offline kismet dumps don't carry the menu BP — so the exact entry→dialog→RPC wiring
(widget names, the dialog's fields) needs a kismet pass over the player-context-menu UI BPs. The resolved
pieces are the RPC (fields above) and the ticket URL.

## 2. Duplicate login — "disconnect the one in game?"
Mechanism (one account may be in-game with a single character): logging in while a character is still in
game makes the **login screen** show the prompt, and on Yes the server kicks the old session.

The two locres strings (GamePlayLocalization), with their keys:
- Prompt shown to the **new** login: **"Disconnect Other Player?"** (TR "Diğer Oyuncuyu Bağlantıdan Kes?")
  — key `487C6CE3474A805C89EEF6B0770129EE`.
- Message shown to the **old** session as it is kicked: **"Disconnect Other Player Login..! Game Kick You"**
  (TR "Başka Bir Oyuncu Girişi Kesildi..! Oyun Sizi Attı") — key `66009CD140ED2B4B8C3C4A967C19D4BE`.
- Related GM/admin texts: "Disconnect User", "Disconnect User {name}?".

**Open:** the exact login-side **record** that signals "already in game" (an HTTP `/login` or
`/select-character` field, or the first zone-TCP `0x01` login_result sub-reason) and the client's **Yes**
answer (a re-login with a force/disconnect flag) are not in the held captures — none captured two logins of
one account. `BeaconCallProxyStruct.ConnectResult : FString` exists but is a beacon-proxy field, not
confirmed as the carrier. Settling the wire bytes needs a **duplicate-login capture** (log the same account
in twice and answer Yes); the prompt/kick text keys above are the resolved client side.
