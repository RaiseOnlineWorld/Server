# Phase 8: one account, one character in the game (K365 (5))

The user's rule (K365 (5), 2026-12-26): an account is never in the game with two characters. When an account
logs in while one of its characters is still in the game, the login screen asks whether to disconnect it; on
yes the old session is kicked, then the login goes on. The wire of the question and of the yes follows RE
(question P8-ONECHAR-1 in the local question list). K367: until the question's wire is settled, the
replace-on-login of `LoginType=1` stays.

The yes is settled by RE (K368 (1), `docs/phase-9/re-k368-logintype-kick-url-native.md` and
`docs/phase-9/re-k368-loginkick-beacon-proxy-native.md`, Ghidra on the build 2026-12-23 binary): the async
node `MMOnlineBeaconCallProxyBase::LoginKickPlayer(world, MyUserId, MyCharacterId, SessionKey, MyHash,
MySecondaryHash, MyClanId)` travels with the `?LoginType=3?...` URL, a zone login over the same path as
`LoginType=1`, and broadcasts `OnKickSuccess` on the server's acknowledgement. The login is built
(section 3). The server answer that opens the question, the one that fires `OnKickSuccess` and what the kicked
client receives are still open (section 4).

This page records what the server does today at every step, the client-side candidates for the question, what
is built, and what is unknown.

## 1. Today's behaviour, step by step

World keeps at most one stay per account: `in_game` is a map keyed by the account
(`crates/ro-game/src/world/session.rs`, `InGame`), and every admission waits behind the handover barrier until
the account's previous player has left with its final save (`world/mod.rs`, "Single active session"). Nothing
asks the player: a newer login silently replaces the older one, which is an automatic "yes".

| Step | Code | What happens to the character in the game | Tests |
|---|---|---|---|
| `POST /login` | `ro-login/src/handlers/login.rs` → `WorldGateway::open_session_from` → `world/select.rs` `open_session`, `Sessions::open` | The login always succeeds when the password is right. The account's older login session is replaced at once: its key, its zone ticket and a pending TeleportHash are dead. The player in the game is **not touched**: it plays on with its now dead session key. No answer field says the account is in the game, and no session end is announced, so its side-service sockets stay open. | `world.rs` `second_login_drops_first_session_and_waits_for_final_save` (first half); `world/kick.rs` `a_kick_leaves_a_newer_login_of_the_account_in_place` |
| `/characters` | `ro-login/src/handlers/characters.rs` | Lists the characters as always; nothing marks the one in the game. | — |
| `/select-character` | `world/select.rs` `finish_select` → `drop_old_player` | After the session, owner, ban and channel checks, World tells the old instance to drop its player (`LeaveReason::Replaced`): a normal leave with its final save; no kick note, no session end. The same for the same character or another one of the account. | `second_login_drops_first_session_and_waits_for_final_save`; `world/one_character.rs` `a_second_character_of_an_account_is_never_admitted_beside_the_first` |
| Zone TCP login, `LoginType=1` | `world/join.rs` `resolve_tcp` | When the account is in the game, the old player is told to leave again (`Replaced`) and the admission waits at the barrier (`Stage::Barrier`); it loads the character only after the old leave report. A second character is never admitted beside the first: it is neither refused nor doubled, it waits. | the same two tests; `a_stale_leave_report_leaves_the_newer_admission_in_place` |
| Zone TCP login, `LoginType=3` (duplicate kick, K368 (1)) | `zone/endpoint_tcp/login.rs` `parse_login` → `WorldHandle::resolve_kick_login_as` → `world/join.rs` `resolve_tcp` with `DuplicateLogin::Kick` | The option list must be exactly type 3's (no `MyAccountName`, no `TeleportHash`, all of `MyUserId`, `MyCharacterId`, `SessionKey`, `MyHash`, `MySecondaryHash`, `MyClanId`), else a malformed login (violation, refusal). The credential and `MyUserId` are checked as in type 1; a refused login kicks nobody. When the account is in the game, its stay is kicked (`kick_account_character`: `LeaveReason::Kicked`, the stay's side-service sockets close, the login's session stays) and the admission waits at the barrier for the stay's leave with its final save; without a stay it is admitted as type 1. | `world/one_character.rs` `a_duplicate_kick_login_*`; `endpoint/kick_login.rs`; `endpoint_tcp/login.rs` unit tests |
| Zone TCP login, `LoginType=2` (zone change) | `world/zone_moves.rs` `resolve_teleport` | Refused with "Teleport Wait" while the account is still in the game; the TeleportHash stays usable. A newer `/login` removes the TeleportHash, so the old stay cannot come back through a zone change. | `crates/ro-game/tests/transfer` |

