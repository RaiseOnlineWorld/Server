# P11-011 — the three zone-login `LoginType` query formats (static-settled, 2027-01-01)

Settled via Ghidra: the client builds the zone-login query string in **`FUN_14577c090`** (build 2026-12-23),
choosing one of three `LoginType` templates. The three format strings (image-relative, `%d`/`%s` are
placeholders — no values):

| LoginType | format string (template) | meaning |
|---|---|---|
| **1** | `?LoginType=1?MyUserId=%d?MyCharacterId=%d?MyAccountName=%s?SessionKey=%s?MyHash=%s?MySecondaryHash=%s?MyClanId=%d` | **initial login** — carries `MyAccountName` |
| **2** | `?LoginType=2?MyUserId=%d?MyCharacterId=%d?SessionKey=%s?TeleportHash=%s?MyHash=%s?MySecondaryHash=%s?MyClanId=%d` | **teleport / zone-change re-login** — carries `TeleportHash`, no account name |
| **3** | `?LoginType=3?MyUserId=%d?MyCharacterId=%d?SessionKey=%s?MyHash=%s?MySecondaryHash=%s?MyClanId=%d` | **reconnect** — minimal (no account name, no teleport hash) |

(String addresses: type-3 `0x14a098790`, type-1 `0x14a098860`, type-2 `0x14a098950`; each referenced once
from `FUN_14577c090` at 0x14577c3e1 / 0x14577c15e / 0x14577c2b5.)

## Reading
The common fields across all three are `MyUserId`, `MyCharacterId`, `SessionKey`, `MyHash`,
`MySecondaryHash`, `MyClanId`. The discriminator is:
- **Type 1** adds **`MyAccountName`** — the first entry into a zone from character-select (the server still
  has the account context).
- **Type 2** swaps in **`TeleportHash`** — a cross-zone teleport / channel change, where the destination
  zone is authorised by a one-time teleport hash instead of the account name (matches the
  channel-change/zone-hop re-login path).
- **Type 3** carries neither — the lightest reconnect (session already established; only ids + session key +
  the two hashes).

So on our server, a zone login must accept all three `LoginType` shapes and validate accordingly:
type 1 by account+session, type 2 by the teleport hash, type 3 by session/hashes only.

## Verdict — **settled** (static)
The three LoginType query formats and their field sets are read directly from the client binary; which type
is sent when follows from the discriminator fields (account-name / teleport-hash / neither). No recording
needed for the shapes. (The server-side validation of each hash is a server concern, not a client shape.)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
