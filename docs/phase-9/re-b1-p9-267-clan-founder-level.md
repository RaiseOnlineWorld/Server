# B-1 / P9-267 — does the client gate clan creation on the founder's level? (2026-12-25)

**Question:** does `ClanCreate.CreateClanEmitServer` / native `ServerCreateClan` / the clan
socket check the founder's level against a fixed number (expected: a level-30 check)?
**Answer: the client does NOT. No founder-level gate exists in the clan-create client BP.**

## Evidence (cue4parse Kismet)

- `ClanCreate.CreateClanEmitServer` emits socket event **`create-clan`** with keys
  `name, symbol, description, application_type, min_level, min_point`. **No
  `SetField`/comparison reads or sends the founder's own level.** The `min_level` /
  `min_point` here are the **new clan's join requirements** (the minimum level / clan-point
  a *future applicant* must have), chosen by the founder — the same pair `update-clan`
  carries (see `re-u8-u12-u14-clan-party-socketio.md`). They are not a gate on the founder.
- A scan of every `ClanCreate` and `ClanSubSystem` function finds **no function that reads
  a character Level and compares it to a constant** (no `Greater/Less/GreaterEqual_Int` on
  a level), and specifically no `== 30` / `>= 30` founder check. The only int compares in
  `ExecuteUbergraph_ClanCreate` are `EqualEqual_IntInt` against `0/1/75` — a text-length /
  state check (75 = a name/description char cap), not a level gate.

## Conclusion

The founder-level requirement for creating a clan (if the server enforces one, e.g. 30) is
**server-side** — the native `ServerCreateClan` / the node server rejects an underage
founder; the client sends `create-clan` unconditionally with the clan's chosen
`min_level`/`min_point` join criteria. The handoff's expected "ClanSubSystem level-30
check" is not present in the client; Phase 6/node must own that gate. (The client will of
course show whatever error the server returns, but it does not pre-check.)

**Method:** cue4parse Kismet of `ClanCreate` + `ClanSubSystem`; per-emit key scan. No player
data, no addresses, no keys.