The Node prototype did the same at `/login` without asking (`server/components/login-http-api.js`, "Kill
existing session").

Because World already never admits two characters of one account, no refusal was added (the task's
condition "if today it can" does not hold). Replacing the automatic replacement with a refusal plus the
question needs the wire (section 4): without it the client could not answer, and a player whose client lost
its connection without a clean leave could not get back in.

## 2. Client-side candidates for the question

None of these is in a recording; every row is a candidate until RE confirms it. Nothing below is coded
(R-PROTO-1).

| Candidate | Evidence | Status |
|---|---|---|
| Question text `Disconnect Other Player?` (TR `Diğer Oyuncuyu Bağlantıdan Kes?`), key `487C6CE3474A805C89EEF6B0770129EE` | client locres `GamePlayLocalization`, empty namespace (a Blueprint widget text), extract of 2026-12-26 (`docs/phase-9/re-k363-macro-captcha-anticheat-spymod-userinfo-spectator.md` names the extract); the Turkish letters are restored by hand from a lossy dump | candidate: the question itself |
| Button text `Disconnect User` (TR `Kullanıcıyı Bağlantıdan Kes`), key `908FE92540B2A4C6721F0EA1554297A5` | same locres | candidate: the yes button |
| `Disconnect Other Player Login..! Game Kick You` (TR `Başka Bir Oyuncu Girişi Kesildi..! Oyun Sizi Attı`), key `66009CD140ED2B4B8C3C4A967C19D4BE` | same locres | candidate: what the kicked (old) client shows |
| `Game Login Failed......!` (`5A8B90FB4ED73CA4AA2703AFE7086213`), `Wait for login` (`D0960BDF49B5AE33ADDB4DA3F053DD7E`) | same locres | other login-screen texts, probably not the question |
| Native class `MMOnlineBeaconCallProxyBase` (a `BlueprintAsyncActionBase`): functions `LoginPlayPlayer`, `LoginTeleportPlayer`, `LoginKickPlayer`; delegates `OnPlayLogin`, `OnPlayLoginError`, `OnPlayLoginZoneChange`, `OnTeleportSuccess`, `OnTeleportError`, `OnTeleportWait`, `OnKickSuccess`, `OnFailure`, `OnActive` | object dump of client 17.0.1 (prototype `docs/RiseOnline-Win64-Shipping-dump-Ingame_1701-20261225-154735.jsonl`) | candidate: the login screen's zone login, with a kick action of its own |
| Login widget `MainMenu_C`: function `KickLoginUser`; bound events `OnKickSuccess_*`, `OnPlayLogin_*`, `OnPlayLoginError_*`, `OnPlayLoginZoneChange_*` of that proxy | same object dump | candidate: the screen that asks and sends the yes |
| Zone login format string `?LoginType=3?MyUserId=%d?MyCharacterId=%d?SessionKey=%s?MyHash=%s?MySecondaryHash=%s?MyClanId=%d` | Ghidra on build 2026-12-23, string at 0x14A098790, beside types 1 (0x14A098860) and 2 (0x14A098950); `LoginTypesAllowingDuplicates` (0x149E64F70) holds type 3 (`docs/phase-9/re-k368-logintype-kick-url-native.md`); `MainMenu_C` `KickLoginUser` → `LoginKickPlayer` (`docs/phase-9/re-k367-duplicate-login-mainmenu-bp.md`); in no capture | **settled**: the yes, a zone login over the same path as type 1, sent by `LoginKickPlayer` with exactly these seven values (`docs/phase-9/re-k368-loginkick-beacon-proxy-native.md`); catalog `tcp.login.duplicate_kick_login_type` |
| Beacon RPCs `ServerKickLoginUser` / `ClinetKickLoginUser` of `MMOOnlineBeaconClientServer` | same object dump | the official servers' own mesh (game server and portal), not the client's wire; we run one process and need none |
| `/login` answer `type` `"Multi"` / `"redirect"` branch with a `message` | static reading of an older build's parser (prototype `docs/mmoinstance-and-playerstate-login-flow.md` section 4) | not the question: the 17.x `/login` answer carries neither key (`docs/protocol/http.md`, `LoginResponse` note) |

The most likely shape, to be confirmed: the zone TCP login (`LoginType=1`) is refused with s2c 0x01 result 0
and a `?ErrorMessage=...` string that `OnPlayLoginError` turns into the question; on yes the client sends
c2s 0x01 with `LoginType=3`; an accepted s2c 0x01 fires `OnKickSuccess`, and the client logs in again with
`LoginType=1`.

## 3. Built without the wire

- **`WorldHandle::kick_account_character(account)`** (`world/kick_account.rs`): ends the account's stay
  through the kick path of Task 19. World sends the instance `PlayerLeave { reason: Kicked }`; the instance
  removes the player (its zone TCP and UDP links close) and sends the kick note; World ends the stay's login
  session, or, when a newer login of the account replaced it (the normal case: the question comes after the
  new `/login`), keeps the newer session and still announces the end for the stay's character
  (`SessionEnded`, cause "kicked by a newer login of its account"), so the side services close its sockets.
  The request is answered with the character once the leave, with its final save, is through World; a zone
  login of the account waiting at the barrier goes on at that moment. An account without a character in the
  game is answered `None` at once and nothing is touched. A stay whose instance has already ended is answered
  when that instance's shutdown reports the leave; its sockets are told to close at once.
- Tests (`crates/ro-game/tests/world/one_character.rs`):
  - `a_second_character_of_an_account_is_never_admitted_beside_the_first`: another character's zone login
    waits while the first is in the game, and is admitted after the first left;
  - `a_kick_by_account_ends_the_old_stay_and_lets_the_new_login_in`: a kicked leave reaches the instance, the
    stay's sockets are told to close, the newer session stays, the stay's UDP credential is dead, the answer
    comes after the final save, and the new login is admitted at once with the saved row;
  - `a_kick_by_account_without_a_newer_login_ends_the_stays_session`: the Task 19 rule when no newer login
    exists;
  - vacuum guard `a_kick_by_account_touches_nothing_when_the_account_is_not_in_the_game`.

- **The duplicate-kick login, `LoginType=3`** (K368 (1)). Catalog: `tcp.login.duplicate_kick_login_type` = 3
  and the option names `tcp.login.hash_option`, `tcp.login.secondary_hash_option`, `tcp.login.clan_id_option`
  (`catalog/tcp/facts.toml`, verified from the RE). `parse_login` accepts it with exactly its option list:
  `MyAccountName` or `TeleportHash` in it, or one of its own options missing (`MyClanId` not a number
  included), is a malformed login, refused with s2c 0x01 result 0 like type 1's; other options are ignored as
  in the other types (K85). World (`resolve_tcp` with `DuplicateLogin::Kick`) checks the ticket, the endpoint,
  the character and `MyUserId` exactly as for type 1, so a refused login kicks nobody. A character of the
  account in the game is then kicked with `kick_account_character`; the admission waits at the handover
  barrier, which the stay's leave report (after its final save) opens, the same report that answers the kick.
  Without a character in the game the login is admitted as type 1. A type-3 login of the stay's own session
  (selected again without a new `/login`) keeps that session (`session_end.rs`, `on_kicked`).
- `LoginType=1` keeps today's replace-on-login unchanged (K367), and `/select-character` still drops the old
  player with `LeaveReason::Replaced`.
- Tests: `crates/ro-game/tests/world/one_character.rs`
  `a_duplicate_kick_login_kicks_the_accounts_stay_and_is_admitted_after_its_final_save`,
  `a_duplicate_kick_login_without_a_character_in_the_game_is_admitted_as_a_first_login`,
  `a_duplicate_kick_login_of_the_stays_own_session_keeps_the_session` and the vacuum guard
  `a_duplicate_kick_login_with_a_wrong_credential_is_refused_and_kicks_nobody`;
  `crates/ro-game/tests/endpoint/kick_login.rs` (the option list over the zone TCP endpoint); the unit tests
  of `crates/ro-game/src/zone/endpoint_tcp/login.rs`.

A known gap of the order: `/select-character` already told the instance to drop the old player
(`Replaced`). When the instance has removed it before the kick arrives, the kicked leave is ignored there, no
kick note comes, and the stay's side-service sockets are not told to close (as after a type-1 replace
today). The login itself is still admitted after the leave report. Which step asks the question decides
whether `/select-character` keeps its drop (section 4, 1).

