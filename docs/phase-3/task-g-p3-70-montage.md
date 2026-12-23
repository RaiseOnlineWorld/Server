# G-P3-70 — s2c 0x26 `ai_play_montage` (monster attack montage)

Source: 2026-12-12 official-session capture `captures/phase3-official-20261212-173003_*.pcapng` (POC repo), decoded zone-TCP streams in `logs/decoded/official-198.51.100.{169,171,173}-*-s2c.jsonl`. BP event = `MMO_Native_Player.OnClinetAIPlayMontage` (exec relays to the shared BP stub @0x1416C3720 — no C++ body; wire layout is from the capture). Facts only, no player ids/names (K125).

## Wire layout (CONFIRMED from 352 captured frames)
Every s2c 0x26 frame is **exactly 16 bytes, sub = 0x00**:

```
off  size  field          notes
0    1     op = 0x26
1    1     sub = 0x00
2    8     actorId (u64)   monster registry instance id (the attacker)
10   1     field10 = 0x01  CONSTANT across all 352 frames (play flag / count)
11   1     montage_type    CONSTANT 0x05 across all 352 frames = basic melee attack
12   4     index (u32 LE)  animation-variant index, values {0,1,2} ONLY
```

Example bodies (hex): `2600 7501000000000000 01 05 02000000` (actor 0x175, type 5, index 2); `2600 a703000000000000 01 05 00000000` (actor 0x3a7, type 5, index 0).

## Tabulation (all official streams, 352 frames total)
- **montage_type (byte 11): `0x05` in 100% of frames.** No other value observed — so this capture contains only basic-attack montages (no skill-cast or death montages were emitted as 0x26; those use other opcodes).
- **field10 (byte 10): `0x01` in 100% of frames.**
- **index (u32): only `0`, `1`, `2`** — distribution 163 / 92 / 97 across the capture.
- **actorId:** many distinct monster instances, e.g. per stream clusters `0x0174..0x017b` and `0x020f`, `0x02ed`, `0x028d..0x0291`, `0x03a5..0x03a9`, `0x0340` — these are **monster registry instance ids, not player ids.** Per-stream 0x26 counts: `.169` s12 = 259, s6 = 21; `.173` s3 = 57, s9 = 15; smaller counts on `.171`/`.173` s15. (Resolving instance id → NPC-type row needs the spawn/world-actor records from the same capture; the montage rule below is NPC-type-independent.)

## What it coincides with
The session markers (`captures/phase3-markers-20261212-173003.md`) document the scenario: *"Beast hits you ~70× without you attacking"* — monster→player melee, no player attacks. So **every 0x26 coincides with a monster basic-attack swing.** No skill montages and no death montages appear as 0x26 in this capture (montage_type never left 0x05). The player character never appears as the `actorId` (these are all NPC/monster instances).

## Index rule — it is a uniform random pick over the MONSTER'S OWN variant set (NOT a 50/25/25 global roll)
The per-actor index sequence for one monster (actor 0x175, stream ≈ time order) is
`0 1 2 2 2 2 1 0 2 2 2 2 2 0 0 1 2 0 2 0 2 2 1 0 1 0 0 2 2 1 0 0 0 0 2 0 2 2 2 2 1 0 0 2 0 1 2 0 1 1 1 2 0 1 1 …` — a random pick per swing, not a 0→1→2 round-robin.

**The aggregate 163/92/97 (≈46/26/28) is NOT a code-level weighted roll (e.g. `rand%4` folding 3→0). It is a pooling artifact of mixing monster types with different numbers of attack-montage variants.** Splitting the 352 frames per monster instance proves it:

| group | frames | idx0 | idx1 | idx2 | shape |
|---|---|---|---|---|---|
| Dorion beast cluster 0x174–0x17b (pooled 4 instances) | 185 | 66 | 55 | 64 | **uniform 1/3** (χ²=1.11, df 2, p≈0.57) |
| 12 monster types seen only at idx0 (8e02 ×10, a703 ×9, a803 ×7, 2801 ×5, …) | 52 | 52 | 0 | 0 | **single variant** (P(all-0 under uniform-3) ≈ 3⁻⁵² ≈ 0) |

So each multi-variant monster picks **uniformly among its V attack-montage variants**; a monster with 3 variants → uniform over {0,1,2}, a monster with 1 variant → always 0. Pooling V=1 monsters (all idx0) with V=3 monsters (uniform) is exactly what skews the global pool toward 0 and produces the ~50/25/25 illusion. The variant count **V is a per-NPC-type property** (how many basic-attack montages that monster's AnimBP/montage set has). The client field is `MontageIndex` (FName @0x149e441a0; the client plays `montage[MontageIndex]`). The *choice* of index is made server-side — it arrives in the s2c packet — so the official selection code is **not** in the client binary; only the montage array it indexes is.

## Rule for our server (what to send)
On a **monster basic (melee) attack**, send s2c **0x26 / 0x00**:
`[0x26][0x00][u64 monster actorId][0x01][montage_type = 0x05][u32 index]` — 16 bytes.
- `montage_type = 0x05` for a basic melee attack (the only type seen in the official capture).
- `index` = **uniform random in `[0, V−1]`**, where `V` = that NPC type's number of basic-attack montage variants. For the 3-variant monsters (the Dorion beasts) that is uniform `{0,1,2}`; for a 1-variant monster it is always `0`. **Do NOT use a fixed 50/25/25 weighting** — that only reproduces the pooled aggregate, not any single monster. If `V` per NPC type is not yet wired, sending `index = 0` always is safe (the client plays `montage[0]`, valid for every monster); add per-type `V` to get the animation variety back.
- `field10 = 0x01` constant.
- One 0x26 per swing; it is purely cosmetic (plays the attack animation on the attacking monster actor) and is independent of the damage/HP messages (0x15/0x02) that carry the actual hit.

## Open / caveat
- Other `montage_type` values (ranged attack, skill cast, death, spawn) were not present as 0x26 in this capture, so their numeric codes are not yet observed. If the server needs non-basic montages, a capture that includes a monster casting/dying is required to extend the type table. (`OnAIPerformMeleeAttack` / `OnAIPerformRangedAttack` exist as separate natives — ranged may use a different type byte.)
- Literal pcap frame numbers were not extracted (the decoder emits op/sub/len/hex per frame, not `frame.number`); references above are by decoded stream + counts. A timestamped re-extract to a scratch dir can add frame numbers on request (the existing `logs/decoded/official-*.jsonl` are CI golden fixtures and must not be overwritten).
