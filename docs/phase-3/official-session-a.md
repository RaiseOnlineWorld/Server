# Phase 3 official session A: combat and progression (facts)

The facts of the recorded official session (2026-12-12, the observation Priest class 112 Paladin,
level 82, official server, Dorion start) for **session A (combat and progression)** of
`observation-protocol.md` §5. The capture, the proxy method, the streams and the full mining are in
[official-sessions.md](official-sessions.md) and [official-session-mining.md](official-session-mining.md);
this file is the session-A reading of them (the session was recorded as one sitting with session B).

R-SEC (K125 / R-SEC-1): no key material, no account identity, no server IPs, no other players; the
character is "the observation Priest".

## What was done (protocol §5)

R-only Beasts, monster hits, Holy Shock II ×10 / III ×5, heals and heal-over-time ×3, every Priest
buff ×1, sitting regeneration (90 s), town-return refusals, an in-combat channel-change attempt,
the death step, 19 Mountain Harpie / Cunning Harpie kills.

## Facts (sample counts and verdicts, from the mining)

| Item | Samples | Verdict |
|---|---|---|
| Profile at login | 6 logins | attack 1332, defence 341, max HP 4154, max MP 3336 exact; premium type 0 (K142 base rate) |
| Basic attack | 30 hits (25 non-lethal) | per-swing c2s 0x06 confirmed 30/30; interval 1.49 s consistent (median 1.501 s); spread consistent with 0.2 (0.1 and 0.15 refuted); weapon wear exact 193/193 |
| Skill hits | 223 `Superior Impact` casts, 0 Holy Shock | type-1 damage consistent; `Torture` = defence × 0.70 consistent; MP = `Msp` exact for 9 skills; `Superior Impact` re-use window 0.69–0.72 s differs from `ReCastTime` 0.5; type-3 damage still open |
| Heals | 63 heals | amount = `FirstDamage` exact; HP after = min(before + amount, max) exact 67/67; no heal-over-time used |
| Buffs | 6 own buffs, 6 debuffs on monsters | display recalc exact; the attack buff's damage effect is not the displayed attack (effective 2111–2148, displayed 2176) |
| Hits taken | 250 melee hits, ~590 DoT ticks | HP loss = pre × 85/100 (class-12 passive) and armour wear from the pre-passive amount, consistent 227/229; subtractive defence form suggested, not fitted |
| Sitting | 5 HP + 5 MP ticks | sitting HP 309, MP 153 exact; sit carrier = c2s 0x18/0x02 → s2c 0x18 flag 2; tick interval 5.08 s |
| Experience | 19 kills | 4692 per Mountain Harpie ×18 (constant), 11956 Cunning Harpie; eligibility per monster, not by level difference |
| Death | 1 | loss 221,315,968 = 4 % × 5,532,899,200 exact (K142) |
| Town return, channel | 5 refusals; 0 channel changes | reason 2 = 3.0 s window, value = seconds left; started by damage taken and by an accepted town return; channel change not done |

## Sample status against the pre-registered numbers (OP §8.1/§8.2)

N1 R hits 25 of 100 (0 toward the test: profile L82, not M1); N2 `Superior Impact` 193 non-lethal
(largest group 72, Mountain Harpie buffed attack 2176); N3 hits taken 250 (Mountain Harpie at
defence 641: 118); K1 kills 18 Mountain Harpie + 1 Cunning Harpie; R1 sitting ticks 5 HP + 5 MP;
K2 drop kills 0 (session C not done). The parity verdicts are in [parity.md](parity.md).

## Open points after the session

The list of `official-session-mining.md` §"Still open after this session": type-3 damage and its
rider, heal-over-time amounts, how the attack buff enters the damage, monster defence and
resistances (Θ only), a `Superior Impact` on a player target, the monster → player formula, the
monster DoT amount, the `Superior Impact` re-use window source, the tick interval 5.08 s vs a 5 s
timer, sitting R1 and the stand-up record, the experience distance gate and share, the level-up
refill, town-return reasons 1 and 3, a channel change in combat, and the drop chances (session C).
Its register rows are in [guessed-values.md](guessed-values.md); the RE side is in [RE.md](RE.md).
