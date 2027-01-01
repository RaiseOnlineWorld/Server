# P11-024 — `/Teleport` direction is the `isSummon` bool of `Server_GmTeleport` (2026-12-29)

The GM teleport command is **`SocialSystemNativeComponet.Server_GmTeleport(strPlayerName:FString, isSummon:bool)`**
(live dumper, read-only, build 3794). The second parameter **`isSummon` is the direction bit**:

- `isSummon = false` → the GM is teleported **to** the named player (go-to).
- `isSummon = true`  → the named player is **summoned to** the GM (bring-to-me).

So "the direction of `/Teleport <name>`" and the `isSummon` parameter meaning (G-P8-21) are the same question:
the command carries a target name + a direction flag, and the server moves one party to the other per `isSummon`.

## Evidence
- `read_search_objects GmTeleport` → `Server_GmTeleport` (outer `SocialSystemNativeComponet`), and a BP
  `MinimapGmTeleport`.
- `read_functions` on `SocialSystemNativeComponet`: `Server_GmTeleport(strPlayerName:StrProperty @0,
  isSummon:BoolProperty @16)`, Net (c2s server RPC), no return.
- `read_find_refs` on `Server_GmTeleport` → only the class `NetFields` registration + the `Next` sibling;
  **no BP caller**, so the slash-command parser that fills `strPlayerName`/`isSummon` is **native** (the Ghidra DB
  carries no xrefs to confirm the per-command literal, and the "Teleport"/"Summon" command strings below have
  no DB xref).
- Ghidra strings: **"Teleport" @0x1494e3908** and **"Summon" @0x1494e378c** sit adjacent in `.rdata` — the two
  GM actions over the one RPC. "Teleport" = the go-to action (`isSummon=false`); "Summon" = the bring-to-me
  action (`isSummon=true`). The batch's `/ch <name>` is the **Summon** command (`isSummon=true`) paired with
  `/Teleport <name>` (`isSummon=false`) — inferred from the string pair + the parameter; the exact slash-string
  is set in the native parser.

## Confirm (trivial, optional)
As a GM, run `/Teleport <name>` then `/ch <name>` on two characters and watch which pawn moves
(the dumper reads positions read-only). That pins the `/ch`→`isSummon=true` label beyond the string-pair
inference. Mechanism + parameter are already proven.

## Rest of P11-024 (already settled)
- `iRewardType` literal order 1 Exp / 2 Gold / 3 RP / 4 ACP — RE 7b6631e44.
- `ClientCheatFly`/`Ghost`/`Walk` — engine debug calls, no body in a Shipping client (sweep 2026-12-28), never
  sent. `isSummon`/`ShowTopNotice`/`ForceKill`/`AllSsid` closed in `docs/phase-8/re-gm.md`; this note adds the
  `isSummon` direction semantics.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
