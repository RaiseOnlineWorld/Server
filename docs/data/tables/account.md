# `game.account` — login account

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14a |
| Table status | guessed (Rise has no server-side account struct) |
| Approval | 2026-12-07, K68; columns `email` and `sub` 2026-12-10, K123; column `seal_password_hash` 2026-12-20, K193 (2) and K194; column `cash` 2026-12-21, K203 (1) and K204 (1); `email` unique 2026-12-24, K309 (2); column `login_paused_until` 2026-12-27, K392; columns `totp_secret_encrypted` and `totp_enabled_at` 2026-12-29, K412 (2); column `nation_changed_at` 2026-12-30, K412 (5) (`docs/data/tables/_approvals.md`) |
| Extractor | none |
| Rows | written by the login service |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `PlayerInfoDb`: `user_id`, `AccountName`, `Authority` | the account values a character row carries | verified |
| Enum | `AuthorityTypes`, `Nation` | values | verified |
| HTTP API | `/login` request (`username`, `password`, `ticket`, `mac`, `motherboard`) and response (`userid`, `accountName`, `nation`, …); `/characters` response (`nation`, `results`) | what the client needs | observed |
| Session token claims | `email`, `sub` of the official session token (prototype `logs/server_fullproxy2.log:147`, `server_fullproxy3.log:147`; names and shapes only; catalog `SessionTokenClaims`) | the account values the token carries (K123) | observed |
| TCP | 0x01 login string (`MyUserId`, `MyAccountName`), 0x31 `userId`, `authority` | what the zone needs | observed |
| Client widgets | `MainMenu`, `LobyPlayerState`, `UmgSkin2` (Blueprint bytecode and texts) | login checks, automatic registration, nation choice | verified |

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| `users` (30 columns) | one row per login with authority and creation time | HDKO stores the password readable, plus e-mail, phone, security question, cash points: none of it is taken (the e-mail column of K123 comes from the official token, not from HDKO) | guessed |
| `account_characters.nation` | the nation belongs to the account | the Rise client confirms it | observed |

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `account_id` | `user_id` | bigint | identifier | — | — | no | verified | identity; int32 on the wire |
| `login_name` | `AccountName` | text | user name as typed at registration | — | — | no | verified | rules in section 3 |
| `password_hash` | — | text | argon2id hash (PHC string with its own salt and parameters) of the `password` value of `/login` | — | — | no | guessed | server: new |
| `authority` | `Authority` | integer | 0 game master, 1 player, 250 limited game master | — | AuthorityTypes | no | verified | default 1; decision 2 |
| `nation` | — (HTTP `nation`) | integer | nation of all characters of the account | — | Nation | yes | observed | NULL = not chosen yet, sent as 0: the client then shows the nation selection |
| `status` | — | text | `active` or `closed` | — | — | no | guessed | server: new; default `active` |
| `created_at` | — | timestamptz | registration | — | — | no | guessed | server: new; default `now()` |
| `last_login_at` | — | timestamptz | last successful login | — | — | yes | guessed | server: new |
| `bank_money` | `BankaMoneyDb` | bigint | money in the bank | — | — | no | observed | FString in `PlayerControllerNative`; account-wide (0x31 category "user"); default 0 |
| `email` | `email` (session token claim) | text | the account's e-mail address | — | — | yes | guessed | K123 (game 0017); NULL = none, sent as an empty `email` claim; personal data, never logged; one account per address, compared without case (K309 (2), `account_email_key`); written by the panel's registration (K308 (8)) and its "add e-mail" form once the address is confirmed by mail (K309 (4)); the login API does not write it |
| `sub` | `sub` (session token claim) | uuid | subject: a stable identifier of the account | — | — | no | guessed | K123 (game 0017); a random UUID drawn by the default `gen_random_uuid()` at creation (auto-register included); existing rows got one each in the migration; the official value's derivation is not known; personal data, never logged |
| `seal_password_hash` | — (`ProtectionPassword` of `Server_ProtectItem`; the user: "SealPassword") | text | argon2id hash (PHC string with its own salt and parameters) of the password that locks and unlocks the items of the account | — | — | yes | guessed | server: new; K193 (2), K194 (game 0047); NULL = the account never protected an item. Created once, by the first protection, in the transaction of that item; afterwards only the account web panel replaces it, with the old one or after a reset of 72 hours (K233 (3), [`web-panel.md`](../../phase-8/web-panel.md)). 4 to 9 decimal digits, checked before the hash is made; the readable password is never stored or logged |
| `cash` | — (the shop's "Rise Cash" balance) | bigint | the account's Rise Cash: what the web shop sells products for | Rise Cash | — | no | guessed | server: new; K203 (1), K204 (1) (game 0051); default 0, never negative. Changed only by a web shop purchase (in the purchase's own transaction) and by the admin command `cash_give`; every change writes an economy log row (kind 3). Not kept in memory: no game packet carries it (the client shows it only in the shop page), so the shop reads it when it serves a page and a purchase takes it with a conditional update |
| `login_paused_until` | — | timestamptz | no login of the account before this time: the pause of a clan nation change | — | — | yes | guessed | server: new; K392 (game 0920). The whole-clan nation change (K391 (2)) sets it to its commit time plus 10 minutes (the official forum guide's stop of the logins) for every member account in its transaction; `/login` refuses a paused account with `http.refusal.login_paused` after the password check. NULL or a past time: no pause. Read only at the login, never kept in memory |
| `totp_secret_encrypted` | — | bytea | the TOTP secret (RFC 6238: HMAC-SHA1, 30 s, 6 digits) of the account's two-factor authentication, encrypted | — | — | yes | guessed | server: new; K412 (2) (game 1003). 20 random bytes, sealed with the server's key `RO_TOTP_KEY` (encrypt-then-MAC with HMAC-SHA256, `ro_db::totp`): version byte, 16-byte nonce, ciphertext, 32-byte tag. Written by the account web panel only: a setup stores a new one (pending), switching off clears it. NULL = no 2FA. The readable secret is shown once to the owner in the panel and never logged |
| `totp_enabled_at` | — | timestamptz | when the two-factor authentication was switched on | — | — | yes | guessed | server: new; K412 (2) (game 1003). Written when the owner types back a correct code of the pending secret; from then on the item lock (`Server_ProtectItem`) asks the current 6-digit code instead of the seal password (official, F 17945 2025-04-01; K411 (5)). NULL = off (with a secret: a setup that waits). Never kept in memory: the seal desk reads it at each lock, so a change in the panel counts at once |
| `nation_changed_at` | — | timestamptz | the last nation change of the account | — | — | yes | guessed | server: new; K412 (5) (game 1005). Written by every nation change of the account (character service, GM, the clan's change for each member account); read by the election (72 hours, F 19669 note 3) and the end of a season (5 days, F 30766). NULL: none known |

### 2a. Guessed columns

`password_hash`, `status`, `created_at`, `last_login_at`, `email`, `sub`, `seal_password_hash`, `cash`, `login_paused_until`, `totp_secret_encrypted`, `totp_enabled_at`; that `authority` is kept per account. `bank_money` is observed, not guessed: the field and its account scope are both in Rise.

### 2b. Source columns not imported

| Source value | Reason |
|---|---|
| `SessionKey`, `token`, `token2`, `token3`, `ticket` | session secrets, memory only |
| `mac`, `motherboard` | hardware identifiers are personal data; needed only when `is_hardware_affected` punishments are implemented (open question 2) |
| premium type and time (0x31, account-wide) | owned by 14e; reported to the gap list |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `account_pkey` | `(account_id)`, `bigint GENERATED ALWAYS AS IDENTITY` | numbers are never reused. Ids are drawn only by inserts that will succeed (registration below) |
| Check | `account_account_id_check` | `account_id <= 2147483647` | the id must fit the int32 fields of the wire |
| Check | `account_bank_money_check` | `bank_money >= 0` | |
| Check | `account_cash_check` | `cash >= 0` | K203 (1): never negative; a purchase or a take that would pass below 0 is refused, never clamped |
| Unique | `account_account_id_nation_key` | `(account_id, nation)` | target of the foreign key of `game.character` that keeps one nation per account |
| Unique index | `account_login_name_key` | `(lower(login_name COLLATE "C"))` | one account per name without regard to case |
| Check | `account_login_name_check` | `login_name ~ '^[A-Za-z0-9_.-]{3,32}$'` | below |
| Check | `account_password_hash_check` | `password_hash LIKE '$argon2id$%'` | a readable password can never be stored by mistake |
| Check | `account_seal_password_hash_check` | `seal_password_hash LIKE '$argon2id$%'` | as `account_password_hash_check`; NULL passes |
| Check | `account_totp_check` | `totp_enabled_at IS NULL OR totp_secret_encrypted IS NOT NULL` | K412 (2): 2FA is on only with a secret; a secret alone is a pending setup |
| Check | `account_status_check` | `status IN ('active', 'closed')` | not a Rise enum |
| Check | `account_email_check` | `email IS NULL OR (length(email) <= 254 AND email ~ '^[!-?A-~]+@[!-?A-~]+$')` | one address of printable ASCII without blanks, so a token carrying it stays bounded after JSON escaping (the `SelectCharacterRequest.ticket` bound); 254 = the longest address SMTP carries (RFC 5321) |
| Unique | `account_sub_key` | `(sub)` | one subject per account |
| Unique index | `account_email_key` | `(lower(email COLLATE "C"))` | K309 (2), game 0459: an address belongs to one account only, since it resets that account's password (`docs/phase-8/web-panel.md`, section 7). Without regard to case: domains have no case and the providers deliver `Ali@example.org` and `ali@example.org` to one mailbox; the check above allows ASCII only, so the `"C"` rules fold exactly A-Z. NULL (no address) is free for every account. The migration stops, naming only the count, when existing rows already share an address; it changes no row |

**Login names.**

| Rule | Value | Evidence |
|---|---|---|
| Characters | `A–Z a–z 0–9 _ . -` | partly verified: the client puts the name into the text `?MyUserId=…?MyAccountName=…?SessionKey=…`, so `?`, `=`, `#`, `&` and blanks would break the zone login. The client checks only that the field is not empty; the exact set is guessed |
| Length | 3 to 32 | guessed; no limit in the client |
| Comparison | ignores case with the `"C"` rules | guessed; prevents names that differ only in case (also a second account because of Caps Lock). Look-alikes such as `I`/`l` or `O`/`0` remain possible |
| Turkish letters | refused, so İ/I/ı/i cannot be confused; `I` equals `i` | follows from the character set |
| Password length | at least 6 at registration | observed: "Your password should be at least 6 characters long." in `MainMenu`. Checked by the login service, not by the table |

**Automatic registration (K21).** If `game.server_settings` has `auto_register = true` and no row matches the folded name, `/login` creates the account and continues as a normal login. With `false` an unknown name is refused like a wrong password. The official client carries the same promise on its login screen: typing ID and password and pressing Login creates the account automatically.

Rules for the login service (owner: Phase 1 login), because every registration costs an argon2 hash and an id:
- Validate before inserting: name pattern, password length, setting `auto_register`. Invalid input never reaches the insert.
- The argon2 hash of the new password is computed first, outside any transaction and lock (on the bounded hashing pool), so no lock is held during the slow step. Then, in one transaction at READ COMMITTED, take a transaction advisory lock on the folded name, look the name up (each statement sees the latest committed rows, so a name committed by the previous lock holder is found), then insert. Two first logins with the same name therefore do not race on the unique index; the second one waits and is then checked as a normal login. No `INSERT … ON CONFLICT`: a conflicting insert would still draw an id.
- Limits per source IP and per hardware id (`motherboard` of `/login`) on registrations and on failed logins. The limiter lives in memory only: it keys its counters by an HMAC-SHA256 of the IP or hardware id with a random key made at process start, keeps them for the limit window only, and never writes them to the database or the logs (hardware ids are personal data). A restart clears the counters, which is acceptable for a rate limit. A global limit bounds concurrent argon2 hashes (spec §6.4: semaphore). Values come from config; a client over the limit gets the normal error and a violation record (R-SEC-3).
- With these rules only a crash or a database error can lose an id; 2147483647 numbers are then not a realistic limit. When the identity reaches 2147483648, `account_account_id_check` fails and registration stops; existing accounts keep working. The last id is a metric of the admin API with an alert at 2000000000 (guessed threshold, config).

**Other registration paths of the client: not supported.** The client also has a "Create an account" form (account name, e-mail, password twice, at least 6 characters), a link to the official website's registration page, an e-mail security request (`action: send_mail` to `<host>security`) and a one-time-code field after login (`LoginAuthTextBox`, `WBP_GenericInputOTP`). The server offers none of them in Phase 1: the website is not part of the project (K23), and the client's mailed-code login is not offered (since K412 (2) the table keeps a TOTP secret; the item lock and, since K414 (4), the game login ask its code through the client's code field). Since K123 the table keeps an optional e-mail address (`email`, for the session token's `email` claim), which only the account web panel collects (its registration and its "add e-mail" form, K308 (8), K309 (4)); the client's forms above stay unsupported. The form's request was not traced; if it reaches the server, it is answered with an error. Listed on the gap list.

**Life cycle.** Accounts are never deleted, only closed (`status = 'closed'`): the login is refused, the characters stay as they are, name and id stay taken. A hard delete fails because of the foreign keys. Bans are not a status but rows of `game.character_punishment`.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Only what login and zone entry need, plus the account bank money | task scope; everything else of HDKO `users` is web shop data | K40 |
| 2 | `authority` is stored here only, not in `game.character` as the example of N-19 showed (corrected in fix round 1) | it decides GM rights, so there must be one place. `PlayerInfoDb` is no proof for a per-character value: it also contains account name and session key. The client requires 0x03 and 0x31 to carry the same number | SDK, GM check in the client |
| 3 | The values 11 (muted), 12 (attack disabled) and 255 (banned) of `AuthorityTypes` are not used | punishments express the same with a start and an end | SDK `PunishmentDetails` |
| 4 | `nation` on the account and on each character, tied by a foreign key | the client reads one nation for the whole list and creates characters with it; the character row needs it on the wire. The key makes a mixed account impossible | client widgets |
| 5 | The seal password is a column of its own, not a second use of `password_hash` | the client's window takes digits only and the user wants a password of its own; HDKO has one too | K193 (2) |
| 6 | The password is created in the database transaction of the first protected item, where the column is still NULL | either both exist or neither; a second creation is a conflict, never an overwrite | K193 (2), R-ARCH-7 |
| 7 | Rise Cash is an account balance, Action Points stay on the character | the user's decision; the official shop shows one balance per login | K203 (1) |
| 8 | `cash` is not kept in memory (unlike `bank_money`) | the tick never reads it; a purchase spends it with `UPDATE … SET cash = cash - price WHERE cash >= price` in the purchase's transaction, so two purchases at once cannot both spend the last coin (K171: the database only where a commit must be durable) | K171, K203 |
| 9 | Two-factor authentication (TOTP) is two columns of the account: the encrypted secret and its enable time; the item lock asks its code once it is on, and since K414 (4) the game login too (`/login` answers `redirect: "security"`, `/security` takes the code) | official: the lock uses the account's 6-digit 2FA code (F 17945, 2025-04-01); the secret is encrypted at rest with a key of the server's configuration, so a copy of the database alone gives no codes | K411 (5), K412 (2) |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Does the client send the password as typed or a derived value? | nothing: the hash is made of whatever arrives. If a patch changed the derivation, all passwords would stop working | Phase 1, login work |
| 2 | Which identifiers must be kept for punishments that affect IP or hardware? | that feature | with the punishment feature; needs a decision on personal data |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** tests insert a name differing only in case, a name with `ı`, a readable password (in both hash columns), an id above 2147483647, negative bank money, and delete an account with characters; each must fail.
- **Registration:** two concurrent first logins with the same name create one account and draw one id.
