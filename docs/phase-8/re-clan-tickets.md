# The in-game ticket window on the clan socket (`clan-tickets`, P9-224)

Read 2026-12-26 from the installed client's Blueprint bytecode (`tools/cue4parse-export kismet` of
`Content/MMO/Blueprints/UserInterface/WebShop/TicketSystemGame*` and `Content/MMO/Blueprints/MMOPlayerController`).
Static reading only; no recording shows the window. Game data only: no player data, no addresses, no keys.

This corrects two points of RE 7-26 (`docs/phase-7/re-daily.md`): the `self` routes were listed in reading
order, not by their jump targets, and the `clan-tickets` branch has no default dialog (the
`DialogShowMessage(message)` after it belongs to `alliance_request`).

## 1. The window

`TicketSystemGame_C` (`UserInterface/WebShop/TicketSystemGame`), with the rows `TicketSystemGame_Text_C` (a
ticket of the list) and `TicketSystemGame_WriteText_C` (a message of a ticket). It lists the player's tickets,
shows one ticket's messages and sends another message to it. **It cannot open a ticket**: no function of the
three widgets writes a subject or a first message, and no emit other than the three below exists. Tickets are
opened in the web window `WebTicketSystem` (`docs/phase-8/support-tickets.md`), so both windows show the same
tickets.

Hint text of the window: "Please add precise and accurate informations about players and incidents to get faster
reply." Column titles: `Ticket ID`, `Date`, `Status`. An empty message is not sent: the window shows the warning
"Please enter message text" itself.

## 2. What the client sends (event `clan-tickets`, clan socket, namespace `/`)

| Function | Keys (as `SIOJsonObject` writes them) | When |
|---|---|---|
| `FuncBalanceEmit_ClanEmit` | `action` = `list`, `self` = `open` (strings) | the window opens |
| `FuncEmit_TicketDetail_0` | `id` = the ticket (number: `SetNumberField` of `TickedID`, an `int` made a float), `action` = `detail`, `self` = `detail` | a ticket of the list is clicked (`TicketSystemGame_Text.FuncEmit_TicketDetail` emits the same), and after the answer `reply` |
| `FuncEmit_TicketDetail` | `id` (number, `TickedID`), `action` = `reply`, `self` = `reply`, `content` = the typed text (string) | the send button, when the text box is not empty |

`self` names the client's own handler of the answer: the server writes it back unchanged (section 3).

## 3. What the client reads (`MMOPlayerController.ClanGenericEvent`)

The answer is the clan socket's generic `message` event: `event` = `clan-tickets`, then `self` picks the handler
(jump targets: `reply` 36109, `detail` 36341, `open` 36573; the calls lie in that byte order). The window must be
open (`FindWindow`), else the answer is dropped.

| `self` | Interface call | Widget function | Keys read |
|---|---|---|---|
| `open` | `TicketInitList` | `InitClanTicket`: clears the list, one `TicketSystemGame_Text` row per entry | `results` (object array): `id` (number, truncated to `int`, shown as text), `status` (string, shown), `subject` (string, shown), `created_at` (string, shown) |
| `detail` | `TicketInitMessages` | `InitWidgetMSG`: clears the conversation, one `TicketSystemGame_WriteText` per entry, then `TickedID` = `id` and the text box is emptied | `results` (object array): `type` (string; `admin` puts the message on the GM's side, anything else on the player's), `created_at` (string, shown), `message` (string, shown), `sender` (string, shown); top level `id` (number, truncated to `int`) |
| `reply` | `TicketRefreshInfo` | `RefleshTicketInfo`: `TickedID` = `id`, then emits `detail` for it | top level `id` (number) |
| other | none | | |

Before the `event` switch the handler reads the top-level `type` (`error` goes to the clan socket's generic
error display) and `self` = `clanname`; the ticket answers carry neither.

## 4. What is ours (guessed)

The client shows `status`, `subject`, `created_at` and `sender` as text, so their wording is ours; the values
are listed in `docs/phase-8/guessed-values.md` (support tickets). The window has no text of its own for a refused
message; a refusal is told with the clan socket's `notice-message` banner in our own text, as K329 does for the
item-recovery buy (question P8-TICKET-1).
