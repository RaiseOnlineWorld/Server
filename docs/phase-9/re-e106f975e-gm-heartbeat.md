# MMOPlayerController_C.E106F975E — the "ClientIsGM?" GM-status heartbeat (2026-12-25)

`MMOPlayerController_C.E106F975E(ClientIsGM? : bool)` — a BP-compiler-generated custom-event name (the
hex is the K2 custom-event GUID the Blueprint compiler emitted, not a hand-written name). c2s,
reliable, NetServer|Owning; catalog c2s rec index **191** (2026-12-17 layer). The client sends it
~880×/session (≈ every 1 s). Live dumper (build 3794) + BP kismet of `MMOPlayerController.uasset`.

## (a) Meaning + caller
The event's body is the standard BP net-event stub that dispatches into
`ExecuteUbergraph_MMOPlayerController` at the event's offset; its ubergraph logic references **IsGM**.
So E106F975E is a **periodic client→server report of the client's own GM status** ("ClientIsGM?").
The ≈1 s cadence (880/session) is a looping timer in the controller ubergraph (a `SetTimer`/
`SetTimerDelegate` loop — the controller has 44 SetTimer / 14 SetTimerDelegate sites; the exact node
driving E106F975E sits inside `ExecuteUbergraph` and was not isolated to a single statement here).

## (b) What the bool carries + who sets it
`ClientIsGM?` carries the client's **local IsGM flag** — whether this client currently considers itself a
GM (the player authority / GM-mode state; authority 0 = GM / 250 = limited GM, per the GM-authority
model). It is read from `IsGM` on the controller/player, not computed fresh per call.

## (c) Server reply + what happens with no answer
E106F975E has **no return value** and is NetServer reliable — a **one-way, fire-and-forget** report.
There is **no s2c reply** and the client does **not** wait for or gate anything on an answer (no return
pin to branch on). So an unanswered call does **not** block GM tools, targeting or input on the client.
Its purpose is **server-side**: it feeds the anti-cheat **GM-mode-consistency** check — the client's
claimed GM status is compared against the server's record, and a mismatch triggers the AC's
`QuitGame` path (see `docs/anticheat-surface.md`: "GM-mode-mismatch → QuitGame"). It is a GM-mode
heartbeat / anti-spoof, not a feature RPC.

## (d) Did its index/signature change in 17.0.1?
Signature unchanged (still one `bool` param, no return). The **index** (191 in 2026-12-17) moves only
if a net function sorting **before** "E106F975E" in name order was added to the `MMOPlayerController_C`
net cache in 17.0.1. We confirmed `MMO_Native_Player` gained +1 net function and `PlayerControllerNative`
is unchanged; whether the controller net cache gained one (shifting 191) needs the full 17.0.1 object
dump + `make_cache.py --check` (same blocker as `re-z-1701-net-layout-check.md`). Being a fire-and-forget
heartbeat, an index shift here would make our 17.0.0 server mis-bucket the report but would **not** by
itself block Z (each RPC is its own bunch).

## Status
(a) GM-status heartbeat via ExecuteUbergraph + IsGM, ~1 s timer — RESOLVED (exact timer node inside the
ubergraph, not isolated). (b) bool = client IsGM — RESOLVED. (c) no reply, no client gating; server-side
AC GM-mode-mismatch check — RESOLVED. (d) index-change — pending the full 17.0.1 dump.
