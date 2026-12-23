# Phase 3 — mining of the official session 2026-12-12 against the formula specifications (Tasks 10b, 11b)

The "mine" half of Phase 3 Tasks 10b and 11b. Input: the official session of 2026-12-12 (`official-sessions.md`). Checked against `formulas-attack-defence.md`, `formulas-skill-damage.md` and `formulas-progression-loot.md` (cited as AD §n, SD §n, PL §n), the observation protocol (`observation-protocol.md`, cited as OP §n; its §8 numbers are fixed, R-TEST-5) and `blockers.md`. Rules: K33, K125, K134, K141, K142, R-SEC-1, R-PROTO-1. Written 2026-12-12.

**Security (K125, R-SEC-1).** The zone TCP was decrypted in memory by `ro-pcap` with the fixed key and each stream's own nonce frame. No session-key file was opened or copied. The character is "the observation Priest", other players are "another player". No player id, character id, actor id of a player, name or address appears below. Monster names, levels, item and skill numbers are game data. Every local tool output was deleted after this document was written.

## 0. Method and sources

**Capture.** `captures/phase3-official-20261212-173003_00001_20261212173003.pcapng` (POC repository), 217 k packets. Times below are **capture-relative seconds** (frame time from `tshark`, frame number → time only). Frames are pcap frame numbers.

The capture holds **six** zone TCP streams and six UDP sessions, not three. The write-up's "three" are the three zone servers; the character returned to two of them.

| Stream | Zone (UDP `SetZoneName`) | Zone TCP port | TCP frames | Capture time (s) | Content |
|---|---|---|---|---|---|
| S0 | Dorion 1 (7000) | 27000 | 806–4857 | 338–409 | login, `Sprint`, gate |
| S1 | Lunaskar Kingdom 1 (2000) | 22000 | 4891–29532 | 413–643 | basic attacks (R) on Bandit Mage, Stalker, Treant; first buffs and heals; archers |
| S2 | Haddar Lighlands 1 (3000) | 23000 | 29583–45499 | 646–799 | first Mountain Harpie fight (`Superior Impact`), hits taken |
| S3 | Lunaskar Kingdom 1 | 22000 | 45555–65460 | 800–983 | `Superior Impact` with the attack buffs on Poisonous Rock, Flame Rock |
| S4 | Haddar Lighlands 1 | 23000 | 65502–210896 | 985–2240 | bulk: Mountain Harpie, Cunning Harpie, Gloomgong, Ogre, `Torture`, heals, town returns, death, sitting, shop, equip, inventory |
| S5 | Lunaskar Kingdom 1 | 22000 | 210919–216775 | 2241–2300 | refused gate requests, end |

**Tools.** `ro-pcap walk-tcp` (all frames) and `walk-zone` at the `phase-3-combat` tip `4cde1c9c`, built and run through the test queue in worktree `p3-a`. Three local, uncommitted instrumentation patches were needed. They are tool gaps for Task 17:

- **G-M1. `walk-zone` silently skips the RPCs of a component sub-object.** A content block whose object is a sub-object is resolved by `class_named(instance name)`. A component's instance name (`SocialSystemComponent`) is not a catalog class name (`SocialSystemComponent_C`), so the block is dropped without a problem counter. The local patch tried `<name>_C` (and stripped `_GEN_VARIABLE`). Item 12 depends on it.
- **G-M2. `walk-tcp` withholds the whole s2c 0x31/0x01 `inventory_full_sync`**, because it names a player. The local patch printed only its non-identity fields: level, experience, gold, premium type/time/infos, authority, HP, MP, stat points and the bag list. No name, id or key.
- **G-M3. `walk-zone` does not list the opens and closes of `DropBox_C` channels.** Needed for the box life. The local patch printed them.

Further gaps, not patched:
- `OpenLootContainer`, `SendServerShopBuying`, `SendServerShopSelling` have no parameter codec (bit length only).
- The frames of `RegeneServer`, `Server_ClientReviveReady` and `LootItem` are not printed (they are not in `PARAMETER_RPCS`).
- c2s 0x22 (5 bytes) and c2s 0x18/0x02 (2 bytes) are uncatalogued. The walker withholds 0x22's bytes because the opcode could hold a text.

**No step markers.** No `#a…`/`#b…` marker reached the chat records, and the marker log has none. Steps were therefore reconstructed from the records.

