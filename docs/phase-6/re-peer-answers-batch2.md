# Phase 6 / 8 RE answers — batch 2 (static, 2026-12-22)

## R6 — what reads `PunishmentParameters`
Readers (native): **`MMO_Native_Player.hasPunishment` (0x145584BE0)** and **`hasAnyPunishment` (0x145584820)** = the gates (is this action/the player punished); **`GameManeger.GetPunishments` (0x145533410)** = the list; **`MMOUtility.GetPunishmentMessage` (0x145533290)** = the display text; **`Client_UpdatePunishment` (0x145515EA0)** / `OnUpdatePunishment` = the s2c that refreshes it; `NativeGameMode.UserPunishment` applies it. So `PunishmentParameters` is read by the punishment **gate** (`hasPunishment`/`hasAnyPunishment`) + the **message/list** getters; a punished player's blocked actions and the shown reason come from these. (It is "sent empty" in T19 → every `hasPunishment` returns false, which is the intended no-punishment state.)

## R7 — `pazarItems.hash` formula
On the auction connect (`Socket Connected Auction_contller`, MMOPlayerController) the client emits `pazarItems { character_id, session_key, hash }`:
- `character_id` = the character id (IntToString).
- `session_key` = `MMOInstance.MySessionKey` (the server-issued session key).
- **`hash` = `MD5( Format("<16-char secret prefix>{1}{2}", {1}, {2}) )`** — a hardcoded 16-char secret literal + two format args (the pazar/session values), md5'd. **The secret prefix is a client constant and is kept OUT of this doc** (treat like the chat SecretKey / PAK key). So the pazar auth hash is a salted MD5 over the session values; server recomputes with the same prefix. (Distinct from the chat `generateToken` and from `generateHash`.)

## R3 — `ClanFlag` tier (partial)
`ClanFlag` is carried in the clan-socket **`handshake_login.clan { … flag … }`** object and set via **`GameManeger.UpdateClanFlag(flag, …)` (0x14550E010)** (exec-thunk → C++ core, 2 ints). Whether a **tier** derived from `flag` is **displayed** is not confirmed from the native side — it would be a `ClanSystem` widget read of `clan.flag` (e.g. a flag/tier icon). **Partial: binding (flag field + UpdateClanFlag) confirmed; the tier-display proof needs the clan widget read (static, next).**

## Phase 8 login — refused `/login` handling (partial)
`MMOInstance` binds **`OnPlayLogin` / `OnPlayLoginError(Result) / OnPlayLoginZoneChange`** on `LoginPlayPlayer`. On error the ubergraph builds **`"Oto LoginFailed " + Result.ErrorValue`** (the auto-login path logs/【shows】 the server `ErrorValue`) and the error branches end in **`OpenLevel(...)`** (travel back to the login/menu level). So a refused login carries an **`ErrorValue`** string from the server and the client returns to the login screen. **Open (needs the login-widget + the HTTP-request BP, deeper): the exact UI text for an HTTP-200-with-error-body vs a 503, whether it auto-retries, and how many connections /login opens.** Partial.

## Curse caster — decode status update (2026-12-22)
Per peer: Curse I = magic id **29979225** (s2c **0x25 sub 0x01**, 46×), Curse II = **29979224** (4×), in the 12 Dec capture, likely the Haddar or Dorion stream. I extended the decode (auto-recovering each stream's nonce from its 0x78 frame) to all three zone TCP streams of that capture: **Haddar(23000) 43764 s2c frames, Dorion(27000) 1156, Lunaskar(22000) 10611** — but a scan of `0x25/0x01` records for the magic id as a plain u32 (`0x01C97D19` / `…18`) found **0** in all three. So either my per-stream **nonce recovery differs from the correct session nonce** (the main-mixer nonce vs the raw 0x78 body) or the **0x25/0x01 magic-id is not a plain u32 at the offsets scanned**. **The records exist (peer: `official-session-mining.md` lines 257–258); fastest close = the exact `0x25/0x01` byte layout (where the magic id + caster id sit) or the correct nonce, then the caster/npc/distance/timing join is mechanical.** (Official server IP kept out of all notes.)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
