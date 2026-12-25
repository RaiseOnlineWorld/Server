# G-P2-14 — the reconnect stray byte is a SHIM artifact (host_redirect.cpp) (2026-12-25)

Follow-up to `183333b13`. The controller's hypothesis — our shim's in-place URL patch leaves a leftover when
the replacement is shorter — is **confirmed by the shim code** (`eos-shim/host_redirect.cpp`). This explains
why the official server never sees the byte: it is produced by our own patch, not by the stock client. No
player data; no IP literals (the shim's local host is written here as "<LOCAL>").

## The replacement lengths (UTF-16 units / TCHARs)
The socket endpoints are replaced by a **shorter** local URL:
| endpoint | original (chars) | replacement (chars) | delta |
|---|---|---|---|
| chat  `https://chat.riseonlineworld.com:8443/`    | 38 | 27 | −11 |
| auction `https://auction.riseonlineworld.com:8443/` | 41 | 27 | −14 |
| clan  `https://clan.riseonlineworld.com:2096/`    | 38 | 27 | −11 |
| login `https://login.riseonlineworld.com/`        | 34 | 22 | −12 |
(The replacement is `https://<LOCAL>[:port]/`.) Wide-byte sizes are ×2 (e.g. chat 76→54 bytes).

## What the shim writes after the shorter replacement — the inconsistency
Two patch paths, and they differ in how they treat the tail:
- **`PatchAt`** (the blind `.rdata` / MEM_PRIVATE scan, `ScanOnce`) writes dst then **zero-fills** the whole
  remaining original span: `memcpy(at,buf,dn); for (i=dn; i<srcBytes; i++) at[i]=0;`. Then `FixLengthsOnce`
  rewrites the owning FString's `ArrayNum` to the new length. → clean buffer + clean length.
- **`PatchGiFString`** (the DETERMINISTIC GameInstance-offset patch — THIS is the one that patches the socket
  URLs `SocialSocketUrl`/`AuctionSocketUrl`/`ClansSocialURL`/`LuckyDraw`, offsets 0x54C0/0x54D0/0x54F0/0x54E0)
  writes dst, then **one** null (`data[dlen]=0`), and sets `fs->Num=dlen+1` — but it **does NOT clear the
  leftover tail**. Positions `[dlen+1 .. Max)` keep the ORIGINAL URL's trailing TCHARs (e.g. `com:8443/`).

Two concrete ways that leftover becomes the 12th path byte on reconnect:
1. **FString length counts the null.** `ArrayNum` includes the terminator (shim comment confirms). After the
   GI patch, `Num = dlen+1`. If the socket.io/engine.io client copies the stored base URL by `Num` TCHARs
   (not `Num−1`) when it re-derives the path on reconnect, it copies the trailing **`\0` (0x00)** as a real
   character — a byte < 0x20, exactly the symptom. The first connect builds the path fresh (clean
   `/socket.io/`); the reconnect reuses the stored, patched FString and takes the counted null.
2. **A copy whose `ArrayNum` was never fixed.** `FixLengthsOnce` only rewrites `ArrayNum` where it still equals
   `origChars(+1)`. A heap copy the socket.io client made of the base URL (its own `std::string`/buffer) is not
   in that registry, so if that copy carried the original length it reads dst + the **uncleared leftover**
   (from `PatchGiFString`) past the null → a stray trailing TCHAR leaks into the reconnect path.

Either way the stray byte is a **shim-side** artifact of a shorter in-place replacement whose tail/length is
not fully normalized on the GameInstance path.

## Fix belongs in the shim, not our server's parser
- In **`PatchGiFString`**, after writing dst+null, **zero-fill the rest of the buffer** up to `Max`
  (mirror `PatchAt`): `for (int i=dlen+1; i<cap; i++) data[i]=0;`. Then any over-length or null-inclusive read
  yields 0x00s, not leftover URL chars, and a correct length read is unaffected.
- Keep `Num=dlen+1` (UE convention: ArrayNum includes the null). Do **not** change the server's socket.io path
  parser to tolerate the byte — the official server never emits it, so tolerating it would mask the real
  (shim) defect.
- **Verify** with a live reconnect capture (break on the reconnect URL builder, read the 12 bytes) to confirm
  the exact value: expected **0x00** (the counted FString null) per theory 1, or a leftover TCHAR (`m`/`/` low
  byte) per theory 2. That one capture distinguishes the two and confirms the zero-fill fix.

## Client-side builder confirms the mechanism (Ghidra, build-3794)
The socket.io/engine.io URL builder is **`FUN_1453f9870`** (reads `/socket.io/` at 0x149e9d640 via an SSE
`MOVSD`, which is why a `lea`-scan missed it). Two paths, matching the symptom:
- **First connect** — when the stored path is exactly `"/"`, it builds the **inline literal `/socket.io/`**
  (immediates `0x2e74656b636f732f` = "/socket." + `0x2f6f69` = "io/", length `0xB` = 11). Clean 11 bytes.
- **Reconnect** — it reuses the **stored path FString at `param_1+0x5b8` (length `param_1+0x5c8`)** and builds
  `'/'` + stored_path + NUL (`*(u8*)p=0x2f; memcpy(p+1, stored, len); p[len+1]=0`). The final URL is then
  `<scheme/host>` + that path + `"?EIO=4&transport=websocket"`.
⇒ the reconnect path is taken from a **stored** string, not the clean first-connect literal. If that stored
path carries one extra TCHAR (the shim's uncleared leftover / counted-null from the base URL it was derived
from), it becomes the 12th byte. The exact value is whatever sits at `param_1+0x5b8[len]` at runtime — read it
on a reconnect to confirm 0x00 vs a leftover char. This is the client half of the shim-side cause above.

---
Row updated: G-P2-14 cause = shim `host_redirect.cpp` in-place shorter-URL replacement. `PatchAt` zero-fills +
fixes length (clean); `PatchGiFString` (the socket-URL GI patch) writes dst+one-null, sets Num=dlen+1, but does
NOT clear the tail → leftover original TCHARs / counted-null leak into the reconnect `/socket.io/` path. Fix =
zero-fill the tail in PatchGiFString (shim), not the server parser; confirm the exact byte with a reconnect
capture. Evidence: `eos-shim/host_redirect.cpp` (PatchGiFString vs PatchAt). No player data, no IPs, no keys.