## 4. Unknown: the wire (P8-ONECHAR-1, for RE)

1. Which server answer makes the login screen ask: the delegate of `MMOnlineBeaconCallProxyBase` that leads to
   `Disconnect Other Player?` in `MainMenu_C`, and what fires it (the result byte and the `?name=value` options
   of an s2c 0x01 refusal, or an HTTP answer of `/login` or `/select-character`).
2. What the yes sends (`KickLoginUser` → `LoginKickPlayer`): c2s 0x01 with `LoginType=3`? On a new zone TCP
   connection? With which session key and character?
3. Which answer fires `OnKickSuccess` (and `OnFailure`), and what the client does next (a new `LoginType=1`
   with the same session key? A new `/select-character`?). Our zone ticket is single-use and is taken as soon as
   the zone login arrives (`resolve_tcp`), so the flow decides whether a refusal with the question must keep it.
4. What the kicked client receives to show `Disconnect Other Player Login..! Game Kick You`.
5. What "no" does (back to the character list, or to the login panel).

Item 2 is answered by RE (K368 (1), `docs/phase-9/re-k368-logintype-kick-url-native.md`,
`docs/phase-9/re-k368-loginkick-beacon-proxy-native.md`): c2s 0x01 with `LoginType=3` and the options above,
over the same zone TCP path as `LoginType=1` (a ClientTravel URL from the `LoginKickPlayer` async node), with
the player's `MyUserId`, `SessionKey` and selected character; built (section 3). The node fires
`OnKickSuccess` on the server's acknowledgement, but which message that is stays item 3. Item 5 is answered on the client side by the
`MainMenu_C` Blueprint (`docs/phase-9/re-k367-duplicate-login-mainmenu-bp.md`): `BDisconetCancel` closes
`DisconetPanel` and stays at the login screen, so the old stay plays on and the server needs nothing for it.
Items 1, 3 and 4 stay open: the Ghidra database's
reference table is incomplete, so the builder of the format string and the `ConnectResult` switch around it
are not followed yet; the two-login recording (NEXT-RECORDING) answers them too.

When RE answers the rest: the catalog gets the rows, the zone login refuses `LoginType=1` with the question
instead of replacing the stay (and `/select-character` stops dropping the old player), the type-3 admission
sends whatever fires `OnKickSuccess`, and the kicked side gets its record.
