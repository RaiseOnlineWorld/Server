# What follows from a violation

Rules of Phase 8 Task 19, in `crates/ro-game/src/violation_policy/`. They are connected to the game in `crates/ro-game/src/instance/policy.rs`; nobody has built or run it yet. The values are in [guessed-values.md](guessed-values.md).

## The steps

`log` → `correct` (a refused move is set back) → `warn` (a system message) → `kick` (an ordinary leave with its final save; the player may come back at once, with a new login: the kick ends the login session and closes the clan, chat and auction sockets with it, Phase 8 Task 19).

- **The server never bans; a ban is always a GM's (K240 (3)).** After three kicks in a day the account is put on the GMs' list with its kicks and reasons (the content editor's page `/editor/kicks`, G-P8-53). A GM decides. A kick that was our fault is cleared there with a reason: it stays on the list, marked, and no longer counts at the next start (a ledger in memory keeps it until then; it only marks the case for review).
- `[violation] highest_step` says how far the server goes by itself. **The user decided (K240 (3), 2026-12-22): `correct` at the opening; the list of held-back steps is watched for one week; after that `kick` may be switched on.** A harder step that a rule asks for is then written to the log as held back, so a trial shows what would happen.
- Every step says why: `kick: speed_exceeded counted 20 times in 19 s; last: move farther than the effective speed allows`.

## How an honest player causes it, and what keeps them safe

The last column is the hardest step a rule may take. A configuration that goes further is refused at the start.

| Kind | An honest cause | What keeps the player safe | At most |
|---|---|---|---|
| `speed_exceeded` | A line hangs and many moves arrive at once. The server has just teleported, pushed, slowed or dismounted the player. A GM has edited an item or skill that changes the speed. Our tick came late | One cause counts once a second. After something the server did, refused moves do not count for a while. It takes 20 separate seconds in a minute | `kick` |
| `invalid_position` | Our map has a hole or a wrong height where the client's has none | Refused and corrected only, until Task 18 has walked the real maps | `correct` |
| `malformed_packet` | An old client. A decoder of ours that is wrong | The warning asks to update. A kick needs level `high`, which no check gives today | `warn`; `high`: `kick` |
| `unknown_opcode` | A new client, or a message we do not know yet | Never has a consequence | `log` |
| `flood_rate` | A held key, a macro keyboard, a line that hung | A warning at most. A real flood is ended by the endpoint, which protects the others | `warn` |
| `unexpected_message` | Two honest messages cross: the trade closed while a click was under way | Only level `high` counts. Today only two checks give it, both before the login, where nothing counts (next section) | `high`: `kick` |
| `unauthorized_gm` | A player who types a GM command into the chat is **not** one: the client lets everybody type them, so that is `unexpected_message`, level `low`. A GM whose rights were just taken. A limited GM whose client shows the button | A limited GM never counts. The panel is not visible to a player | `high`: `kick` |
| `refused_call` | The catalog calls a request impossible that the client does send | Only level `high` counts, and a row gets it only with proof | `high`: `kick` |
| `duplicate_item` | Always our fault | Alert, no consequence | `log` |
| `client_report` | The player's machine says it about itself; anybody can forge it. The report c2s 0x82 with another text than "nothing found", none for five minutes, `AntiCheatMessageToServer`, an answer to a captcha that cannot be right (Task 20) | Counted, one line a minute with its length and a hash, never its text; never acted on | `log` |

A violation of level `low` never has a consequence, whatever its kind. A full GM never gets more than a log line.

## What must never count against a player

- **Anything before the login has succeeded.** A stranger can name any character there. The line about a login under a false identity (`connection.rs`, `attach.rs`) carries the character it named, which is the victim. Such a violation is logged and reaches no ledger: a report needs the admission number that World gives for a login that succeeded, and the instance compares it with the player's current one.
- **Datagrams.** UDP has no cipher, so whoever knows a player's address and port can send in the player's name (Task 4). A malformed datagram or a flood on a link can therefore warn at most, which the ceilings above ensure. Whoever goes that far can break the victim's connection anyway.

## The side services

The chat and the clan socket report what they refuse (P9-288). Only a socket whose character the server knows reports: a chat socket bound to its character, a clan socket whose session the server verified. A socket without one reports nothing, since a stranger could name anybody there. World hands the report to the instance where the character plays, under its current admission, so a character that is not in the game counts nowhere (`world/side_reports.rs`; the kinds are mapped in `ro-server`, `side_violations.rs`).

| Side service | What it refuses | Counts as | At most |
|---|---|---|---|
| chat | lines or registrations over the rate, Say lines that wait too long for their range | `flood_rate`, `medium` | `warn` |
| chat | a text or a field outside its bounds | `malformed_packet`, `medium` | `warn` |
| chat | a chat type it does not take | `unexpected_message`, `medium` | `log` |
| clan | a claimed character that is not the session's: counted for the session's own character, never for the claimed one | `unexpected_message`, `medium` | `log` |

A chat socket is bound by its address for now (K128, K305 (4)), so a housemate behind the same address could cause such a line: that is why none of them goes further than a warning, as for the datagrams. The web services report nothing: what they refuse comes before the request names its account (a stranger's request), or is an honest answer (no Cash, the character away). The excuse for refused moves does not concern them: no side service judges a move.

## A session key taken from a GM

The session of a GM, full or limited, is bound to the address its login came from (P9-288, K309 (6), `world/session_home.rs`). From any other address its key is refused like an ended session at every door that takes it (the `kind` of the counter):

| Door | `kind` | Where the address is compared |
|---|---|---|
| The zone TCP login, first or after a transfer | `zone` | `world/join.rs` `resolve_tcp`, `world/zone_moves.rs` `resolve_teleport`; the TCP peer |
| The zone UDP login (the `GuidHash` the TCP login handed out) | `zone_udp` | `world/join.rs` `resolve_udp`; the source address of the NMT_Login datagram (`zone/endpoint_udp/attach.rs`) |
| Every request of the login API (`/characters`, `/select-character`, `/logout`, ...) | `login_api` | `ro-login` `handlers::authenticate` → `WorldGateway::session_from` |
| Every page and call of the web shop and its support ticket pages, the first open with the session key and every later one with the page token | `web_shop` | `ro-login` `webshop::ShopState::open_session` → `ShopGateway::open_from` → `ro-server` `web_shop.rs` `ShopBridge::open_at` |
| The handshake of the clan socket (the chat socket binds to the clan socket of the same address) | `clan` | `ro-social` `clan.rs` `on_connect` → `ActorDirectory::session_character_from` → `ro-server` `wiring.rs` `SessionDirectory` |

**The refused attempt ends the GM's session** (K309 (6)): World ends the account's session the way a changed password does (`world/end_account.rs`): the key, its zone ticket, its TeleportHash and GuidHash die, a zone login in progress is turned away, and the GM's player leaves the game with its final save, as when a newer login replaces it. The GM logs in again; the new session is bound to the new login's address. The stranger learns nothing either way. The refusal is counted in `ro_gm_session_elsewhere_total{kind}` and raises `GmSessionElsewhere`; its log line names the account and the address, never the key. It is not a violation of the GM, who is the one robbed: nothing before a login counts against anybody. A player's session is bound at the web shop only (K407 (3), P9-300): its shop pages and page tokens answer only at the login's address, a request from elsewhere is refused without ending anything (`ro_shop_session_away_total`), and a new login from the new address makes a new session bound there; the other doors take a player's key from anywhere. The server's own machine is never elsewhere (development: the login API over loopback, the zone over the LAN address). An IPv4 address written as IPv6 (`::ffff:a.b.c.d`) is the same address. A GM whose address changes in the middle of a session logs in again. This is no network list (K305 (1)): any address the GM logs in from is the GM's for that session.

The addresses compared are those the server sees. Behind an ordinary home or office NAT the login, the zone TCP connection and the UDP datagrams of one machine leave from the same public address. They may not when: a carrier-grade NAT pools several public addresses without keeping one per machine (RFC 4787 "paired" pooling, which most do keep); the client reaches the login API over IPv6 and the zone over IPv4 (the zone address is IPv4); or a proxy or VPN carries only part of the traffic. Such a GM is refused in the game and its session ends at once; it needs a line or a VPN that keeps one address. A UDP link that moves to a new address after its login (the K107 handshake restart) is not compared again: only the login datagram is.

## A client that claims to be a GM

The client of a GM reports itself every 15 s (`PC.E106F975E`). A claim from an account that is neither GM nor limited GM means a changed client: `unauthorized_gm`, level `high`, one log line at most every few seconds.

The official server then closes the client at once (`PC.B9C2B9E`). Ours does so with `[violation] gm_claim_disconnect = true`, whatever `highest_step` says: the client gets the message and the player leaves a second later. **It is off until the user has decided.** One point for that decision: the claim comes over UDP, which has no cipher. Whoever can read or guess a player's connection could forge it.

## When refused moves do not count

For five seconds after: the entry; every placement by the server (teleport, warp skill, GM; a later push takes the same way); a tick of ours that came late; an edit of the content that changed the player; and **every time the allowed speed falls** (the end of a speed buff, a dismount, a slow, a stun). Sitting down does not excuse, because a player does it at will. The moves stay refused and corrected, so somebody who mounts and dismounts all the time wins nothing but that no rule counts.

## Many players at once: our fault

When the same check refuses many players (values in the register), the rules stop for that check, its marks and the kicks it gave are struck out everywhere, and an alert goes out with the accounts. Refusing and correcting go on. The rules work again when almost nobody does it any more.

- It is counted per instance (one map, one channel) and by World over the whole server, which then stops the rules in every instance.
- The first players can be kicked before the others arrive at the same fault. The kick costs them a login, and it is struck out.
- A few cheaters together can stop a rule where few players are online. They gain nothing by it but time: every move is still corrected, and the alert names them.

## What fades and what stays

- A mark counts for the window of its rule, a kick for a day.
- The marks belong to the account. They go along to another channel or map, and wait for the player after a logout or with another character. A restart of the server empties the marks. The kicks are written to `game.account_event` and read once when the server starts; a kick that was our fault keeps its row there and counts again after a restart, which can bring the account before a GM and no more.

## A client without a UDP link

A client can log in over TCP and never open its UDP link. It then stands in the game without seeing it. That is no violation, since a very slow machine looks the same. After 180 s the player leaves in the ordinary way.

## Punishments

Phase 6 stores and reads them and checks the login, chat, trade, merchant and party. `punished_action.rs` names the action that each of the other types stops. A GM gives them; no rule does.
