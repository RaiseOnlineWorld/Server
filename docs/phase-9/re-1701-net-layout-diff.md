# 17.0.1 vs 17.0.0 net-layout diff — the +1 is non-net; RPC indices unchanged (2026-12-25)

Full 17.0.1 UE5CEDumper artifacts (produced by the user, outside the repo under `C:\riseonlinepoc\docs\`):
- dump: `RiseOnline-Win64-Shipping-dump-Ingame_1701-20261225-154735.jsonl` (classes) + `.objects.jsonl`
- usmap: `RiseOnline-Win64-Shipping-Ingame_1701.usmap`
- SDK header: `RiseOnline-Win64-Shipping_SDK-Ingame_1701.h`; symbols: `…_symbols-Ingame_1701.txt`

Diffed the class dump against the 17.0.0 dump (`…dump-Ingame_17-20261223-021647.jsonl`) for the Z-path /
heartbeat classes:

| class | 17.0.0 → 17.0.1 funcs | change |
|---|---|---|
| **MMO_Native_Player** | 751 → 752 | **+1 `isCareerCrafting`** |
| **MMOPlayerController_C** | 514 → 514 | none |
| **ModularPlayerCharacter_C** | 521 → 521 | `changeChannel` → `ChangeChannel` (rename only) |
| **MMOPlayerState_C** | 174 → 174 | none |

## The +1 is NOT a net function
`MMO_Native_Player.isCareerCrafting()` → `BoolProperty` return, flags `0x14020401` — a BlueprintPure/
Final getter, **FUNC_Net (0x40) is NOT set**. A non-replicated getter does **not** enter the class net
cache, so it **does not shift any net RPC index**. The earlier "a new net function shifted the RPC
indices" hypothesis is therefore **not** what the +1 is.

`ModularPlayerCharacter_C`'s only delta is a **capitalization rename** `changeChannel`→`ChangeChannel`
(IntProperty `ChannelNumber`, flags `0xC020000` — BlueprintEvent, not FUNC_Net). Also not a net-cache
change.

## Conclusion — the RPC index layout is unchanged 17.0.0 → 17.0.1
For the core gameplay classes, the **net RPC indices did not move**: `MMOPlayerController_C` is
byte-for-byte the same net-function set (so `ServerGetNpcClinet` stays #175 and `E106F975E` stays
#191), and the character gained only a non-net getter. **The 2026-12-17 catalog net layer is valid for
the 2026-12-23 (17.0.1) client** — no renumbering. This matches the peer's finding that Z broke because
the dev server was on the wrong content/build, not because of a net-layout change (and that the
"client sent no attack/target RPC" log was a false lead — wire.log only records unimplemented RPCs).

- Closes the dump-pending in `re-z-1701-net-layout-check.md` (property offsets already shown unchanged;
  now the function side is settled too: +1 is non-net).
- Closes `re-e106f975e-gm-heartbeat.md` item (d): E106F975E index **191 unchanged** in 17.0.1.

## Follow-up for the peer
For full certainty over all 14 classes, run `make_cache.py --check` with the new `Ingame_1701` dump
(path above) against `catalog/builds/2026-12-17`; the Z-path classes above are already confirmed stable,
so a new net function (if any) would have to be on one of the other classes and not on the Z path.