The session departs from OP §5–§6 in five ways:
- the character is **Priest L82** (OP's Priest L82, P82 of offline §1.1), not Priest L57;
- the monsters are Bandit Mage L52, Stalker L51 and Treant L49 (R hits, Lunaskar) and **Mountain Harpie L60** (most of the rest, Haddar Lighlands), not the Beast;
- the protocol's skill S1 (OP §4.4) is `Superior Impact`;
- **no Holy Shock was cast**;
- no channel change and no repair were done.

### OP §8 sample status

The pre-registered tests are defined for Priest L57 on M1 (OP §8.1). Samples of another profile belong to other groups (OP §8.2): they are reported here, not tested.

| Name | Fixed number | This session | Toward the test |
|---|---|---|---|
| N1 R hits | 100 | 25 non-lethal R hits (4 monster types; largest group 10) | 0 (profile L82, not M1); no R group reaches 100 |
| N2 S1 hits | 30 | 193 non-lethal `Superior Impact` hits; largest group 72 (Mountain Harpie, displayed attack 2176) | 0 for P-DMG (profile); the L82 group reaches 30 |
| N3 hits taken | 60 | 250 melee hits; Mountain Harpie at defence 641: 118 | 0 for P-HIT (profile); the L82 group reaches 60 |
| K1 kills with experience | 20 | 18 Mountain Harpie + 1 Cunning Harpie | 0 (profile); the Mountain Harpie group has 18 < 20 |
| R1 sitting ticks | 10 HP + 10 MP | 5 HP + 5 MP | not reached |
| K2 drop kills | 300 | 0 (session C not done) | — |

## Summary

| # | Item | Samples | Verdict |
|---|---|---|---|
| 1 | Profile at login | 6 logins | attack 1332, defence 341, max HP 4154, max MP 3336: **exact** (AD §1.5, §1.6, `blockers.md` MaxHP/MaxMP). Premium type 0 (K142 base rate applies) |
| 2 | Basic attack | 30 hits (25 non-lethal) | per-swing c2s 0x06 **confirmed** (30/30). Interval 1.49 s **consistent** (median 1.501 s). Spread **consistent with 0.2** (0.1, 0.15 refuted). Weapon wear `trunc(sqrt(dmg×0.05))` **exact** 193/193 |
| 3 | Skill hits | 223 `Superior Impact` casts, 0 Holy Shock | type-1 damage **consistent** with SD §6.2 + GetMagicDamage. `Torture` = defence ×0.70 **consistent**. MP = `Msp` **exact** for 9 skills. `Superior Impact` re-use window 0.69–0.72 s **differs** from `ReCastTime` 0.5. **Type-3 damage still open** |
| 4 | Heals | 63 heals | amount = `FirstDamage` **exact**; HP after = min(before + amount, max) **exact** 67/67. No heal-over-time used |
| 5 | Buffs | 6 own buffs, 6 debuffs on monsters | display recalc **exact** (STR +30 → 1451; ×1.5 → 2176; Shelter +300; Undying +20 % of the base defence; Chosen +2000). **New: the attack buff's damage effect is not the displayed attack** (effective 2111–2148, displayed 2176) |
| 6 | Hits taken | 250 melee hits, ~590 DoT ticks | tabulated. HP loss = pre × 85/100 (class-12 passive) and armour wear from the pre-passive amount: **consistent** 227/229 (SD §7.4 step 8c, §8.3). Suggests a subtractive defence form; not fitted |
| 7 | Sitting | 5 + 5 ticks | sitting HP 309, MP 153: **exact** (PL §4.1). Sit carrier = c2s 0x18/0x02 → s2c 0x18 flag 2 (**new**). Tick interval 5.08 s |
| 8 | Experience | 19 kills | 4692 per Mountain Harpie ×18 (constant), 11956 Cunning Harpie. Eligibility is per monster, not by level difference (**new**) |
| 9 | Death | 1 | loss 221,315,968 = 4 % × 5,532,899,200: **exact** (K142). Sequence recorded |
| 10 | Town return, channel | 5 refusals; 0 channel changes | reason 2 = 3.0 s window, value = seconds left (**new**), started by damage taken and by an accepted town return. Channel change not done |
| 11 | Shop, sell, equip, inventory | 2 buys, 3 sells, 1 unequip/equip, 5 moves | buy = `BuyPrice` × n **exact**. Sell = `BuyPrice`/5 **exact** (also for a worn item). Unarmed attack 113 = D 3, c 0 **exact** ("Damage 1" refuted). No repair |
| 12 | Loot | 25 own boxes, 18 gold drops, 3 items; 0 drop-info RPCs | `GetItemDropInfoOnServer` **0** (both directions). Box life 30 s (`boxLife` 0) (**new**). Gold consistent with mode 3 |
| 13 | Archers | 42 s2c 0x21 | one s2c 0x21 per cast; one s2c 0x14 per landed arrow (≤ `NeedArrow`) (**new**, settles "phase 3 per arrow") |

---

## 1. Character profile at login

**Samples:** 6 logins (S0–S5). Each has s2c 0x13/0x02, 0x31/0x01 and 0x03/0x01; 0x03/0x01 is withheld (it names a player). **Frames:** S0 0x13/0x02 1009, 0x31/0x01 1045; again at 4972/5007, 29642/29694, 45619/45648, 65560/65578, 210985/211008.

| Field | Value |
|---|---|
| Level (0x31/0x01) | 82, all 6 logins |
| Base STR, STA, DEX, INT, CHA; item bonus; skill bonus | 255, 152, 55, 75, 50; 45, 56, 0, 8, 0; 0 |
| Attack, defence, max HP, max MP (0x13/0x02) | 1332, 341, 4154, 3336 |
| Ability pairs | ItemMaxHp 290, ItemMaxMp 302, ItemPhyAc 207, MaxWeightBonus 250; gear score 1989 |
| Weapon | `Earthshaker (+7.1)` 146110047: `Damage` 156, `Delay` 149, `PoisonDamage` 70, `Duration` 11500, kind 42 (named by the c2s 0x29/0x00 unequip, frame 207258; durability 10534 at the first hit, 8488 at the unequip) |
| Premium (0x31/0x01) | `premium_type` 0, `premium_time` 0, `premium_infos` empty, 6 of 6 logins |
| Authority | player |
| Experience at the first login; gold | 4,133,225,673 (74.7 % of `MaxExp[82]` 5,532,899,200); 1,712,998 |
| Free stat points | 0; spent 297 = 5·82 − 113 (PL §3.1) |

| Check | Computation (spec) | Result |
|---|---|---|
| Attack (AD §1.5) | D 156, c 0.00025, L 82, S 300: `trunc(959.39996 + 265.19998)` = 1224; + (255 − 150) + 3 | **1332 = 1332** |
| Defence (AD §1.6) | (207 + 82) × 1.0 = 289; + (152 − 100) | **341 = 341** |
| Max HP (`ComputeMaxHP`) | S 208: `trunc(82²·0.0015·208 + 0.1·82·208 + 208/5 + 20)` = 3864; + 290 | **4154 = 4154** |
| Max MP (`ComputeMaxMP`) | M = 75 + 8 + 30 = 113: `trunc((82·0.0015 + 0.2)·82·113 + 113/5 + 20)` = 3034; + 302 | **3336 = 3336** |

**Verdict:**
- All four values **match the specification exactly**. This is the same profile as P82 in offline §1.1.
- **K142: the account had no premium** (`premium_type` 0). So the death in item 9 is the base-rate sample.

## 2. Basic attack (R)

**Samples:** 30 landed R hits, all by the observation Priest at attack 1332 with no attack buff (25 non-lethal, 5 lethal) — against N1 = 100, toward which none of them counts (OP §8). **Frames:** S1 7783–8934 (Bandit Mage), 12648–14586 (Stalker), 25135–26093 (Treant); S2 36544; S4 127939–128118, 194555.

**Per-swing model — confirmed.**
- Each of the 30 hits is preceded by exactly one c2s 0x06 (11 bytes: `06 01 01` + u64 target). There are 30 c2s 0x06 in the capture and no other.
- The hit records arrive together, 0.033–0.096 s after the c2s 0x06: s2c 0x34/0x00 (weapon), 0x15/0x02 and s2c 0x06.
- A further swing on a surviving target needs a new c2s 0x06 (R3-06 settled).

**Interval:** 24 gaps between consecutive c2s 0x06 within a fight.

| n | Median | Min | 19 of 24 within | Others (user pauses) | AD §6 |
|---|---|---|---|---|---|
| 24 | 1.501 s | 1.470 s | 1.470–1.533 s | 1.604–1.724 s | `clamp(149 × 0.01, 1, 2) / 1.0` = 1.49 s |

Verdict: **consistent**. The client paces the swing; the capture jitter is about ±0.03 s.

**Hit values** (s2c 0x15/0x02, `scope` 1, `attached_value` = −damage as a two's-complement u32, `hp` = HP after):

| Target (max HP) | Non-lethal hits in order | Lethal (= HP left) |
|---|---|---|
| Bandit Mage L52 (3296) | 566, 568, 554, 551, 550, 544 | 127 |
| Stalker L51 (2896) | 578, 591, 572, 571, 596, 573, 590, 576, 574, 583 | 132, 144 |
| Treant L49 (3440) | 558, 580, 582, 560, 578, 567 | 187 |
| Mountain Harpie L60 (16480) | 499, 499, 508 | 63 |

**HP before each hit.**
- HP after = HP before − hit for every hit, except where a monster regeneration tick fell between two hits.
- That happened 4 times in the R fights and 33 times in all fights. The gain is `trunc(5 % × max HP)` in all 33 (3 more gains of other sizes are attribution artefacts): Bandit Mage 164, Stalker 144, Treant 172, Mountain Harpie 824, Cunning Harpie 1397, Flame Rock 819, Poisonous Rock 568.
- New fact: **monsters regenerate 5 % of their maximum HP per tick, also in combat.** From two monsters whose ticks fall between hits, the period is 8.35–9.55 s.

**Deterministic part and spread** (AD §2.2–2.4 + SD §4.3 elemental term).
- A hit is `trunc(r×0.3 + hitB×0.85)` + the weapon's poison term. hitB = `idiv(2×100×attack, ac + 240)`. r is drawn from `[0, trunc(hitB×0.2)]`.
- The monster's defence `ac` and its poison resistance (which sets the elemental term e) are server data (AD §2.2, PL §9.2). They are fitted as one pair (OP §8.3, p = 1 per term).
- Mountain Harpie has both R hits and `Superior Impact` hits at attack 1332. The joint fit leaves Θ = {ac 335…352, e 88…116} (55 pairs).
  - So its poison resistance is not 0: e = 201 at resistance 0, and 201 is outside Θ.
  - The R-only monsters leave Θ non-empty, with e unresolved.
- **Spread factor.** The fit is a range check only:
  - For Mountain Harpie, 0.1 and 0.15 leave Θ empty, so they are **refuted**.
  - 0.2 is the smallest factor that fits.
  - 0.25 and 0.3 also fit, but they make the observed range of the 26 `Superior Impact` hits (66 of the predicted ~99 / ~119) unlikely (P ≈ 0.005 / 0.0003 for uniform draws).
  - The three R groups of 6 or more hits show a width of 24–25, which is the predicted `0.3 × trunc(0.2 × hitB)` at hitB ≈ 400.
  - **Verdict: consistent with the compiled 0.2** (AD §8 open point 1). Not proven, because the monster data are server-side.
- The deterministic part cannot be checked exactly without the monster's `m_sTotalAc` and resistances: **still open (server data)**.

**Weapon durability** (SD §8):
- s2c 0x34/0x00 slot 6 after every hit. The loss equals `trunc(sqrt(dmg × 0.05))` in **193 of 193** R and skill hits.
- Examples: 544–596 → 5; lethal 127, 132, 144 → 2; 63 → 1; 187 → 3; `Superior Impact` ~1450 → 8; ~2300 → 10; lethal 820 → 6.
- A lethal hit wears by the HP that was left, not by the rolled damage. **Exact.** This replaces the register row "−1 per landed R hit", which held only for 20-HP targets.

**s2c 0x15/0x02 for a non-lethal hit:**
- `attached_value` = −damage, `hp` = HP after, `scope` 1, `event_flag` 0, `actor_registry` 0, `name` = the monster's name.
- **Observed**: register row "s2c 0x15/0x02 for a non-lethal hit" resolved.

## 3. Skill hits

**Samples:**

| Skill | c2s casts | Accepted | Non-lethal damage records |
|---|---|---|---|
| `Superior Impact` 30156912 | 223 | 213 | 193 (on 6 monster types) |
| `Torture` 30157024 | 11 | 6 | — |
| Holy Shock II / III | **0** | — | — |

N2 = 30 is not met for Priest L57 / M1.

**Frames:**
- `Superior Impact`: 36650–195384.
- `Torture` 0x23 on monsters: 123557, 139505, 159615, 165139, 168997, 175264.

**0x19 phase bytes.** c2s 0x19 byte 1 ("caster type"):

| Skill (`CastTime`) | Phase 1 | Phase 3 | Phase 1 → 3 |
|---|---|---|---|
| `Therapy` (15) | 13 | 11 | 1.446–1.534 s (median 1.484) |
| `Uplift` (15) | 23 | 19 | 1.446–1.539 s (median 1.517) |
| `Chosen` (15) | 5 | 4 | 1.535–1.601 s |
| `Shelter` (15) | 5 | 4 | 1.551–1.607 s |
| `Torture` (15) | 11 | 6 | 1.566–1.619 s |
| `Dispel` (15) | 1 | 1 | 1.398 s |
| `Superior Impact` (0), `Sprint` (0), `Strength of the Beast` (0), potions | yes | none | — |
| `Aarvad's Myth` (5) | 4 | none | effect 0.08 s after phase 1 |

- **Phase 3 is sent once `CastTime`/10 s has passed, for `CastTime` 15.** The s2c 0x20 result and the effect (0x23, 0x15) follow phase 3.
- A phase 1 that is never followed by phase 3 is an interrupted cast. The client sends c2s 0x16 `send_remove_skill_lock` after it.
- `Aarvad's Myth` (`CastTime` 5) behaves like an instant cast.
- **Targeted casts use the 40-byte c2s 0x19**: `19 01 01` + skill u32 + target u64 + `01` + 24 zero bytes. All 223 `Superior Impact` and all 17 `Torture` records have this form (the uncatalogued form of offline §1.3).
- The observer's s2c 0x19 has `hit_type` 1 in all cases. `has_secondary_target` is 1 for a targeted skill and 2 for a self skill.

**0x20 results** (`failed_type` is always 0):

| Skill | Accepted | Refused |
|---|---|---|
| `Superior Impact` | 213 | 10 |
| `Sprint` | 87 | 219 |
| `Strength of the Beast` | 3 | 6 |
| `Chosen` | 4 | 1 |
| `Shelter` | 4 | 1 |
| `Therapy` | 11 | 1 |
| `Uplift` | 19 | 0 |
| `Torture` | 6 | 0 |
| `Aarvad's Myth` | 4 | 0 |
| `Dispel` | 1 | 0 |
| `Great health potion` | 33 | 4 |
| `Great mana potion` | 37 | 3 |

A refused cast of a buff that is still active comes with a 35-character s2c 0x27/0x15 ErrorMsg.

**Damage** (`Superior Impact`: `MAGIC_TYPE1.Type` 1, `hit` 290, `sHitForPriests` 300; displayed attack from the last 0x13/0x02):

| Target (max HP) | Attack | `Torture` on target | n | Range | Lethal (HP left) |
|---|---|---|---|---|---|
| Mountain Harpie L60 (16480) | 1332 | no | 26 | 1432–1498 | 665 |
| Mountain Harpie | 1451 (STR buff) | no | 12 | 1545–1596 | 24 |
| Mountain Harpie | 1451 | yes | 7 | 1857–1931 | 1804 |
| Mountain Harpie | 2176 (STR + `Aarvad's Myth`) | no | 72 | 2220–2342 | 10 values |
| Mountain Harpie | 2176 | yes | 24 | 2691–2827 | 820, 603, 826, 835 |
| Cunning Harpie L63 (27952) | 1332 | no | 24 | 1289–1355 | 503 |
| Gloomgong L68 (37900) | 1332 | no | 10 | 1366–1430 | — |
| Flame Rock L63 (16390) | 2176 | no | 10 | 1662–1722 | 287 |
| Poisonous Rock L60 (11370) | 2176 | no | 6 | 1710–1785 | 1433 |
| Ogre L70 (51820) | 1332 | no | 2 | 821, 844 | — |

**Verdict against SD §6.2** (type 1: `temp = trunc(h × 0.01 × hitB)`, r drawn from `[0, trunc(temp × 0.2)]`, `i16(trunc(r × 0.3 + temp + 0.99))`, then the elemental term):
- At attack 1332 the R and `Superior Impact` hits on Mountain Harpie share one Θ (item 2): **consistent**.
- Both `hit` 290 (the monster column, SD §6.2) and 300 fit. The column cannot be separated on a monster; this needs a player target or a known monster defence.
- `AddDamage` 50 is not needed (SD §6.2 says the core never reads it): consistent.
- **The isolation of the attack-buff and defence-break terms is in item 5.**

**MP costs:** the MP drop of the cast's s2c 0x08/0x01 equals `MAGIC_TABLE.Msp` **exactly** in every accepted cast:

| Skill | MP drop | Casts |
|---|---|---|
| `Superior Impact` | 280 | 213 |
| `Therapy` | 850 | 11 |
| `Uplift` | 320 | 19 |
| `Chosen` | 480 | 4 |
| `Shelter` | 250 | 4 |
| `Strength of the Beast` | 100 | 3 |
| `Torture` | 50 | 6 |
| `Dispel` | 25 | 1 |
| `Sprint` | 2 | 87 |

`Aarvad's Myth` costs 0, as its `Msp` 0 says.

**Cooldowns:**
- **`Superior Impact` — differs from the table.**
  - 10 refusals, each 0.585–0.687 s after the previous accepted cast, with MP sufficient.
  - The accepted casts are ≥ 0.720 s apart (n = 174).
  - So the server window is between 0.687 and 0.720 s (arrival times, about ±0.03 s), while `MAGIC_TABLE.ReCastTime` is 0.5 s.
- **`Sprint`:** accepted casts are ≥ 10.03 s apart (`Duration` 10 s, `ReCastTime` 6.0). Most refusals fall while the buff is active.

**Over-time ticks:**
- **No own type-3 over-time skill was cast.**
- Received from monsters:
  - `Curse I` 29979225 (`MAGIC_TYPE3.TimeDamage` −5000, `Duration` 200, `Attribute` 6): ticks of −11/−12/−13 every ~2.0 s per application (stacked applications give 1 s spacing). 46 applications (s2c 0x25/0x01), about 550 ticks.
  - 29979224: 4 applications. Ticks of −1 and −23/−24/−25 every ~2.0 s.
  - A tick is an s2c 0x15/0x02 on the Priest with no wear.
  - How −5000 becomes −12 is not in the client (SD §5.2 type 3 = stub): **open**.

**Type-3 damage (Holy Shock): 0 samples — still open.**

## 4. Heals

**Samples:** 63 heals on the Priest, plus 4 records of the `Chosen` maximum-HP increase. **Frames:** `Therapy` 9455–177759, `Uplift` 110084–183532, potions 15544–195715.

| Source | Records | `attached_value` | Table value |
|---|---|---|---|
| `Therapy` 30156665 | 11 | +4000 each | `MAGIC_TYPE3.FirstDamage` 4000 |
| `Uplift` 30156670 | 19 | +2000 each | `FirstDamage` 2000 |
| `Great health potion` (30019902, 30075585) | 33 | +800 each | (potion row) |
| `Chosen` (maximum-HP buff) | 4 | +2000 | `MAGIC_TYPE4.MaxHp` 2000 |

**Verdict:**
- The heal amount equals `FirstDamage` with **no multiplier**.
- HP after = min(HP before + amount, max HP) in **67 of 67** records.
- The record carries the nominal amount even when the result is capped: `Therapy` from 2989 shows +4000 and ends at 4154.
- Heal-over-time: **0 samples** (no HoT skill was cast). Still open.

## 5. Buffs

**Samples:** 6 own buffs and 6 `Torture` debuffs on monsters (s2c 0x23). **Frames:** `Strength of the Beast` 50981–130609, `Aarvad's Myth` 51052–168421, `Chosen` 10068–145949, `Shelter` 10260–146158, `Undying` 38803–184639, cancels 125125–125212 and 145357–145509.

| Buff | 0x23 `kind` / `duration` | 0x13/0x02 change | Check |
|---|---|---|---|
| `Sprint` 30156120 | 6 / 10000 | none | `BuffType` 6, `Speed` 150 |
| `Strength of the Beast` 30156622 | 7 / 700000 | attack 1332 → 1451 | AD §1.5 with STR 330: `trunc(1055.34 + 288.6)` = 1343, + 108 = **1451 exact** |
| `Aarvad's Myth` 30156107 | 4 / 240000 | 1451 → 2176; 1332 → 1998 | displayed `idiv(attack × 150, 100)`: **exact** (AD §1.5 `OPEN(+0x14DC)`) |
| `Chosen` 30156993 | 1 / 900000 | max HP 4154 → 6154 | +`MaxHp` 2000 **exact** |
| `Shelter` 30157003 | 2 / 900000 | defence 341 → 641 | +`Ac` 300, flat (AD §1.6 `m_BonusDefance`) **exact** |
| `Undying` 30156927 (passive, procs at low HP) | 176 / 10000 | defence 341 → 398; 641 → 698 | `ACPct` 20: `idiv(120 × 289, 100)` = 346, + 52 = **398 exact**, so it enters as `m_sACPercentSecondary` (AD §1.6) |
| `Torture` 30157024 on a monster (`actor_realm` 1) | 2 / 90000 | — | `ACPct` 70 |

**Buff end** (s2c 0x11 `slot_flag` 4, item id = skill, `kind` = `BuffType` in every case):

| Buff | Natural ends | Time after the 0x23 | Duration |
|---|---|---|---|
| `Sprint` | 85 | 9.962–10.995 s | 10 s |
| `Undying` | 10 | 10.19–11.02 s | 10 s |
| `Aarvad's Myth` | 1 | 240.806 s | 240 s |

- 0x08/0x03 is sent with the 0x11 only for `Sprint` (`UserStatusSpeed` / `UserStatusCure`, 85 of 85) and for the poison cure.
- **New: c2s 0x22** (5 bytes) is the buff-cancel request. Each one is answered within 0.02–0.03 s by 0x13/0x02 + 0x11 for the cancelled buff (`Strength of the Beast`, `Aarvad's Myth`).
  - Task 16 read the bytes (walked in memory with `ro-pcap`, the probe removed): 8 frames `[0x22][u32 skill]` at 125125–145509, 4 cancels (`Strength of the Beast`, `Aarvad's Myth`, `Chosen`, `Shelter`), each sent twice about 4 frames apart, each answered by s2c 0x11 `slot_flag` 4 with the same skill and its `BuffType`. Catalogued as `tcp:0x22:buff_cancel_request`.
- **Death removes every buff**: one 0x13/0x02 + 0x11 pair per buff in the death frame (item 9).

**Attack WITH vs WITHOUT the attack buff:**
- The base Θ of Mountain Harpie (item 2, attack 1332) is held fixed, and the attack of each buffed group is solved for.
- STR buff alone: attack 1411–1462 fits; the displayed **1451 fits**.
- STR + `Aarvad's Myth`: attack **2111–2148 fits; the displayed 2176 does not** (72 + 24 hits).
- Candidates that fit:
  - 2117 = `1.5 × 1332 + 119`: the +50 % on the attack without the STR buff, plus the STR gain;
  - 2122 = `trunc(1.5 × 1343) + 108`: the +50 % on the weapon part `t` only;
  - 2131 = `1.6 × 1332`: the two buffs as added percentages.
- **Verdict: differs.** The client shows `idiv(attack × 150, 100)`, but the server's damage does not use that number. Which of the three applies is open; a hit sample with `Aarvad's Myth` alone (displayed 1998) separates them.

**Attack WITH vs WITHOUT the defence break:**
- With the target's defence × m/100, m = 69–73 fits at attack 1451.
- With the attack candidates 2117 or 2122, m = 68–70 fits.
- **Verdict: consistent with `Torture` `ACPct` 70 → the monster's `m_sACPercent` 70**, i.e. `ac = idiv(m_sTotalAc × 70, 100)` (AD §2.2).

## 6. Hits taken (monster → player)

**Samples:**
- 250 melee hits of ≥ 60 HP on the Priest, against N3 = 60 (none count: profile L82).
- About 590 DoT ticks (item 3).

**Frames:** S1 7873–26061, S2 36618–39709, S3 51161–59864, S4 78939–197384.

The attacker of a hit is the monster whose s2c 0x26 montage precedes it. Median lag 0.75 s for Mountain Harpie, 0.45 s for Stalker; with several attackers this attribution is a heuristic.

| Monster | Priest defence | n | HP loss min–max | Mean | Montage index (n) |
|---|---|---|---|---|---|
| Bandit Mage L52 | 341 / 641 | 6 / 1 | 170–223 / 120 | 194 / 120 | 0 (7) |
| Stalker L51 | 641 | 15 | 111–144 | 127 | 0 (15) |
| Treant L49 | 641 | 6 | 85–110 | 98 | 0, 1 |
| Mountain Harpie L60 | 341 | 15 | 462–898 | 672 | 0 (5), 1 (3), 2 (7) |
| Mountain Harpie | 398 (`Undying`) | 5 | 415–785 | 573 | 0, 1, 2 |
| Mountain Harpie | 641 (`Shelter`) | 118 | 296–597 | 406 | 0 (41), 1 (42), 2 (35) |
| Mountain Harpie | 698 (`Shelter` + `Undying`) | 38 | 282–586 | 403 | 0, 1, 2 |
| Cunning Harpie L63 | 641 / 698 | 19 / 2 | 306–600 / 291–328 | 400 / 310 | 0, 1, 2 |
| Flame Rock L63 | 641 | 10 | 294–572 | 401 | 0, 1 |
| Poisonous Rock L60 | 641 | 5 | 304–453 | 365 | 0 |
| Gloomgong L68 | 641 | 8 | 443–813 | 553 | 0, 1, 2 |
| Ogre L70 | 641 | 2 | 887, 1107 | — | 1, 2 |

- **Interval:** the gaps between two hits of the same montage actor have a median of 1.24 s for Mountain Harpie (n = 148; several attackers make the extremes meaningless), 1.17 s for Stalker and 1.52 s for Bandit Mage.
- **Miss:** no zero-damage hit record was seen.

**The class passive reduces the hit:**
- **Armour wear when hit:** each hit pushes s2c 0x34/0x00 for slots 1, 4, 10, 12 and 13 (`Head`, `Torso`, `Legs`, `Hands`, `Feet`), all with the same loss.
- 229 of the 250 hits have their armour push in the same frame. On these, `trunc(sqrt(HP loss × 0.05))` fails in 67 (one too low).
- With the HP loss = `trunc(pre × 85 / 100)` and the wear = `trunc(sqrt(pre × 0.05))`, **227 of 229 fit**. The 2 others are adjacent hits at 1869.8 and 1871.0 s whose pushes look swapped.
- This is SD §7.4 step 8c: class 112 % 100 = 12, level ≥ 70 → ×85/100. The armour wear is taken at step 3, before it (SD §8.3).
- **Verdict:** consistent with both. Register: the observed HP loss of a priest is 85 % of the monster's hit.

**Form suggested** (no fit, K141: the player case is a client stub, AD §7):
- Pre-passive means (loss / 0.85) for Mountain Harpie: 790 at defence 341 (n = 15), 477 at 641 (n = 118).
- 300 more defence lowers the hit by ~313, about 1 per point. That suggests a subtractive defence term, like the client's unit form (AD §7: `v = hit − ac`, 0.7 v … 1.3 v).
- The ratio form `ap × 2 / (ac + 240)` predicts 1.52 for the ratio of these means; observed 1.66.
- The max/min spread of a group is ~2.0, against 1.86 for 0.7–1.3.
- The defence 698 group (474) shows no further drop against 641 (477); expected about −57. **Open.**

## 7. Sitting

**Samples:** 5 HP + 5 MP sitting ticks, against R1 = 10 each (not reached). **Frames:** sit 197981; ticks 198499–200414; the town return that ended the sitting 200450.

| Step | Time | Record |
|---|---|---|
| Sit | 2101.229 | c2s **0x18/0x02** (2 bytes `18 02`, uncatalogued) → s2c 0x18 `combat_flag` **2**, own actor, 0.017 s later |
| HP ticks | 2106.640, 2111.729, 2116.820, 2121.877, 2126.991 | s2c **0x08/0x00** only (no 0x15/0x02): 2089 → 2398 → 2707 → 3016 → 3325 → 3634, **+309 each** |
| MP ticks | 2106.701 … 2127.056 (same frames + 1) | s2c 0x08/0x01: 1063 → 1216 → … → 1828, **+153 each** |
| End | 2127.336 | c2s 0x05/0x01 town return. The next MP ticks are +42 (standing); no stand-up record was sent |

**Amounts** (PL §4.1, L 82):

| Tick | Formula | Value | Observed |
|---|---|---|---|
| Sitting HP | `trunc((82·(1/30) + 1)·82 + 3.0)` | 309 | +309, **exact** (5/5) |
| Sitting MP | `3 + (3336 × 5) / (82 + 29)` | 153 | +153, **exact** (5/5) |
| Standing MP | — | 42 | +42 in all 321 standing ticks of the session |

**Interval:**

| Ticks | n | Median | Mean | Range |
|---|---|---|---|---|
| Sitting | 4 | 5.09 s | — | 5.057–5.114 s |
| Standing MP, whole session | 311 | 5.081 s | 5.079 s | 4.989–5.163 s |

- The first sitting tick came 5.41 s after the sit.
- **The interval is about 5.08 s, not 5.00 s.** Register value; whether it is a 5 s timer on a coarser server tick is **open**.
- No HP regeneration while standing: confirmed again; standing HP changed only by hits, heals and potions.

## 8. Experience

**Samples:** 19 kills with experience, against K1 = 20 (none count: profile and monster). **Frames:** `ChangeExpClinet` / `UpdateExpClinet` 39706, 109321, 128117–184772 (UDP, same frame each). No level-up record (`ChangePlayerLvlClinet`) was seen.

| Monster | Kills with experience | `ChangeExpClinet` | Kills without experience |
|---|---|---|---|
| Mountain Harpie L60 | 18 | **4692 each** | 0 |
| Cunning Harpie L63 | 1 | **11956** | 0 |
| Bandit Mage L52, Stalker L51 (×2), Treant L49 | 0 | — | 4 (R kills, no other attacker) |
| Poisonous Rock L60, Flame Rock L63 | 0 | — | 2 (all damage records in the observation Priest's `Superior Impact` range; the Priest was the box owner of the Poisonous Rock kill) |

- `UpdateExpClinet` carries the absolute value and `ChangeExpClinet` the delta (PL §1.4).
  - Chain: 4,133,225,673 + 4692 = 4,133,230,365 (frame 39706) … + 11956 + 17 × 4692 = 4,133,322,085 before the death. **Exact.**
- Experience per kill of one monster type is **constant** (18 of 18).
- **Eligibility:**
  - Poisonous Rock L60 gives nothing where Mountain Harpie L60 gives 4692, so **the gate is a per-monster column, not the level difference**. This is consistent with PL §1.2 (`npc_stat.maximum_experience_drop_level`).
  - The distance gate (50.0) was not tested: all kills were in melee or skill range.

## 9. Death

**Samples:** 1 death, against P-EXP death, which is one sample (OP §8.5). **Frames:** 185016–187679.

| Time | Frame | Record |
|---|---|---|
| 1980.587 | 185016 | s2c 0x15/0x02 on the Priest −299 → **HP 0**, with armour wear (0x34) |
| 1980.587 | 185016–185017 | s2c 0x08/0x03 `UserStatusPoison` / `UserStatusCureAll`. Then, per buff, 0x13/0x02 + 0x11 `slot_flag` 4: `Shelter`, `Chosen`, `Strength of the Beast`, `Aarvad's Myth`, `Undying` |
| 1980.591 | 185019 | UDP s2c **`DeathNotify`** (`NewHp` not sent), **`UpdateExpClinet`** 3,912,006,117, **`ChangeExpClinet`** −221,315,968 |
| — | — | c2s `RegeneServer` and `Server_ClientReviveReady` (UDP, 1 each in that session; the walker does not print their frames) |
| 1991.870 | 186271 | UDP s2c **`RespawnClient`** (no parameters), 11.28 s after the death |
| 1991.885 | 186274 | TCP s2c 0x08/0x00 HP **4154/4154**; 0x09 `state_tag` 3 value 4 (blink); 0x05 `actor_init_transform` (town) |
| 2007.064 | 187679 | 0x09 `state_tag` 3 value 1: blink ends 15.18 s after the respawn |

- No s2c 0x84, no `ClinetDeatNotice` and no `ClinetNativeDeatNotice` was sent to the dying player.
- **Experience:** 4,133,322,085 → 3,912,006,117, a loss of **221,315,968 = 4 % × `MaxExp[82]` 5,532,899,200, exact**. The account had no premium (item 1).
  - **K142 confirmed** (base rate, one sample).
- **HP and MP after the town revive:** HP full (4154). **MP not refilled**: 860 before the death, 902 at the first MP tick, 16.2 s after the respawn (860 + 42).
  - No regeneration tick came while dead (27.5 s gap).
- The death penalty is in no client body (PL §2), so this is the only source.

## 10. Town-return refusals and channel change in combat

**Samples:**

| Case | Samples |
|---|---|
| s2c 0x38/0x01, reason 2 | 5 |
| Reasons 1 and 3 | 0 |
| Accepted town returns | 7 |
| Channel changes | 0 |

**Frames:** 79233 (the hit taken) and 79422–79662.

| Time | Request | Answer | `reject_value` |
|---|---|---|---|
| 1106.918 | — | Priest takes an Ogre hit (−1107) | — |
| 1108.468 | c2s 0x05/0x01 | 0x38/0x01 reason **2** | 1.4414322 |
| 1109.151 | c2s 0x05/0x01 | reason 2 | 0.7584219 |
| 1109.551 | c2s 0x05/0x01 | reason 2 | 0.35644078 |
| 1109.801 | c2s 0x05/0x01 | reason 2 | 0.10541558 |
| 1109.985 | c2s 0x05/0x01 | **accepted** (0x05 to town) | — |
| 1110.270 | c2s 0x05/0x01 | reason 2 | 2.7180042 |

**New facts:**
- **`reject_value` is the seconds left of a 3.0 s window.**
  - Each value falls by the time between the requests (0.683, 0.400, 0.251 s).
  - `1108.488 − (3.0 − 1.4414)` = 1106.93: the window started at the damage taken (1106.918).
  - After the accepted return a new 3.0 s window runs: 2.718 = 3.0 − 0.282.
- Whether dealing damage also starts it cannot be separated here, because the last dealt hit (1105.624) came before the last hit taken.
- This settles the Phase 2 register row "town return re-use window" (3.0 s, value = remaining). Reasons 1 and 3: still open.

**Channel change:**
- **Not done.** All 6 `TeleportUserSucces` are zone changes with `ZoneKanalID` 1; no channel-change request is in the capture.
- S5 holds 6 refused gate requests (c2s 0x05/0x03), each answered by an s2c 0x27/0x15 ErrorMsg (70 or 14 characters). These are not channel changes.

## 11. Shop, sell, equip, repair, inventory

**Samples:**

| Operation | Samples |
|---|---|
| Purchases | 2 |
| Sales | 3 |
| Weapon unequip + equip | 1 each |
| Inventory moves | 5 |
| Repairs | **0** |

**Frames:** shop 201921–205841, inventory 206492–207059, equip 207258–207363.

| Operation | Records | Values | Spec | Verdict |
|---|---|---|---|---|
| Buy 1 `Arrow` 391010000 | c2s `SendServerShopBuying`; s2c `ChangeGoldClinetSend` Type 1 `newGold` 2; s2c `ClientReceiveLoot` (amount 1) | gold 1,663,868 → 1,663,866 | `BuyPrice` 2 × 1 (PL §6.3) | **exact** |
| Buy 100 `Arrow` | same | −200; stack 101 | 2 × 100 | **exact** |
| Sell 1 `Arrow` | c2s `SendServerShopSelling`; `UpdateInventoryNativeRobItemClinet` (amount 100); `ChangeGoldClinetSend` Type 2, `newGold` not sent | gold unchanged | `2 / 5` = 0 (PL §6.1) | **exact** |
| Sell the other 100 `Arrow` | `IsRemove` true; Type 2, no gold | 0 | 100 × 0 | **exact** |
| Sell `Falchion (+1)` 120550041 (durability 7922 of 8000) | `IsRemove`; Type 2 `newGold` 129,600 | +129,600 | `648000 / 5` = 129,600; no premium | **exact**; durability does not lower the price |
| Unequip `Earthshaker (+7.1)` | c2s 0x29/0x00 → s2c 0x29/0x03 (to bag slot 18, durability 8488) + 0x13/0x02 | attack 1332 → **113**; defence, max HP, max MP unchanged | AD §1.4 unarmed D 3, c 0: `trunc(340 × 3 × 0.005)` = 5, + 108 = **113** | **exact**. "Damage 1" would give 109: **refuted** |
| Equip it again | c2s 0x29/0x01 → s2c 0x29/0x01 + 0x13/0x02 | attack 113 → 1332 | — | exact |
| Inventory moves | c2s 0x30 `server_move_inventory_stack` ×5 → s2c 0x30/0x01 `inventory_move_stack_result` ×5 (new and old slot, new amount, flag, duration) | moves 18 → 17, 16 → 18, 18 → 16, 20 → 19, 31 → 29 | — | record pair settled (R3-01) |

- **New:** the shop delivers the bought item with s2c `ClientReceiveLoot`, the same RPC as loot.
- Gate teleports cost gold: `ChangeGoldClinetSend` Type 1 with 5000, 7000 or 12000 at each gate and zone change.
- **Repair:** no repair RPC in the capture. Which repair form is used (PL §6.4) is still open.

## 12. Loot

**Samples:** in the four sessions with kills,
- 25 own kills, each with a `DropBox_C` opened 0.00–0.03 s before the lethal 0x15/0x02;
- 38 c2s `TryToLootBox`, each answered by s2c `OpenLootContainer`;
- 18 gold drops, 3 items;
- 18 c2s `LootItem` / s2c `DropItemSucces` in S4.

**Frames:** `TryToLootBox` 9026–182946; gold (Type 3) 39888–183013; `ClientReceiveLoot` 13780, 52127, 109663.

**`GetItemDropInfoOnServer`: 0, in both directions, in all 6 UDP sessions** (with G-M1 patched, so that `SocialSystemComponent_C` RPCs resolve).
- Other RPCs of that component were seen: `Client_ReceiveSystemMessage`, `Client_PossesFishMessage`, `Client_ObjectEventLogMessage`, `Client_UpdateSequentialDetails`. So its NetGUID was known, and a c2s call on it would have been counted. None was.
- 18 c2s sub-object blocks stay unresolved. 17 are 12–33 bits, too short for an i32 parameter, and one is a single 193-bit block.
- **The official server sent no drop list this session.** The drop preview next to the target's HP bar is fed by something else. The likely source is the client's static per-monster display rows (`RATE_INFO_MONSTER` family, no chances); this is a reading, not verified.

| Monster | Kills (own) | Gold (Type 3 `newGold`) | Items |
|---|---|---|---|
| Mountain Harpie L60 | 18 (17 boxes looted; the last one was not, the Priest died 1.5 s after that kill) | 17 drops: 1265, 1164, 1412, 1398, 1267, 1267, 1352, 1185, 1560, 1360, 1229, 1573, 1165, 1246, 1200, 1247, 1511 (min 1164, max 1573) | none |
| Cunning Harpie L63 | 1 | 1469 | `Great mana potion` 389020000 ×1 |
| Stalker L51 | 2 | none | `Orc token` 606700000 ×1 |
| Poisonous Rock L60 | 1 | none | `Bone Crusher (+2)` 136210062 (durability 7500) |
| Bandit Mage L52, Treant L49, Flame Rock L63 | 1 each | none | none (196-bit `OpenLootContainer`: empty box) |

**Item membership (checked 2026-12-12 against the client's drop display lists `RATE_INFO_MONSTER` + `RATE_INFO_MONSTER_POOL`, snapshot 2026-12-04):** all three observed items are in their monster's list: `Great mana potion` 389020000 in Cunning Harpie 70003, `Orc token` 606700000 in Stalker 40038, `Bone Crusher (+2)` 136210062 in Poisonous Rock 40054 and 60008. The lists carry no chances. With 25 kills and 3 item drops the session proves membership, the gold formula and the box flow, not the slot chances: the K132/K134 drop sample (Task 12a, 150 + 150 kills) is still what tests chances.

**Gold:**
- PL §5.3 mode 3: `(RandRange(70,100) × money) / 100 + RandRange(1,9)`.
- The Mountain Harpie amounts fit any `money` in 1564–1661: **consistent**. `money` is server data.
- The 30-level gate: Stalker L51 and Treant L49 (82 > level + 30) give no gold, consistent. Bandit Mage L52 (82 ≤ 82) and the two Rocks give none either, so a per-monster column (`m_sMaxGoldDropLevel` or `money` 0) applies too.

**Box life** (G-M3 patched):
- 16 boxes that the Priest did not loot closed `Destroyed` **29.8–30.5 s** after their channel opened. 5 more closed 31.3–41.2 s after opening; another player probably opened those.
- An empty box looted at once also closes 30.0 s after its creation.
- A box with content closes 30.4–31.5 s **after its first `TryToLootBox`** (for example opened at 13.6 s, closed at 44.1 s).
- Boxes that left relevancy close with `Relevancy`.
- `MonsterInfoDb.boxLife` is **0.0** for all nine monster types involved.
- **New fact:** `box_life` 0 means a 30 s life. The life restarts at the owner's first open of a box with content.

**Box type:** one archetype, `DropBox_C` (class not in the catalog, `BoxType` not decoded). `box_drop_type` of every monster spawn entry seen is 0.

**The loot answers decoded (Phase 3 Task 30, `ro-pcap convert-loot`, `tests/golden/2026-12-04/phase3/official/udp-loot.jsonl`; `OpenLootContainer.Name` catalogued as the empty text, G-P3-35):**
- `OpenLootContainer`: never a title, never special; the box's location; one `InventorySlotInfo` per entry in the generator's order (gold first): `ItemNum`, `Amount` (the gold amount for item 900000000), `SlotNumber` -1, `Duration` as dropped (0 for the `Bone Crusher (+2)`), serial 0, flag 0 (22 entries offered). An entry already taken stays in the list as the empty record, all zero (14 entries of the re-opens), so the slots keep their indices.
- `LootItem(slot)` names the index in that list (a box of gold and an item: `LootItem(0)` for the gold, `LootItem(1)` for the item).
- The answer, in one frame: the gold → `ChangeGoldClinetSend(Type 3, amount, balance)` then `DropItemSucces(slot)`; an item → `ClientReceiveLoot(the inventory slot as it is now, Picket = true)` then `DropItemSucces(slot)`. The two purchases' `ClientReceiveLoot` carry `Picket` false. The `Bone Crusher (+2)` arrived with `Duration` 7500 (its item row's) although its box entry showed 0.
- Boxes of an empty list exist: the 196-bit answers (frames 9028, 26224, 56336) are boxes without an entry.
- An emptied box is not closed: it closes `Destroyed` when its life ends (30 s from its first `TryToLootBox` with content).

## 13. Other players' casts, including archers

**Samples:** another player (an archer) in S1 and S4. **Frames:** s2c 0x21 10607–18807 (S1), 73329–75170 (S4).

| Skill (`NeedArrow`, `HitType`) | s2c 0x19 | s2c 0x21 | s2c 0x14 |
|---|---|---|---|
| `Penta Shot` 30161108 (5, 0) | 30 | 16 | 44 |
| `Impressive Shot` 30160675 (1, 0) | 84 | 17 | 15 |
| `Tripple Shot` 30160700 (3, 0) | 10 | 6 | 18 |
| `Charged Shot` 30160703 (1, 2) | 3 | 3 | 2 |

**Flow:**
1. s2c 0x19 (`hit_type` 1, `has_secondary_target` 1) at the cast.
2. s2c 0x21 `magic_attack_arrow_apply` (caster, skill, target) 0.35–0.45 s later.
3. s2c 0x14 `actor_skill_effect` on the target 0.06–0.2 s after that.

The archer's c2s records are not visible to an observer. Several s2c 0x19 of one skill can come for one release (84 against 17 for `Impressive Shot`).

**Multi-arrow skills:**
- **Exactly one s2c 0x21 per cast:** no second 0x21 of the same skill within 0.3 s, in 42 of 42.
- The number of s2c 0x14 on the target within 0.6 s of the 0x21:

| Skill | 0x14 per 0x21 (casts) |
|---|---|
| `Tripple Shot` | 3 (6 casts) |
| `Penta Shot` | 5 (5), 4 (1), 3 (3), 1 (6), 0 (1) |
| `Impressive Shot` | 1 (15), 0 (2) |
| `Charged Shot` | 1 (2), 0 (1) |

- **Verdict (settles the open "phase 3 per arrow" point of R3-06):** a volley is **one** s2c 0x21. Its arrows show as **one s2c 0x14 per landed arrow, up to `NeedArrow`**. They are not several 0x21 records.

---

## 14. Monster channels and movement (Task 20)

Added by Phase 3 Task 20 (2026-12-13), from `ro-pcap walk-tcp` (it prints a non-player's 0x02/0x02 state) and `ro-pcap walk-zone --npc-props` (Task 20 fix round 1: every property tape of a `BP_NPC_Base_C` channel with its frame, its fields and the values of `hp`, `MaxHp`, `bHidden`, `IsNpcSleep`, `RemoteViewPitch16`, `ReplicatedMovementMode`, and a count per session), run on this capture, S3 (`proxy-20261210-220526`) and D6B (`proxy-20261206-195717`). The walk outputs name the official servers' addresses and stay local; the counts below come from them. No golden compares a captured update yet (G-P3-48).

**The UDP channel of a monster** (681 opens and 666 property updates in the three captures; this capture alone: 579 opens in its six zone sessions, 595 updates):
- Every open carries the actor's property tape and one empty content block of a stably named sub-object (its `BehaviorComponent`), as a placed `NPC_C`'s open. The NetGUIDs are allocated in the order actor, AI controller (the actor's + 2), component (+ 4).
- **HP to observers between hits:** a property update of `hp` after every hit and every regeneration tick: 389 `hp` updates (this capture 375, S3 11, D6B 3); e.g. a Stalker 2896 → 2323 → 1733 → 1301 → 727 → 144 → 0, a regeneration 2641 → 2805. No s2c 0x84 was sent; the carrier of a monster's HP is the UDP `hp` property (`npcst` O-2 settled).
- **Death:** `hp` 0 (47 updates to 0: 35, 9, 3); the channel stays open; the death RPC `DeathNotify` is the only RPC on the channel (35 calls in this capture).
- **Corpse end:** a property update of `bHidden` true alone, `DisappearTime` after the death (6.01–6.02 s for Chickens in S3, 10.02 s for a Stalker): 48 updates (36, 9, 3); the channel stays open. 24 of the 681 opens are of a hidden corpse (`hp` 0, `bHidden` true; 18, 1, 5).
- **Respawn:** one property update of `bHidden` false with `hp` the maximum, on the same channel and NetGUID: 29 updates (27 in this capture with exactly those two fields; 2 in S3 that also carry `ReplicatedMovementMode` 1, after a fall); every one has the monster's full HP (2896, 13870, 16480, 21200, 210). The TCP 0x02/0x02 states at the new placement (MOVE_Falling as it lands, then the stop states) come just before it. `npcst` O-3 settled: the actor is never closed or destroyed.
- Other updates (three captures): `RemoteViewPitch16` (111, 30 of them with `hp`; mostly 0, three slight pitches), `ReplicatedMovementMode` (60, and the 2 respawns above), `RemoteRole`/`Role` (88); their triggers are not known (G-P3-45). No `ReplicatedMovement` in any open or update (`npcst` M-5: the UDP actor does not replicate movement).

**The TCP movement of a monster** (s2c 0x02/0x02 `actor_kind` 1; 54,120 states of the actors the streams list as monsters, S2-L, S3-L, D6B and this capture; pets move with kind 1 too):
- Cadence (M-2): 37,596 intervals between two moving states: p10 250 ms, median 253 ms, p90 267 ms; 96 % at 250 ms or more. The official interval is 250 ms.
- Speed (M-1): the velocity bytes are cm/s and the position advances at that speed (distance per second over velocity: median 1.00); wandering monsters run at about 300 cm/s (Idle `movement_speed` 300), chases at 450–700. The velocity ramps up over about 0.75 s at a start (88, 176, 264, 308 cm/s in 0.25 s steps).
- Parts (M-3): position, yaw, velocity and movement mode; never angular velocity or scale. Sync flags: 171 moving straight (rotational rest), 43 moving and turning, 235 settled (both rests), 107/98 turning in place before a move (98 without position and velocity), 163 and 35 without velocity.
- Stop: 171 with zero velocity, then 163, then 235 about 0.47 s after the stop (1220 of the stops of this capture).
- Facing (M-4): the yaw is the velocity's heading (median difference 0°, p10/p90 ±1.7°); a monster turns in place (98) before it moves.
- Timestamps: the owner timestamp leads the world time by an amount fixed for a server run (0.29 s in S2/S3, 0.02 s here); both increase per actor.
- Wander pause (M-7, for Task 21): about 4.65 s from the settled state to the next turn, about 5.1 s from the zero-velocity stop state.

**The TCP entry of a monster** (s2c 0x03/0x05): 734 monster entries of 21 monster kinds in the four captures, all of one form (`blockers.md` R3-05; the facts `tcp.actor.monster_*`). Every 0x03/0x05 list answers a c2s 0x03/0x05 (879 requests, 879 lists): the server never pushes an entry.

## Values to register

| Value | Observed | Samples | Register action |
|---|---|---|---|
| s2c 0x15/0x02 for a non-lethal hit | `attached_value` = −damage, `hp` = HP after, `scope` 1, `actor_registry` 0 | 218 | resolve the P3 row |
| Weapon wear | `trunc(sqrt(dmg × 0.05))`, dmg clamped to HP left; skills likewise | 193/193 | replace the P3 row "−1 per R hit" (SD §8 confirmed) |
| Armour wear when hit | 5 slots, `trunc(sqrt(pre × 0.05))` with HP loss = `trunc(pre × 85/100)` (priest passive) | 227/229 | new row (confirms SD §7.4, §8.3) |
| Unarmed attack | D 3, c 0 (attack 113 at L82, STR 300) | 1 | replace the P3 row "Damage 1" (AD §1.4 confirmed) |
| Spread factor `0x14BEEB5A4` | consistent with 0.2; 0.1 and 0.15 refuted | 193 | keep 0.2, mark observed-consistent |
| Monster HP regeneration | `trunc(5 % × max HP)` per tick, also in combat; period 8.35–9.55 s | 33 | new row (amount observed, period guessed) |
| Regeneration tick interval | mean 5.079 s, median 5.081 s, 4.99–5.16 s | 311 | update the P3 row (5.08 s observed; 5 s timer guessed) |
| Sitting HP / MP at L82 | +309 / +153 per tick (PL §4.5 exact) | 5 + 5 | mark observed |
| First sitting tick | 5.41 s after the sit | 1 | new row |
| Buff end after `Duration` | `Sprint` 9.96–11.00 s for 10 s; `Undying` 10.19–11.02 s; `Aarvad's Myth` 240.81 s for 240 s | 96 | update the P3 row (85 more samples) |
| `Superior Impact` re-use | refused ≤ 0.687 s, accepted ≥ 0.720 s after the last accepted cast (`ReCastTime` 0.5) | 10 + 174 | new row (window 0.69–0.72 s) |
| Attack buff (`Aarvad's Myth`) in damage | effective attack 2111–2148 where 2176 is displayed | 96 | new row: formula open |
| Defence break (`Torture`) | monster `m_sACPercent` 70 | 31 | new row, observed-consistent |
| Experience per kill | Mountain Harpie 4692, Cunning Harpie 11956; Poisonous Rock, Flame Rock, Bandit Mage, Stalker, Treant 0 at L82 | 25 | content values for the monster rows (`maximum_experience_drop_level` below 82 for the zero ones) |
| Death loss | 4 % × `MaxExp[level]`, no premium | 1 | K142 confirmed |
| Revive (town) | HP full, MP kept; respawn 11.28 s after death (user choice); blink 15.18 s | 1 | new rows |
| Town-return window (0x38 reason 2) | 3.0 s; `reject_value` = seconds left; started by damage taken and by an accepted return | 5 | resolve the P2 row |
| Loot box life | 30 s from creation when `box_life` 0; restarts at the first open of a box with content | 16 + 22 | `LootBoxLifeMs` 30000 observed (P3/P4 `mechanic_setting`) |
| Gold, Mountain Harpie | 1164–1573 (n 17); `money` in 1564–1661 under mode 3 | 17 | content value range |
| Sell price | `BuyPrice / 5`, no premium, independent of durability | 3 | confirms PL §6.1 |

## Still open after this session

| Open point | Step that settles it |
|---|---|
| Type-3 damage (Holy Shock II/III, any magic attack) and its rider | OP `#a3` with a type-3 skill on a surviving monster: 10 casts of each with the target's HP records |
| Heal-over-time amounts, ticks and step | A HoT skill cast 3× below full HP (OP `#a8`) |
| How the attack buff enters the damage (2117, 2122 or 2131) | `Superior Impact` hits with `Aarvad's Myth` alone (displayed 1998), and with the STR buff alone, on one monster type |
| Monster defence, resistances and the deterministic hit (Θ only) | OP `#a2`/`#a12` on M1 with N1 R hits, or the monster rows from server data |
| `hit` 290 vs `sHitForPriests` 300 on a player | a `Superior Impact` on a player target (PvP session) |
| Monster → player formula; why `Undying` (+57 defence) shows no drop | OP `#a4` on one monster with 60 hits at two defence values, no `Undying` proc (HP kept above its trigger) |
| Monster DoT amount (`TimeDamage` −5000 → −12) | the same DoT on a second character with other resistances |
| `Superior Impact` re-use window source (0.69–0.72 s vs `ReCastTime` 0.5) | casts at fixed 0.60, 0.65, 0.70, 0.75 s spacing |
| Tick interval 5.08 s vs a 5 s timer | a capture of the standing ticks next to the server time (`Client_UpdateServerTime`) |
| Sitting R1 (10 + 10 ticks) and the stand-up record | OP `#a7`: sit 90 s, stand up without a town return |
| Experience: distance gate, kill share with another attacker, party | kills at > 50 m (e.g. arrow) and a kill shared with a second character |
| Experience of a level-up (HP/MP refill) | a kill that crosses a level |
| Town return reasons 1 and 3; does dealing damage start the window | OP `#a6b`, `#a6d` |
| Channel change in combat | OP `#a9` |
| Repair cost form (PL §6.4) | OP `#b7c` |
| Shop distance, weight limit, potion use from bag and bar | OP `#b8`, `#b10`, `#b6` |
| Max-MP formula with a max-MP item, non-club weapon coefficient | OP `#b4` (mace kind 181) |
| `OpenLootContainer` parameters, `LootItem` / `DropItemSucces` fields, `DropBox_C.BoxType` | catalog codec (Task 17) and a re-walk of this capture |
| ~~c2s 0x22 (buff cancel) and c2s 0x18/0x02 (sit) layouts~~ | done by Task 16: `tcp:0x22:buff_cancel_request` `[0x22][u32 skill]` (8 frames, each cancel sent twice) and `tcp:0x18:sit_down_request` |
| Drop chances (P-DROP), gold drop rate | session C (below) |

### Drop sample (session C): not done

Session C (OP §7, K2 = 300 complete kills, split 150/150) was not recorded. It needs a monster that the character may loot gold and items from:
- **within 30 levels below the character**: the client's gold gate is `looter level ≤ monster level + 30` (PL §5.3);
- whose `maximum_gold_drop_level` and `money` let gold drop.

For Priest L82 that means a monster of level 52 or higher. The Mountain Harpie (L60, gold on every kill, 4692 experience, 16,480 HP) is a working choice from this session. Manki (L10), the protocol's M2, is below the gate for Priest L82 and gives no gold: Session C with Manki needs a character of level 40 or lower. The server's drop lists cannot be taken from the wire: `GetItemDropInfoOnServer` was not sent this session (item 12), so the chances must be estimated by counting kills.

## Potion refusals re-examined (2026-12-15)

**Question.** Were the refused health potions refused because HP was full, or for another reason? The register row "A health potion (`direct_type` 111) at full HP is refused" (`guessed-values.md`) cites D4-D 4526, 4607 and 4633, `observation-offline.md` §7.3, and "the official session's 4 + 3 refused potions were answered by s2c 0x20".

**Method.**
- `ro-pcap walk-tcp --from --to` (the release build in the queue target `.superpowers/target-queue-2`, run locally) over the official capture of §0 and over the D4 capture `poc/pcap/zone-20261204-141121-multi_00001_20261204141122.pcap` (stream D4-D of `observation-offline.md` §0). Frame times are from `tshark`, in capture-relative seconds of each capture.
- A potion use is a c2s 0x19 of one of the three potion skills below. Its answer is the next s2c 0x20 of that skill.
- HP and MP before a use are the last own s2c 0x08/0x00 and 0x08/0x01 records before the request. Every HP change of the observation Priest (s2c 0x15/0x02) is followed by one.
- The two "since" columns run between the client's request frames, back to the previous **accepted** request. The arrival jitter is about ±0.03 s, as in §3.
- All tool output stayed local and was deleted afterwards. No player id, name or key appears below.

**The potion rows** (`data/builds/2026-12-04/live_ram_MAGIC_TABLE.jsonl`, `live_ram_MAGIC_TYPE3.jsonl`):

| Magic id | Name | `UseItem` | `DirectType` | `FirstDamage` | `CastTime` | `ReCastTime` | `ItemGroup` | `Type1` |
|---|---|---|---|---|---|---|---|---|
| 30019902 | Great health potion | 889014000 | 111 | 800 | 5 | 2.0 | 9 | 3 |
| 30075585 | Great health potion | 389014000 | 111 | 800 | 5 | 2.0 | 9 | 3 |
| 30075643 | Great mana potion | 389020000 | 112 | 2000 | 5 | 2.0 | 9 | 3 |

Besides `CastTime` and `ReCastTime`, the MAGIC table has no cooldown column and no group column.

### Every potion use

There are 81 requests: 77 in the official session (streams S1–S4: 37 health, 40 mana) and 4 in D4-D. 71 were accepted and 10 refused.
- "Since same id": the time since the last accepted request of the same magic id.
- "Since any potion": the time since the last accepted request of any of the three potions.
- "—": no earlier request in that capture.

| Stream | Frame | Time (s) | Potion (magic id, item) | HP / max before | MP / max before | Answer | Since same id (s) | Since any potion (s) | Verdict |
|---|---|---|---|---|---|---|---|---|---|
| S1 | 15532 | 510.634 | health `30075585` (389014000) | 4137 / 6154 | 1864 / 3336 | 0x19 ph. 1, 0x20 ok | — | — | accepted |
| S2 | 38008 | 732.210 | health `30075585` (389014000) | 2259 / 4154 | 1152 / 3336 | 0x19 ph. 1, 0x20 ok | 221.58 | 221.58 | accepted |
| S2 | 38247 | 734.217 | mana `30075643` (389020000) | 4142 / 4154 | 302 / 3336 | **0x20 refused, `failed_type` 0, no 0x19** | — | 2.01 | **cooldown** (not full) |
| S2 | 38282 | 734.533 | mana `30075643` (389020000) | 4142 / 4154 | 302 / 3336 | 0x19 ph. 1, 0x20 ok | — | 2.32 | accepted |
| S2 | 38523 | 736.799 | mana `30075643` (389020000) | 3121 / 4154 | 1784 / 3336 | 0x19 ph. 1, 0x20 ok | 2.27 | 2.27 | accepted |
| S2 | 38856 | 739.983 | health `30075585` (389014000) | 682 / 4154 | 2776 / 3336 | 0x19 ph. 1, 0x20 ok | 7.77 | 3.18 | accepted |
| S2 | 39112 | 742.133 | health `30075585` (389014000) | 943 / 4154 | 2258 / 3336 | 0x19 ph. 1, 0x20 ok | 2.15 | 2.15 | accepted |
| S2 | 39554 | 745.512 | health `30075585` (389014000) | 848 / 4154 | 1978 / 3336 | 0x19 ph. 1, 0x20 ok | 3.38 | 3.38 | accepted |
| S2 | 40471 | 753.475 | mana `30075643` (389020000) | 3416 / 4154 | 932 / 3336 | 0x19 ph. 1, 0x20 ok | 16.68 | 7.96 | accepted |
| S3 | 50406 | 848.805 | health `30075585` (389014000) | 3416 / 4154 | 3068 / 3336 | 0x19 ph. 1, 0x20 ok | 103.29 | 95.33 | accepted |
| S3 | 54492 | 888.212 | mana `30075643` (389020000) | 4328 / 6154 | 566 / 3336 | 0x19 ph. 1, 0x20 ok | 134.74 | 39.41 | accepted |
| S3 | 54979 | 892.653 | health `30075585` (389014000) | 3661 / 6154 | 1768 / 3336 | 0x19 ph. 1, 0x20 ok | 43.85 | 4.44 | accepted |
| S3 | 55241 | 894.914 | health `30075585` (389014000) | 3351 / 6154 | 1530 / 3336 | 0x19 ph. 1, 0x20 ok | 2.26 | 2.26 | accepted |
| S3 | 55620 | 897.856 | health `30075585` (389014000) | 3413 / 6154 | 690 / 3336 | 0x19 ph. 1, 0x20 ok | 2.94 | 2.94 | accepted |
| S3 | 55761 | 899.233 | mana `30075643` (389020000) | 3831 / 6154 | 452 / 3336 | **0x20 refused, `failed_type` 0, no 0x19** | 11.02 | 1.38 | **cooldown** (not full) |
| S3 | 55797 | 899.583 | mana `30075643` (389020000) | 3831 / 6154 | 452 / 3336 | **0x20 refused, `failed_type` 0, no 0x19** | 11.37 | 1.73 | **cooldown** (not full) |
| S3 | 55852 | 900.112 | mana `30075643` (389020000) | 3537 / 6154 | 452 / 3336 | 0x19 ph. 1, 0x20 ok | 11.90 | 2.26 | accepted |
| S3 | 57878 | 920.184 | health `30075585` (389014000) | 2717 / 6154 | 1778 / 3336 | 0x19 ph. 1, 0x20 ok | 22.33 | 20.07 | accepted |
| S3 | 59431 | 932.018 | health `30075585` (389014000) | 3517 / 6154 | 1860 / 3336 | 0x19 ph. 1, 0x20 ok | 11.83 | 11.83 | accepted |
| S3 | 59850 | 936.150 | health `30075585` (389014000) | 4317 / 6154 | 1902 / 3336 | 0x19 ph. 1, 0x20 ok | 4.13 | 4.13 | accepted |
| S4 | 92400 | 1227.233 | mana `30075643` (389020000) | 4648 / 6154 | 540 / 3336 | 0x19 ph. 1, 0x20 ok | 327.12 | 291.08 | accepted |
| S4 | 92778 | 1230.618 | health `30075585` (389014000) | 3651 / 6154 | 1742 / 3336 | 0x19 ph. 1, 0x20 ok | 294.47 | 3.39 | accepted |
| S4 | 94369 | 1245.219 | health `30075585` (389014000) | 2528 / 6154 | 1306 / 3336 | 0x19 ph. 1, 0x20 ok | 14.60 | 14.60 | accepted |
| S4 | 96264 | 1263.238 | health `30075585` (389014000) | 3328 / 6154 | 1428 / 3336 | 0x19 ph. 1, 0x20 ok | 18.02 | 18.02 | accepted |
| S4 | 97257 | 1273.665 | health `30075585` (389014000) | 4128 / 6154 | 1510 / 3336 | 0x19 ph. 1, 0x20 ok | 10.43 | 10.43 | accepted |
| S4 | 106076 | 1346.808 | health `30019902` (889014000) | 3829 / 6154 | 1288 / 3336 | 0x19 ph. 1, 0x20 ok | — | 73.14 | accepted |
| S4 | 106436 | 1349.810 | mana `30075643` (389020000) | 3673 / 6154 | 448 / 3336 | 0x19 ph. 1, 0x20 ok | 122.58 | 3.00 | accepted |
| S4 | 106713 | 1352.265 | health `30019902` (889014000) | 2938 / 6154 | 1930 / 3336 | 0x19 ph. 1, 0x20 ok | 5.46 | 2.46 | accepted |
| S4 | 107177 | 1355.981 | mana `30075643` (389020000) | 3036 / 6154 | 1132 / 3336 | 0x19 ph. 1, 0x20 ok | 6.17 | 3.72 | accepted |
| S4 | 107489 | 1358.707 | health `30019902` (889014000) | 2168 / 6154 | 2572 / 3336 | 0x19 ph. 1, 0x20 ok | 6.44 | 2.73 | accepted |
| S4 | 107786 | 1361.042 | health `30019902` (889014000) | 2582 / 6154 | 2054 / 3336 | 0x19 ph. 1, 0x20 ok | 2.34 | 2.34 | accepted |
| S4 | 108034 | 1363.347 | health `30019902` (889014000) | 2438 / 6154 | 1774 / 3336 | 0x19 ph. 1, 0x20 ok | 2.31 | 2.31 | accepted |
| S4 | 108292 | 1365.531 | health `30019902` (889014000) | 2453 / 6154 | 1214 / 3336 | 0x19 ph. 1, 0x20 ok | 2.18 | 2.18 | accepted |
| S4 | 108568 | 1367.927 | health `30019902` (889014000) | 2726 / 6154 | 696 / 3336 | 0x19 ph. 1, 0x20 ok | 2.40 | 2.40 | accepted |
| S4 | 108897 | 1370.631 | mana `30075643` (389020000) | 2615 / 6154 | 136 / 3336 | 0x19 ph. 1, 0x20 ok | 14.65 | 2.70 | accepted |
| S4 | 109043 | 1371.894 | health `30019902` (889014000) | 2133 / 6154 | 1898 / 3336 | **0x20 refused, `failed_type` 0, no 0x19** | 3.97 | 1.26 | **cooldown** (not full) |
| S4 | 109085 | 1372.247 | health `30019902` (889014000) | 1805 / 6154 | 1898 / 3336 | **0x20 refused, `failed_type` 0, no 0x19** | 4.32 | 1.62 | **cooldown** (not full) |
| S4 | 109140 | 1372.634 | health `30019902` (889014000) | 1805 / 6154 | 1898 / 3336 | **0x20 refused, `failed_type` 0, no 0x19** | 4.71 | 2.00 | **cooldown** (not full) |
| S4 | 109192 | 1372.992 | health `30019902` (889014000) | 1780 / 6154 | 1618 / 3336 | 0x19 ph. 1, 0x20 ok | 5.06 | 2.36 | accepted |
| S4 | 110954 | 1388.786 | health `30019902` (889014000) | 4217 / 6154 | 1142 / 3336 | 0x19 ph. 1, 0x20 ok | 15.79 | 15.79 | accepted |
| S4 | 111357 | 1391.490 | mana `30075643` (389020000) | 5017 / 6154 | 1184 / 3336 | 0x19 ph. 1, 0x20 ok | 20.86 | 2.70 | accepted |
| S4 | 128184 | 1535.344 | health `30019902` (889014000) | 1292 / 6154 | 118 / 3336 | 0x19 ph. 1, 0x20 ok | 146.56 | 143.85 | accepted |
| S4 | 128734 | 1539.861 | mana `30075643` (389020000) | 2092 / 6154 | 160 / 3336 | 0x19 ph. 1, 0x20 ok | 148.37 | 4.52 | accepted |
| S4 | 131689 | 1562.722 | mana `30075643` (389020000) | 4778 / 6154 | 254 / 3336 | 0x19 ph. 1, 0x20 ok | 22.86 | 22.86 | accepted |
| S4 | 133470 | 1575.822 | mana `30075643` (389020000) | 2743 / 6154 | 140 / 3336 | 0x19 ph. 1, 0x20 ok | 13.10 | 13.10 | accepted |
| S4 | 133728 | 1577.555 | health `30019902` (889014000) | 2743 / 6154 | 2140 / 3336 | **0x20 refused, `failed_type` 0, no 0x19** | 42.21 | 1.73 | **cooldown** (not full) |
| S4 | 133781 | 1577.971 | health `30019902` (889014000) | 2743 / 6154 | 2140 / 3336 | 0x19 ph. 1, 0x20 ok | 42.63 | 2.15 | accepted |
| S4 | 134621 | 1584.904 | health `30019902` (889014000) | 3531 / 6154 | 1662 / 3336 | 0x19 ph. 1, 0x20 ok | 6.93 | 6.93 | accepted |
| S4 | 135053 | 1588.374 | health `30019902` (889014000) | 3523 / 6154 | 542 / 3336 | 0x19 ph. 1, 0x20 ok | 3.47 | 3.47 | accepted |
| S4 | 135637 | 1592.715 | mana `30075643` (389020000) | 4311 / 6154 | 304 / 3336 | 0x19 ph. 1, 0x20 ok | 16.89 | 4.34 | accepted |
| S4 | 138271 | 1614.242 | mana `30075643` (389020000) | 2680 / 6154 | 510 / 3336 | 0x19 ph. 1, 0x20 ok | 21.53 | 21.53 | accepted |
| S4 | 138879 | 1618.357 | health `30019902` (889014000) | 2680 / 6154 | 2272 / 3336 | 0x19 ph. 1, 0x20 ok | 29.98 | 4.12 | accepted |
| S4 | 140794 | 1633.515 | mana `30075643` (389020000) | 1532 / 6154 | 386 / 3336 | 0x19 ph. 1, 0x20 ok | 19.27 | 15.16 | accepted |
| S4 | 142370 | 1645.745 | mana `30075643` (389020000) | 4328 / 6154 | 190 / 3336 | 0x19 ph. 1, 0x20 ok | 12.23 | 12.23 | accepted |
| S4 | 147285 | 1683.496 | mana `30075643` (389020000) | 6154 / 6154 | 1194 / 3336 | 0x19 ph. 1, 0x20 ok | 37.75 | 37.75 | accepted |
| S4 | 151026 | 1714.380 | mana `30075643` (389020000) | 1279 / 6154 | 884 / 3336 | 0x19 ph. 1, 0x20 ok | 30.88 | 30.88 | accepted |
| S4 | 154576 | 1742.642 | mana `30075643` (389020000) | 3354 / 6154 | 282 / 3336 | 0x19 ph. 1, 0x20 ok | 28.26 | 28.26 | accepted |
| S4 | 156256 | 1755.573 | mana `30075643` (389020000) | 4675 / 6154 | 634 / 3336 | 0x19 ph. 1, 0x20 ok | 12.93 | 12.93 | accepted |
| S4 | 157627 | 1766.614 | mana `30075643` (389020000) | 4003 / 6154 | 438 / 3336 | 0x19 ph. 1, 0x20 ok | 11.04 | 11.04 | accepted |
| S4 | 159041 | 1776.812 | mana `30075643` (389020000) | 6027 / 6154 | 1112 / 3336 | 0x19 ph. 1, 0x20 ok | 10.20 | 10.20 | accepted |
| S4 | 162214 | 1801.793 | mana `30075643` (389020000) | 3584 / 6154 | 430 / 3336 | 0x19 ph. 1, 0x20 ok | 24.98 | 24.98 | accepted |
| S4 | 163246 | 1809.671 | mana `30075643` (389020000) | 3226 / 6154 | 1634 / 3336 | 0x19 ph. 1, 0x20 ok | 7.88 | 7.88 | accepted |
| S4 | 164108 | 1817.508 | mana `30075643` (389020000) | 1861 / 6154 | 1978 / 3336 | 0x19 ph. 1, 0x20 ok | 7.84 | 7.84 | accepted |
| S4 | 165891 | 1832.851 | mana `30075643` (389020000) | 2507 / 6154 | 1330 / 3336 | 0x19 ph. 1, 0x20 ok | 15.34 | 15.34 | accepted |
| S4 | 166774 | 1839.400 | mana `30075643` (389020000) | 2537 / 6154 | 2218 / 3336 | 0x19 ph. 1, 0x20 ok | 6.55 | 6.55 | accepted |
| S4 | 167772 | 1846.901 | mana `30075643` (389020000) | 1079 / 6154 | 2818 / 3336 | 0x19 ph. 1, 0x20 ok | 7.50 | 7.50 | accepted |
| S4 | 169326 | 1860.584 | mana `30075643` (389020000) | 5007 / 6154 | 2520 / 3336 | 0x19 ph. 1, 0x20 ok | 13.68 | 13.68 | accepted |
| S4 | 171961 | 1881.226 | mana `30075643` (389020000) | 3233 / 6154 | 3056 / 3336 | 0x19 ph. 1, 0x20 ok | 20.64 | 20.64 | accepted |
| S4 | 173897 | 1896.936 | health `30019902` (889014000) | 2211 / 6154 | 1140 / 3336 | 0x19 ph. 1, 0x20 ok | 278.58 | 15.71 | accepted |
| S4 | 174228 | 1899.122 | health `30019902` (889014000) | 2964 / 6154 | 1140 / 3336 | 0x19 ph. 1, 0x20 ok | 2.19 | 2.19 | accepted |
| S4 | 176115 | 1912.821 | mana `30075643` (389020000) | 3061 / 6154 | 376 / 3336 | 0x19 ph. 1, 0x20 ok | 31.59 | 13.70 | accepted |
| S4 | 178038 | 1927.589 | mana `30075643` (389020000) | 5695 / 6154 | 212 / 3336 | 0x19 ph. 1, 0x20 ok | 14.77 | 14.77 | accepted |
| S4 | 178316 | 1929.967 | mana `30075643` (389020000) | 5660 / 6154 | 2254 / 3336 | 0x19 ph. 1, 0x20 ok | 2.38 | 2.38 | accepted |
| S4 | 179457 | 1939.221 | mana `30075643` (389020000) | 3257 / 6154 | 1978 / 3336 | 0x19 ph. 1, 0x20 ok | 9.25 | 9.25 | accepted |
| S4 | 181552 | 1955.740 | mana `30075643` (389020000) | 3692 / 6154 | 1422 / 3336 | 0x19 ph. 1, 0x20 ok | 16.52 | 16.52 | accepted |
| S4 | 183187 | 1967.397 | mana `30075643` (389020000) | 2512 / 6154 | 1420 / 3336 | 0x19 ph. 1, 0x20 ok | 11.66 | 11.66 | accepted |
| S4 | 195708 | 2083.010 | health `30019902` (889014000) | 1373 / 4154 | 922 / 3336 | 0x19 ph. 1, 0x20 ok | 183.89 | 115.61 | accepted |
| D4-D | 4398 | 71.969 | mana `30075643` (389020000) | 816 / 816 | 1707 / 1964 | 0x19 ph. 1, 0x20 ok | — | — | accepted |
| D4-D | 4523 | 72.626 | health `30019902` (889014000) | 816 / 816 | 1964 / 1964 | **0x20 refused, `failed_type` 0, no 0x19** | — | 0.66 | **cooldown + full HP (confounded)** |
| D4-D | 4604 | 73.164 | health `30019902` (889014000) | 816 / 816 | 1964 / 1964 | **0x20 refused, `failed_type` 0, no 0x19** | — | 1.19 | **cooldown + full HP (confounded)** |
| D4-D | 4631 | 73.395 | health `30019902` (889014000) | 816 / 816 | 1964 / 1964 | **0x20 refused, `failed_type` 0, no 0x19** | — | 1.43 | **cooldown + full HP (confounded)** |

A refusal is answered by the s2c 0x20 alone. Between the request and that 0x20 there is no s2c 0x19, 0x14, HP, MP or weight record of the potion, in all 10 cases, so nothing was consumed. An accepted use is answered by s2c 0x19 phase 1, then the potion's records, then 0x20 success.

### Findings

1. **None of the 7 official refusals was at full HP or MP.** The 4 health potions were refused at HP 1805–2743 of 6154. The 3 mana potions were refused at MP 302–452 of 3336.
2. **Each official refusal came 1.26–2.01 s after an accepted potion of the other kind**: a health potion after a mana potion, or a mana potion after a health potion.
   - The same magic id had last been accepted 3.97–42.21 s earlier, or not at all in that stream. That is beyond the row's own `ReCastTime` of 2.0 s.
   - Each time, the next request was accepted 2.15–2.36 s after that other potion (S2 38282, S3 55852, S4 109192, S4 133781).
3. **One cooldown shared by the health and mana potions explains all 10 refusals.**
   - Of the 81 requests, every refused one lies 0.66–2.01 s after the last accepted potion of any kind. Every accepted one lies at least 2.15 s after it (the four lowest: 2.15, 2.15, 2.18, 2.19 s). The two ranges do not overlap.
   - So the server's window is between 2.01 and 2.15 s. That is consistent with the rows' `ReCastTime` of 2.0 s applied to the potions as one group, plus the arrival jitter.
   - The client tables do not say which key groups them. `ItemGroup` 9 is also the value of most weapon-class rows (`hdko-magic-engine.md` §1, finding 6).
   - HDKO's potion rule has the same shape: one lock shared by the HP and MP potions, of 2.4 s (`hdko-magic-engine.md` §2.2, check 11).
4. **The lock belongs to the potions; it is not a general cast lock.** Potions were accepted:
   - 0.05 s after a `Superior Impact` (S3 55241);
   - 0.12 s after a `Healing Spring` landing (D4-D 4398);
   - while a `Therapy` cast was open (S2 38008: its phase 1 was sent 0.32 s before, its phase 3 1.15 s after).
5. **The client seems to gate only the same magic id** (an inference; the client's own check was not read).
   - It never sent a potion within 2.15 s of the last accepted use of the same id.
   - It did send the other kind 0.66–2.01 s after one; those are the 10 refusals.
   - This fits a client cooldown per magic id (the stamp of `fsd` §10) and a server lock across the potions. That would explain why these refusals reach the wire at all.
6. **The D4-D refusals are confounded.**
   - The 3 health potions were requested at HP 816/816 and MP 1964/1964. The stream holds no s2c 0x15 record at all, and the last HP record before them (the login, frame 1490) shows 816/816.
   - They were also requested 0.66, 1.19 and 1.43 s after the accepted Great mana potion (request 4398, landing 4411), which puts them inside the shared lock.
   - No health potion was requested after the lock had passed.
   - Whether item 889014000 was in the bag was not checked, because `walk-tcp` withholds the bag (s2c 0x31/0x01). The client's own item gate (`SkillHata` `ItemError`, `blockers.md`) makes a request without the item unlikely.
7. **No health potion was requested at full HP outside the lock**, in either capture. The highest HP at an accepted health potion was 3416/4154 (S3 50406, 82 %).
8. **No mana potion was requested at full MP.**
   - The highest MP at an accepted one was 3056/3336 (S4 171961). The D4-D one was at 1707/1964.
   - The 3 refused ones were at 302–452 of 3336, inside the lock.
   - Mana potions were accepted at full HP (S4 147285 at 6154/6154, D4-D 4398 at 816/816). That shows only that a `DirectType` 112 potion does not check HP.
9. In the same D4-D stream, the heal **skill** `Healing Spring` (30156624, `CastTime` 15) was cast at HP 816/816 and accepted. It took its MP cost of 90 (1797 → 1707) and sent no HP record.

### Conclusion

**Confounded.** The full-HP refusal of a health potion is not observed on its own, and it is not contradicted either:
- the official session's 4 + 3 refused potions are cooldown refusals at HP and MP far below the maximum, so they do not support the full-HP row;
- the only health potions requested at full HP (D4-D 4523, 4604, 4633) were also inside the shared potion cooldown, which explains them by itself;
- no health potion was requested at full HP outside that cooldown.

Every observed answer is consistent with potions being usable at full HP and MP, as in HDKO.

**MP potions:** no mana potion was requested at full MP in either capture, so a full-MP refusal has no evidence.

**For the register (this section changes nothing there):**
- The row "A health potion (`direct_type` 111) at full HP is refused" loses its evidence. Its D4-D frames are confounded, and the official refusals are cooldown refusals.
- A new observed row is due: one cooldown shared by the three potion skills (refused ≤ 2.01 s, accepted ≥ 2.15 s after the last accepted potion of any kind; 10 + 71 samples).
  - The client gates only the same magic id (finding 5).
  - Under `CooldownGracePercent` (a stamp of `ReCastTime` less 10 %, 1.8 s), our server would accept the requests at 2.00 and 2.01 s (S4 109140, S2 38247) that the official server refused.
- The row "A first effect that refuses sends no s2c 0x19 …" cites the D4-D refusals. Those show a refused landing (the cooldown) answered by s2c 0x20 alone, and the 7 official refusals confirm it.
- The step that settles the question: a health potion at full HP and a mana potion at full MP, each requested at least 3 s after any other potion.
