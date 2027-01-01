# Native-tail status — items blocked without a debugger (2026-12-23)

**Build:** 2026-12-23 / live client 3794. **Method:** dumper re-anchoring + static Ghidra.
Read-only; **no debugger** (the client self-terminates under one; its protection is not defeated).
Each item below is static-exhausted; what would settle it is noted.

## Why these are blocked

The peer's prior addresses are from the 17.0.x build and are **stale** on 2026-12-23 (e.g. the
shop-check `0x145798D70` is now a stub; `0x145778A90` and `0x1457A2840` are not functions here).
Re-anchoring by name via the dumper (UFunction → `code_addr`) works, but the bodies then bottom out
in forms static RE can't resolve read-only: struct-field accesses that don't land in defined
functions, and **vtable-indirect** calls whose concrete override needs a live breakpoint to capture.

## E5 — write/read wiring of `m_bBlockTeleportSkillsUsage` (+0x0A9F)

**Known (committed, re-p11-e5-…):** the client-side Blink/Swap gate is
`MMO_Native_Player::m_bBlockTeleportSkillsUsage` (byte @0x0A9F); `RegionAreaEvent_C` is
notification-only; region enum on `MMOSpecialReginon::RegionInfo` @0x02C0. Non-reflected (no BP
read/write).
**Static result:** a byte-displacement search for +0x0A9F (`9F0A0000`) returns hits only in
data/undefined regions — the setter (region-entry) and the cast-time reader are not in defined
functions by this search. **Settle with:** a recv/zone capture while walking into a
`RegionTeleportDisbaled` zone (watch the flag flip), or a read-only breakpoint on the Blink/Swap
cast — both need the debugger that is ruled out, or a dumper live-watch of +0x0A9F while entering
the zone.

## E7 — Summoning Scroll vs the teleport block (Titan's Arena)

**Known:** ties to the same `m_bBlockTeleportSkillsUsage`; `Client_TeleportBlockStatusRep(true)` is
the replicated event that sets the block (name from the peer; not a reflected property on
2026-12-23). The Summoning Scroll is a teleport-class item.
**Static result:** the scroll-use gate that would test the block is native and not isolable by
offset search. **Settle with:** a live dumper read of the block flag + attempt the scroll in
Titan's Arena (does the client refuse it client-side?), or a capture of the scroll-use attempt while
blocked.

## RE-3.2 — faction-change native check + code-0 login return

**Known:** no faction/nation-change **UFunction** is exposed by name (only `LogPlayerFactionChange`
struct + UI textures); the character faction change is native/socket, not a reflected function.
**Static result:** the account-characters-on-own-faction-map check and its result code are
server-side/native; the client's post-code-0 behaviour (does it return to the login screen itself?)
is in the native result handler, not a named reflected function. **Settle with:** a capture of a
faction-change success on the dev server (observe whether the client disconnects to login on its
own, vs waiting for the server kick) — a recording, no debugger needed. Peer's server currently
kicks after a guessed 5 s; the recording would confirm client-initiated vs server-kick.

## fw4 — grandmaster title in the recalc; "level / 10"; captcha kind 4

**Known:** the 17.0.x address `0x145778A90` is **not a function** on 2026-12-23 (stale). The
grandmaster band is `profession_level / 10 → GM1..6`.
**Static result:** the recalc that reads the profession level isn't re-anchored (no grandmaster
UFunction by name; it's inside the native stat/title recalc). Whether "level/10" reads the **lowest**
crafting level, the **highest**, or an own field (offset) is in that native recalc.
`ECaptchaType::PossesNativeObjects` (kind 4) and `Client_ForceCaptchaReason` / client-side gather
block are likewise native. **Settle with:** a capture of a grandmaster title update (which level
drives it) and a captcha-kind-4 event, or a live dumper read of the title/level fields at known
profession levels.

## fw5 RE-5.9 — OnDeathNative PvP point split

**Re-anchored:** `MMO_Native_Player::OnDeathNative` → exec thunk **0x1455A5460**; the thunk unpacks
2 params and calls the body via a **vtable-indirect** call `(*(*this + 0xE80))(this, p1, p2)`. The
concrete override (where the battle-point distribution lives) cannot be resolved statically.
**Settle with:** a capture of a PvP kill with a party present (observe whether each member gets a
split or the full points, and whether distance matters) — a recording, no debugger. K413 (6)
currently splits across the whole party at any distance; the recording confirms.

## Summary

All five are **static-exhausted read-only**. None needs guessing changed: each is parked with its
re-anchored/known facts and a **capture/recording** (not a debugger) that would settle it. The
reflected/BP items of this batch are all resolved and committed.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
